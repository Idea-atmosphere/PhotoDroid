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
use craft::menu::{ItemKind, LayoutOptions, MenuBar, Node, Target, layout};
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::overlay::{PopupRegion, SizeLimits, ViewportShare, WindowShare};
use craft::ui::contract::{Bind, CommandSet as _, Pad, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::dialog::{ButtonPlace, Dialog};
use craft::ui::layout_components::Stack;
use craft::ui::runtime::env::{BodyMode, ShellCx, SlotKey, WindowKey, Word, WordRows, Words, WordsOverride};
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::shell::{AppShell, OptionsBarPlace, Slot, SlotSize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::i18n::t;
use crate::panels::tool_commands::{ToolCommand, command_of};
use crate::state::Tool;
use crate::{PhotocraftApp, panels};
use craft::ui::rails::SlotId;

/// A window whose shorter side is under this many points gets the phone layout.
pub const PHONE_MAX_SIDE: f32 = 600.0;
/// The key of the top bar's slot: the shell's top pane, so the bar sits at the window's edge rather than in the title
/// slot the frame keeps its move band in.
const BAR_SLOT: SlotKey = "phone-bar";
/// The key of the tool strip's slot.
const TOOL_STRIP_SLOT: SlotKey = "phone-tools";
/// The key of the virtual keyboard's slot, at the foot of the screen under the strip.
const KEYS_SLOT: SlotKey = "phone-keys";

/// The margin the phone's screen keeps around what it draws over the picture: a share of the screen's short side, so a
/// small phone keeps less of its width than a large one, and never less than 8 pt (a phone's own bezel) or more than
/// 24 pt (a tablet's).
///
/// One number, named once: the old layout had three (`screen - 24` for a dialog, `screen - 48` for a window, and a
/// separate 12 pt rule for the region dialogs are placed in), and a sheet was measured against one of them while it was
/// placed by another.
pub fn screen_margin(screen: egui::Vec2) -> f32 {
    (screen.x.min(screen.y) * 0.03).clamp(8.0, 24.0)
}

/// The room a dialog's content has on the phone: the screen less the margin on each side and at least 160 points.
/// A dialog that is laid out for this width never reaches past a phone's screen.
pub fn dialog_room(screen: egui::Vec2) -> f32 {
    (screen.x - 2.0 * screen_margin(screen)).max(160.0).min(screen.x.max(1.0))
}

/// A dialog's width: `desired`, or the room the phone's screen leaves it when that is less. Off the phone (`room` is
/// `None`) it is `desired`.
pub fn fit_width(desired: f32, room: Option<f32>) -> f32 {
    room.map_or(desired, |r| desired.min(r))
}

/// The room a floating window's content has on the phone: the screen less the margin and a frame on each side, and at
/// least 160 points.
pub fn window_room(screen: egui::Vec2) -> f32 {
    (screen.x - 2.0 * screen_margin(screen) - 24.0).max(160.0).min(screen.x.max(1.0))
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
fn phone_mode_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-mode-active")
}

pub(crate) fn is_on(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(phone_mode_id()).unwrap_or(false))
}

pub(crate) fn set_on(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(phone_mode_id(), on));
}

pub fn active(app: &PhotocraftApp, ctx: &egui::Context) -> bool {
    let viewport = ctx.viewport_rect().size();
    let fits = fits_phone(viewport);
    let on = app.phone_layout && fits;
    // The one decision the whole phone layout hangs on, with both of its inputs, written whenever the answer
    // changes and not sixty times a second. "Double tapping a layer does nothing" has been a report against this
    // app more than once, and every branch of it — the rename, the edit, the drawer — turns on these three values;
    // without them in the log there is no way to tell a gesture that was not recognised from a layout that was not
    // in use. Nothing here is the person's: two sizes and two flags.
    let key = u64::from(app.phone_layout as u8) | (u64::from(fits as u8) << 1) | (u64::from(on as u8) << 2);
    let said = move || {
        format!(
            "layout: phone layout {} — the host's flag is {}, the window is {:.0}x{:.0} pt and a phone is under {:.0} on its short side, so the window {}",
            if on { "in use" } else { "not in use" },
            if app.phone_layout { "set" } else { "not set" },
            viewport.x,
            viewport.y,
            PHONE_MAX_SIDE,
            if fits { "fits" } else { "does not fit" }
        )
    };
    photocraft_doc::diag::note_changed(0x5048_4f4e_454c_4159, key, said);
    on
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

/// The room the phone's own sheets (the menu, the fonts) stand in: the picture's own room — the bands keep the screen's
/// edges — cut to the screen and inset by [`screen_margin`], so a sheet is never wider than the screen it is on.
///
/// This is the one room a sheet is both *given* and *drawn in*. The sheet used to be handed the picture's room while
/// its dialog was placed in the overlay region (that room less 12 pt), and a body that filled the room it was handed
/// came out wider than the region it was placed in: the menu sheet stood 4 pt past a 411 pt screen, with its Close
/// button off the edge. The room a sheet's body fills and the room it is placed in are the same number now.
pub fn sheet_room(ctx: &egui::Context) -> egui::Rect {
    let screen = screen_rect(ctx);
    let body = body_rect(ctx).filter(|rect| rect.is_positive()).unwrap_or(screen).intersect(screen);
    let body = if body.is_positive() { body } else { screen };
    let margin = screen_margin(screen.size()).min(body.width() * 0.25).min(body.height() * 0.25);
    let room = body.shrink(margin);
    // A picture's room smaller than twice the margin is no room at all: the body is the sheet's when the margin has
    // eaten it, and a sheet over the whole body is still on the screen.
    if room.is_positive() { room } else { body }
}

/// The screen the phone draws on: the content rect the host gives the app, else the window's own viewport before the
/// first pass has measured it.
fn screen_rect(ctx: &egui::Context) -> egui::Rect {
    let screen = ctx.content_rect();
    if screen.is_positive() { screen } else { ctx.viewport_rect() }
}

/// The room phone-owned dialogs and popups keep inside: the picture's room, cut to the screen and inset by
/// [`screen_margin`] — the same rule [`sheet_room`] follows, because a hosted dialog and a phone-owned sheet stand in
/// the same place and must land in the same room. Off the picture's room, the content rect is the only geometry
/// available. The margin is a placement, not a transform applied after the framework has laid out a layer.
fn overlay_region(ctx: &egui::Context) -> egui::Rect {
    let screen = screen_rect(ctx);
    let body = body_rect(ctx).filter(|rect| rect.is_positive()).unwrap_or(screen);
    let body = body.intersect(screen);
    let body = if body.is_positive() { body } else { screen };
    let margin = screen_margin(screen.size()).min(body.width() * 0.25).min(body.height() * 0.25);
    let region = body.shrink(margin);
    if region.is_positive() { region } else { body }
}

/// Runs `body` with the shell and popup regions that the phone's separate chrome and dialog host need. The phone's
/// `AppShell` ends its own scope before the Fonts sheet is drawn, and PhotoDroid's raw `DialogHost` runs after that
/// shell returns, so neither path inherits an embedded shell automatically. `ShellCx::with_region` makes modal and
/// window layers use this room; `PopupRegion` gives their popups the same room. This is an environment scope, not a
/// layer transform, and it does not affect the desktop frame.
pub(crate) fn with_overlay_region<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let region = overlay_region(ui.ctx());
    let shell = ShellCx::detached(WindowKey::main(), BodyMode::Normal, region).with_region(region);
    craft::ui::runtime::env::with_env(
        ui,
        |overrides| {
            shell.put(&mut overrides.values);
            overrides.values.set(PopupRegion::new(Some(region)));
        },
        body,
    )
}

