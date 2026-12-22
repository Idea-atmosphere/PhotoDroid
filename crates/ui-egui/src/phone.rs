//! The phone layout: the editor arranged for a narrow touch screen, built on the craft framework's shell.
//!
//! The desktop chrome — the menus and the document title at the top, the options bar above the canvas, the dock's tool
//! column, the status bar — leaves almost no room for the picture on a phone. This layout keeps the same editor and the
//! same commands, in other places:
//!
//! - a **top bar** in the window's title slot: the menus, phone settings, the donation button, undo and redo, and the
//!   three toggles of the virtual mouse, the magnifier and the virtual keyboard, then the panels sheet's own toggle;
//! - the **options of the active tool** in the shell's options slot, docked at the bottom (the shell moves that slot
//!   for [`OptionsBarPlace`]) and sized as a narrow window's;
//! - the **tool strip** in a bottom slot under it: the same toolbar slots the desktop rail shows, one row, so a
//!   customized toolbar fits both, with each slot's flyout on a hold;
//! - the **virtual keyboard** in a bottom slot under the strip, as tall as its keys and shown only while it is on;
//! - the **dock sheet** and the **menu sheet** over the picture: one dock group, or one menu level, at a time, with the
//!   pointer and its loupe under them and the donation dialog over them.
//!
//! The canvas keeps whatever room those leave. Off the phone none of this runs: the desktop and the web keep their
//! chrome, their status bar and their mouse, because [`active`] is the only thing that decides, and it needs both the
//! host's flag ([`PhotocraftApp::phone_layout`], which the Android shell sets) and a window whose shorter side is under
//! [`PHONE_MAX_SIDE`].
//!
//! # The touch layer
//!
//! A finger drives the tool through the same events a mouse sends; the pointer takes them first, in
//! `PhotocraftApp::raw_input_hook`, while [`active`] holds. Two fingers belong to the picture: [`pinching`] gives the
//! tool no press while they are down and cancels a stroke a second finger interrupts ([`pinch_started`]), so a pinch
//! never paints the stroke it began. [`held_or_double`] is the second tap a phone cannot make fast enough.
//!
//! # What is not here yet
//!
//! `mobile.rs`, `touch_guard.rs`, `phone_sheet_layout.rs` and `swipe_cadence.rs` stay in this crate unreferenced: they
//! are the old layout's body, kept as the specification for what the sheets and the strips show. Only the Android
//! shell (`docs/phone-ui-rebuild.md` §6.9) is left before they can go.
//!
//! # The menu sheet
//!
//! The sheet draws the menus the model has already laid out for [`here`]'s platform, one level per page. Its rows are
//! owned copies handed to the dialog's body, and the body answers through a cell, because a dialog may run its body
//! twice in one pass: once to cost itself and once for real. Anything a row runs goes through [`PhotocraftApp::run`],
//! the same dispatch the desktop's rows use, so a command that refuses shows its reason in the status line.

use craft::behavior::IconId;
use craft::behavior::overlay::Side;
use craft::menu::{ItemKind, LayoutOptions, MenuBar, Node, Target, layout};
use craft::ui::buttons::{Button, ButtonChord, IconButton};
use craft::ui::contract::overlay::{FloatPlace, OverlayFit, Place, ViewportShare};
use craft::ui::contract::{Bind, CommandSet as _, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::dialog::{ButtonPlace, Dialog};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::runtime::env::{Label, SlotKey, WindowKey};
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::shell::{AppShell, OptionsBarPlace, Slot, SlotSize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

use crate::i18n::t;
use craft::ui::rails::SlotId;
use crate::panels::tool_commands::command_of;
use crate::state::Tool;
use crate::{PhotocraftApp, panels};

/// A window whose shorter side is under this many points gets the phone layout.
pub const PHONE_MAX_SIDE: f32 = 600.0;
/// The key of the top bar's slot: the shell's top pane, so the bar sits at the window's edge rather than in the title
/// slot the frame keeps its move band in.
const BAR_SLOT: SlotKey = "phone-bar";
/// The key of the tool strip's slot.
const TOOL_STRIP_SLOT: SlotKey = "phone-tools";
/// The key of the virtual keyboard's slot, at the foot of the screen under the strip.
const KEYS_SLOT: SlotKey = "phone-keys";

/// The room a dialog's content has on the phone: the screen less a margin on each side and at least 160 points.
/// The old layout's own rule, kept here so a dialog never runs off a phone's screen.
pub fn dialog_room(screen: egui::Vec2) -> f32 {
    (screen.x - 24.0).max(1.0)
}

/// A dialog's width: `desired`, or the room the phone's screen leaves it when that is less. Off the phone (`room` is
/// `None`) it is `desired`.
pub fn fit_width(desired: f32, room: Option<f32>) -> f32 {
    room.map_or(desired, |r| desired.min(r))
}

/// The room a floating window's content has on the phone: the screen less a margin and a frame on each side, and at
/// least 160 points.
pub fn window_room(screen: egui::Vec2) -> f32 {
    (screen.x - 48.0).max(160.0)
}

/// Does the panels sheet go beside the picture? Only a phone held sideways, wide enough for both: the old layout's
/// rule, kept so the sheet and the picture never share a narrow screen.
pub fn side_sheet(screen: egui::Vec2) -> bool {
    screen.x > screen.y * 1.3 && screen.x >= 560.0
}

/// Does a window of this size get the phone layout? Its shorter side must be under [`PHONE_MAX_SIDE`], in either
/// orientation. The window's own size is what counts, system bars included, not the room the safe area leaves.
pub fn fits_phone(size: egui::Vec2) -> bool {
    size.x.min(size.y) < PHONE_MAX_SIDE
}

/// Is the phone layout in use this frame? The host's flag and the window's size. The desktop and the web never set the
/// flag, so they keep their chrome even in a small window.
pub fn active(app: &PhotocraftApp, ctx: &egui::Context) -> bool {
    app.phone_layout && fits_phone(ctx.viewport_rect().size())
}

fn top_bar_rect_id() -> egui::Id {
    egui::Id::unique("phone-top-bar-rect")
}

/// The phone's top bar as it was last drawn (`None` before the layout's first frame): the loupe keeps clear of it.
pub fn top_bar_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(top_bar_rect_id()))
}

fn room_rect_id() -> egui::Id {
    egui::Id::unique("phone-room-rect")
}

/// The room the layout drew in, as it was last drawn: what the shell gave `chrome`, margins and all. The bands are
/// placed inside it, so a test measures them against it rather than against the window's size.
pub fn room_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(room_rect_id()))
}

fn body_rect_id() -> egui::Id {
    egui::Id::unique("phone-body-rect")
}

/// The shell's body as it was last drawn: the picture's own room, between the bands. A band that takes its height off
/// the window shows here: the body is what is left, so the keyboard's band leaves it smaller by exactly its height.
pub fn body_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(body_rect_id()))
}

fn tool_strip_rect_id() -> egui::Id {
    egui::Id::unique("phone-tool-strip-rect")
}

fn options_rect_id() -> egui::Id {
    egui::Id::unique("phone-options-bar-rect")
}

/// The options row's rect as it was last drawn (`None` while it draws nothing). A tap over the picture's room that the
/// log calls "over a bar" is the options row standing in the way — the one band the old layout kept above the strip.
pub fn options_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(options_rect_id()))
}

/// The tool strip's rect as it was last drawn (`None` before the strip's first pass).
pub fn tool_strip_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(tool_strip_rect_id()))
}

/// How long after the first finger a second one still makes a pinch from the start: within it the first finger has
/// barely painted, and what it started goes.
pub const QUICK_SECS: f64 = 0.35;

