# PhotoDroid: PhotoCraft for Android

<p align="center" dir="ltr">
  <a href="https://github.com/Idea-atmosphere/PhotoDroid/releases"><img alt="Total downloads" src="https://img.shields.io/github/downloads/Idea-atmosphere/PhotoDroid/total?style=for-the-badge&amp;logo=android&amp;logoColor=white&amp;label=Downloads&amp;color=3A5AD4"></a>
  <a href="https://github.com/Idea-atmosphere/PhotoDroid/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Idea-atmosphere/PhotoDroid?style=for-the-badge&amp;label=Latest&amp;color=7A4FD1"></a>
  <a href="https://github.com/Idea-atmosphere/PhotoDroid/stargazers"><img alt="Stars" src="https://img.shields.io/github/stars/Idea-atmosphere/PhotoDroid?style=for-the-badge&amp;logo=github&amp;label=Stars&amp;color=2F7D6B"></a>
  <a href="README.md#licence"><img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-5B6690?style=for-the-badge"></a>
  <a href="https://idea-atmosphere.github.io/Nothing/designs/minimal.html"><img alt="Donate — Gram (TON), Tron (TRX), Ethereum (ETH)" src="https://img.shields.io/badge/Donate-TON%20%C2%B7%20TRX%20%C2%B7%20ETH-E5397A?style=for-the-badge&amp;logo=githubsponsors&amp;logoColor=white"></a>
</p>

<p align="center" dir="ltr">
  <img src="assets/screenshots/01.png" alt="PhotoDroid home screen" width="42%">
  <img src="assets/screenshots/02.png" alt="PhotoDroid editing canvas with virtual mouse and magnifier" width="42%">
</p>

The badge counts downloads of all GitHub Release assets, not unique users or installs. APK and ZIP downloads are counted separately.

**English** | [فارسی](README.fa.md)