/// The hosted-dialog pass used by both the phone frame and its geometry harnesses. Keeping the scope here, rather
/// than only in `frame.rs`, makes the test exercise the same environment as the device path.
pub(crate) fn run_dialogs(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    // A dialog on a phone is a **floating window**: its own size, its own place, moved by dragging its title band, as a
    // desktop's is. §6.35 put the phone's dialogs under the shell's region, which placed every one of them at the
    // picture's room — 382 pt wide — and a placed layer cannot be moved, so a dialog laid out for 514 pt (Layer Style's
    // three columns) lost its last column off the edge and could not be dragged to it (§6.49). Only the *popups* are
    // still contained in that room, so a dropdown opened inside a dialog stays on the screen.
    let region = overlay_region(ui.ctx());
    // On a phone a dialog's own window is wider than the screen it opens on, and the framework's share of it (80% of
    // the width, 90% of the height) is narrower than the dialogs themselves were laid out for: Layer Style's three
    // columns ask for 514 pt, and in 382 it drops the page column that stands beside its effect list. So the phone
    // offers its windows a share past the screen — each takes the size its own window has on a desktop, complete and
    // unsqueezed — and the user drags it left or right to the part being used, as a desktop's floating window is
    // dragged (§6.50). The share is as much as the widest window needs and no more (549 x 752 on a 407 x 836 screen):
    // the window is wider than the screen by the width of the column it was dropping, not a screen and a half, and it
    // stays a window rather than becoming the screen (§6.51).
    craft::ui::runtime::env::with_env(
        ui,
        |overrides| {
            overrides.values.set(PopupRegion::new(Some(region)));
            overrides.values.set(WindowShare::new(ViewportShare::new(1.35, 1.15)));
        },
        |ui| crate::dialogs::run(app, ui),
    );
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

/// Whether a sheet covers the picture and the bars: any sheet but the panels put in a window of their own, around
/// which everything keeps working.
fn docked(app: &PhotocraftApp) -> bool {
    match app.ui.phone.sheet {
        Sheet::Closed => false,
        Sheet::Panels => app.ui.phone.float.is_none(),
        Sheet::Menu | Sheet::Fonts => true,
    }
}

/// A lasso's outline is being drawn: Undo takes its last point back.
fn outline_open(app: &PhotocraftApp) -> bool {
    app.canvas_tools.selection.outline_open()
}

/// Undo, as the phone's buttons mean it: the last lift of the finger of an outline under way, else the last step of the
/// document.
fn undo(app: &mut PhotocraftApp) {
    let tool = app.ui.tool;
    if app.canvas_tools.selection.undo_stroke(tool) {
        let start = app.canvas_tools.selection.undone_stroke_start();
        point_at(app, start);
    } else if app.canvas_tools.selection.keep_points(tool) {
        app.ui.phone.keys.push(egui::Key::Backspace);
    } else {
        let from = history_row(app);
        run(app, "edit.undo", json!({}));
        if history_row(app) != from
            && let Some((doc, row)) = from
        {
            let before = app.virtual_mouse.trail.step(doc, row).map(|(before, _)| before);
            point_at(app, before);
        }
    }
}

/// Redo, as the phone's buttons mean it: the lift Undo took back, else the document's step.
fn redo(app: &mut PhotocraftApp) {
    let tool = app.ui.tool;
    if app.canvas_tools.selection.redo_stroke(tool) {
        let end = app.canvas_tools.selection.stroke_end();
        point_at(app, end);
    } else {
        let from = history_row(app);
        run(app, "edit.redo", json!({}));
        let to = history_row(app);
        if to != from
            && let Some((doc, row)) = to
        {
            let after = app.virtual_mouse.trail.step(doc, row).map(|(_, after)| after);
            point_at(app, after);
        }
    }
}

/// The active document and the history row it is at.
fn history_row(app: &PhotocraftApp) -> Option<(photocraft_doc::DocId, u64)> {
    let st = app.session.active()?;
    Some((st.doc.id, st.history.row_id(st.history.past_len())?))
}

/// Puts the pointer on the document's point `at`, through the view the canvas shows.
fn point_at(app: &mut PhotocraftApp, at: Option<craft::behavior::kurbo::Point>) {
    if let Some(at) = at
        && let Some(view) = crate::canvas::document_display::active_view(app)
    {
        let canvas = app.last_canvas_rect;
        app.virtual_mouse.move_to(view.to_screen(at), canvas);
    }
}

/// A press of the pointer's button, kept as the document's point for the step it may make (§6.29).
pub(crate) fn note_press(app: &mut PhotocraftApp) {
    if let Some(at) = app.virtual_mouse.take_press()
        && let Some(view) = crate::canvas::document_display::active_view(app)
    {
        app.virtual_mouse.trail.press(view.to_doc(at));
    }
}

/// Each frame: what the history did since the last one, and where the pointer is now (§6.29).
fn follow_history(app: &mut PhotocraftApp) {
    if let Some(at) = app.virtual_mouse.pointer()
        && let Some((doc, row)) = history_row(app)
        && let Some(view) = crate::canvas::document_display::active_view(app)
    {
        app.virtual_mouse.trail.observe(doc, row, view.to_doc(at));
    }
    // A press from before the pointer went off is no later step's.
    if app.virtual_mouse.pointer().is_none() {
        app.virtual_mouse.trail.drop_press();
    }
}

/// The popup or dialog over the screen, and whether it is a dialog. The canvas's floating bars are not one: the
/// overlay stack's `top` names them too, as they can take the keys, and counted as popups they left every bar and
/// page unscrollable for as long as one showed.
pub(crate) fn popup_over(ctx: &egui::Context) -> Option<(egui::Rect, bool)> {
    use craft::ui::runtime::overlay::{self, Rank};
    let mut entry = overlay::entry(ctx, overlay::top(ctx)?)?;
    if !matches!(entry.rank, Rank::Popup | Rank::Modal { .. } | Rank::ModalChrome) || entry.exiting {
        return None;
    }
    let modal = !matches!(entry.rank, Rank::Popup);
    // A dialog's own popups stand on the dialog: its family's root is the room that takes the swipe.
    while modal && let Some(parent) = entry.parent.and_then(|parent| overlay::entry(ctx, parent)) {
        entry = parent;
    }
    // Where it stands once the phone moved it wholly onto the screen (`phone_windows`); the stack's own rect is where
    // it was asked to stand, which for a window that grew is past the screen's edge.
    let rect = modal.then(|| crate::phone_windows::dialog_rect(ctx)).flatten().unwrap_or(entry.rect);
    Some((rect, modal))
}

/// Whether the phone's Undo and Redo have a step to take.
fn can_step(app: &PhotocraftApp) -> (bool, bool) {
    let outline = outline_open(app);
    let undo = outline || crate::menus::is_enabled(app, "edit.undo");
    let redo = app.canvas_tools.selection.can_redo_stroke(app.ui.tool) || (!outline && crate::menus::is_enabled(app, "edit.redo"));
    (undo, redo)
}

/// The keys the buttons asked for, as the frame's events.
pub(crate) fn type_keys(app: &mut PhotocraftApp, events: &mut Vec<egui::Event>) {
    for key in std::mem::take(&mut app.ui.phone.keys) {
        for pressed in [true, false] {
            events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE });
        }
    }
}

/// Whether a touch at `at` is on the picture: inside the canvas the frame laid out last, and not on a window that
/// floats over it. The pointer takes a press only there; a touch on the bars, a sheet or a floating window is the
/// screen's own.
pub fn screen_is_canvas(app: &PhotocraftApp, at: egui::Pos2) -> bool {
    !docked(app)
        && app.last_canvas_rect.contains(at)
        && !app.ui.phone.flyout.is_some_and(|list| list.contains(at))
        && !app.ui.document_windows.floating.iter().any(|(_, rect)| rect.contains(at))
}

fn drawer_sheet_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-drawer-sheet")
}

/// Whether the canvas must keep its view this pass: a finger is scrolling something that lies over the picture (the
/// drawer, the floating panels, the strip's variants or a menu), and the wheel that scroll is made of must not reach the
/// picture under it. Where the finger was is remembered, as the scroll glides on after it lifted.
pub(crate) fn holds_view(app: &PhotocraftApp, ctx: &egui::Context) -> bool {
    if !active(app, ctx) {
        return false;
    }
    let (at, moving) = ctx.input(|i| {
        let wheel = i.smooth_scroll_delta() != egui::Vec2::ZERO
            || i.zoom_delta() != 1.0
            || i.events.iter().any(|event| matches!(event, egui::Event::MouseWheel { .. }));
        (i.pointer.latest_pos(), wheel)
    });
    let id = egui::Id::unique("photocraft-phone-wheel-covered");
    if let Some(at) = at {
        let floating = app.ui.phone.sheet == Sheet::Panels
            && app.ui.phone.float.is_some()
            && ctx.data(|d| d.get_temp::<egui::Rect>(drawer_sheet_id())).is_some_and(|sheet| sheet.contains(at));
        let covered = floating || app.ui.phone.flyout.is_some_and(|list| list.contains(at));
        ctx.data_mut(|d| d.insert_temp(id, covered));
    }
    moving && (docked(app) || app.ui.canvas_tool_menu.is_some() || ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false))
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
    /// Every font family, large (`phone_extra`).
    Fonts,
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
    /// The menu title the sheet's first page shows, as an index into the bar's menus: the tab row under the sheet's
    /// title (`menu_sheet`), the drawer's own pattern at the menus' level.
    pub menu_tab: usize,
    /// The dock group the sheet shows, as an index into [`SHEET_GROUPS`].
    pub group: usize,
    /// The active panel in each group, remembered when switching groups.
    pub sub_panels: [usize; 8],
    /// The share of its room the panels drawer was left at; `None` for the usual height.
    pub sheet_height: Option<f32>,
    /// Where the strip's list of tool variants stands while it is up: it lies over the picture, and a press on it is
    /// not the picture's.
    pub flyout: Option<egui::Rect>,
    /// Where the panels were put as a window of their own (its top left corner); `None` while they are the drawer at
    /// the foot.
    pub float: Option<egui::Pos2>,
    /// Whether the picture behind the drawer is dimmed. Off unless the drawer's button turned it on.
    pub dim: bool,
    /// Keys a button on the screen asked for, typed in the next frame: a phone has no keyboard for a tool's Enter,
    /// Escape or Backspace.
    pub keys: Vec<egui::Key>,
}

/// The dock groups the sheet offers, in order: the panels, the group's icon and its name. They are the panels the dock
/// registers, in the order a phone wants them: the two an edit uses most first. **Every registered panel is here**
/// (§6.22): the sheet is the phone's whole dock — the columns the desktop keeps beside the canvas are not the
/// phone's — so nothing the dock registers may be missing from it.
pub(crate) const SHEET_GROUPS: [(&[&str], &str, &str); 8] = [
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
    // The Fonts sheet is drawn after `AppShell::show` has returned, so give the whole chrome pass the outer region as
    // well as the shell's own nested scope. The hosted-dialog pass has its own scope around `dialogs::run`.
    with_overlay_region(ui, |ui| {
        // Recorded so a drag that begins on a slider or a colour field stays theirs (`phone_scroll`).
        crate::phone_scroll::record_controls(ui, "chrome", |ui| shell(app, ui));
    });
}