fn guard_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-touch-guard")
}

#[derive(Clone, Copy, Default)]
struct Guard {
    /// When the first finger of the touches came down.
    since: Option<f64>,
    /// Two fingers have been down since; the tool gets nothing until they have all lifted.
    latched: bool,
}

/// Whether the tool must get nothing this frame, because two fingers are (or were, until every finger has lifted) on
/// the screen. Calls [`pinch_started`] once, as the second finger lands.
pub fn pinching(app: &mut PhotocraftApp, ctx: &egui::Context) -> bool {
    if !active(app, ctx) {
        return false;
    }
    let (touching, multi, now) = ctx.input(|i| (i.any_touches(), i.multi_touch().is_some(), i.time));
    let mut guard: Guard = ctx.data(|d| d.get_temp(guard_id())).unwrap_or_default();
    if !touching {
        // The frame the fingers lift is still the pinch's: its release must not reach the tool as a click.
        let held = guard.latched;
        ctx.data_mut(|d| d.insert_temp(guard_id(), Guard::default()));
        return held;
    }
    let since = *guard.since.get_or_insert(now);
    if multi && !guard.latched {
        guard.latched = true;
        if now - since <= QUICK_SECS {
            pinch_started(app, ctx);
        }
    }
    ctx.data_mut(|d| d.insert_temp(guard_id(), guard));
    guard.latched
}

/// A second finger landed on the picture: what the first one started is dropped as if it never happened, and the tool
/// gets nothing until every finger has lifted — the lift's own release included, so the end of a pinch never clicks.
///
/// A pinch's second finger usually lands soon after the first, while the first has barely painted; a gesture that was
/// already under way when the fingers came (a long stroke, or a canvas tool's own gesture) is kept and simply gets no
/// more input. The cancel goes through `tool_changed`, the canvas tools' one cancel path.
pub fn pinch_started(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if app.virtual_mouse.is_on() {
        // The pointer handles two fingers itself (`virtual_mouse`).
        return;
    }
    if let Some(index) = app.session.active_index() {
        let host = crate::canvas::document_display::CanvasHost::primary(app, index);
        crate::canvas::tools::tool_changed(app, ctx, host);
    }
}

/// Is a finger on the phone's screen? egui knows it has a touch screen once it has had a touch and keeps the knowledge.
/// On one, a list row takes clicks only (`row_sense`): a drag there would take the swipe that scrolls the list.
pub fn touch_screen(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.has_touch_screen())
}

/// Does `resp` ask for its second-tap action? With a mouse that is a double click. A phone's second tap often comes
/// too late to count as one (egui allows 0.3 s between the two), so a press held down does the same job: egui reports
/// a long press only for touches, so a mouse keeps the double click alone.
pub fn held_or_double(resp: &egui::Response) -> bool {
    resp.double_clicked() || resp.long_touched()
}

/// Whether a touch at `at` is on the picture: inside the canvas the frame laid out last, and not on a window that
/// floats over it. The pointer takes a press only there; a touch on the bars, a sheet or a floating window is the
/// screen's own.
pub fn screen_is_canvas(app: &PhotocraftApp, at: egui::Pos2) -> bool {
    app.last_canvas_rect.contains(at) && !app.ui.document_windows.floating.iter().any(|(_, rect)| rect.contains(at))
}

/// Which sheet is over the picture: none, the dock's groups, or the menus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sheet {
    /// No sheet: the canvas has all the room the bars leave.
    #[default]
    Closed,
    /// The dock's groups, one at a time.
    Panels,
    /// The menus, one level at a time.
    Menu,
}

impl Sheet {
    /// The sheet after its button was pressed: a button closes an open sheet and opens a closed one.
    fn toggled(self, sheet: Sheet) -> Sheet {
        if self == sheet { Sheet::Closed } else { sheet }
    }
}

/// The phone layout's own state: which sheet is up and how deep into the menus it is. Kept on the app and never saved
/// with a document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhoneLayout {
    /// The sheet over the picture, if any.
    pub sheet: Sheet,
    /// The menus' open path, outermost first: a title, then its submenus. Empty on the first page.
    pub menu_path: Vec<String>,
    /// The dock group the sheet shows, as an index into [`SHEET_GROUPS`].
    pub group: usize,
    /// The active panel in each group, remembered when switching groups.
    pub sub_panels: [usize; 8],
}

/// The dock groups the sheet offers, in order: the panels, the group's icon and its name. They are the panels the dock
/// registers, in the order a phone wants them: the two an edit uses most first. **Every registered panel is here**
/// (§6.22): the sheet is the phone's whole dock — the columns the desktop keeps beside the canvas are not the
/// phone's — so nothing the dock registers may be missing from it.
const SHEET_GROUPS: [(&[&str], &str, &str); 8] = [
    (&["layers", "channels", "paths", "styles"], "layers", "Layers"),
    (&["history", "actions", "layerComps", "notes"], "clock", "History"),
    (&["color", "swatches", "gradients", "gradientEditor", "patterns"], "palette", "Color & Swatches"),
    // The catalog's name for the sliders glyph is `adjustments`; `sliders-horizontal` is its file, not an icon name.
    (&["properties", "adjustments", "shapes", "toolPresets"], "adjustments", "Properties"),
    (&["navigator", "histogram", "info", "measurementLog"], "navigation", "Navigator"),
    (&["character", "paragraph", "glyphs"], "type", "Type"),
    (&["brushes", "brushSettings", "cloneSource"], "brush", "Brushes"),
    (&["timeline", "modifierKeys"], "split_horizontal", "Timeline"),
];

/// The glyphs of the dock sheet's group row, in the order the sheet shows them: the sheet's and the bar's icons are the
/// phone's own, and a test pins that each one resolves.
pub fn sheet_group_icons() -> &'static [&'static str] {
    const ICONS: [&'static str; SHEET_GROUPS.len()] = {
        let mut icons = [""; SHEET_GROUPS.len()];
        let mut at = 0;
        while at < SHEET_GROUPS.len() {
            icons[at] = SHEET_GROUPS[at].1;
            at += 1;
        }
        icons
    };
    &ICONS
}

/// What the top bar asked for this pass. Applied after the shell's pass, so a press changes the app once.
#[derive(Default)]
struct TopBar {
    sheet: Option<Sheet>,
    run: Option<&'static str>,
}

/// Draw the phone chrome around the canvas, then the sheet over it. This replaces the chrome of `app/frame.rs`'s
/// `ui_body` when [`active`]; the rest of the frame — the stages, the dialogs, the shortcuts — is shared with the
/// desktop.
pub fn chrome(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    // A phone's controls are the medium size, whatever a desktop's tool bars use: the small one is a 24 pt glyph, drawn
    // and impossible to hit with a finger. The scope covers the whole shell, so the bar's buttons, the strip's tools and
    // the options row's controls all take it.
    craft::ui::runtime::env::with_env(ui, |overrides| overrides.size = Some(craft::theme::ControlSize::Md), |ui| chrome_body(app, ui));
}

