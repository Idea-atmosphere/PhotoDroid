//! The platform services the shared UI calls (`photocraft_ui_egui::Services`), for Android.
//!
//! Files come in through the system file picker: the activity hands each picked file over (as a
//! descriptor, or as a copy in app cache) and a reader thread puts its bytes in [`Link::inbox`],
//! for the UI to open. The UI thread never reads a file itself. Saves go to `Projects` or `Output`
//! inside `Download/PhotoDroid` through MediaStore (see `PhotoCraftActivity.save`). Preferences, crash recovery and brush
//! presets live in app-private storage. Anything that needs a desktop facility is left `None`, so
//! the UI hides or skips it, as it does on the web.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use photocraft_doc::Document;
use photocraft_format::RecoveryStore;
use craft::host::{FileError, Files, PickId, PickRequest, Picked, PendingPick, WriteIntent};
use photocraft_ui_egui::{ExportSettings, Inbox, Recoverable, Services};

use crate::platform;
use crate::protocol;

/// Storage used by the Android shell. Recovery, preferences and the temporary font copy stay in
/// app-private internal storage. The activity mirrors user fonts from `Download/PhotoDroid/Fonts`
/// into [`Dirs::fonts`], and publishes diagnostic logs to `Download/PhotoDroid/log` through
/// MediaStore; neither operation needs a broad storage permission.
#[derive(Clone)]
pub struct Dirs {
    root: PathBuf,
}

impl Dirs {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Private staging copy of the user's public TTF/OTF/TTC/OTC files. The activity refreshes it
    /// on a worker before the Text tool registers this directory.
    pub fn fonts(&self) -> PathBuf {
        self.root.join("Fonts")
    }

    pub fn presets(&self) -> PathBuf {
        self.root.join("Presets")
    }

    fn preferences(&self) -> PathBuf {
        self.root.join("preferences.json")
    }

    fn recovery(&self) -> PathBuf {
        self.root.join("Recovery")
    }

    fn staging(&self) -> PathBuf {
        self.root.join("staging")
    }

    fn export_index(&self) -> PathBuf {
        // Previous versions indexed URIs under Download/PhotoCraft. Start a separate index for
        // Download/PhotoDroid so saving or clearing logs never deletes files in the old folder.
        self.root.join("exports-photodroid.txt")
    }
}

/// A message for the user, shown as a notice on the next frame.
pub struct Message {
    pub error: bool,
    pub text: String,
}

/// What the services, the shell and the reader threads share. The reader threads can't touch the
/// UI, so everything they hand over is locked, and `ctx` wakes the UI when there is something new.
#[derive(Clone)]
pub struct Link {
    /// Files read from the picker, drained by the UI each frame (see `PhotocraftApp::logic`).
    pub inbox: Inbox,
    messages: Arc<Mutex<Vec<Message>>>,
    picking: Arc<AtomicBool>,
    /// A Save As pick waiting for the system create-document picker, with the suggested name and
    /// the ticket its answer goes to.
    pending_save: Arc<Mutex<Option<(u64, String)>>>,
    /// The answers the picker gave, each under its ticket; `AndroidFiles::take_answer` drains them.
    picked: Arc<Mutex<Vec<(u64, Picked)>>>,
    next_pick: Arc<AtomicU64>,
    /// Display name -> content URI chosen in the Save As picker, so the write that follows the
    /// dialog (and later plain Saves of that name) go to the user's chosen location.
    save_targets: Arc<Mutex<HashMap<String, String>>>,
    /// The transparent Android IME view is active, so its event queue needs regular frames.
    keyboard: Arc<AtomicBool>,
    diagnostic_worker: Arc<Mutex<Option<crate::diagnostic_worker::Worker>>>,
    ctx: egui::Context,
}

impl Link {
    pub fn new(ctx: egui::Context) -> Self {
        Self {
            inbox: Inbox::default(),
            messages: Arc::default(),
            picking: Arc::default(),
            pending_save: Arc::default(),
            picked: Arc::default(),
            next_pick: Arc::default(),
            save_targets: Arc::default(),
            keyboard: Arc::default(),
            diagnostic_worker: Arc::default(),
            ctx,
        }
    }