fn shell(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    // Two taps of a finger are further apart than two clicks of a mouse, and a frame that rebuilds the layers after the
    // first tap stretches them more: Android allows 0.3 s from lift to press, egui counts the whole (§6.33).
    ui.ctx().options_mut(|options| options.input_options.max_double_click_delay = 0.45);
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
        // The bar is as tall as it draws: one row of squares on a screen wide enough for eight of them, two on
        // one that is not. A fixed title-bar height cut the second row off — the bar's own buttons in it were drawn
        // outside its slot's clip rect, and a press on one never arrived.
        .top(
            Slot::new(BAR_SLOT).size(SlotSize::Content),
            |_| None,
            |ui, _cx, app| {
                asked = top_bar(app, ui, sheet);
            },
        )
        // The foot's bands, in the order the shell claims them: a bottom slot claims the footmost room left, so the
        // first one written here is the one at the screen's very foot. The old layout, read from the bottom up, was the
        // strip, then the options row, then the picture (§6.14); with the keys up, they take the foot and the strip
        // stands on them. The keyboard is written first for that, the strip second, the options bar last.
        //
        // A dialog over the screen dims the keys, so they are drawn again above the dimming, where they can still be
        // read and pressed.
        .bottom(
            Slot::new(KEYS_SLOT).size(SlotSize::Content).visible(keys_on),
            |_| None,
            |ui, _cx, app| {
                let covered = !app.framework.dialogs.stack().is_empty();
                crate::virtual_input::panel(app, ui, covered);
            },
        )
        // The strip and the options row are on every screen, Home included: the old phone layout stacked them under the
        // picture whatever was in it, and a strip a screen hides is a strip whose swipes go nowhere.
        .bottom(
            Slot::new(TOOL_STRIP_SLOT).size(SlotSize::OptionsBarNarrow),
            |_| None,
            |ui, _cx, app| {
                tool_strip(app, ui);
            },
        )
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
        .body(|ui, _cx, app| {
            // The picture's own room, for the layout tests: a band's height comes off this and not off the window.
            ui.ctx().data_mut(|d| d.insert_temp(body_rect_id(), ui.max_rect()));
            // What a finger's drag scrolls (`phone_scroll`): the page in the picture's room while no sheet is up, and
            // the whole room while one is. A document's canvas is not one of them: a drag there is the tool's. The
            // options row is one too, and it scrolls **sideways** — a bar of members is a horizontal scroller, and a
            // finger's vertical travel handed to it scrolled its body down inside its slot (§6.16).
            let mut regions = Vec::new();
            let floating = sheet == Sheet::Panels && app.ui.phone.float.is_some();
            // What lies over the bars keeps its drags: a swipe on it must not scroll what is under it.
            let covered_bars = app.ui.phone.flyout.is_some() || !app.framework.dialogs.stack().is_empty();
            if sheet == Sheet::Panels {
                // The drawer lies over the bars: what scrolls is its content alone. Its head is left out, where a
                // drag moves the drawer.
                if let Some(content) = ui.ctx().data(|d| d.get_temp::<egui::Rect>(drawer_content_id())) {
                    regions.push(crate::phone_scroll::Region::both(content));
                }
            }
            if (sheet != Sheet::Panels || floating)
                && !covered_bars
                && let Some(options) = options_rect(ui.ctx())
            {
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
            if app.ui.canvas_tool_menu.is_some() {
                // The canvas's menu lies over everything here, and a finger's drag scrolls it.
                regions.clear();
                regions.push(crate::phone_scroll::Region::down(ui.ctx().content_rect()));
            } else if sheet == Sheet::Panels && !floating {
            } else if sheet == Sheet::Menu || sheet == Sheet::Fonts {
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
            // A dialog takes the swipe alone; a popup takes the swipes on it, and the bars beside it keep theirs.
            if sheet != Sheet::Panels
                && let Some((rect, modal)) = popup_over(ui.ctx())
            {
                if modal {
                    regions.clear();
                }
                regions.insert(0, crate::phone_scroll::Region::both(rect));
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
    match asked.run {
        Some("edit.undo") => undo(app),
        Some("edit.redo") => redo(app),
        Some(id) => menu_run(app, &ui.ctx().clone(), id, json!({})),
        None => {}
    }
    // The pointer and its loupe are over the picture, under the sheets. A sheet, a dialog or the menus cover the
    // picture, and a covered pointer presses nothing: it lets its button go where it was, as the old layout had it.
    let covered = docked(app) || !app.framework.dialogs.stack().is_empty();
    app.virtual_mouse.set_covered(covered);
    follow_history(app);
    // A press that made no step before a sheet or a dialog took over is not that one's step either.
    if covered {
        app.virtual_mouse.trail.drop_press();
    }
    // The pointer glides: while it still has to reach where the finger put it, the frames keep coming.
    if app.virtual_mouse.wants_frames() {
        ui.ctx().request_repaint();
    }
    app.virtual_mouse.overlay(&ui.ctx().clone());
    // The buttons floating over the picture's foot: undo and redo, an outline's end, the pointer's right click.
    canvas_bar(app, &ui.ctx().clone());
    // The donation dialog is over everything, as it is in the old layout.
    crate::donate_button::donate_dialog(app, &ui.ctx().clone());
    crate::phone_extra::font_field(app, &ui.ctx().clone());
    // The sheets are over the picture, on every screen: the bar's Menu and Panels buttons toggle the sheet, so a screen
    // that did not draw it would leave the button setting a sheet nothing shows — the menu would seem never to open.
    // A sheet stands in the picture's room, not over the whole window: the bands are the screen's — the options row and
    // the strip are the foot's furniture, and the old layout's sheet stood between them. Drawn after the shell in the
    // window's flow, its frame reached the window's bottom and the sheet's own foot (its Close button, the dock's
    // Channels and Paths rows) was painted over the options row and the strip — "the controls of the bar vanish under
    // it". It gets the room the body recorded, which is the same rect a sheet's swipe scrolls.
    if app.ui.phone.sheet != Sheet::Panels {
        // Closed, the drawer's slide starts over, and the layer whose picture was last tapped is forgotten.
        app.phone_thumb_tap = None;
        ui.ctx().animate_bool_with_time(drawer_open_id(), false, 0.0);
    }
    if app.ui.phone.sheet != Sheet::Closed {
        // The room a sheet is both given and drawn in (§ the doc on `sheet_room`): the picture's room, cut to the
        // screen and inset, so nothing it fills can reach past the screen's edge.
        let room = sheet_room(ui.ctx());
        if app.ui.phone.sheet == Sheet::Panels {
            // The drawer is a raw egui area over the bars, not a hosted dialog; it places itself.
            dock_sheet(app, ui);
        } else {
            // The menu and font sheets are craft dialogs. Run them under the phone's overlay region so a popup opened
            // *inside* them (the font family list, a submenu) is contained in the picture's room rather than laid out
            // against the whole window: a contained layer re-roots its env, and without the region here the dropdown's
            // `PopupRegion` is the window's, which is how the family list came to hang off the screen (§6.40, §6.42).
            with_overlay_region(ui, |ui| {
                let mut sheet = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::top_down(egui::Align::Min)));
                sheet.set_clip_rect(room.intersect(ui.clip_rect()));
                match app.ui.phone.sheet {
                    Sheet::Menu => menu_sheet(app, &mut sheet),
                    Sheet::Fonts => crate::phone_extra::font_sheet(app, &mut sheet),
                    _ => {}
                }
            });
        }
    }
}

/// The top bar: the menus, phone settings, undo, redo, the virtual mouse, the magnifier, the virtual keyboard and the
/// panels toggle — eight controls, in that order.
///
/// Two things differ from the old bar and neither moves a control. The settings button opens its popup here, holding the
/// system keyboard's switch and the donation button, where the old one hung the popup off `icons::button`; and the
/// squares are drawn by this layout rather than by an `IconButton`, because an `IconButton` measures itself by its glyph
/// and a glyph is capped at 32 pt — a bar of 22 pt buttons is a bar nothing can be tapped in.
///
/// **The bar wraps instead of squeezing** (§ the phone's design). Eight squares of a finger each want 352 pt; a 360 pt
/// screen has that and a 320 pt one does not. The old bar divided its width by eight whatever came of it, so a 320 pt
/// phone drew 40 pt squares — a control the screen shows and a finger cannot hit, which is the compression this layout
/// exists to avoid. The bar now takes a second row for those screens: the same eight controls, every one of them a
/// finger's square, and a bar twice as tall rather than each control a tenth smaller.
fn top_bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, sheet: Sheet) -> TopBar {
    let mut asked = TopBar::default();
    let (can_undo, can_redo) = can_step(app);
    let (mouse_on, lens_on, keys_on) = (app.virtual_mouse.is_on(), app.virtual_mouse.magnifier_on(), app.virtual_input.keyboard_on());
    let (mut menus, mut undo, mut redo) = (false, false, false);
    let (mut mouse, mut lens, mut keys, mut panels) = (false, false, false, false);
    // The bar draws itself: a row of squares on the chrome's fill. A `TitleBar` from the frame would put a window-drag
    // band over them, and the band takes a press before a button sees it.
    let tokens = crate::theme::Tokens::get(ui.ctx());
    // The bar's rows: one while eight fingers fit across it, two when they do not. `per_row` controls stand in each row
    // and every one of them is a finger's square, which is the whole point of taking a second row.
    let width = ui.available_width();
    let rows = if width >= 8.0 * FINGER { 1 } else { 2 };
    let per_row = 8 / rows;
    let side = (width / per_row as f32).clamp(0.0, FINGER);
    let bar_height = rows as f32 * TOP_BAR;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, bar_height), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, tokens.chrome);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, tokens.separator));
    ui.ctx().data_mut(|d| d.insert_temp(top_bar_rect_id(), rect));
    // The count the log reads ("the top bar drew N of 8 glyphs"): the bar's own eight glyphs, counted here once a pass
    // (§6.13). The counter used to be bumped by every square of every bar — the strip's tools and the sheets' group
    // icons added in — while only this row reset it, so the log said "75 of 8" (§6.17).
    let glyphs = ["align-justify", "settings", "undo-2", "redo-2", "mouse-pointer-2", "search", "keyboard", "layers"];
    GLYPHS.with(|n| n.set(glyphs.iter().filter(|icon| craft::ui::primitives::has_icon(&IconId::new(*icon))).count()));
    for row in 0..rows {
        let at = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, row as f32 * TOP_BAR), egui::vec2(rect.width(), TOP_BAR));
        // The row's squares stand together in the middle of the bar: a screen wider than the squares need does not push
        // them into one corner, and a second row's four are as centred as the first row's eight.
        let slot = egui::Rect::from_center_size(at.center(), egui::vec2(side * per_row as f32, at.height()));
        let first = row * per_row;
        ui.scope_builder(egui::UiBuilder::new().max_rect(slot), |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for column in 0..per_row {
                    match first + column {
                        0 => menus = bar_button(ui, "align-justify", side, sheet == Sheet::Menu, true, t("Menu")),
                        1 => settings_popup(app, ui, side),
                        2 => undo = bar_button(ui, "undo-2", side, false, can_undo, t("Undo")),
                        3 => redo = bar_button(ui, "redo-2", side, false, can_redo, t("Redo")),
                        4 => mouse = bar_button(ui, "mouse-pointer-2", side, mouse_on, true, t("Virtual mouse")),
                        5 => lens = bar_button(ui, "search", side, lens_on, true, t("Magnifier")),
                        6 => keys = bar_button(ui, "keyboard", side, keys_on, true, t("Virtual keyboard")),
                        7 => panels = bar_button(ui, "layers", side, sheet == Sheet::Panels, true, t("Panels")),
                        _ => {}
                    }
                }
            });
        });
    }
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
        ui.set_min_width(220.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        let system_keyboard = !app.virtual_input.system_keyboard_disabled();
        let label = t("System keyboard");
        let (row, toggle) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(204.0), FINGER), egui::Sense::click());
        let tokens = crate::theme::Tokens::get(ui.ctx());
        if system_keyboard {
            ui.painter().rect_filled(row, tokens.radius, tokens.accent_soft);
        } else if toggle.hovered() {
            ui.painter().rect_filled(row, tokens.radius, tokens.hover);
        }
        let box_rect = egui::Rect::from_center_size(egui::pos2(row.left() + 20.0, row.center().y), egui::Vec2::splat(20.0));
        ui.painter().rect_stroke(box_rect, 4.0, egui::Stroke::new(1.5, if system_keyboard { tokens.accent } else { tokens.text_faint }), egui::StrokeKind::Inside);
        if system_keyboard {
            ui.painter().rect_filled(box_rect.shrink(4.0), 2.0, tokens.accent);
        }
        ui.painter().text(egui::pos2(row.left() + 40.0, row.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(14.0), if system_keyboard { tokens.accent_text } else { ui.visuals().text_color() });
        toggle.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::CheckBox, true, system_keyboard, label));
        if toggle.clicked() {
            app.virtual_input.set_system_keyboard_disabled(system_keyboard);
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
    let ink = if !enabled {
        tokens.text_faint
    } else if on {
        tokens.accent_text
    } else {
        visuals.fg_stroke.color
    };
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

/// A menu title as a tab: a chip a finger's own height and as wide as its word, lit while it is the chosen one.
///
/// Drawn by hand for the same reason the bar's squares are ([`bar_button_response`]): a `Button` sizes itself by the
/// environment's control size — 32 pt in this shell — and a row of 32 pt tabs is the compression this layout exists to
/// avoid. The chip takes its width from its own word, so a sheet's row of tabs is the bar's order and nothing more.
fn tab_button(ui: &mut egui::Ui, label: &str, on: bool) -> bool {
    let tokens = crate::theme::Tokens::get(ui.ctx());
    let font = egui::FontId::proportional(15.0);
    let width = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), egui::Color32::PLACEHOLDER).size().x + 24.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width.ceil(), FINGER), egui::Sense::click());
    let visuals = ui.style().interact_selectable(&response, on);
    if on {
        ui.painter().rect_filled(rect.shrink(2.0), tokens.radius, tokens.accent_soft);
    } else if response.hovered() {
        ui.painter().rect_filled(rect.shrink(2.0), tokens.radius, tokens.hover);
    }
    let ink = if on { tokens.accent_text } else { visuals.fg_stroke.color };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, font, ink);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    response.clicked()
}