/// The shell itself: `chrome` runs it in the phone's control size.
fn chrome_body(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    // The room the bands are laid out in, for the layout tests: the shell gives the whole window on a phone.
    ui.ctx().data_mut(|d| d.insert_temp(room_rect_id(), ui.max_rect()));

    let home = app.home_screen_up();
    let window_title = panels::title_bar::window_title(app);
    let sheet = app.ui.phone.sheet;
    let keys_on = app.virtual_input.keyboard_on();
    // The system keyboard is asked away from (or back to) a text field, and the keys' script font is loaded once.
    crate::virtual_input::logic(app, &ui.ctx().clone());
    // The shell binds a copy of the mode, since `show` takes the app too; the copy goes back after the pass.
    let mut mode = app.ui.view.screen_mode;
    let mut asked = TopBar::default();
    AppShell::new(WindowKey::main())
        .window_title(window_title)
        .screen_mode(Bind::bound(&mut mode))
        // The options row docked at the bottom: the old layout's foot, read from the screen's foot upward, is the strip,
        // then the options row above it, then the picture (§6.14). A top-docked bar (the default, and what this was) put
        // the options under the top bar instead — the extra row of controls the old layout never had.
        .options_place(Bind::given(OptionsBarPlace::new(true, false, None)))
        // The bar takes the shell's top pane, not its title slot: the title slot is the window's move band, and a press
        // there can go to the move before a button sees it. A phone has no window to move.
        .top(Slot::new(BAR_SLOT).size(SlotSize::TitleBar), |_| None, |ui, _cx, app| {
            asked = top_bar(app, ui, sheet);
        })
        // The foot's bands, in the order the shell claims them: a bottom slot claims the footmost room left, so the
        // first one written here is the one at the screen's very foot. The old layout, read from the bottom up, was the
        // strip, then the options row, then the picture (§6.14); with the keys up, they take the foot and the strip
        // stands on them. The keyboard is written first for that, the strip second, the options bar last.
        //
        // A dialog over the screen dims the keys, so they are drawn again above the dimming, where they can still be
        // read and pressed.
        .bottom(Slot::new(KEYS_SLOT).size(SlotSize::Content).visible(keys_on), |_| None, |ui, _cx, app| {
            let covered = !app.framework.dialogs.stack().is_empty();
            crate::virtual_input::panel(app, ui, covered);
        })
        // The strip and the options row are on every screen, Home included: the old phone layout stacked them under the
        // picture whatever was in it, and a strip a screen hides is a strip whose swipes go nowhere.
        .bottom(Slot::new(TOOL_STRIP_SLOT).size(SlotSize::OptionsBar), |_| None, |ui, _cx, app| {
            tool_strip(app, ui);
        })
        .options_bar(
            true,
            // Not memoized by the bar's content version (`|_| None`, as the top bar and the strip): a swipe's scroll
            // is not a change of content, and a pass that replayed a kept paint would leave the row where it was
            // while a finger moved it (§6.20).
            |_| None,
            |ui, _cx, app| {
                // Where the row stands, for the log: a tap the log calls "over a bar" inside the picture's room is this row,
                // and the rect says so instead of the reader guessing.
                ui.ctx().data_mut(|d| d.insert_temp(options_rect_id(), ui.max_rect()));
                panels::phone_options_bar(app, ui);
            },
        )
        .body(|ui, cx, app| {
            // The picture's own room, for the layout tests: a band's height comes off this and not off the window.
            ui.ctx().data_mut(|d| d.insert_temp(body_rect_id(), ui.max_rect()));
            // What a finger's drag scrolls (`phone_scroll`): the page in the picture's room while no sheet is up, and
            // the whole room while one is. A document's canvas is not one of them: a drag there is the tool's. The
            // options row is one too, and it scrolls **sideways** — a bar of members is a horizontal scroller, and a
            // finger's vertical travel handed to it scrolled its body down inside its slot (§6.16).
            let mut regions = Vec::new();
            if let Some(options) = options_rect(ui.ctx()) {
                regions.push(crate::phone_scroll::Region::across(options));
            }
            // A sheet's column takes both axes (§6.17): the panels scroll up and down and their rows sideways when
            // they run past the room. The wheel's split hands each axis to its own taker, so both may be sent. The page
            // behind no sheet is vertical only, and a document's canvas is none of these. With a document docked the
            // dock's own columns beside the canvas take both axes: the first hands-on run's log (§6.18) had a finger
            // dragged across the panels move nothing, while the sheet's same panel bodies scrolled — the bridge never
            // handed those drags to them. The canvas between the strips keeps its drags; they are the tool's.
            //
            // Every region here is the picture's room — `body_rect`, where the body drew — never `room_rect`, which is
            // the whole window the bands stand in. A region that runs under the options row and the strip swallows the
            // strip's swipe before its own tracker sees it: the second hands-on run's log had the strip's presses armed
            // as a dock column's drag and the row never moved (§6.19).
            if sheet != Sheet::Closed {
                regions.push(crate::phone_scroll::Region::both(body_rect(ui.ctx()).unwrap_or(ui.max_rect())));
            } else if home {
                regions.push(crate::phone_scroll::Region::down(ui.max_rect()));
            } else if let Some(room) = body_rect(ui.ctx()) {
                let canvas = app.last_canvas_rect;
                if canvas.left() - room.left() > 8.0 {
                    regions.push(crate::phone_scroll::Region::both(egui::Rect::from_min_max(room.min, egui::pos2(canvas.left(), room.max.y))));
                }
                if room.right() - canvas.right() > 8.0 {
                    regions.push(crate::phone_scroll::Region::both(egui::Rect::from_min_max(egui::pos2(canvas.right(), room.min.y), room.max)));
                }
            }
            crate::phone_scroll::record(ui.ctx(), regions);
            // The body runs every pass; the dock's columns and the document area replay while their versions hold.
            crate::canvas::document_area::each_pass(app, ui.ctx());
            if home {
                crate::canvas::document_area(app, ui);
            } else {
                // The phone's body is the canvas alone (§6.22): the tool rail and the dock's columns are the
                // desktop's chrome, and every panel lives in the top bar's sheet instead.
                crate::panels::panel_docking::show_canvas(app, ui);
            }
            crate::notices::show(app, ui);
        })
        .show(ui, app);
    app.ui.view.screen_mode = mode;
    if let Some(sheet) = asked.sheet {
        app.ui.phone.sheet = sheet;
        // A sheet always opens on its first page.
        app.ui.phone.menu_path.clear();
    }
    if let Some(id) = asked.run {
        run(app, id, json!({}));
    }
    // The pointer and its loupe are over the picture, under the sheets. A sheet, a dialog or the menus cover the
    // picture, and a covered pointer presses nothing: it lets its button go where it was, as the old layout had it.
    let covered = app.ui.phone.sheet != Sheet::Closed || !app.framework.dialogs.stack().is_empty();
    app.virtual_mouse.set_covered(covered);
    // The pointer glides: while it still has to reach where the finger put it, the frames keep coming.
    if app.virtual_mouse.wants_frames() {
        ui.ctx().request_repaint();
    }
    app.virtual_mouse.overlay(&ui.ctx().clone());
    // The pointer's own buttons, floating over the picture's foot: its right click and the precise pointer.
    mouse_bar(app, &ui.ctx().clone());
    // The donation dialog is over everything, as it is in the old layout.
    crate::donate_button::donate_dialog(app, &ui.ctx().clone());
    // The sheets are over the picture, on every screen: the bar's Menu and Panels buttons toggle the sheet, so a screen
    // that did not draw it would leave the button setting a sheet nothing shows — the menu would seem never to open.
    // A sheet stands in the picture's room, not over the whole window: the bands are the screen's — the options row and
    // the strip are the foot's furniture, and the old layout's sheet stood between them. Drawn after the shell in the
    // window's flow, its frame reached the window's bottom and the sheet's own foot (its Close button, the dock's
    // Channels and Paths rows) was painted over the options row and the strip — "the controls of the bar vanish under
    // it". It gets the room the body recorded, which is the same rect a sheet's swipe scrolls.
    if app.ui.phone.sheet != Sheet::Closed {
        let room = body_rect(ui.ctx()).unwrap_or_else(|| ui.max_rect());
        let mut sheet = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::top_down(egui::Align::Min)));
        sheet.set_clip_rect(room.intersect(ui.clip_rect()));
        match app.ui.phone.sheet {
            Sheet::Menu => menu_sheet(app, &mut sheet),
            Sheet::Panels => dock_sheet(app, &mut sheet),
            Sheet::Closed => {}
        }
    }
}