    pub fn notify(&self, error: bool, text: impl Into<String>) {
        locked(&self.messages).push(Message { error, text: text.into() });
        self.ctx.request_repaint();
    }

    /// Drain the writer before the Android activity and its JNI reference go away.
    pub fn stop_diagnostic_worker(&self) {
        let worker = locked(&self.diagnostic_worker).take();
        drop(worker);
    }

    /// A file has been read: it goes to the UI's inbox.
    pub fn deliver(&self, name: String, bytes: Vec<u8>) {
        locked(&self.inbox).push((name, bytes));
        self.ctx.request_repaint();
    }

    pub fn take_messages(&self) -> Vec<Message> {
        std::mem::take(&mut *locked(&self.messages))
    }

    /// The system picker is open, so its files and its end are still to come.
    pub fn is_picking(&self) -> bool {
        self.picking.load(Ordering::Relaxed)
    }

    pub fn set_picking(&self, picking: bool) {
        self.picking.store(picking, Ordering::Relaxed);
    }

    pub fn is_keyboard_active(&self) -> bool {
        self.keyboard.load(Ordering::Relaxed)
    }

    fn set_keyboard_active(&self, active: bool) {
        self.keyboard.store(active, Ordering::Relaxed);
        // Also schedule a final drain when the keyboard is being hidden.
        self.ctx.request_repaint();
    }

    /// The name -> chosen-URI map the saver writes through (see `Saver::save`).
    pub fn save_targets(&self) -> Arc<Mutex<HashMap<String, String>>> {
        self.save_targets.clone()
    }

    /// Asks the activity for a create-document (Save As) picker; its answer arrives through
    /// [`Self::resolve_save_as`] and goes to ticket `id`.
    fn start_save_as(&self, id: u64, suggested: &str) {
        let name = protocol::file_name(suggested);
        *locked(&self.pending_save) = Some((id, name.clone()));
        let argument = protocol::join_fields(&[&name, protocol::mime_type(&name)]);
        if let Err(e) = platform::call("save_as", &argument).and_then(|r| protocol::parse_reply(&r)) {
            if let Some((id, _)) = locked(&self.pending_save).take() {
                locked(&self.picked).push((id, Picked::Cancelled));
            }
            self.notify(true, format!("The Save As picker could not be opened: {e}"));
        }
    }

    /// The Save As picker answered: answer ticket `id` with the chosen path (recording where writes
    /// of that name go), or with a cancel when the user backed out.
    pub fn resolve_save_as(&self, name: String, uri: String) {
        let Some((id, suggested)) = locked(&self.pending_save).take() else { return };
        if uri.is_empty() {
            locked(&self.picked).push((id, Picked::Cancelled));
            return;
        }
        let chosen = if name.is_empty() { suggested } else { protocol::file_name(&name) };
        locked(&self.save_targets).insert(chosen.clone(), uri);
        locked(&self.picked).push((id, Picked::Saved { path: PathBuf::from(chosen), file_type: None }));
    }

    fn start_picker(&self) {
        self.set_picking(true);
        if let Err(e) = platform::call("open", "").and_then(|reply| protocol::parse_reply(&reply)) {
            self.set_picking(false);
            self.notify(true, format!("The file picker could not be opened: {e}"));
        }
    }
}

/// Lock a queue; a thread that panicked while holding it leaves the queue usable.
fn locked<T>(queue: &Mutex<T>) -> MutexGuard<'_, T> {
    queue.lock().unwrap_or_else(|e| e.into_inner())
}

/// The file service the UI picks through (`Services::files`). The phone has no native panel
/// (`craft-dialogs` wraps `rfd`, which has no Android backend), so a pick starts the system picker
/// and its answer comes back here: Open through the activity's own picker into [`Link::inbox`], Save
/// through the create-document picker (`Link::start_save_as`). Reads and writes go to the shares the
/// activity hands over, which is where the save targets live.
pub struct AndroidFiles {
    link: Link,
    /// Writes go through the same saver the export path uses, so a Save As target the user placed is
    /// honoured and exports land in Projects/Output like every other write.
    saver: SaverHandle,
}

impl AndroidFiles {
    pub fn new(link: Link, saver: SaverHandle) -> Self {
        Self { link, saver }
    }