/// The buttons floating at the picture's foot while the pointer is on or a selection tool is in use: undo and redo,
/// the end of a lasso's outline (finish or cancel it) and, with the pointer, its right click and the precise mode.
///
/// The right click is a switch for the menu it opens: pressed while a menu is open it only closes that menu. The
/// press may close the menu before the button sees its click (a press outside a menu closes it), so whether one was
/// open is taken from the frame before the press.
fn canvas_bar(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let canvas = app.last_canvas_rect;
    let mouse = app.virtual_mouse.is_on();
    let selecting = matches!(
        app.ui.tool,
        Tool::RectMarquee
            | Tool::EllipseMarquee
            | Tool::SingleRowMarquee
            | Tool::SingleColumnMarquee
            | Tool::Lasso
            | Tool::PolygonLasso
            | Tool::MagneticLasso
            | Tool::MagicWand
            | Tool::ObjectSelection
            | Tool::QuickSelection
    );
    if !(mouse || selecting) || !canvas.is_positive() || docked(app) || app.home_screen_up() || app.session.active().is_none() {
        return;
    }
    let outline = outline_open(app);
    let (can_undo, can_redo) = can_step(app);
    let precise = app.virtual_mouse.precise_on();
    let state = egui::Id::unique("photocraft-phone-mouse-bar-menu");
    let open_now = egui::Popup::is_any_open(ctx);
    let (open_before, mut open_at_press): (bool, bool) = ctx.data(|d| d.get_temp(state)).unwrap_or_default();
    if ctx.input(|i| i.pointer.primary_pressed() && i.multi_touch().is_none()) {
        open_at_press = open_before || open_now;
    }
    let (mut back, mut again, mut right, mut fine) = (false, false, false, false);
    let mut key = None;
    // In the windows' own order, so that the panels put anywhere pass over it rather than under it.
    egui::Area::new(egui::Id::unique("photocraft-phone-mouse-bar"))
        .order(egui::Order::Middle)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(canvas.right_bottom() - egui::vec2(10.0, 12.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    back = bar_button(ui, "undo-2", FINGER, false, can_undo, t("Undo"));
                    again = bar_button(ui, "redo-2", FINGER, false, can_redo, t("Redo"));
                    if outline {
                        if bar_button(ui, "check", FINGER, false, true, t("Finish Outline")) {
                            key = Some(egui::Key::Enter);
                        }
                        if bar_button(ui, "x", FINGER, false, true, t("Cancel Outline")) {
                            key = Some(egui::Key::Escape);
                        }
                    }
                    if mouse {
                        right = right_click_button(ui);
                        fine = bar_button(ui, "scan", FINGER, precise, true, t("Precise Pointer"));
                    }
                });
            });
        });
    if back && can_undo {
        undo(app);
    }
    if again && can_redo {
        redo(app);
    }
    if let Some(key) = key {
        let finish = key == egui::Key::Enter;
        if app.canvas_tools.selection.holds_strokes() {
            if finish {
                crate::canvas::tools::selection::finish_strokes(app);
            } else {
                app.canvas_tools.selection.drop_strokes();
            }
        } else {
            app.canvas_tools.selection.forget_points();
            app.ui.phone.keys.push(key);
        }
        ctx.request_repaint();
    }
    if right {
        if open_at_press || egui::Popup::is_any_open(ctx) {
            egui::Popup::close_all(ctx);
        } else {
            app.virtual_mouse.right_click();
        }
        open_at_press = false;
    }
    if !app.ui.phone.keys.is_empty() || right {
        ctx.request_repaint();
    }
    // Read before the write: egui's context is locked inside `data_mut`, and asking it anything there hangs.
    let open_after = egui::Popup::is_any_open(ctx);
    ctx.data_mut(|d| d.insert_temp(state, (open_after, open_at_press)));
    if fine {
        app.virtual_mouse.toggle_precise();
    }
}