/// The top bar, as the old layout's `mobile.rs` drew it: the menus, phone settings, undo, redo, the virtual mouse, the
/// magnifier, the virtual keyboard and the panels toggle — eight controls, in that order, on one line.
///
/// Two things differ from the old bar and neither moves a control. The settings button opens its popup here, holding the
/// system keyboard's switch and the donation button, where the old one hung the popup off `icons::button`; and the
/// squares are drawn by this layout rather than by an `IconButton`, because an `IconButton` measures itself by its glyph
/// and a glyph is capped at 32 pt — a bar of 22 pt buttons is a bar nothing can be tapped in.
fn top_bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, sheet: Sheet) -> TopBar {
    let mut asked = TopBar::default();
    let (can_undo, can_redo) = (crate::menus::is_enabled(app, "edit.undo"), crate::menus::is_enabled(app, "edit.redo"));
    let (mouse_on, lens_on, keys_on) = (app.virtual_mouse.is_on(), app.virtual_mouse.magnifier_on(), app.virtual_input.keyboard_on());
    let (mut menus, mut undo, mut redo) = (false, false, false);
    let (mut mouse, mut lens, mut keys, mut panels) = (false, false, false, false);
    // The bar draws itself: a row of squares on the chrome's fill. A `TitleBar` from the frame would put a window-drag
    // band over them, and the band takes a press before a button sees it.
    let tokens = crate::theme::Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), TOP_BAR), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, tokens.chrome);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, tokens.separator));
    ui.ctx().data_mut(|d| d.insert_temp(top_bar_rect_id(), rect));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(4.0, 0.0))), |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // Eight controls fit even on a narrow phone, without removing any existing action: each takes an eighth of the
            // bar's width, up to a finger's square. A 360 pt phone gives each 44; a narrower one shrinks them together.
            let side = (ui.available_width() / 8.0).clamp(0.0, FINGER);
            // The count the log reads ("the top bar drew N of 8 glyphs"): the bar's own eight glyphs, counted here
            // once a pass (§6.13). The counter used to be bumped by every square of every bar — the strip's tools and
            // the sheets' group icons added in — while only this row reset it, so the log said "75 of 8" (§6.17).
            let asked = ["align-justify", "settings", "undo-2", "redo-2", "mouse-pointer-2", "search", "keyboard", "layers"];
            GLYPHS.with(|n| n.set(asked.iter().filter(|icon| craft::ui::primitives::has_icon(&IconId::new(*icon))).count()));
            menus = bar_button(ui, "align-justify", side, sheet == Sheet::Menu, true, t("Menu"));
            settings_popup(app, ui, side);
            undo = bar_button(ui, "undo-2", side, false, can_undo, t("Undo"));
            redo = bar_button(ui, "redo-2", side, false, can_redo, t("Redo"));
            mouse = bar_button(ui, "mouse-pointer-2", side, mouse_on, true, t("Virtual mouse"));
            lens = bar_button(ui, "search", side, lens_on, true, t("Magnifier"));
            keys = bar_button(ui, "keyboard", side, keys_on, true, t("Virtual keyboard"));
            panels = bar_button(ui, "layers", side, sheet == Sheet::Panels, true, t("Panels"));
        });
    });
    if menus {
        asked.sheet = Some(sheet.toggled(Sheet::Menu));
    }
    if undo {
        asked.run = Some("edit.undo");
    }
    if redo {
        asked.run = Some("edit.redo");
    }
    if mouse {
        // The canvas the pointer works over: the picture's own rect, as the old bar took it.
        let canvas = app.last_canvas_rect;
        app.virtual_mouse.toggle(canvas);
    }
    if lens {
        let canvas = app.last_canvas_rect;
        app.virtual_mouse.toggle_magnifier(canvas);
    }
    if keys {
        app.virtual_input.toggle_keyboard();
    }
    if panels {
        asked.sheet = Some(sheet.toggled(Sheet::Panels));
    }

    asked
}

/// How many of the top bar's eight controls the last pass drew, for the log: a glyph the app's icon set lacks draws
/// nothing, and "some icons are missing" is then a number in the file rather than a sentence in a report.
pub fn bar_glyphs() -> usize {
    // Read from the thread's copy, which `top_bar` writes; no context is at hand where the log reads it.
    GLYPHS.with(|n| n.get())
}

thread_local! {
    /// The count `top_bar` wrote in the pass that ran on this thread.
    static GLYPHS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The bar's settings button: the system keyboard's switch and the donation button, in a popup, exactly as the old
/// layout's settings button opened them.
fn settings_popup(app: &mut PhotocraftApp, ui: &mut egui::Ui, side: f32) {
    let response = bar_button_response(ui, "settings", side, false, true, t("Phone settings"));
    let ctx = ui.ctx().clone();
    egui::Popup::menu(&response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(190.0);
        let mut system_keyboard = !app.virtual_input.system_keyboard_disabled();
        if ui.checkbox(&mut system_keyboard, t("System keyboard")).changed() {
            app.virtual_input.set_system_keyboard_disabled(!system_keyboard);
            ctx.request_repaint();
        }
        ui.separator();
        if crate::donate_button::button(ui).clicked() {
            // The donation dialog is app state, not a command: its module keeps the flag and draws the dialog.
            ctx.data_mut(|d| d.insert_temp(crate::donate_button::donate_open_id(), true));
            ctx.data_mut(|d| d.remove::<(usize, bool, f64)>(crate::donate_button::donate_status_id()));
            egui::Popup::close_all(&ctx);
        }
    });
}

/// A finger's target, in points: the old layout's `TOUCH`, and the side of every control the phone's bars draw.
const FINGER: f32 = 44.0;
/// The top bar's height: the old layout's `TOP_BAR`, one finger plus the bar's own margins.
const TOP_BAR: f32 = 48.0;
/// How far a bar glyph sits in from its square's edge, as a share of the square's side: half of a 22 pt mark in a 44 pt
/// square, the old bar's mark in its target. The square is the target; the mark in it stays a mark.
const GLYPH_INSET: f32 = 0.25;

/// One square of the top bar, as a response: `side` wide, the icon centred in it, and the whole square the press's
/// target.
///
/// The bar draws its own controls rather than an `IconButton` for two reasons: an `IconButton` measures itself by its
/// glyph (22 pt here, and the theme caps a glyph at 32), so it cannot be a finger's target; and a bar built on the frame's
/// title bar hands the press to the frame's drag band before the button sees it. A square egui is asked to sense takes the
/// press itself, and a finger anywhere on it is a click.
fn bar_button_response(ui: &mut egui::Ui, icon: &'static str, side: f32, on: bool, enabled: bool, label: &str) -> egui::Response {
    if !craft::ui::primitives::has_icon(&IconId::new(icon)) {
        // A glyph the sets lack draws nothing: the square is still a target, but the user sees an empty one.
        crate::diag_line(|| format!("ui: the top bar has no glyph for {icon:?}"));
    }
    let tokens = crate::theme::Tokens::get(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
    let visuals = ui.style().interact_selectable(&response, on);
    // The face: the accent's wash while what it opens is open, the hover's while it is under the pointer.
    if on {
        ui.painter().rect_filled(rect.shrink(2.0), tokens.radius, tokens.accent_soft);
    } else if response.hovered() && enabled {
        ui.painter().rect_filled(rect.shrink(2.0), tokens.radius, tokens.hover);
    }
    // The glyph, a little in from the square's edge so the mark reads smaller than the target it sits in.
    let ink = if !enabled { tokens.text_faint } else if on { tokens.accent_text } else { visuals.fg_stroke.color };
    // The mark is squared to the target and never grown: the icon painter fits the glyph to the rect it is given, so a
    // rect narrower than it is tall would centre a mark wider than its own control.
    let mark = side.max(0.0) * (1.0 - 2.0 * GLYPH_INSET);
    // Squared and drawn from the control's own left edge: `rect` may be the room the cursor had left, and the painter fits
    // the glyph to the rect it is handed.
    let at = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - side * 0.5), egui::vec2(side, side));
    crate::icons::paint(ui, egui::Rect::from_center_size(at.center(), egui::vec2(mark, mark)), icon, ink);
    response.on_hover_text(label.to_owned())
}