    fn next_ticket(&self) -> u64 {
        self.link.next_pick.fetch_add(1, Ordering::SeqCst) + 1
    }
}

impl Files for AndroidFiles {
    fn pick(&self, request: PickRequest) -> PickId {
        let id = self.next_ticket();
        match request.kind {
            craft::host::PickKind::Save => {
                let suggested = suggested_name(&request);
                self.link.start_save_as(id, &suggested);
            }
            // Open and Folder: the activity's own picker, and the picked files go to the inbox as a
            // new document each, the way File > Open has always worked on the phone. The pick itself
            // is answered as cancelled so nothing waits on a path it cannot get.
            craft::host::PickKind::Open | craft::host::PickKind::OpenMany | craft::host::PickKind::Folder => {
                self.link.start_picker();
                locked(&self.link.picked).push((id, Picked::Cancelled));
            }
        }
        PickId(id)
    }

    fn take_answer(&self, id: PickId) -> Option<Picked> {
        let mut picked = locked(&self.link.picked);
        let at = picked.iter().position(|(ticket, _)| *ticket == id.0)?;
        Some(picked.remove(at).1)
    }

    fn forget(&self, id: PickId) {
        locked(&self.link.picked).retain(|(ticket, _)| *ticket != id.0);
        if locked(&self.link.pending_save).as_ref().is_some_and(|(ticket, _)| *ticket == id.0) {
            *locked(&self.link.pending_save) = None;
        }
    }