/// The right click's button: a mouse with its right button filled, which says what it is without a word.
fn right_click_button(ui: &mut egui::Ui) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(FINGER), egui::Sense::click());
    let tokens = crate::theme::Tokens::get(ui.ctx());
    if response.hovered() {
        ui.painter().rect_filled(rect.shrink(2.0), tokens.radius, tokens.hover);
    }
    let ink = ui.visuals().text_color();
    let body = egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 26.0));
    let half = egui::Rect::from_min_max(egui::pos2(body.center().x, body.top()), egui::pos2(body.right(), body.top() + 11.0));
    ui.painter().rect_filled(half, egui::CornerRadius { nw: 0, ne: 9, sw: 0, se: 0 }, tokens.accent);
    let line = egui::Stroke::new(1.5, ink);
    ui.painter().rect_stroke(body, 9.0, line, egui::StrokeKind::Middle);
    ui.painter().hline(body.x_range(), body.top() + 11.0, line);
    ui.painter().vline(body.center().x, body.top()..=body.top() + 11.0, line);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t("Right Click")));
    response.clicked()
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
    if !docked(app) && app.framework.dialogs.stack().is_empty() {
        strip_scroll_track(ui, &mut st, strip);
    }
    let mut pick = None;
    let mut taken = None;
    let mut hold = None;
    // A square held down opens its variants, timed here: egui's own long press gives up on a thumb that drifts.
    let held_id = egui::Id::unique("phone-strip-held");
    let mut held: Option<SlotId> = ui.ctx().data(|d| d.get_temp(held_id));
    let now = ui.input(|i| i.time);
    // When the press the strip is following began, by the strip's own clock.
    let since_id = egui::Id::unique("phone-strip-pressed-since");
    let pressed_since = (st.pressed && !st.dragging).then(|| {
        let since = ui.ctx().data(|d| d.get_temp::<f64>(since_id)).unwrap_or(now);
        ui.ctx().data_mut(|d| d.insert_temp(since_id, since));
        since
    });
    if !st.pressed {
        ui.ctx().data_mut(|d| d.remove::<f64>(since_id));
    }
    let down = st.pressed;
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
        let tool = tools.iter().copied().find(|tool| *tool == current).or_else(|| remembered.get(*slot).copied()).or_else(|| tools.first().copied());
        let Some(tool) = tool else { continue };
        let label = tool_label(tool);
        let in_use = tool == current;
        let response = bar_button_response(&mut row, crate::icons::tool_icon_name(tool), FINGER, in_use, true, &label);
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, in_use, &label));
        // The tool in use is outlined in the accent as well: the fill alone is too faint to find at a glance.
        if in_use {
            let accent = crate::theme::Tokens::get(row.ctx()).accent;
            row.painter().rect_stroke(response.rect.shrink(3.0), 6.0, egui::Stroke::new(2.0, accent), egui::StrokeKind::Inside);
        }
        // A corner mark says the square holds other tools.
        if tools.len() > 1 {
            let corner = response.rect.right_bottom() - egui::vec2(5.0, 5.0);
            let ink = crate::theme::Tokens::get(row.ctx()).text_faint;
            row.painter().add(egui::Shape::convex_polygon(vec![corner, corner - egui::vec2(6.0, 0.0), corner - egui::vec2(0.0, 6.0)], ink, egui::Stroke::NONE));
        }
        // A drag is no tap: once the press is the strip's, the square under it does not act.
        if st.dragging {
            continue;
        }
        if tools.len() > 1
            && held.is_none()
            && let Some(since) = pressed_since
            && st.origin.is_some_and(|origin| response.rect.contains(origin) && strip.contains(origin))
        {
            let left = STRIP_HOLD_SECS - (now - since);
            if left <= 0.0 {
                held = Some(*slot);
                // Not through `pick`: a pick from the list is what puts the list away.
                taken = Some(tool);
                hold = Some(Some(Flyout { at: response.rect, tools: tools.clone() }));
            } else {
                row.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        }
        // The release that ends a hold is not a tap as well.
        if response.clicked() && held != Some(*slot) {
            // Pressing the tool in use brings its slot's other tools up over the square (§6.22), and a press on one
            // of them picks it — this is how the variants of the lasso and the rest are reached. Pressing it again
            // puts them away. A tap on another square still switches tools.
            if tool == current && tools.len() > 1 {
                let showing = flyout_tools(row.ctx()).is_some_and(|open| open.tools == *tools);
                hold = Some((!showing).then(|| Flyout { at: response.rect, tools: tools.clone() }));
            } else {
                pick = Some(tool);
            }
        }
        // A slot of several tools offers the others on a hold, as the desktop rail's flyout does.
        if response.long_touched() && tools.len() > 1 && held != Some(*slot) {
            hold = Some(Some(Flyout { at: response.rect, tools: tools.clone() }));
        }
        let _ = group_end;
    }
    ui.ctx().data_mut(|d| {
        if let Some(slot) = held.filter(|_| down) {
            d.insert_temp(held_id, slot);
        } else {
            d.remove::<SlotId>(held_id);
        }
    });
    // How far the row can travel: what the squares take, less the width the strip shows. Counted rather than measured
    // from the row's `min_rect`, so the travel does not depend on how egui accounts for a clipped child.
    let wire = 3.0 + 1.0 + 3.0;
    let content = squares.len() as f32 * FINGER + squares.iter().filter(|square| square.2).count() as f32 * wire;
    st.max = (content - strip.width()).max(0.0);
    st.offset = st.offset.clamp(0.0, st.max);
    ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
    // While a finger moves the strip, the platform's synchronous log write waits (see `app::diagnostic_log`).
    crate::strip_scroll::set_dragging(ui.ctx(), st.dragging);
    // The variants stay up from pass to pass until one is picked: a tap opens them for good, not for its own frame.
    if let Some(change) = hold {
        set_flyout(ui.ctx(), change);
    }
    if st.dragging {
        set_flyout(ui.ctx(), None);
    }
    if docked(app) || !app.framework.dialogs.stack().is_empty() {
        set_flyout(ui.ctx(), None);
    }
    app.ui.phone.flyout = flyout_tools(ui.ctx()).map(|open| strip_flyout(app, ui.ctx(), &open, &mut pick));
    if let Some(tool) = pick.or(taken) {
        crate::tool_memory::select(app, tool);
    }
}

/// The variants on show: the square they came from and the slot's tools.
#[derive(Clone)]
struct Flyout {
    at: egui::Rect,
    tools: Vec<Tool>,
}

fn flyout_id() -> egui::Id {
    egui::Id::unique("phone-strip-flyout")
}

fn flyout_tools(ctx: &egui::Context) -> Option<Flyout> {
    ctx.data(|d| d.get_temp::<Flyout>(flyout_id()))
}

fn set_flyout(ctx: &egui::Context, open: Option<Flyout>) {
    ctx.data_mut(|d| {
        if let Some(open) = open {
            d.insert_temp(flyout_id(), open);
        } else {
            d.remove::<Flyout>(flyout_id());
        }
    });
}

/// A slot's other tools, over the square that holds it: the flyout the desktop rail opens, drawn for a finger, each
/// row the tool's icon and name with the one in use lit. It stays until a tool is picked or the screen is pressed
/// elsewhere.
fn strip_flyout(app: &PhotocraftApp, ctx: &egui::Context, open: &Flyout, picked: &mut Option<Tool>) -> egui::Rect {
    let room = ctx.content_rect();
    let row_w = 220.0_f32.min((room.width() - 24.0).max(160.0));
    let left = open.at.left().clamp(room.left() + 4.0, (room.right() - row_w - 20.0).max(room.left() + 4.0));
    let shown = egui::Area::new(flyout_id().with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(left, open.at.top() - 6.0))
        .pivot(egui::Align2::LEFT_BOTTOM)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // A long slot on a short screen scrolls rather than running off it.
                egui::ScrollArea::vertical().max_height((open.at.top() - room.top() - 30.0).max(FINGER * 2.0)).show(ui, |ui| {
                    for tool in &open.tools {
                        if flyout_row(ui, row_w, *tool, *tool == app.ui.tool) {
                            *picked = Some(*tool);
                        }
                    }
                });
            });
        });
    // A press away from the square that opened it **and its flyout** puts the flyout away. A stray second finger is
    // no press "away": hands land two and three fingers at once, and a resting thumb must not close it (§6.23).
    let popup = shown.response.rect;
    let elsewhere = ctx.input(|i| i.pointer.primary_pressed() && i.multi_touch().is_none())
        && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| !open.at.expand(4.0).contains(p) && !popup.contains(p));
    if picked.is_some() {
        crate::diag_line(|| "ui: the tool flyout picked a tool over the strip".to_owned());
    } else if elsewhere || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        crate::diag_line(|| "ui: the tool flyout closed on a press away".to_owned());
    }
    if picked.is_some() || elsewhere || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        set_flyout(ctx, None);
    }
    popup
}

/// One row of the flyout: whether it was tapped.
fn flyout_row(ui: &mut egui::Ui, width: f32, tool: Tool, on: bool) -> bool {
    let tokens = crate::theme::Tokens::get(ui.ctx());
    let label = tool_label(tool);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, FINGER), egui::Sense::click());
    if on {
        ui.painter().rect_filled(rect.shrink(2.0), tokens.radius, tokens.accent_soft);
    } else if response.hovered() {
        ui.painter().rect_filled(rect.shrink(2.0), tokens.radius, tokens.hover);
    }
    let ink = if on { tokens.accent_text } else { ui.visuals().text_color() };
    let mark = egui::Rect::from_center_size(egui::pos2(rect.left() + FINGER / 2.0, rect.center().y), egui::Vec2::splat(FINGER / 2.0));
    crate::icons::paint(ui, mark, crate::icons::tool_icon_name(tool), ink);
    ui.painter().text(egui::pos2(rect.left() + FINGER + 4.0, rect.center().y), egui::Align2::LEFT_CENTER, &label, egui::FontId::proportional(14.0), ink);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &label));
    response.clicked()
}