/// [`bar_button_response`] as a press: whether the square was tapped, and only while it is enabled.
fn bar_button(ui: &mut egui::Ui, icon: &'static str, side: f32, on: bool, enabled: bool, label: &str) -> bool {
    bar_button_response(ui, icon, side, on, enabled, label).clicked() && enabled
}

/// The pointer's own two buttons, floating at the picture's foot while the pointer is on: its right click (which
/// opens the menu where the pointer is) and the precise pointer, which shows whether it is on.
///
/// The right click is a switch for the menu it opens: pressed while a menu is open it only closes that menu. The
/// press may close the menu before the button sees its click (a press outside a menu closes it), so whether one was
/// open is taken from the frame before the press.
fn mouse_bar(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let canvas = app.last_canvas_rect;
    if !app.virtual_mouse.is_on() || !canvas.is_positive() {
        return;
    }
    let precise = app.virtual_mouse.precise_on();
    let state = egui::Id::unique("photocraft-phone-mouse-bar-menu");
    let open_now = egui::Popup::is_any_open(ctx);
    let (open_before, mut open_at_press): (bool, bool) = ctx.data(|d| d.get_temp(state)).unwrap_or_default();
    if ctx.input(|i| i.pointer.any_pressed()) {
        open_at_press = open_before || open_now;
    }
    let (mut right, mut fine) = (false, false);
    egui::Area::new(egui::Id::unique("photocraft-phone-mouse-bar"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(canvas.right_bottom() - egui::vec2(10.0, 12.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    right = bar_button(ui, "ellipsis", FINGER, false, true, t("Right Click"));
                    fine = bar_button(ui, "scan", FINGER, precise, true, t("Precise Pointer"));
                });
            });
        });
    if right {
        if open_at_press || egui::Popup::is_any_open(ctx) {
            egui::Popup::close_all(ctx);
        } else {
            app.virtual_mouse.right_click();
        }
        open_at_press = false;
    }
    // Read before the write: egui's context is locked inside `data_mut`, and asking it anything there hangs.
    let open_after = egui::Popup::is_any_open(ctx);
    ctx.data_mut(|d| d.insert_temp(state, (open_after, open_at_press)));
    if fine {
        app.virtual_mouse.toggle_precise();
    }
}

/// The tool strip: the toolbar's slots as one row of squares a finger can hit, with a slot's other tools under a hold.
///
/// It reads the same slots and the same remembered tools as the desktop rail, so both show the same tools in the same
/// order and a tool picked in one is the tool both show. It draws the squares itself rather than a `ToolRail`, for the
/// reason the bar does: a rail's square is a rail's size, and the rail folds its slots into as many columns as the room
/// it is shown in holds — inside a strip that is a column of tools on two or three rows, with nothing left to scroll.
/// One row, wider than the strip, is what a finger can swipe through.
fn tool_strip(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    // Where the strip is, for the layout tests and for anything that has to clear it.
    ui.ctx().data_mut(|d| d.insert_temp(tool_strip_rect_id(), ui.max_rect()));
    let slots = app.toolbar_slots.get(&app.session.prefs);
    let extras = app.toolbar_slots.extras(&app.session.prefs);
    let current = app.ui.tool;
    let remembered = app.toolbar_slots.remembered(panels::toolbar::last_used(&slots, &extras, &app.ui.group_tools));
    // A slot is one square — the tool in use if the slot holds it, else the tool it showed last, else its first — and
    // the square's others are a hold away. The wire the desktop rail draws between groups is the strip's separator.
    let mut squares: Vec<(SlotId, Vec<Tool>, bool)> = slots
        .iter()
        .filter_map(|slot| {
            let tools: Vec<Tool> = slot.tools.iter().map(|tool| tool.id).collect();
            (!tools.is_empty()).then_some((slot.id, tools, slot.group_end))
        })
        .collect();
    let extra_tools: Vec<Tool> = extras.tools.iter().map(|tool| tool.id).collect();
    if !extra_tools.is_empty() {
        squares.push((extras.id, extra_tools, true));
    }
    // The strip scrolls sideways under a finger, and it tracks that finger itself: an egui scroll area answers the
    // wheel, not a drag on a phone, and the old strip tracked its own drag for the same reason (`mobile.rs`'s
    // `begin_strip_scroll`). A press inside the strip that travels further than `STRIP_SCROLL_SLOP` moves the row by
    // that travel; a shorter one is a tap on the square under it.
    let strip = ui.max_rect();
    let state_id = egui::Id::unique("phone-tool-strip-scroll");
    let mut st: StripScroll = ui.ctx().data(|d| d.get_temp(state_id)).unwrap_or_default();
    strip_scroll_track(ui, &mut st, strip);
    let mut pick = None;
    let mut hold = None;
    // One row, laid out past the strip's edge and cut off there by the clip: the row's own width is what the scroll
    // travels over, and no `ScrollArea` is involved — the framework refuses one (8.6), and its drag is not a finger's.
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_size(strip.min - egui::vec2(st.offset, 0.0), egui::vec2(UNBOUNDED_ROW, strip.height())))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    row.set_clip_rect(strip.intersect(ui.clip_rect()));
    row.spacing_mut().item_spacing.x = 0.0;
    for (at, (slot, tools, group_end)) in squares.iter().enumerate() {
        if at > 0 && squares[at - 1].2 {
            row.add_space(3.0);
            let (wire, _) = row.allocate_exact_size(egui::vec2(1.0, FINGER - 8.0), egui::Sense::hover());
            let tokens = crate::theme::Tokens::get(row.ctx());
            row.painter().line_segment([wire.center_top(), wire.center_bottom()], egui::Stroke::new(1.0, tokens.separator));
            row.add_space(3.0);
        }
        let tool = tools
            .iter()
            .copied()
            .find(|tool| *tool == current)
            .or_else(|| remembered.get(*slot).copied())
            .or_else(|| tools.first().copied());
        let Some(tool) = tool else { continue };
        let label = tool_label(tool);
        let response = bar_button_response(&mut row, crate::icons::tool_icon_name(tool), FINGER, false, true, &label);
        // A drag is no tap: once the press is the strip's, the square under it does not act.
        if st.dragging {
            continue;
        }
        if response.clicked() {
            // Pressing the tool in use brings its slot's other tools up over the square (§6.22), and a press on one
            // of them picks it — this is how the variants of the lasso and the rest are reached. A tap on another
            // square still switches tools.
            if tool == current && tools.len() > 1 {
                hold = Some((response.rect, tools.clone()));
            } else {
                pick = Some(tool);
            }
        }
        // A slot of several tools offers the others on a hold, as the desktop rail's flyout does.
        if response.long_touched() && tools.len() > 1 {
            hold = Some((response.rect, tools.clone()));
        }
        let _ = group_end;
    }
    // How far the row can travel: what the squares take, less the width the strip shows. Counted rather than measured
    // from the row's `min_rect`, so the travel does not depend on how egui accounts for a clipped child.
    let wire = 3.0 + 1.0 + 3.0;
    let content = squares.len() as f32 * FINGER + squares.iter().filter(|square| square.2).count() as f32 * wire;
    st.max = (content - strip.width()).max(0.0);
    st.offset = st.offset.clamp(0.0, st.max);
    ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
    // While a finger moves the strip, the platform's synchronous log write waits (see `app::diagnostic_log`).
    crate::strip_scroll::set_dragging(ui.ctx(), st.dragging);
    if let Some((at, tools)) = hold {
        strip_flyout(app, ui, at, &tools, &mut pick);
    }
    if let Some(tool) = pick {
        crate::tool_memory::select(app, tool);
    }
}