    fn pending_pick(&self) -> Option<PendingPick> {
        None
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, FileError> {
        std::fs::read(path).map_err(|e| FileError::Other(e.to_string()))
    }

    fn write(&self, path: &Path, bytes: &[u8], _intent: WriteIntent) -> Result<bool, FileError> {
        locked(&self.saver).save(&path.to_string_lossy(), bytes).map(|()| false).map_err(FileError::Other)
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn last_folder(&self, _purpose: &str) -> Option<PathBuf> {
        None
    }

    fn save(&self, request: PickRequest, _bytes: Vec<u8>) -> PickId {
        let id = self.next_ticket();
        let suggested = suggested_name(&request);
        self.link.start_save_as(id, &suggested);
        PickId(id)
    }

    fn can_pick(&self) -> bool {
        true
    }

    fn browser_saves(&self) -> bool {
        false
    }
}

/// The settings store's own file access (`craft::settings::SettingsFiles`): plain reads and writes in
/// the app-private folder, which is the store's `Location::Dir`. The store keeps its rules — a backup
/// before an overwrite, a damaged file moved aside, owner-only permissions — and asks only for the
/// operations.
pub struct AndroidSettingsFiles;

impl craft::settings::SettingsFiles for AndroidSettingsFiles {
    fn read_bytes(&self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn write(&self, path: &Path, text: &str) -> std::io::Result<()> {
        write_atomic(path, text.as_bytes()).map_err(std::io::Error::other)
    }

    fn move_aside(&self, path: &Path) -> std::io::Result<PathBuf> {
        let aside = path.with_extension("damaged");
        std::fs::rename(path, &aside)?;
        Ok(aside)
    }

    fn write_backup(&self, path: &Path, text: &str) -> std::io::Result<()> {
        let backup = path.with_extension("bak");
        write_atomic(&backup, text.as_bytes()).map_err(std::io::Error::other)
    }

    fn create_dir(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)
    }

    /// Whether the store may write in `dir`: the app-private folder always is. The check the store's
    /// disk access does (`craft::settings::recovery::check_writable`) is behind the crate's own path
    /// helpers, so a folder that is there and readable stands for it.
    fn check_writable(&self, dir: &Path) -> std::io::Result<()> {
        let meta = std::fs::metadata(dir)?;
        if meta.is_dir() {
            Ok(())
        } else {
            Err(std::io::Error::other(format!("{} is not a folder", dir.display())))
        }
    }
}

/// Builds the services for one launch. `link` is the same one the shell polls.
pub fn services(dirs: &Dirs, link: &Link) -> Services {
    let store: SharedRecovery = Rc::new(RefCell::new(Some(RecoveryStore::new(dirs.recovery()))));
    // Preferences and saved memories live in the app-private folder, read and written through the same
    // files service the picks go through.
    let settings = craft::settings::SettingsStore::open_with(craft::settings::OpenOptions::new(
        craft::settings::Location::Dir(dirs.preferences()),
    ).files(std::sync::Arc::new(AndroidSettingsFiles)));
    let (autosave_store, results_store, flush_store, discard_store, adopt_store) =
        (store.clone(), store.clone(), store.clone(), store.clone(), store);
    let recovery_dir = dirs.recovery();
    // Serialize log writes, exports and log deletion, including the shared MediaStore URI index.
    let saver = Arc::new(Mutex::new(Saver::new(dirs.staging(), dirs.export_index(), link.save_targets())));
    let files = Arc::new(AndroidFiles::new(link.clone(), saver.clone()));
    let saver_for_debug = saver.clone();
    let worker_saver = saver.clone();
    let generation = Arc::new(AtomicU64::new(0));
    let worker_generation = generation.clone();
    let enqueue_generation = generation.clone();
    let manual_generation = generation.clone();
    let worker_ctx = link.ctx.clone();
    let worker = crate::diagnostic_worker::Worker::new(move |snapshot| {
        let text = photocraft_doc::diag::dump();
        let lines = text.lines().count();
        let began = std::time::Instant::now();
        let saver = locked(&worker_saver);
        if !crate::diagnostic_worker::snapshot_is_current(&snapshot, worker_generation.load(Ordering::SeqCst), photocraft_doc::diag::enabled()) {
            return;
        }
        crate::crash_report::keep_copy(text.as_bytes());
        match saver.save_log(crate::crash_report::LOG_NAME, text.as_bytes()) {
            Ok(()) => photocraft_doc::diag::note_quiet(move || format!("log saved: {lines} lines in {} ms (background)", began.elapsed().as_millis())),
            Err(e) => {
                log::warn!("the background diagnostic log could not be saved: {e}");
                photocraft_doc::diag::mark_dirty();
                worker_ctx.request_repaint();
            }
        }
    });
    let queue_diagnostic_log: Option<Box<dyn FnMut() -> Result<(), String>>> = match worker {
        Ok(worker) => {
            *locked(&link.diagnostic_worker) = Some(worker);
            let slot = link.diagnostic_worker.clone();
            Some(Box::new(move || {
                let slot = locked(&slot);
                let worker = slot.as_ref().ok_or("diagnostic writer stopped")?;
                // `Ok(false)` is "the writer is busy with one now": the lines stay due and the app asks again next
                // frame, so a log that keeps changing still gets written.
                worker.enqueue_latest(enqueue_generation.load(Ordering::SeqCst)).map(|_| ()).map_err(str::to_string)
            }))
        }
        Err(e) => {
            log::warn!("could not start background diagnostic writer: {e}");
            None
        }
    };
    let (debug_root, cpu_root) = (dirs.root().to_path_buf(), dirs.root().to_path_buf());
    let keyboard_link = link.clone();
    Services {
        import: Some(Box::new(|name: &str, bytes: &[u8], opts: &photocraft_io::ImportOptions| {
            crate::crash_guard::guard("Open", || {
                photocraft_io::import_with_options(name, bytes, opts).map(|r| (r.document, r.warnings)).map_err(|e| e.to_string())
            })
        })),
        export: Some(Box::new(export_document)),
        files: Some(files),
        settings: Some(settings),
        write: Some(Box::new(move |path: &str, bytes: &[u8]| {
            let name = protocol::file_name(path);
            if is_diagnostic_log(&name) {
                // Keep a second private copy for an unclean shutdown; publish the readable log in
                // Download/PhotoDroid/log without sending ordinary .txt exports there.
                // An older queued snapshot must not overwrite an explicit save.
                if name == crate::crash_report::LOG_NAME {
                    manual_generation.fetch_add(1, Ordering::SeqCst);
                }
                let saver = locked(&saver);
                if name == crate::crash_report::LOG_NAME && photocraft_doc::diag::enabled() {
                    crate::crash_report::keep_copy(bytes);
                }
                return saver.save_log(&name, bytes);
            }
            locked(&saver).save(path, bytes)
        })),
        queue_diagnostic_log,
        font_folder: Some(Box::new(font_folder)),
        set_debug_log: Some(Box::new(move |enabled: bool| {
            generation.fetch_add(1, Ordering::SeqCst);
            let saver = locked(&saver_for_debug);
            crate::crash_report::set_debug_enabled(&debug_root, enabled);
            if !enabled {
                // Remove logs in Download/PhotoDroid/log and logs written by older versions into
                // the export folder itself.
                saver.remove_logs()?;
            }
            Ok(())
        })),
        set_cpu_cores: Some(Box::new(move |cores: usize| {
            crate::crash_report::save_cpu_cores(&cpu_root, cores);
            Ok(())
        })),
        open_url: Some(Box::new(open_url)),
        // The activity makes the request explicit (see `softKeyboard` there); a failed request
        // leaves the keyboard as it is.
        soft_keyboard: Some(Box::new(move |show: bool| {
            keyboard_link.set_keyboard_active(show);
            let _ = platform::call("keyboard", if show { "show" } else { "hide" });
        })),
        inbox: Some(link.inbox.clone()),
        append_text: Some(Box::new(append_text)),
        // Queued, then written in the background: the queue's refusal is the error returned here, and the
        // outcome of each write comes back through `autosave_results`, which the app polls every frame.
        autosave: Some(Box::new(move |doc: &Arc<Document>, revision: u64, path: Option<&str>| {
            with_store(&autosave_store, |s| s.autosave_checked(doc, revision, path.map(str::to_string))).and_then(|queued| queued)
        })),
        // Android must not wait ten minutes for crash recovery: dirty revisions become eligible
        // on each upkeep pass, while the incremental writer coalesces rapid edits.
        autosave_on_change: true,
        autosave_results: Some(Box::new(move || with_store(&results_store, |s| s.take_completed()).unwrap_or_default())),
        flush_autosaves: Some(Box::new(move || with_store(&flush_store, |s| s.flush()).unwrap_or_default())),
        discard_autosave: Some(Box::new(move |id: u64| {
            let _ = with_store(&discard_store, |s| s.discard(id));
        })),
        // Listed now; each document is read only when the user opens it (the shell runs `load` on a worker).
        recover: Some(Box::new(move || {
            photocraft_format::list_recovery(&recovery_dir)
                .into_iter()
                .map(|e| Recoverable {
                    key: e.info.key.clone(),
                    name: e.info.document_name.clone(),
                    path: e.info.original_path.clone(),
                    load: Box::new(move || photocraft_format::recover(&e).map_err(|err| err.to_string())),
                })
                .collect()
        })),
        adopt_autosave: Some(Box::new(move |id: u64, key: &str| {
            let _ = with_store(&adopt_store, |s| s.adopt(id, key));
        })),
        // Clipboard images, OS events, displays, automation and the desktop-only file dialogs
        // (open-paths-as-arguments, rfd's save dialog) are not used here: the defaults are None.
        ..Default::default()
    }
}

fn export_document(doc: &Document, path: &str, settings: &ExportSettings) -> Result<(Vec<u8>, Vec<String>), String> {
    let opts = settings.io_options();
    crate::crash_guard::guard("Export", || photocraft_io::export(doc, path, &opts).map(|r| (r.bytes, r.warnings)).map_err(|e| e.to_string()))
}

/// The activity's font folder actions (see `Services::font_folder`).
fn font_folder(action: &str) -> Result<String, String> {
    let command = match action {
        "import" => "import_font",
        "grant" => "grant_fonts",
        "access" => "font_access",
        "rescan" => "rescan_fonts",
        other => return Err(format!("unknown font folder action: {other}")),
    };
    platform::call(command, "").and_then(|reply| protocol::parse_reply(&reply))
}

/// Open a web link in the browser (or the app that handles it).
fn open_url(url: &str) -> Result<(), String> {
    let reply = platform::call("url", url)?;
    protocol::parse_reply(&reply).map(|_| ())
}

/// Append to a text file (the History Log).
fn append_text(path: &str, text: &str) -> Result<(), String> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

/// Write `bytes` crash-safely (temp file beside the target, fsync, rename; see
/// `photocraft_format::atomic_write`), so an interrupted save never destroys the old file.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    photocraft_format::atomic_write(path, bytes).map_err(|e| e.to_string())
}

/// Only the app's own diagnostic names go to `log`; a document export never changes destination
/// merely because it is a `.txt` file.
fn is_diagnostic_log(name: &str) -> bool {
    name == crate::crash_report::LOG_NAME || (name.starts_with("photocraft-log-unclean-") && name.ends_with(".txt"))
}

/// Index keys for published logs carry their subdirectory; legacy root-level log keys have no
/// prefix. Ordinary text exports must never be treated as diagnostics.
fn is_diagnostic_log_key(key: &str) -> bool {
    is_diagnostic_log(key.strip_prefix("log/").unwrap_or(key))
}

/// Saves project documents into `Download/PhotoDroid/Projects`, other exports into `Output`, and
/// diagnostic logs into `log`. It remembers the copy each key was saved to, so a second save
/// replaces that copy instead of adding "name (1)". Bare document keys also retain the previous
/// root-level URI within this folder. Log keys have a `log/` prefix to avoid document collisions.
/// The saver as the file service holds it: the same queue the export path writes through.
type SaverHandle = Arc<Mutex<Saver>>;

/// The name a Save pick starts with: the request's own, or the app's default when it named none.
fn suggested_name(request: &PickRequest) -> String {
    request.file_name.clone().unwrap_or_else(|| "Untitled.png".to_owned())
}

struct Saver {
    staging: PathBuf,
    index: PathBuf,
    saved: RefCell<HashMap<String, String>>,
    /// Display name -> content URI from the Save As picker (shared with the dialog service).
    targets: Arc<Mutex<HashMap<String, String>>>,
}

impl Saver {
    fn new(staging: PathBuf, index: PathBuf, targets: Arc<Mutex<HashMap<String, String>>>) -> Self {
        let saved = std::fs::read_to_string(&index).map(|text| protocol::parse_index(&text)).unwrap_or_default();
        Self { staging, index, saved: RefCell::new(saved), targets }
    }