/// A tool's name, for its square and its flyout row: the label its command carries (`ToolCommand`'s
/// `#[command(label = ..)]`), in the phone's language, so the strip and the menus name a tool the same way. The tool
/// commands are the interface's own, not the engine's, so they are read from their own set.
fn tool_label(tool: Tool) -> String {
    static LABELS: std::sync::OnceLock<std::collections::HashMap<String, String>> = std::sync::OnceLock::new();
    let labels =
        LABELS.get_or_init(|| ToolCommand::defs().unwrap_or_default().into_iter().map(|def| (def.command.id.to_string(), def.label.to_string())).collect());
    let id = command_of(tool).id();
    t(labels.get(id).map_or(id, String::as_str)).to_owned()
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

/// How long a square is held before its variants come up.
const STRIP_HOLD_SECS: f64 = 0.4;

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

/// The share of its room the drawer opens at before a finger has left it anywhere else.
const DRAWER_USUAL: f32 = 0.8;
/// Dragged lower than this share, the drawer closes.
const DRAWER_CLOSE: f32 = 0.36;
/// The drawer's head: the grab handle and the title row, the part a finger drags it by.
const DRAWER_HEAD: f32 = 60.0;

/// The room the panels drawer stands in: the room the shell drew in, the picture's own room, and the screen, cut to
/// the screen's own edges.
///
/// Cut to the screen because the `ui` a pass is handed is the frame's, and a frame's room can hang past the glass — a
/// report had the drawer's sheet at `8,408 391x466` on a 407x836 screen, 38 pt of its foot below it, which is the last
/// rows of every panel drawn where nothing can tap them (§6.42). A bottom sheet stands on the screen's foot whatever
/// room the pass was given; and its head starts at the picture's, so the bands above it keep theirs.
fn drawer_room(window: egui::Rect, picture: Option<egui::Rect>, screen: egui::Rect, keys_on: bool) -> egui::Rect {
    let window = {
        let cut = window.intersect(screen);
        if cut.is_positive() { cut } else { screen }
    };
    let picture = picture.unwrap_or(window).intersect(window);
    let top = if picture.is_positive() { picture.top() } else { window.top() };
    let foot = if keys_on { picture.bottom() } else { window.bottom() };
    egui::Rect::from_min_max(egui::pos2(window.left(), top), egui::pos2(window.right(), foot))
}

/// The dock sheet: a drawer that slides up from the foot of the screen over the bars, as a phone's bottom sheet does.
/// Its head is dragged to make it taller or shorter and, pulled low, to close it; a tap on the picture above closes it
/// too. In it, the group icons, the chosen group's panel tabs, and the one chosen panel over all the height that is
/// left. The panel is drawn by the dock's own body for it, so the sheet and the desktop column never drift apart. A
/// group's panels are never stacked: several filling panels would share the height and crush one another.
fn dock_sheet(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let chosen = app.ui.phone.group.min(SHEET_GROUPS.len() - 1);
    let (_, icon, name) = SHEET_GROUPS[chosen];
    // A phone held sideways has width to spare and no height: the tabs stand in columns beside the panel there.
    let sideways = side_sheet(ctx.content_rect().size());
    // The group a press of this pass picks; the sheet shows the group it kept until then.
    let mut picked_group = chosen;
    let mut picked_sub = app.ui.phone.sub_panels[chosen].min(SHEET_GROUPS[chosen].0.len() - 1);
    let mut close = false;

    // Under the top bar, down to the window's foot, over the options row and the strip; with the keys up it stands
    // on the picture's room, above them.
    //
    // The room is cut to the **screen**, not taken from the `ui` this runs in. A pass is handed the frame's own ui,
    // and one report had the drawer's sheet at `8,408 391x466` on a 407x836 screen: the sheet's foot stood 38 pt
    // below the glass, so the last rows of every panel — the Layers row's menu button among them — were drawn where
    // nothing can tap them, and the drawer "opened 392 past the bottom" (§6.42). A bottom sheet stands on the screen's
    // own foot whatever room the pass was given.
    let room = drawer_room(ui.max_rect(), body_rect(&ctx), screen_rect(&ctx), app.virtual_input.keyboard_on());
    let most = room.height().max(1.0);

    let share_id = egui::Id::unique("phone-drawer-share");
    let rest = app.ui.phone.sheet_height.unwrap_or(if sideways { 1.0 } else { DRAWER_USUAL });
    let dragged: Option<f32> = ctx.data(|d| d.get_temp(share_id));
    let share = match dragged {
        Some(share) => ctx.animate_value_with_time(share_id, share, 0.0),
        None => ctx.animate_value_with_time(share_id, rest, 0.18),
    }
    .clamp(0.0, 1.0);
    // It slides up as it opens.
    let open = ctx.animate_bool_with_time(drawer_open_id(), true, 0.22);
    let slide = (1.0 - open).powi(3);
    let height = most * share;
    let floating = app.ui.phone.float;
    let sheet = if let Some(at) = floating {
        // A window of its own: smaller than the screen, so there is somewhere to move it and something left around it.
        let width = (room.width() - 24.0).min(if sideways { 440.0 } else { 344.0 }).floor();
        let height = if sideways { most } else { (most * 0.66).max(300.0).min(most) }.floor();
        let size = egui::vec2(width, height);
        let at = egui::pos2(at.x.clamp(room.left(), room.right() - width), at.y.clamp(room.top(), room.bottom() - height)).round();
        egui::Rect::from_min_size(at, size)
    } else {
        egui::Rect::from_min_size(egui::pos2(room.left(), room.bottom() - height + height * slide), egui::vec2(room.width(), height))
    };
    // What the panels take of the screen: with the scrim over the picture while they are the drawer.
    let taken = if floating.is_some() { sheet } else { room };
    let mut float = floating;
    let tokens = crate::theme::Tokens::get(&ctx);

    egui::Area::new(egui::Id::unique("phone-drawer")).order(egui::Order::Middle).fixed_pos(taken.min).constrain(false).show(&ctx, |ui| {
        ui.ctx().move_to_top(ui.layer_id());
        ui.set_clip_rect(room);
        // The area is as large as what it covers: a touch on it is the panels', never the picture's under it.
        ui.expand_to_include_rect(taken);
        if floating.is_none() {
            // A tap on the picture behind puts the drawer away; it is dimmed only when asked.
            let above = egui::Rect::from_min_max(room.min, egui::pos2(room.right(), sheet.top().max(room.top())));
            if app.ui.phone.dim {
                ui.painter().rect_filled(above, 0.0, egui::Color32::from_black_alpha((90.0 * open) as u8));
            }
            if ui.interact(above, ui.id().with("scrim"), egui::Sense::click()).clicked() {
                close = true;
            }
        }
        // Nothing under the drawer takes a press that lands on it.
        ui.interact(sheet, ui.id().with("back"), egui::Sense::click_and_drag());
        let low = if floating.is_some() { 16 } else { 0 };
        let round = egui::CornerRadius { nw: 16, ne: 16, sw: low, se: low };
        ui.painter().rect_filled(sheet, round, tokens.chrome);
        if floating.is_some() {
            ui.painter().rect_stroke(sheet, round, egui::Stroke::new(1.0, tokens.text_faint), egui::StrokeKind::Inside);
        }
        ui.painter().hline(sheet.shrink2(egui::vec2(16.0, 0.0)).x_range(), sheet.top() + 0.5, egui::Stroke::new(1.0, tokens.separator));

        let head = egui::Rect::from_min_size(sheet.min, egui::vec2(sheet.width(), DRAWER_HEAD));
        ctx.data_mut(|d| {
            d.insert_temp(drawer_head_id(), head);
            d.insert_temp(drawer_sheet_id(), sheet);
        });
        let grab = ui.interact(head, ui.id().with("head"), egui::Sense::click_and_drag());
        let pill = egui::Rect::from_center_size(egui::pos2(head.center().x, head.top() + 9.0), egui::vec2(44.0, 5.0));
        ui.painter().rect_filled(pill, 3.0, tokens.text_faint);
        let title_at = egui::pos2(head.left() + 16.0, head.top() + 38.0);
        crate::icons::paint(ui, egui::Rect::from_center_size(title_at + egui::vec2(10.0, 0.0), egui::Vec2::splat(20.0)), icon, ui.visuals().text_color());
        ui.painter().text(title_at + egui::vec2(28.0, 0.0), egui::Align2::LEFT_CENTER, t(name), egui::FontId::proportional(16.0), ui.visuals().text_color());
        let close_at = egui::Rect::from_min_size(egui::pos2(head.right() - FINGER - 8.0, head.top() + 14.0), egui::Vec2::splat(FINGER));
        let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(close_at));
        let cross = bar_button_response(&mut corner, "x", FINGER, false, true, t("Close"));
        cross.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t("Close")));
        if cross.clicked() {
            close = true;
        }
        // The pin takes the panels off the foot, to be put anywhere, and puts them back.
        let pin_at = close_at.translate(egui::vec2(-FINGER - 4.0, 0.0));
        let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(pin_at));
        let pin_label = if floating.is_some() { t("Dock Panel") } else { t("Float Panel") };
        let pin = bar_button_response(&mut corner, "pin", FINGER, floating.is_some(), true, pin_label);
        pin.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, pin_label));
        if pin.clicked() {
            float = match floating {
                Some(_) => None,
                // Sideways it starts at the left, clear of the buttons over the picture's right.
                None => Some(egui::pos2(if sideways { room.left() + 8.0 } else { (room.center().x - 172.0).max(room.left() + 4.0) }, room.top() + 8.0)),
            };
            ctx.request_repaint();
        }
        if floating.is_none() {
            let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(pin_at.translate(egui::vec2(-FINGER - 4.0, 0.0))));
            let label = t("Dim Background");
            let dim = bar_button_response(&mut corner, "contrast", FINGER, app.ui.phone.dim, true, label);
            dim.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, app.ui.phone.dim, label));
            if dim.clicked() {
                app.ui.phone.dim = !app.ui.phone.dim;
                ctx.request_repaint();
            }
        }

        if floating.is_some() {
            if grab.dragged() {
                float = Some(sheet.min + grab.drag_delta());
                ctx.request_repaint();
            }
        } else if grab.dragged() {
            let next = (share - grab.drag_delta().y / most).clamp(0.15, 1.0);
            ctx.data_mut(|d| d.insert_temp(share_id, next));
            ctx.request_repaint();
        } else if let Some(left_at) = dragged {
            ctx.data_mut(|d| d.remove::<f32>(share_id));
            // The drawer stays where the finger left it; only a pull, or a flick, far enough down closes it.
            let speed = ctx.input(|i| i.pointer.velocity().y);
            let aim = left_at - speed * 0.15 / most;
            if aim < DRAWER_CLOSE {
                close = true;
            } else {
                app.ui.phone.sheet_height = Some(left_at.clamp(DRAWER_CLOSE, 1.0));
            }
            ctx.request_repaint();
        } else if grab.clicked() {
            app.ui.phone.sheet_height = Some(if rest < 1.0 { 1.0 } else { DRAWER_USUAL });
        }

        let content = egui::Rect::from_min_max(egui::pos2(sheet.left() + 8.0, head.bottom()), egui::pos2(sheet.right() - 8.0, sheet.bottom() - 6.0));
        ctx.data_mut(|d| d.insert_temp(drawer_content_id(), content));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
        inner.set_clip_rect(content.intersect(room));
        Stack::new().label(t(name).to_owned()).fill().pad(Pad::None).show(&mut inner, |ui, _cx| {
            let members = SHEET_GROUPS[chosen].0;
            let shown_sub = picked_sub;
            // A measuring run goes without the panel: a panel body run twice would claim its rows' places twice (§6.23).
            let shown = members.get(shown_sub).copied().filter(|_| !craft::ui::runtime::measure::active(ui.ctx()));
            let remembered = app.ui.phone.sub_panels;
            let mut group_tabs = |ui: &mut egui::Ui, range: std::ops::Range<usize>| {
                for (at, (_, icon, name)) in SHEET_GROUPS.iter().enumerate().take(range.end).skip(range.start) {
                    if bar_button(ui, icon, FINGER, at == chosen, true, t(name)) {
                        picked_group = at;
                        picked_sub = remembered[at].min(SHEET_GROUPS[at].0.len() - 1);
                    }
                }
            };
            let mut picked_member = None;
            let mut member_tabs = |ui: &mut egui::Ui| {
                for (at, id) in members.iter().enumerate() {
                    let Some(entry) = panels::registry::entry(*id) else { continue };
                    if bar_button(ui, entry.icon, FINGER, shown_sub == at, true, &(entry.label)()) {
                        picked_member = Some(at);
                    }
                }
            };
            let count = SHEET_GROUPS.len();
            if sideways {
                // The groups in two columns, the chosen group's panels in a third, and the panel over the whole height.
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                    for column in 0..2 {
                        ui.vertical(|ui| group_tabs(ui, column * count / 2..(column + 1) * count / 2));
                    }
                    ui.separator();
                    ui.vertical(|ui| member_tabs(ui));
                    ui.separator();
                    if let Some(id) = shown {
                        ui.vertical(|ui| sheet_panel(app, ui, id));
                    }
                });
            } else {
                // Every group and panel stays in sight at a finger's size: the groups on one line where the sheet is
                // wide enough, two where it is not, each line spread evenly across the width it has.
                let width = ui.available_width();
                let gap = |buttons: usize| ((width - buttons as f32 * FINGER) / (buttons.max(2) - 1) as f32).max(0.0).floor();
                let per_line = if width >= count as f32 * FINGER { count } else { count.div_ceil(2) };
                for line in 0..count.div_ceil(per_line) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap(per_line);
                        group_tabs(ui, line * per_line..(line + 1) * per_line);
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    // A group of fewer panels keeps the groups' spacing rather than spreading to the edges.
                    ui.spacing_mut().item_spacing.x = gap(members.len().max(per_line));
                    member_tabs(ui);
                });
                ui.separator();
                if let Some(id) = shown {
                    sheet_panel(app, ui, id);
                }
            }
            if let Some(at) = picked_member {
                picked_sub = at;
            }
        });
    });
    // Back, or Escape, closes it when nothing in it has the key's use.
    if app.framework.dialogs.stack().is_empty() && !egui::Popup::is_any_open(&ctx) && !ctx.text_edit_focused() && !outline_open(app) {
        close |= ctx.input(|i| i.key_pressed(egui::Key::Escape));
    }
    app.ui.phone.float = float;
    app.ui.phone.group = picked_group;
    app.ui.phone.sub_panels[picked_group] = picked_sub;
    if close {
        app.ui.phone.sheet = Sheet::Closed;
        // Pulled shut, it opens at its usual height again.
        if app.ui.phone.sheet_height.is_some_and(|share| share < DRAWER_USUAL) {
            app.ui.phone.sheet_height = None;
        }
        ctx.data_mut(|d| d.remove::<f32>(share_id));
    }
}