/// A slot's other tools, over the square that holds it: the flyout the desktop rail opens, drawn for a finger. It
/// stays until a tool is picked or the picture is pressed.
fn strip_flyout(app: &mut PhotocraftApp, ui: &mut egui::Ui, at: egui::Rect, tools: &[Tool], picked: &mut Option<Tool>) {
    let id = egui::Id::unique("phone-strip-flyout");
    if ui.ctx().data(|d| d.get_temp::<Vec<Tool>>(id)).is_none() {
        ui.ctx().data_mut(|d| d.insert_temp(id, tools.to_vec()));
    }
    let showing: Vec<Tool> = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    let mut close = false;
    let shown = egui::Area::new(id.with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(at.center_top() - egui::vec2(FINGER / 2.0, 6.0))
        .pivot(egui::Align2::LEFT_BOTTOM)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                for tool in &showing {
                    let label = tool_label(*tool);
                    if bar_button(ui, crate::icons::tool_icon_name(*tool), FINGER, *tool == app.ui.tool, true, &label) {
                        *picked = Some(*tool);
                        close = true;
                    }
                }
            });
        });
    // A press away from the square that opened it **and its flyout** puts the flyout away; a press that picked a tool
    // already closed it. The flyout itself used to count as "away", so its own rows closed it before their click
    // could land and the slot's other tools could never be picked (§6.22). A stray second finger is no press "away"
    // either: the hands-on runs land two and three fingers at once, and a resting thumb's press closed the flyout
    // before a variant could be picked (§6.23) — while more than one touch is down, nothing closes it.
    let popup = shown.response.rect;
    let elsewhere = ui.input(|i| i.pointer.any_pressed() && i.multi_touch().is_none())
        && ui.ctx().input(|i| i.pointer.interact_pos()).is_some_and(|p| !at.expand(4.0).contains(p) && !popup.contains(p));
    if close {
        crate::diag_line(|| "ui: the tool flyout picked a tool over the strip".to_owned());
    } else if elsewhere {
        crate::diag_line(|| "ui: the tool flyout closed on a press away".to_owned());
    }
    if close || elsewhere {
        ui.ctx().data_mut(|d| d.remove::<Vec<Tool>>(id));
    }
}

/// A tool's name, for its square's tooltip and the access kit: the label its command carries, in the phone's language.
///
/// The label is the command set's own — `ToolCommand`'s `#[command(label = ..)]` — so the strip and the menus name a
/// tool the same way, and the catalogue's id is what a translation is keyed by.
fn tool_label(tool: Tool) -> String {
    let id = command_of(tool).id();
    let label = photocraft_engine::commands::find(id).map_or(id, |spec| spec.label);
    t(label).to_owned()
}

/// The tool strip's sideways scroll, kept between frames: where the row is, how far it can go, and the finger that is
/// moving it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StripScroll {
    /// How far the row is scrolled, in points.
    pub(crate) offset: f32,
    /// The furthest it can scroll.
    max: f32,
    /// A press inside the strip is being followed.
    pressed: bool,
    /// The finger has travelled past the slop, so the press is a drag and not a tap.
    dragging: bool,
    /// Where the press began, and how far the row was scrolled then.
    origin: Option<egui::Pos2>,
    start_offset: f32,
    /// The touch the row follows (`None` while a mouse's press is the one followed): a second finger's moves never
    /// take the row over mid-drag (§6.18) — the strip is exactly where a stray thumb lands.
    finger: Option<egui::TouchId>,
}

/// The room the strip offers its row: a row that is never wrapped, so the strip's clip is what limits it.
const UNBOUNDED_ROW: f32 = 100_000.0;

/// The distance a finger must travel before a press on the strip is a drag rather than a tap: the old strip's
/// `STRIP_SCROLL_SLOP`, so a thumb's drift during a hold still opens a tool's flyout.
const STRIP_SCROLL_SLOP: f32 = 11.0;

/// Follows a finger across `strip`, moving `st.offset` by its travel once it has gone past [`STRIP_SCROLL_SLOP`]. The
/// row moves with the finger, as a touch screen's scroll does: dragging toward the start shows what is further along.
/// The row follows one contact only — the press the drag began with, by its touch id — so a second finger's move never
/// takes the row over mid-drag (§6.18): the strip is exactly where a stray thumb lands, and the first hands-on run's
/// swipes carried two and three fingers.
fn strip_scroll_track(ui: &egui::Ui, st: &mut StripScroll, strip: egui::Rect) {
    // What this pass's events ask of the row: the followed contact's move, or its end. A press arms the gesture only
    // while none is armed; the emulated pointer of a touch is ignored while a touch is the one followed.
    let mut follow: Option<egui::Pos2> = None;
    let mut ended = false;
    for event in ui.input(|i| i.raw.events.clone()) {
        match event {
            egui::Event::Touch { id, phase, pos, .. } => match phase {
                egui::TouchPhase::Start if !st.pressed && strip.contains(pos) => {
                    st.pressed = true;
                    st.dragging = false;
                    st.origin = Some(pos);
                    st.start_offset = st.offset;
                    st.finger = Some(id);
                }
                egui::TouchPhase::Move if st.finger == Some(id) => follow = Some(pos),
                egui::TouchPhase::End | egui::TouchPhase::Cancel if st.finger == Some(id) => ended = true,
                _ => {}
            },
            egui::Event::PointerButton { pos, pressed, button: egui::PointerButton::Primary, .. } => {
                if pressed && !st.pressed && st.finger.is_none() && strip.contains(pos) {
                    st.pressed = true;
                    st.dragging = false;
                    st.origin = Some(pos);
                    st.start_offset = st.offset;
                } else if !pressed && st.pressed && st.finger.is_none() {
                    ended = true;
                }
            }
            egui::Event::PointerMoved(pos) if st.pressed && st.finger.is_none() => follow = Some(pos),
            _ => {}
        }
    }
    if let (Some(pos), Some(origin)) = (follow, st.origin) {
        let travel = pos.x - origin.x;
        if !st.dragging && travel.abs() > STRIP_SCROLL_SLOP {
            st.dragging = true;
        }
        if st.dragging {
            // Past the slop the row follows the finger from where the drag began, not from the slop itself: the button
            // under the finger keeps its place until the press is a drag.
            let moved = travel - STRIP_SCROLL_SLOP * travel.signum();
            st.offset = (st.start_offset - moved).clamp(0.0, st.max);
            ui.ctx().request_repaint();
        }
    }
    if ended {
        if st.dragging {
            // What the drag did, for the log: the strip's scroll is its own and prints nothing else (§6.18).
            let at = st.offset;
            crate::diag_line(move || format!("ui: the tool strip scrolled to {at:.0}"));
        }
        st.pressed = false;
        st.dragging = false;
        st.origin = None;
        st.finger = None;
    }
}