    fn save(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        let name = protocol::file_name(path);
        // A name the user placed with the Save As picker: write to that exact URI instead of
        // the default Projects/Output folder, with no storage permission involved.
        let target = locked(&self.targets).get(&name).cloned();
        if let Some(uri) = target {
            return self.save_to_uri(&name, &uri, bytes);
        }
        let command = if protocol::is_project_file(&name) { "save_project" } else { "save_output" };
        // Reuse the bare-name key within this folder; replace its previous copy only after the
        // new copy in Projects/Output is complete.
        self.save_as(command, &name, &name, bytes)
    }

    /// Write to the exact content URI the user picked in the Save As picker.
    fn save_to_uri(&self, name: &str, uri: &str, bytes: &[u8]) -> Result<(), String> {
        let staged = self.stage(name, bytes)?;
        let staged_path = staged.to_string_lossy().into_owned();
        let argument = protocol::join_fields(&[name, protocol::mime_type(name), staged_path.as_str(), uri]);
        let reply = platform::call("save_to_uri", &argument);
        let _ = std::fs::remove_file(&staged);
        protocol::parse_reply(&reply?).map_err(|e| format!("{name} could not be saved: {e}"))?;
        self.saved.borrow_mut().insert(name.to_string(), uri.to_string());
        Ok(())
    }