fn drawer_open_id() -> egui::Id {
    egui::Id::unique("phone-drawer-open")
}

fn drawer_content_id() -> egui::Id {
    egui::Id::unique("phone-drawer-content")
}

fn drawer_head_id() -> egui::Id {
    egui::Id::unique("phone-drawer-head")
}

/// Where the drawer's head was last drawn: what a finger drags it by.
pub fn drawer_head_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(drawer_head_id()))
}

/// Where the drawer's own sheet was last drawn, head and panel together: what it covers of the screen.
pub fn drawer_sheet_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(drawer_sheet_id()))
}

fn sheet_panel_rect_id() -> egui::Id {
    egui::Id::unique("phone-sheet-panel-rect")
}

/// The room the sheet's panel was last drawn in: the layout tests measure the panel's controls against it.
pub fn sheet_panel_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(sheet_panel_rect_id()))
}

/// The sheet's one panel, over exactly the room that is left, with no scroll around it: each body scrolls itself, and
/// its lists (layers, channels, history, presets) have no height at all inside a second scroll region.
fn sheet_panel(app: &mut PhotocraftApp, ui: &mut egui::Ui, id: &str) {
    let room = ui.available_rect_before_wrap();
    ui.ctx().data_mut(|d| d.insert_temp(sheet_panel_rect_id(), room));
    let words = sheet_words(ui.ctx());
    Stack::new().fill().pad(Pad::None).show(ui, |ui, _| {
        craft::ui::runtime::env::with_env(
            ui,
            |overrides| {
                overrides.size = Some(craft::theme::ControlSize::Sm);
                overrides.words = Some(WordsOverride::Replace(Arc::clone(&words)));
            },
            |ui| {
                if id != "layers" {
                    app.phone_thumb_tap = None;
                    panels::region_versions::show_panel(app, ui, id);
                    return;
                }
                // Layers has the right click a finger has no button for at the start of its footer, whose own buttons
                // stand at the end (§6.34).
                let room = ui.available_rect_before_wrap();
                ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| panels::region_versions::show_panel(app, ui, id));
                let foot = egui::Rect::from_min_max(egui::pos2(room.left() + 4.0, room.bottom() - LAYER_MENU_ROW), egui::pos2(room.left() + 4.0 + FINGER, room.bottom()));
                ui.scope_builder(egui::UiBuilder::new().max_rect(foot), |ui| crate::phone_extra::layer_menu_button(app, ui));
            },
        );
    });
}

/// The height of the Layers panel's footer, where its menu button stands. A finger tall; the phone layout check's
/// alignment assertion is not binding for now (the check itself may be broken).
const LAYER_MENU_ROW: f32 = FINGER;