/// The share of the viewport a sheet's dialog may take: the room less a 24 pt margin each side, on both axes — the old
/// design's rule that a dialog never runs off the screen (§6.18). The share is measured per pass against the room the
/// sheet stands in, so the rule holds at every width and height the phone turns to: a share derived from the room and
/// applied to the larger screen the framework caps against leaves every margin at least 24 pt.
fn margin_share(ui: &egui::Ui) -> ViewportShare {
    let room = ui.max_rect();
    let room_w = room.width().max(1.0);
    let room_h = room.height().max(1.0);
    ViewportShare::new(((room_w - 48.0) / room_w).clamp(0.1, 1.0), ((room_h - 48.0) / room_h).clamp(0.1, 1.0))
}

/// The dock sheet: the group icons along its top, then the selected group's panels one after the other, each drawn by
/// the dock's own body for it, so the sheet and the desktop column never drift apart.
fn dock_sheet(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let chosen = app.ui.phone.group.min(SHEET_GROUPS.len() - 1);
    let (_, icon, name) = SHEET_GROUPS[chosen];
    // The group a press of this pass picks; the sheet shows the group it kept until then.
    let mut picked_group = chosen;
    let mut picked_sub = app.ui.phone.sub_panels[chosen].min(SHEET_GROUPS[chosen].0.len() - 1);
    // The open state is the app's, as the menu sheet's is: a dialog with no binding of its own reads itself open again
    // the pass after the press that closed it (see [`menu_sheet`]).
    let mut open = app.ui.phone.sheet == Sheet::Panels;
    // The sheet comes up from the bottom and its height is the user's to adjust, as the old layout's bottom sheet was:
    // the dialog's bottom-left corner sits at the room's bottom margin and edge grips resize it (§6.23). The size it
    // opens at is the margin rule's — the room less its 24 pt margins — so a sheet never runs off the screen, and the
    // size the user leaves it at is what it keeps.
    let room = ui.max_rect();
    let at = egui::pos2(room.min.x + 24.0, room.max.y - 24.0);
    // The sheet's title carries the group's icon and name, as the old layout's dock sheet did.
    // The keyboard stays away while the sheet opens (§6.18): a dialog's default focus is its first editable field,
    // and that focus is what asked Android for the system keyboard over the panels — the picture shrank to half the
    // screen before a finger had touched a field. The user taps the field they want to type in; the keyboard opens
    // then, and Find Layers still puts the caret in its Name field by its own request.
    let out = Dialog::new(Label::from(name))
        .opened(Bind::bound(&mut open))
        .title_icon(IconId::new(icon))
        .initial_focus(craft::ui::runtime::focus::Initial::Keep)
        // The sheet comes up from the bottom and its height is the user's to adjust, as the old layout's bottom sheet
        // was (§6.23). Everything the overlay needs is set in this one change: a builder's later `.overlay(...)` calls
        // replace an earlier one, so the resizable grips, the fit that holds the user's size, the place at the room's
        // bottom margin and the opening size must travel together. Each panel in the sheet scrolls its own body, and a
        // panel whose body is one collection (the Layers tree) owns that scroll itself: the dialog's own scroll would
        // take it, and craft refuses a collection that shares one (`body_scroll(false)`).
        .overlay(|overlay| {
            overlay
                .resizable(true)
                .fit(OverlayFit::Resizable)
                .place(Place::Float(FloatPlace::corner_at(at, egui::Align2::LEFT_BOTTOM)))
                .size(egui::vec2(room.width() - 48.0, room.height() - 48.0))
                .min_size(egui::vec2(240.0, 180.0))
                .body_scroll(false)
        })
        .button_place(ButtonPlace::Foot)
        .buttons([FooterButton::new(t("Close").to_owned(), DialogRole::Cancel)])
        .show(ui, |ui, _cx| {
            // The groups' squares wrap in lines of whatever fits (§6.22): the sheet offers every registered panel,
            // and one line of squares runs off a phone's frame before the last group is reachable. The row is named
            // "Panel groups", not "Panels": the top bar's button of that name is what opens the sheet, and the layout
            // tests tap it by name. (A wrapping row, not the grid: in the dialog that sizes from its content the
            // grid's fits put the squares one under another whatever their columns.)
            Stack::new().fill_width().room_height(FINGER).scroll(Scroll::horizontal()).pad(Pad::None).show(ui, |ui, _| {
                Row::new().wrap(false).show(ui, |ui, _cx| {
                    for (at, (_, icon, name)) in SHEET_GROUPS.iter().enumerate() {
                        if bar_button(ui, icon, FINGER, at == chosen, true, t(name)) {
                            picked_group = at;
                            picked_sub = app.ui.phone.sub_panels[at].min(SHEET_GROUPS[at].0.len() - 1);
                        }
                    }
                });
            });
            // A group is a set of destinations, not simultaneous fill children: show one panel at a time so its body
            // gets the complete sheet height. The compact second row makes every registered panel reachable.
            let members = SHEET_GROUPS[picked_group].0;
            Stack::new().fill_width().room_height(FINGER).scroll(Scroll::horizontal()).pad(Pad::None).show(ui, |ui, _| {
                Row::new().wrap(false).show(ui, |ui, _cx| {
                    for (at, id) in members.iter().enumerate() {
                        let label = panels::registry::entry(*id).map_or_else(|| (*id).to_owned(), |entry| (entry.label)());
                        let button = egui::Button::new(label).selected(picked_sub == at);
                        if ui.add_sized(egui::vec2(104.0, FINGER), button).clicked() {
                            picked_sub = at;
                        }
                    }
                });
            });
            if let Some(id) = members.get(picked_sub) {
                // A dialog costs its body once before drawing it. Measuring a panel there too needlessly rebuilds
                // expensive trees (and made a group switch visibly hitch); reserve the last real panel height under
                // a key unique to this group and sub-tab. A cold panel starts at zero, then records its actual run.
                let height_id = egui::Id::new(("photocraft-phone-sheet-panel-height", picked_group, *id));
                if craft::ui::runtime::measure::active(ui.ctx()) {
                    let held: f32 = ui.ctx().data(|d| d.get_temp(height_id)).unwrap_or(0.0);
                    ui.add_space(held);
                } else {
                    let top = ui.min_rect().max.y;
                    // The phone body may be a few points narrower than a desktop panel's minimum control width.
                    // Let that panel scroll horizontally rather than clipping its last control at the frame edge.
                    Stack::new().fill().scroll(Scroll::vertical()).pad(Pad::None).show(ui, |ui, _| {
                        Stack::new().fill().scroll(Scroll::horizontal()).pad(Pad::None).show(ui, |ui, _| {
                            craft::ui::runtime::env::with_env(
                                ui,
                                |overrides| overrides.size = Some(craft::theme::ControlSize::Sm),
                                |ui| panels::region_versions::show_panel(app, ui, id),
                            );
                        });
                    });
                    let taken = ui.min_rect().max.y - top;
                    ui.ctx().data_mut(|d| d.insert_temp(height_id, taken));
                }
            }
        });
    app.ui.phone.group = picked_group;
    app.ui.phone.sub_panels[chosen] = picked_sub;
    if out.output.closed.is_some() {
        app.ui.phone.sheet = Sheet::Closed;
    }
}