    fn save_log(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.save_as("save_log", &format!("log/{name}"), name, bytes)
    }

    fn save_as(&self, command: &str, key: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
        let previous = self.saved.borrow().get(key).cloned().unwrap_or_default();
        // The activity copies from a file, so the bytes are staged in app-private storage first.
        let staged = self.stage(name, bytes)?;
        let staged_path = staged.to_string_lossy().into_owned();
        let argument = protocol::join_fields(&[name, protocol::mime_type(name), staged_path.as_str(), previous.as_str()]);
        let reply = platform::call(command, &argument);
        let _ = std::fs::remove_file(&staged);
        let uri = protocol::parse_reply(&reply?).map_err(|e| format!("{name} could not be saved: {e}"))?;
        self.saved.borrow_mut().insert(key.to_string(), uri);
        let index = protocol::format_index(&self.saved.borrow());
        if let Err(e) = write_atomic(&self.index, index.as_bytes()) {
            log::warn!("could not remember where exports were saved: {e}");
        }
        Ok(())
    }

    fn stage(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let fail = |e: std::io::Error| format!("{name} could not be staged: {e}");
        std::fs::create_dir_all(&self.staging).map_err(fail)?;
        let staged = self.staging.join(format!("{}-{name}", NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&staged, bytes).map_err(fail)?;
        Ok(staged)
    }

    fn remove_logs(&self) -> Result<(), String> {
        let mut uris = Vec::new();
        {
            let mut saved = self.saved.borrow_mut();
            let log_keys: Vec<String> = saved
                .keys()
                .filter(|k| is_diagnostic_log_key(k))
                .cloned()
                .collect();
            for key in log_keys {
                if let Some(uri) = saved.remove(&key)
                    && !uri.is_empty()
                {
                    uris.push(uri);
                }
            }
            let index = protocol::format_index(&saved);
            if let Err(e) = write_atomic(&self.index, index.as_bytes()) {
                log::warn!("could not update export index after removing logs: {e}");
            }
        }
        let refs: Vec<&str> = uris.iter().map(String::as_str).collect();
        let argument = protocol::join_fields(&refs);
        let reply = platform::call("delete_logs", &argument)?;
        protocol::parse_reply(&reply).map(|_| ())
    }
}

type SharedRecovery = Rc<RefCell<Option<RecoveryStore>>>;

/// Run `f` on the recovery store. The service closures never call each other, so the store is
/// never borrowed twice.
fn with_store<R>(store: &SharedRecovery, f: impl FnOnce(&mut RecoveryStore) -> R) -> Result<R, String> {
    let mut slot = store.try_borrow_mut().map_err(|_| "crash recovery is busy".to_string())?;
    Ok(f(slot.as_mut().ok_or("no storage directory")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_export_index_is_read_back_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("photocraft-android-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let index = dir.join("exports.txt");
        let saver = Saver::new(dir.join("staging"), index.clone(), Arc::default());
        saver.saved.borrow_mut().insert("cat.psd".into(), "content://media/external_primary/downloads/7".into());
        write_atomic(&saver.index, protocol::format_index(&saver.saved.borrow()).as_bytes()).unwrap();
        let restarted = Saver::new(dir.join("staging"), index, Arc::default());
        assert_eq!(restarted.saved.borrow().get("cat.psd").map(String::as_str), Some("content://media/external_primary/downloads/7"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_new_folder_uses_a_separate_index_from_the_old_folder() {
        let dir = std::env::temp_dir().join(format!("photodroid-android-folder-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("exports.txt");
        std::fs::write(&old, "old index remains untouched").unwrap();
        let dirs = Dirs::new(dir.clone());
        let index = dirs.export_index();
        assert_eq!(index, dir.join("exports-photodroid.txt"));
        let saver = Saver::new(dirs.staging(), index.clone(), Arc::default());
        assert!(saver.saved.borrow().is_empty(), "old folder URIs must not be used for replacements or log deletion");
        saver.saved.borrow_mut().insert("cat.psd".into(), "content://media/new".into());
        write_atomic(&index, protocol::format_index(&saver.saved.borrow()).as_bytes()).unwrap();
        let restarted = Saver::new(dirs.staging(), index, Arc::default());
        assert_eq!(restarted.saved.borrow().get("cat.psd").map(String::as_str), Some("content://media/new"));
        assert_eq!(std::fs::read_to_string(old).unwrap(), "old index remains untouched");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_diagnostic_log_index_keys_are_cleaned_up() {
        assert!(is_diagnostic_log_key("log/photocraft-log.txt"));
        assert!(is_diagnostic_log_key("log/photocraft-log-unclean-42.txt"));
        assert!(is_diagnostic_log_key("photocraft-log.txt"), "legacy root-level logs are included");
        assert!(!is_diagnostic_log_key("notes.txt"));
        assert!(!is_diagnostic_log_key("log/README.txt"));
        assert!(!is_diagnostic_log_key("log/photocraft-log-notes.txt"));
    }

    #[test]
    fn a_failed_recovery_store_reports_instead_of_panicking() {
        let store: SharedRecovery = Rc::new(RefCell::new(None));
        assert_eq!(with_store(&store, |_| ()), Err("no storage directory".to_string()));
    }
}