**PhotoDroid** ([`Idea-atmosphere/PhotoDroid`](https://github.com/Idea-atmosphere/PhotoDroid)) is an open-source Android port of the desktop [PhotoCraft](https://github.com/storytold/photocraft) image and photo editor — a clean-room Adobe Photoshop (PSD/PSB) editor written in pure Rust
(synced through upstream commit `924e125060741f28e7caacaf2966cec536df81ca`; previous baseline `d2330fccea04d886c93fe7ee35757b72b5db6aff`; see [Upstream sync](#upstream-sync)). The Rust engine and file codecs derive from the desktop app, with Android adaptations; the interface
now comes from the craft framework, and the phone layer is being rebuilt on it. The shell also differs: instead of a winit window with native dialogs,
the app runs inside an Android `NativeActivity`, with the system file picker, MediaStore for saves,
app-private storage for preferences, crash recovery and brush presets, and public
`Download/PhotoDroid/Projects`, `Output`, `Fonts` and `log` folders.

> **Status:** CI builds an arm64 APK and runs host and interface tests. Selected features have been
> tested on an Android device; device coverage is not complete.

## What is in this repository

| Path | What it is |
|---|---|
| `crates/` | The shared engine and UI, ported from upstream through `924e125060741f28e7caacaf2966cec536df81ca` (`engine-core`/`engine-paint`/`engine-vector` behind the `engine` facade, codecs, I/O, text, GPU, `ui-egui`). Two desktop-only crates were left out: `automation` (the TCP/MCP control server) and `tablet` (X11/macOS pen input). PhotoDroid's Android adaptations are being rebuilt on the UI framework upstream adopted in #15449; see [Upstream sync](#upstream-sync). |
| `assets/`, `contributors/` | Fonts, icons, dictionary and app icon the crates embed at build time, with their licences (see `ATTRIBUTION.md`). |
| `apps/photocraft-android/` | The Android shell: a Rust `cdylib` that eframe runs through `android-native-activity`. `src/shell.rs` is the eframe app, `src/services.rs` the platform services, `src/platform.rs` the JNI bridge, `src/protocol.rs` the text protocol with the Java side, `src/intake.rs` the reading of picked files (host-tested). |
| `android/` | The Gradle project: `PhotoCraftActivity` (Java), the manifest, and the launcher icons. |
| `.github/workflows/android.yml` | CI: host tests, the arm64 library, and the APK. `.github/scripts/report-failure.sh` turns a failed build's errors into annotations. |

### Upstream sync

The most recent upstream commit integrated into this branch is **`924e125060741f28e7caacaf2966cec536df81ca`** (2026-12-05, PhotoCraft PR #20602). The prior upstream baseline was `d2330fccea04d886c93fe7ee35757b72b5db6aff`. The fork contains additional Android changes, so the shared files are not necessarily identical to upstream.

For the next sync, fetch PhotoCraft and review commits **after** `924e125060741f28e7caacaf2966cec536df81ca` through the chosen new target (for example, `git log 924e125060741f28e7caacaf2966cec536df81ca..upstream/main` and `git diff 924e125060741f28e7caacaf2966cec536df81ca upstream/main`). Work on a branch, preserve PhotoDroid's Android-specific changes when resolving conflicts, run the Android build and host/interface tests, and update the baseline here only after integrating the target.

How this sync was done (9608 upstream commits, 4347 files). The upstream tree of `crates/`, `Cargo.toml`, `ATTRIBUTION.md`, `NOTICE` and `assets/` was taken at `924e125060741f28e7caacaf2966cec536df81ca`, then adapted for this port:

- The workspace keeps only `crates/*`; the desktop apps (`apps/photocraft`, `photocraft-cli`, `photocraft-web*`) and `xtask` are not ported, and `crates/automation` and `crates/tablet` were dropped as before.
- Upstream split `crates/engine` into `engine-core`, `engine-paint` and `engine-vector` behind a thin `engine` facade, and moved `cms`, `codecs`, `psd`, `heif` and `affinity` into the shared `craft-libs` crates (`craft-cms`, `craft-image-codecs`, `craft-psd`, `craft-heif`, `craft-affinity`). The workspace version is `0.23.1` and the framework revision is `c421832`; `crates/oil-round-proof` is new.
- Translations moved out of the repository: `crates/ui-egui/src/i18n/*.tsv` are gone in favour of the `craft-i18n` catalogs embedded from `CRAFT_I18N_DIR` (the commit in `craft-i18n.rev`). The Android rows this fork had added to the old TSVs (Virtual mouse, Virtual keyboard, Magnifier, Save Diagnostic Log, …) are not in `craft-i18n` yet; they belong with the phone layer's rebuild.
- **The interface was rewritten upstream.** Upstream commit `ed14e1c41` (#15449, “PhotoCraft on the craft UI framework”) replaced the hand-written egui interface with the `craft` framework: 1167 files changed in `crates/ui-egui` alone. PhotoDroid's phone layer (`mobile.rs`, `phone_sheet_layout.rs`, `virtual_mouse.rs`, `virtual_input.rs`, `touch_guard.rs`, `swipe_cadence.rs`, `donate_button.rs`, `action_diagnostic_log.rs`, `canvas/loupe_contrast.rs`, about 6400 lines) is written against the old egui interface and its internals, so it cannot compile against this tree. Those files and the shell (`apps/photocraft-android`) are kept unchanged in the tree but are **not yet wired in**: `apps/photocraft-android` is excluded from the workspace `members`, and the phone modules are carried without `mod` declarations. Rebuilding them on the framework, and re-adding the shell as a member, is the next sync step; `docs/phone-ui-rebuild.md` maps each of the kept modules onto the framework's own components (the shell's slots, the rails, `sections::Panel`, `CommandPalette`, `TaskBar`, `ToolHost::cancel`) and gives the order of work.
- The Android-only pieces that live outside the UI layer are kept and wired in: `crates/doc/src/diag.rs` (the diagnostic log) and `crates/doc/src/cpu.rs` (the CPU-core limit) are declared in `crates/doc/src/lib.rs`; `crates/io/tests/lopdf_security.rs` guards the PDF dependency; `assets/icons/` keeps the phone's glyphs (donate, keyboard, languages, delete, arrows, …) and `crates/ui-egui/src/icon_data.rs` registers them with the app's icon set.
- What the phone layer's rebuild still has to wire, found by checking every `crate::` path in the kept modules against this tree: `mobile.rs` needs `menus::search_items`, `panels::dock_body` (and `dock::Group`), `lasso_ui::phone_bar`, `layer_row_ui::{recorded,renaming}`, `mask_thumbs_ui::recorded` and `tool_memory::select`; `touch_guard.rs` needs `canvas::{tool_event,strokes_live}` and `lasso_ui::pinched`; `virtual_input.rs` needs `cjk_fonts::add_to_all_families` (now `text::cjk_fonts`); `virtual_mouse.rs` needs `gpu_canvas` as a module path (`canvas::gpu_canvas` now). Those were the old egui interface's internals; the framework's shells and rails replace the dock and the menu search, so each has a counterpart to find rather than a line to copy.
- Not imported, by design: PhotoCraft's CI workflows (`.github/workflows/*.yml`, `.coderabbit.yaml`, `sonar-project.properties`), its `contributors/people.toml` additions (the upstream contributors took no part in this port; `contributors.json` is unchanged by upstream), and its desktop-only trees (`docs/`, `book/`, `packaging/`, `scorecard/`, `perf/`, `examples/`, `xtask/`). `Cargo.lock` is not synced: CI resolves it.

The shared crates also carry Android adaptations. The notes below describe the phone layer as it was designed on the pre-#15449 egui interface. That code is preserved in the tree but is not built by this tree yet (see the sync notes above); the entry points that live outside the UI layer — the diagnostic log, the CPU-core limit, the app's icon set — are wired in. The list is kept because it is the specification for the rebuild:

- `crates/text/src/fonts.rs` scans `/system/fonts` on Android and can register the private staging
  copy of the user's public font directory, including nested TTF/OTF/TTC/OTC files;
- `crates/ui-egui/src/gpu_canvas.rs` reads the physical memory on Android as on Linux;
- `crates/ui-egui/Cargo.toml` leaves eframe's `accesskit` feature out of the Android build;
- `crates/ui-egui/src/mobile.rs` (new) is the phone layout. It is used only when the shell sets
  `PhotocraftApp::phone_layout` and the window is narrow, so desktop and web keep their chrome. The
  rest of the change is the flag and its use in `lib.rs` and `canvas.rs` (two-finger pan, phone
  only), and `panels.rs`, where the options bar's contents moved into `options_strip` (re-indented
  only), so the phone can scroll them;
- The touch gestures (`mobile::touch_screen`, `mobile::row_sense`, `mobile::held_or_double`) replace
  the drag or the double-click that is a mouse's only way to do something. They apply only on the
  phone layout (`lib.rs` sets `mobile::set_gestures` each frame) and with a touch screen: the layer
  rows and eyes, the Colour chips, the effect rows (`panels.rs`), the
  swatches (`preset_panels.rs`), the brush rows and groups (`brushes_tab.rs`), the gradient stops
  (`gradient_ui.rs`), the smart filters (`smart_ui.rs`), the layer comps (`comps_ui.rs`), the actions
  (`actions.rs`) and the type panels (`type_panels_ui.rs`);
- `crates/ui-egui/src/lib.rs` and `jobs_ui.rs` gained `open_bytes_owned` and `bytes_owned`, which the
  inbox drain uses: a picked file's bytes go to the background open without a second copy. Opening
  from the desktop is unchanged.
- The engine Type commands support an `allTextLayers` flag for some formatting operations. The phone menu
  supplies it for the relevant commands; OpenType toggles operate on the selected layer.
- `Services::soft_keyboard` bridges explicit Android keyboard requests. The phone settings gear can
  disable the system keyboard independently of the in-app keyboard; typed content is not logged.
- `crates/ui-egui/src/dialogs.rs` and `prefs_ui.rs` fit the dialogs to the phone: a dialog takes the
  width the screen leaves it, a body taller than the screen scrolls above its buttons, and
  Preferences shows its sections as tabs above the fields (`prefs_phone_body`). All of it applies
  only with `mobile::active`; the desktop shows the same dialogs and the same Preferences as before.
- `crates/ui-egui/src/virtual_input.rs` (new) is the on-screen keyboard, a toggle in the phone's top
  bar (`mobile.rs`). The keyboard is a panel in place of the system keyboard, with English and Persian
  layouts and the modifier keys; its events go into the next frame's input in `raw_input_hook`, before
  the clipboard keys, so they take the hardware keys' route. While the keyboard is on, the app suppresses the system keyboard, and the dialogs and the menu keep clear of the keys
  (`dialogs.rs`, `mobile.rs`). `cjk_fonts.rs` exposes `add_to_all_families`, which the keyboard uses
  to load the system's Arabic font for its Persian keys (Android only).
- `crates/ui-egui/src/virtual_mouse.rs` (new) is the virtual mouse, a toggle in the phone's top bar, and
  the magnifier beside it (shown while the pointer is on). The pointer moves by how far a finger moves,
  not to where the finger is, so placing a finger again does not jump it, and it eases to the finger's
  place, so it glides instead of stepping. A slide presses nothing. A tap clicks where the pointer is.
  Two taps in a row are a double click. A second touch that moves after a tap is a drag, and it starts
  the drag lock: the button stays held across lifts, so a finger that lifts and moves again goes on
  dragging, until another double tap ends the lock (single taps then click nothing). Each lift, a second
  finger, or a press on the screen lets the button go, so a stroke ends where the pointer was, and the
  next movement starts a new one there; a view change never carries a stroke across it. Each stroke is
  an undo step. Two fingers that tap together are a right click; two that move pinch and pan as before.
  The magnifier draws a loupe above the pointer, which samples the canvas picture that `canvas.rs`
  records each frame (`record_view`); a rotated view has no such picture, so its frames forget the last
  one (`forget_view`). `raw_input_hook` takes the presses and moves of the first finger on
  the canvas (and only where no floating window is over it) and sends the pointer's in their place; while
  a press on the screen is held, the pointer sends no moves. `logic` asks for frames while the pointer
  eases. The three top-bar toggles use the Lucide icons `mouse-pointer-2`, `search` and `keyboard`, and their
  labels (Virtual mouse, Magnifier, Virtual keyboard) are in the translations. Off the phone, none of this is
  reachable.
- `crates/doc/src/diag.rs` (new) is a diagnostic log: short timestamped lines, kept in memory (the newest
  4000). The engine writes one for each text edit (the damage, the effects' reach, the re-render's
  pixels: `type_cmds.rs`), the canvas writes one for the repaint that follows (`canvas.rs`), and a text
  layer's effect key is written when it changes (`compose/src/lib.rs`). The log is on only in the phone
  build (`lib.rs`). While it changes, it is written to `Download/PhotoDroid/log/photocraft-log.txt` at once and then
  at most every two seconds (`menus.rs`, `tick_diagnostic_log`). Help › Save Diagnostic Log (listed on the phone only)
  saves it at once. `record_panic` puts a panic in the log without waiting for its lock (the panic hook uses it).
- `crates/engine/src/jobs.rs` writes an open's lines to the same log: the bytes read, the decode's time and
  the document's size, layers and text layers, each import warning (20 at most), and the failure or the
  cancel. The open job is the only path the phone uses, so these are the lines that show a PSD's open.
- `crates/ui-egui/src/canvas.rs` repaints the damage of a single edit grown by the document's effect
  reach (`grown_by_effect_reach`). The one-step path used to skip that margin, so a shadow or glow on a
  text layer kept its old pixels after the text changed. This is the fix for that report, and it is a
  shared change: a desktop canvas repaints the same margin when a layer has an effect, and nothing else
  about it changes.
- `crates/text/src/psd.rs` is upstream's, including `9b7349d` (#1560, #1469): an old PSD writer puts point
  text at a zero PointBase with its ink far from the origin, and its transform cancels that origin, so the
  layout that an edit makes lands far off the canvas. On import, such a transform is folded to the ink
  origin (only for that signature; other PSDs are not changed). The one change of ours is a diagnostic line
  in that fold, which the log notes.

## App folders, user fonts and continuous recovery

At startup PhotoDroid creates these folders through MediaStore:

- `Download/PhotoDroid/Projects/`: PSD, PSB, PSDT, PCRAFT and ORA project files are saved here.
- `Download/PhotoDroid/Output/`: other exports, including PNG, JPEG, TIFF and text files, are saved here.
- `Download/PhotoDroid/Fonts/`: put `.ttf`, `.otf`, `.ttc` or `.otc` files here, including inside
  nested folders. A small `README.txt` marks the folder before the first font is added. Because a
  file manager's fonts are not owned by PhotoDroid, the system picker asks for read access to the
  **PhotoDroid** folder: select that folder itself, not all of Download. The grant is persisted for
  later launches; no all-files storage permission is requested. The activity mirrors the fonts to a
  private staging directory and loads them in the background, leaving the originals untouched. Their
  internal family/style names appear in the Text tool's font menus. Restart after adding or replacing
  fonts. Exports and logs still work if the font-folder grant is declined.
- `Download/PhotoDroid/log/`: the current `photocraft-log.txt` and any
  `photocraft-log-unclean-*.txt` from a run that did not end normally are written here through
  MediaStore. A small `README.txt` marks this folder too. Turning diagnostic logging off removes only
  the app's diagnostic logs, not this readme or ordinary text exports.

**Upgrading from older versions:** Existing files in `Download/PhotoCraft` are not automatically
moved or removed. To keep using custom fonts, copy them from the old `Fonts` folder to
`Download/PhotoDroid/Fonts` and grant access to the new `PhotoDroid` folder. Ordinary saves use the
new folder; **Save As** can still choose another location.

Crash recovery no longer waits for the ten-minute default interval on Android. Every changed document
revision is queued on the next UI upkeep pass and written incrementally in the background. If edits
arrive faster than the writer, intermediate queued snapshots are coalesced and the newest complete
snapshot wins. Failed writes retry after two seconds rather than spinning. A normal exit flushes
pending writes; recovered documents are offered at launch. The existing **Save recovery information**
preference still controls whether recovery is enabled.

## Diagnostic log

The phone keeps a log of what the app does (`crates/doc/src/diag.rs`, plus the lines the app writes in
`apps/photocraft-android/src/`). It is in `Download/PhotoDroid/log/photocraft-log.txt`, written as it changes,
and Help › Save Diagnostic Log saves it at once. The log has:

- the start of each run, with the version;
- each open: the bytes read, the decode's time, the size, the layers and text layers, the warnings, and the
  failure or cancel (`jobs.rs`); then `shown as document N` when the UI adds it;
- each text edit and its repaint (see the text notes above);
- `frames: …` summaries of the frames whose work (logic and UI, not painting) took more than 33 ms, once every
  five seconds at most, and `long frame: …` for a frame of 100 ms or more (`perf_log.rs`); a smooth stretch
  writes nothing;
- each panic (`PANIC: …`).

A crash can come before a save, so the log's latest copy is also kept in app-private storage (`last-log.txt`),
written with each save and at a panic. A run marks itself as running at launch and clears the mark when the app
is dropped. A launch that finds the mark, and no clean end, saves that copy in the same `log/` folder as
`photocraft-log-unclean-<seconds>.txt` (`crash_report.rs`). A process that was killed without ending its run
also produces such a file, so it is not proof of a crash.

## What works in v1

- Launch, touch editing, the full interface.
- **File › Open** (and Open As) through the Storage Access Framework. Several files can be picked.
- Ordinary **Save** and exports use MediaStore: `Download/PhotoDroid/Projects` for PSD/PSB/PSDT/PCRAFT/ORA
  and `Download/PhotoDroid/Output` for other formats. **Save As** opens the Android system picker so the
  user can choose a name and destination without broad storage permission.
- Preferences, crash recovery (autosave and restore) and brush presets live in app-private storage.
- Links (Help, and so on) open in the browser.
- The UI stays clear of the status bar, the navigation bar, the display cutout and the soft keyboard
  (`safe_area_insets`, fed from the window insets each frame).

## Known limitations

- Placing files (Place Embedded/Linked), scripts, presets import and notes import need a
  synchronous file picker, which Android doesn't have. They show a message and do nothing.
- Ordinary Save does not ask for a destination; use Save As to choose one. A document opened from
  elsewhere is not automatically written back to its original location.
- Clipboard images, the stylus tilt and eraser (touch force only), and the displays' colour profiles
  are not wired up.
- The phone layout has received device testing, but not every feature has been verified. Tablets and
  windows at least 600 pt on their shorter side keep the desktop layout.
- Some panels still open as floating windows (the brush settings, for one), which can cover much of
  a phone's screen. The sheet holds the dock's groups; the floating windows are not moved into it.
- Two-finger pan is available on the canvas; two-finger rotation is not implemented.
- On the phone, layers, brushes and groups can't be dragged to reorder, and swatches can't be
  dropped on the canvas: use Menu › Layer › Arrange, and a swatch's menu (Apply). A swipe over these
  rows scrolls the list instead.
- **The phone's interface and its document view are both drawn on the GPU, and the imaging itself is done on
  the CPU** (see the design notes). The document's pixels live in CPU tiles and every edit, filter, brush
  stroke and text raster is computed on the CPU's cores; the GPU composites those tiles for the screen and
  draws the interface, through eframe's `wgpu` backend (Vulkan, falling back to OpenGL ES 3). The
  Performance › Rendering Mode preference is `Auto` by default, which lets the compositor run; `CPU` keeps
  the whole view on the CPU. Either way there is a fallback net — an over-budget canvas, a lost device, a
  software adapter or a compositor that failed to build all drop the view back to the CPU and say why in
  the status bar. The diagnostic log states which path ran, in the lines that begin `canvas:` and
  `compositor:`. Large documents still redraw more slowly: an edit composites the document, and a document
  wider or taller than 4096 px may show at a reduced size on the canvas.
- Screen readers (TalkBack) aren't supported: AccessKit is off on Android, because eframe doesn't
  allow it with the NativeActivity backend.
- The APK contains arm64-v8a code only, so it runs on arm64 devices (and arm64 emulator images).
  It is about 59 MB to download (61,002,198 bytes in CI run 51764832959), of which the compressed
  native library is 56 MB; installed, it takes about 134 MB, because the installer extracts
  `libphotocraft_android.so` (137 MB) out of the APK. The workflow prints both sizes on every run.
  It was about 359 MB before the `android` profile in `Cargo.toml` was tuned for size.
- The virtual keyboard and virtual mouse still need broader device testing: the Persian letters depend on a
  system Arabic font being present (`/system/fonts`), and the keys are not shaped, so a letter shows in
  its isolated form. Their layout (the ISIRI 2901 positions and the Shift symbols) is from memory of the
  standard, not checked against a keyboard. They have no suggestions, no long-press accents, and no
  handwriting. The double-tap window (0.35 s), the pointer's gain and its easing may need further tuning,
  and with the pipette tool the tool's own cursor is drawn at the same point as the pointer.

## Building

You need: a stable Rust toolchain (1.95 or newer), the `aarch64-linux-android` target, Android NDK
`27.2.12479018`, JDK 17, Android SDK platform 35 with build-tools 36.0.0, and Gradle 9.6.0.

**1. Host tests** (no Android toolchain needed; this checks the protocol and the other pure code):

```sh
cargo test -p photocraft-android
```

**2. The native library:**

```sh
export NDK="$ANDROID_HOME/ndk/27.2.12479018"
export BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/aarch64-linux-android29-clang"
export CC_aarch64_linux_android="$BIN/aarch64-linux-android29-clang"
export CXX_aarch64_linux_android="$BIN/aarch64-linux-android29-clang++"
export AR_aarch64_linux_android="$BIN/llvm-ar"

cargo build -p photocraft-android --lib --target aarch64-linux-android --profile android
mkdir -p android/app/src/main/jniLibs/arm64-v8a
cp target/aarch64-linux-android/android/libphotocraft_android.so android/app/src/main/jniLibs/arm64-v8a/
```

The `android` profile (in `Cargo.toml`) is release-optimised without fat LTO, to keep builds
reasonable on a hosted runner.

**3. The APK:**

```sh
gradle -p android :app:assembleDebug
# android/app/build/outputs/apk/debug/app-debug.apk
```

The debug APK is signed with the key that Gradle creates for debug builds, so a CI build and a
local build can have different keys. An app installed from one build may then need to be uninstalled
before another build installs (its data goes with it). A fixed key committed to the repository was tried
and reverted.

Install it with `adb install -r android/app/build/outputs/apk/debug/app-debug.apk`. A GitHub
artifact is a zip file: download `PhotoDroid-apk`, unzip it and install the APK inside.

CI also checks the APK without a device (`.github/scripts/inspect-apk.sh`): the library is packaged
for `arm64-v8a` and exports `android_main` and `ANativeActivity_onCreate`, the manifest names the
activity and the library, and the dex files contain the `photocraftCall` method that the library
calls. The results appear as notices on the run.

CI (`.github/workflows/android.yml`) runs the host tests and all three steps, and uploads the APK.
`Cargo.lock` is not taken from upstream. When a build adds dependencies to it, CI commits the updated
lock file back to the branch (`[skip ci]`), which keeps the lock file in step with the code.

## Design notes

- **One shell, one UI.** `PhotocraftApp` (from `photocraft-ui-egui`) is the same app object the
  desktop and web shells create. The Android shell implements `eframe::App` around it, and provides
  `Services` (file access, storage, URLs), the same way the web shell does.
- **Files come in asynchronously.** The picker's files land in the `Services` inbox, which the UI
  drains every frame. The Java side hands each picked file over as an open descriptor (`fd` event,
  no copy); where the provider has no descriptor it copies the file into app cache (`file` event).
  Rust reads either on a `photocraft-read` thread, so the UI never waits on storage, and removes
  the copy afterwards. A document's bytes are held once while it opens.
- **The phone layout.** `mobile.rs` keeps the same panels and tools, arranged for a touch screen: a
  top bar (menus, phone settings, undo, redo, input toggles and panels), the active tool options and
  tool strip, a sheet for dock groups, and searchable menus. The lower strips can be collapsed.
  The canvas takes what is left. Pinch zooms, and two fingers pan. On the phone, a press held down
  does a double-click's job (the Colour chips open the picker, a gradient stop's colour edits), and
  the rows, eyes and swatches under a finger take clicks, so a swipe scrolls the list. The desktop,
  the web and a tablet's desktop chrome keep the mouse's behaviour, even on a touch screen.
- **The document on a phone is drawn on the CPU.** `set_wgpu` doesn't create the wgpu canvas on
  Android (`gpu_canvas::SHARED_GPU_MEMORY`), so layer pages, effect maps and display textures stay
  off the GPU. A PSD open on a Mali-G720 phone churned 16–32 MB GPU allocations for several seconds,
  then the driver lost the device; egui can't draw after that, so the app ended. The 512 MB budget
  and 2048-px tiles tried before didn't prevent it. The canvas stays on the CPU on phones until a
  device run shows the GPU path is safe. Desktop and web are unchanged.
- **Saves stage bytes first.** The Java side copies from a file, so Rust writes the bytes into
  app-private storage, asks Java to copy them into MediaStore or the Save As URI, and removes the staged copy.
- **The JNI surface is one method.** `PhotoCraftActivity.photocraftCall(String, String) -> String`
  takes a command and an argument, and returns `ok`, `ok<SEP>payload` or `err<SEP>message`. Events
  come back one per `poll`. `SEP` is U+001F.
- **`unsafe` is confined to `platform.rs`.** The workspace forbids `unsafe`. This crate is the one
  exception, and only for wrapping the activity's global reference, plus the `android_main` export.

## Licence

PhotoCraft's code and original assets are MIT OR Apache-2.0, as upstream (see `LICENSE-MIT`,
`LICENSE-APACHE` and `NOTICE`). Third-party assets keep their own licences, listed in
`ATTRIBUTION.md`.