/// The menu sheet: one menu level at a time. The first page lists the menus, a later page the level's items and
/// submenus, and a Back button returns to the level above. An item runs the command the menu bar's row runs, with the
/// row's parameters.
fn menu_sheet(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    // The model borrows the app to derive itself; the page reads an owned copy, so the app stays free for the rows.
    let bar = {
        let ctx = ui.ctx().clone();
        // The model's own layout for the platform the phone reports, so the sheet lists what the desktop's Linux bar
        // lists: no AppKit or Win32 rows, and no submenu left empty by dropping one.
        let label = |text: &'static str| t(text).to_owned();
        let keys = |chord: &craft::menu::Chord| craft::ui::runtime::commands::holder(&ctx, chord);
        let options = LayoutOptions::new(crate::native_menu::APP_NAME).label(&label).keys(&keys);
        let source = crate::menus::model(app, &ctx).source().clone();
        layout(&source, here(), &options).bar
    };
    let path = app.ui.phone.menu_path.clone();
    let title = path.last().map_or_else(|| t("Menus").to_owned(), |level| t(level).to_owned());
    // The dialog keeps its body for the pass and may run it again to cost itself, so what the body reads is owned and
    // handed over once, and what it answers lands in a cell the sheet reads after the pass.
    let mut titles: Option<Vec<String>> = Some(bar.menus.iter().map(|menu| menu.title.clone()).collect());
    let mut level: Option<Vec<Node>> =
        Some(if path.is_empty() { Vec::new() } else { nodes_at(&bar, &path).into_iter().cloned().collect() });
    let ask = Rc::new(RefCell::new(MenuAsk::default()));
    // The sheet's open state is the app's, not a slot of the dialog's own: a dialog with no binding keeps its state
    // where its opener left it, and the sheet's opener is the bar's Menu button whose press this pass has already
    // spent. Closed by Back or by a press outside, it read itself open again the next pass — a menu that would not
    // reopen and one that stayed up after Back.
    let mut open = app.ui.phone.sheet == Sheet::Menu;
    // The same margin rule's cap as the dock sheet's (§6.18).
    let share = margin_share(ui);
    let out = Dialog::new(title)
        .opened(Bind::bound(&mut open))
        .overlay(|overlay| overlay.fit(OverlayFit::ContentCapped(share)))
        .button_place(ButtonPlace::Foot)
        .buttons([FooterButton::new(t("Back").to_owned(), DialogRole::Cancel)])
        .show(ui, {
            let ask = Rc::clone(&ask);
            move |ui, _cx| {
                let mut ask = ask.borrow_mut();
                // The body runs twice in a pass — once to measure, once to draw — so the rows are read by reference
                // from the list the pass owns: `take()` would leave the drawing run with nothing to draw, and the
                // sheet would show only the rows that are not in the list (its foot's).
                let (no_titles, no_nodes) = (Vec::new(), Vec::new());
                if path.is_empty() {
                    for title in titles.as_deref().unwrap_or(&no_titles) {
                        // English text is the fallback: the layout above already translated what it could.
                        if Button::new(t(title).to_owned()).show(ui).clicked() {
                            ask.go = Some(vec![title.clone()]);
                        }
                    }
                    // The old layout's menu foot: the diagnostic log's switch and a way to put the log in its file
                    // now. The log runs from the first frame (§6.14), so these two rows are a choice to turn it off and
                    // a hand over of what it recorded — a report never has to ask the user to find a hidden switch.
                    ui.separator();
                    let on = photocraft_doc::diag::enabled();
                    if Button::new(diagnostic_row(on)).selected(on).show(ui).clicked() {
                        ask.debug = Some(!on);
                    }
                    if Button::new(t("Save Diagnostic Log").to_owned()).enabled(on).show(ui).clicked() {
                        ask.save_log = true;
                    }
                } else {
                    if IconButton::new(IconId::new("chevron_left")).label(t("Back").to_owned()).show(ui).clicked() {
                        ask.go = Some(path[..path.len() - 1].to_vec());
                    }
                    for node in level.as_deref().unwrap_or(&no_nodes) {
                        match node {
                            Node::Item(item) => {
                                let checked = item.kind != ItemKind::Plain && item.kind.checked() == Some(true);
                                let label = t(&item.label).to_owned();
                                let shown = Button::new(label)
                                    .enabled(item.enabled)
                                    .selected(checked)
                                    .chord(ButtonChord::Trailing)
                                    .show(ui);
                                if shown.clicked() {
                                    ask.picked = Some((item.command.id.clone(), item.command.params.clone()));
                                }
                            }
                            Node::Submenu { label, enabled, .. } => {
                                let shown = t(label).to_owned();
                                if Button::new(shown).enabled(*enabled).show(ui).clicked() {
                                    let mut next = path.clone();
                                    next.push(label.clone());
                                    ask.go = Some(next);
                                }
                            }
                            Node::Heading(text) => {
                                ui.label(t(&text).to_owned());
                            }
                            Node::Separator => {
                                ui.separator();
                            }
                            // AppKit's own rows, which no phone has, and any node a later model adds.
                            _ => {}
                        }
                    }
                }
            }
        });
    let (go, picked, debug, save_log) = {
        let ask = ask.borrow();
        (ask.go.clone(), ask.picked.clone(), ask.debug, ask.save_log)
    };
    if let Some(on) = debug {
        // The switch is a setting, not a command: the sheet stays open so its new state can be read.
        crate::menus::set_diagnostic_debug(app, on);
    }
    if save_log {
        crate::menus::save_diagnostic_log(app);
    }
    if let Some(next) = go {
        app.ui.phone.menu_path = next;
    } else if let Some((id, params)) = picked {
        // A command closes the sheet and shows what it did, as a menu row does on the desktop.
        app.ui.phone.sheet = Sheet::Closed;
        app.ui.phone.menu_path.clear();
        run(app, &id, params);
    } else if out.output.closed.is_some() {
        app.ui.phone.sheet = Sheet::Closed;
        app.ui.phone.menu_path.clear();
    }
}

/// The Debug row's text: whether the log is on, and where it goes. The log starts on (§6.14), so the row says the log
/// is being kept rather than offering to start it — a file a report can arrive with is the point of the whole thing.
pub(crate) fn diagnostic_row(on: bool) -> String {
    if on {
        format!("{} — {}", t("Debug"), t("saving the log in Download/PhotoDroid/log"))
    } else {
        format!("{} — {}", t("Debug"), t("off"))
    }
}

/// What a pass of the menu sheet's body asked for: a page deeper (or shallower), or the command a row runs.
#[derive(Default)]
struct MenuAsk {
    go: Option<Vec<String>>,
    picked: Option<(String, Value)>,
    /// The Debug switch's new state, and a press on Save Diagnostic Log.
    debug: Option<bool>,
    save_log: bool,
}

/// The menu level at `path`: the children of the submenu the path names, or the menus at the top.
fn nodes_at<'a>(bar: &'a MenuBar, path: &[String]) -> Vec<&'a Node> {
    let mut nodes: &[Node] = match bar.menus.iter().find(|menu| menu.title == path[0]) {
        Some(menu) => &menu.children,
        None => return Vec::new(),
    };
    for step in &path[1..] {
        match nodes.iter().find(|node| matches!(node, Node::Submenu { label, .. } if label == step)) {
            Some(Node::Submenu { children, .. }) => nodes = children,
            _ => return Vec::new(),
        }
    }
    nodes.iter().collect()
}

/// The platform the phone reports to the menu model. A phone is a Linux-like host to the model: no AppKit or Win32
/// rows, and the Preferences submenu the desktop's Linux layout carries.
fn here() -> Target {
    Target::Linux
}

/// Run a command the bar or the strip picked, with the app's own dispatch, so a refusal shows where every refusal
/// does.
fn run(app: &mut PhotocraftApp, id: &str, params: Value) {
    if let Err(reason) = app.run(id, params) {
        // A refusal shows in the status line, the way every other refusal does.
        app.ui.status = reason;
        app.ui.status_error = true;
    }
}