/// The words of a panel in the sheet, in the interface language, with the ones too long for a phone's row cut down:
/// a preset footer's count is its number alone, and the Layer Comps' switch columns, which their icons name, go
/// without headings.
fn sheet_words(ctx: &egui::Context) -> Arc<Words> {
    let code = crate::i18n::current().code();
    let id = egui::Id::unique(("photocraft-phone-sheet-words", code));
    if let Some(words) = ctx.data(|d| d.get_temp::<Arc<Words>>(id)) {
        return words;
    }
    let i18n = crate::i18n::framework_i18n();
    let lang = i18n.from_code(code);
    let base = lang.map_or_else(Words::english, |lang| Words::from_i18n(Arc::clone(i18n), lang));
    // A blank heading is a space: an empty text reads as the English word.
    let rows = [
        ("layerComps.apply", "Apply"),
        ("layerComps.visibility", "Visibility"),
        ("layerComps.position", "Position"),
        ("layerComps.appearance", "Appearance (Layer Style)"),
    ]
    .into_iter()
    .fold(WordRows::new(), |rows, (key, english)| rows.row(Word::keyed(key, english), " "));
    let words = Arc::new(base.overlay(&rows).with_plural(move |key, n, one, other| {
        if key == "presetFooter.count" {
            return Some(n.to_string());
        }
        lang.map(|lang| i18n.trn(lang, n, one, other))
    }));
    ctx.data_mut(|d| d.insert_temp(id, Arc::clone(&words)));
    words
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
    // The first page is the drawer's pattern at the menus' level: a tab for each menu across the top, and the chosen
    // menu's rows under the tabs. It used to be a list of the titles themselves — one row per menu, then a second page
    // — which on a phone was a sheet of five rows and two pages of scrolling for a menu that fits as one tab row and
    // its rows (§6.42). The tabs are the bar's own order, so a menu is where the desktop's bar puts it.
    let tab = app.ui.phone.menu_tab.min(titles.as_ref().map_or(0, |titles| titles.len().saturating_sub(1)));
    let mut level: Option<Vec<Node>> = Some(if path.is_empty() {
        titles
            .as_ref()
            .and_then(|titles| titles.get(tab))
            .map(|title| nodes_at(&bar, std::slice::from_ref(title)).into_iter().cloned().collect())
            .unwrap_or_default()
    } else {
        nodes_at(&bar, &path).into_iter().cloned().collect()
    });
    // The sheet's own last menu stands in for Help where a bar has none: the diagnostics stay in reach everywhere.
    let at_help = titles.as_ref().is_some_and(|titles| titles.get(tab).is_some_and(|title| title == "Help") || tab + 1 == titles.len());
    let ask = Rc::new(RefCell::new(MenuAsk::default()));
    // The sheet's open state is the app's, not a slot of the dialog's own: a dialog with no binding keeps its state
    // where its opener left it, and the sheet's opener is the bar's Menu button whose press this pass has already
    // spent. Closed by Back or by a press outside, it read itself open again the next pass — a menu that would not
    // reopen and one that stayed up after Back.
    let mut open = app.ui.phone.sheet == Sheet::Menu;
    // The menu is a sheet over the picture's room, not a small centred dialog. `placed` gives the host both the
    // position and the size before the body measures, and the room is the one the sheet's own ui was given
    // (`sheet_room`): the same rect, a little inside the screen, so a menu row can never reach past an edge.
    let room = ui.max_rect();
    // The body scrolls only when it genuinely does not fit. Taken as the room less 160 pt — the sheet's title, footer
    // and padding counted a second time, since the dialog takes those out of the room itself — the cap bit into a menu
    // that fits, and the Debug row, which is how a phone turns the diagnostic log on, went below the fold where
    // nothing could tap it (§6.35).
    let menu_max_h = (room.height() - 24.0).max(180.0);
    let out = Dialog::new(title)
        .opened(Bind::bound(&mut open))
        // Placed at the room, and held to exactly its size: without the limits the sheet followed its content and
        // changed width by a point or two as the rows' scrollbar came and went (§6.44, §6.47).
        .overlay(|overlay| {
            overlay
                .placed(room)
                .size_limits(SizeLimits::new(room.size(), room.size()))
                .movable(false)
                .resizable(false)
        })
        .button_place(ButtonPlace::Foot)
        .buttons([FooterButton::new(if path.is_empty() { t("Close") } else { t("Back") }.to_owned(), DialogRole::Cancel)])
        .show(ui, {
            let ask = Rc::clone(&ask);
            move |ui, _cx| {
                let mut ask = ask.borrow_mut();
                // The body runs twice in a pass — once to measure, once to draw — so the rows are read by reference
                // from the list the pass owns: `take()` would leave the drawing run with nothing to draw, and the
                // sheet would show only the rows that are not in the list (its foot's).
                let (no_titles, no_nodes) = (Vec::new(), Vec::new());
                if path.is_empty() {
                    // The menu titles as tabs, a finger's own size and wrapped to the sheet's width: every menu stays
                    // in reach on one row or two. **Above the scroll view, not in it**: the tabs stay put while the rows
                    // of the chosen menu scroll under them, as a page's header does. In the screenshot of §6.45 the tab
                    // row is half way out of its own view, with five hundred points of File's rows under it.
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                        for (at, title) in titles.as_deref().unwrap_or(&no_titles).iter().enumerate() {
                            // English text is the fallback: the layout above already translated what it could.
                            if tab_button(ui, t(title), at == tab) {
                                ask.tab = Some(at);
                            }
                        }
                    });
                    ui.separator();
                }
                // The rows take what the tabs left, read off the body's own rect — not the sheet's room, whose bottom is
                // the footer's, and not `available_height`, which this dialog does not bound. Sized by either, the view
                // hung below the sheet's clip and the last rows could not be scrolled into reach (§6.46).
                let rows_max_h = menu_max_h.min((ui.max_rect().bottom() - ui.cursor().min.y - 8.0).max(160.0));
                egui::ScrollArea::vertical().id_salt("photocraft-phone-menu-scroll").max_height(rows_max_h).show(ui, |ui| {
                // The rows of the chosen menu, and a submenu's Back row, are what scrolls; the tabs over them are not.
                if !path.is_empty()
                    && IconButton::new(IconId::new("chevron_left")).label(t("Back").to_owned()).show(ui).clicked()
                {
                    ask.go = Some(path[..path.len() - 1].to_vec());
                }
                {
                    for node in level.as_deref().unwrap_or(&no_nodes) {
                        match node {
                            Node::Item(item) => {
                                let checked = item.kind != ItemKind::Plain && item.kind.checked() == Some(true);
                                let label = t(&item.label).to_owned();
                                // No keyboard chord on a phone's row: a chord is a key combination this screen has
                                // no keys for, and its text — a second column at the row's far end — is what made the
                                // sheet wider than the room it stands in and pushed its Close button off the edge.
                                let shown = Button::new(label).enabled(item.enabled).selected(checked).sizing(Sizing::FillWidth).show(ui);
                                if shown.clicked() {
                                    ask.picked = Some((item.command.id.clone(), item.command.params.clone()));
                                }
                            }
                            Node::Submenu { label, enabled, .. } => {
                                let shown = t(label).to_owned();
                                if Button::new(shown).enabled(*enabled).sizing(Sizing::FillWidth).show(ui).clicked() {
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
                // The diagnostic log's switch and a way to put the log in its file now, after the **Help menu's own rows**
                // (§6.45), the bar's last menu where it has no Help. They scroll with those rows rather than standing
                // over them: a foot over the rows was what a finger took for the end of the list, so the last commands of
                // a menu could not be scrolled into reach (§6.46).
                if path.is_empty() && at_help {
                    let on = photocraft_doc::diag::enabled();
                    ui.separator();
                    if Button::new(diagnostic_row(on)).selected(on).sizing(Sizing::FillWidth).show(ui).clicked() {
                        ask.debug = Some(!on);
                    }
                    if Button::new(t("Save Diagnostic Log").to_owned()).enabled(on).sizing(Sizing::FillWidth).show(ui).clicked() {
                        ask.save_log = true;
                    }
                }
                });
            }
        });
    let (go, tab, picked, debug, save_log) = {
        let ask = ask.borrow();
        (ask.go.clone(), ask.tab, ask.picked.clone(), ask.debug, ask.save_log)
    };
    if let Some(tab) = tab {
        app.ui.phone.menu_tab = tab;
    }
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
        let picked = id.clone();
        crate::diag_line(move || format!("ui: menu item {picked} tapped"));
        menu_run(app, ui.ctx(), &id, params);
    } else if out.output.closed.is_some() {
        if !app.ui.phone.menu_path.is_empty() {
            app.ui.phone.menu_path.pop();
        } else {
            app.ui.phone.sheet = Sheet::Closed;
            app.ui.phone.menu_path.clear();
        }
    }
}

/// The Debug row's text: whether the log is on, and where it goes. The log starts on (§6.14), so the row says the log
/// is being kept rather than offering to start it — a file a report can arrive with is the point of the whole thing.
pub(crate) fn diagnostic_row(on: bool) -> String {
    if on { format!("{} — {}", t("Debug"), t("saving the log in Download/PhotoDroid/log")) } else { format!("{} — {}", t("Debug"), t("off")) }
}

/// What a pass of the menu sheet's body asked for: a page deeper (or shallower), or the command a row runs.
#[derive(Default)]
struct MenuAsk {
    go: Option<Vec<String>>,
    /// A press on one of the first page's tabs.
    tab: Option<usize>,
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

/// Run a menu's command as the desktop's menu bar does: the interface's own commands (Open, Export, the dialogs) are
/// answered by `menus::invoke`, and the engine's registry alone does not know them.
fn menu_run(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str, params: Value) {
    if let Err(reason) = crate::menus::invoke(app, ctx, id, params) {
        app.ui.status = reason;
        app.ui.status_error = true;
    }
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

#[cfg(test)]
mod room_tests {
    use super::drawer_room;

    /// The drawer stands on the **screen's** foot, not on the foot of whatever room the pass was handed. One report
    /// from a phone had its sheet at `8,408 391x466` on a 407x836 screen: 38 pt of it — the last rows of every panel —
    /// below the glass, and the line that named it said "392 past the bottom" while it opened (§6.42).
    #[test]
    fn the_drawers_room_is_the_screens_whatever_room_the_pass_was_given() {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(407.0, 836.0));
        // The report's own numbers: the shell's room ran 38 pt past the foot and 8 pt in from each side.
        let window = egui::Rect::from_min_max(egui::pos2(8.0, 8.0), egui::pos2(399.0, 874.0));
        let picture = egui::Rect::from_min_max(egui::pos2(0.0, 91.0), egui::pos2(407.0, 779.0));
        let room = drawer_room(window, Some(picture), screen, false);
        assert_eq!(room.bottom(), screen.bottom(), "the drawer's foot is the screen's foot: {room:?}");
        assert_eq!(room.top(), picture.top(), "and its head starts at the picture's top: {room:?}");
        assert!(screen.contains_rect(room), "{room:?} stands on {screen:?}");
        // The keys up: it stands on the picture's foot, above them, and still inside the screen.
        let room = drawer_room(window, Some(picture), screen, true);
        assert_eq!(room.bottom(), picture.bottom(), "with the keys up the drawer stands on the picture: {room:?}");
        assert!(screen.contains_rect(room), "{room:?} stands on {screen:?}");
        // A shell room wholly inside the screen keeps its own edges: the cut takes only what hangs past them.
        let inside = egui::Rect::from_min_max(egui::pos2(12.0, 12.0), egui::pos2(395.0, 828.0));
        let room = drawer_room(inside, Some(picture), screen, false);
        assert_eq!((room.left(), room.right(), room.bottom()), (12.0, 395.0, 828.0), "{room:?}");
        // And a room that is not a room at all falls back to the screen rather than to nothing.
        let room = drawer_room(egui::Rect::NOTHING, None, screen, false);
        assert!(screen.contains_rect(room), "{room:?} stands on {screen:?}");
    }
}
