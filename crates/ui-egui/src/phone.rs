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
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::{ButtonPlace, Dialog};
use craft::ui::layout_components::Row;
use craft::ui::rails::ToolRail;
use craft::ui::runtime::env::{Label, SlotKey, WindowKey};
use craft::ui::sections::{DialogRole, FooterButton, Panel};
use craft::ui::shell::{AppShell, OptionsBarPlace, Slot, SlotSize, Title, TitleBar};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

use crate::i18n::t;
use crate::state::Tool;
use crate::{PhotocraftApp, panels};

/// A window whose shorter side is under this many points gets the phone layout.
pub const PHONE_MAX_SIDE: f32 = 600.0;
/// The key of the tool strip's slot.
const TOOL_STRIP_SLOT: SlotKey = "phone-tools";
/// The key of the virtual keyboard's slot, at the foot of the screen under the strip.
const KEYS_SLOT: SlotKey = "phone-keys";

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
}

/// The dock groups the sheet offers, in order: the panels, the group's icon and its name. They are the panels the dock
/// registers, in the order a phone wants them: the two an edit uses most first.
const SHEET_GROUPS: [(&[&str], &str, &str); 7] = [
    (&["layers", "channels", "paths"], "layers", "Layers"),
    (&["history", "actions", "layerComps"], "clock", "History"),
    (&["color", "swatches", "gradients", "patterns"], "palette", "Color & Swatches"),
    (&["properties", "adjustments"], "sliders-horizontal", "Properties"),
    (&["navigator", "histogram", "info"], "navigation", "Navigator"),
    (&["character", "paragraph"], "type", "Type"),
    (&["brushes"], "brush", "Brushes"),
];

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
        .options_place(Bind::given(OptionsBarPlace::new(true, false, None)))
        .title_bar(|app| Some(panels::region_versions::title_bar(app)), |ui, _cx, app| {
            asked = top_bar(app, ui, sheet);
        })
        .options_bar(!home, |app| Some(panels::region_versions::options_bar(app)), |ui, _cx, app| {
            panels::options_bar(app, ui);
        })
        .bottom(Slot::new(TOOL_STRIP_SLOT).size(SlotSize::OptionsBar).visible(!home), |_| None, |ui, _cx, app| {
            tool_strip(app, ui);
        })
        // The keyboard sits at the foot of the screen, under the strip: it is the last band before the picture. A
        // dialog over the screen dims it, so the keys are drawn again above the dimming, where they can still be read
        // and pressed.
        .bottom(Slot::new(KEYS_SLOT).size(SlotSize::Content).visible(keys_on), |_| None, |ui, _cx, app| {
            let covered = !app.framework.dialogs.stack().is_empty();
            crate::virtual_input::panel(app, ui, covered);
        })
        .body(|ui, cx, app| {
            // The body runs every pass; the dock's columns and the document area replay while their versions hold.
            crate::canvas::document_area::each_pass(app, ui.ctx());
            if home {
                crate::canvas::document_area(app, ui);
            } else {
                // Shift+Tab hides the panels and keeps the tools, as on the desktop.
                let panels_hidden = cx.shell().is_some_and(|shell| shell.panels_hidden());
                crate::panels::panel_docking::show(app, ui, panels_hidden);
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
    // The sheets are over the picture.
    match app.ui.phone.sheet {
        Sheet::Menu if !home => menu_sheet(app, ui),
        Sheet::Panels if !home => dock_sheet(app, ui),
        _ => {}
    }
}

/// The top bar: the menus, phone settings, undo and redo, then the panels sheet's toggle — the controls the old
/// layout's bar held that this layout can drive, in the order `mobile.rs`'s `top_bar` put them. `TitleBar` keeps them
/// on one line. The mouse, magnifier and keyboard toggles join them with the modules they switch (see the note above).
fn top_bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, sheet: Sheet) -> TopBar {
    let mut asked = TopBar::default();
    let (can_undo, can_redo) = (crate::menus::is_enabled(app, "edit.undo"), crate::menus::is_enabled(app, "edit.redo"));
    let (mouse_on, lens_on, keys_on) = (app.virtual_mouse.is_on(), app.virtual_mouse.magnifier_on(), app.virtual_input.keyboard_on());
    let mut menus = false;
    let mut settings = false;
    let mut donate = false;
    let mut undo = false;
    let mut redo = false;
    let mut mouse = false;
    let mut lens = false;
    let mut keys = false;
    let mut panels = false;
    let out = TitleBar::new().show_titled(
        ui,
        Title::new(String::new()),
        |ui, _cx| {
            // The old bar's order: menus, settings, the donation button, undo, redo, then the four toggles.
            menus = toggle_button(ui, "menu", sheet == Sheet::Menu, t("Menus"));
            settings = toggle_button(ui, "settings", false, t("Phone settings"));
            donate = crate::donate_button::button(ui).clicked();
            undo = command_button(ui, "undo-2", can_undo, t("Undo"));
            redo = command_button(ui, "redo-2", can_redo, t("Redo"));
            mouse = toggle_button(ui, "mouse-pointer-2", mouse_on, t("Virtual mouse"));
            lens = toggle_button(ui, "search", lens_on, t("Magnifier"));
            keys = toggle_button(ui, "keyboard", keys_on, t("Virtual keyboard"));
            panels = toggle_button(ui, "layers", sheet == Sheet::Panels, t("Panels"));
        },
        |_, _| {},
    );
    if menus {
        asked.sheet = Some(sheet.toggled(Sheet::Menu));
    }
    if settings {
        // The phone's settings are the desktop's Preferences, on their General page.
        asked.run = Some("edit.preferences.general");
    }
    if donate {
        // The donation dialog is app state, not a command: its module keeps the flag and draws the dialog.
        let ctx = app.ctx().clone();
        ctx.data_mut(|d| d.insert_temp(crate::donate_button::donate_open_id(), true));
        ctx.data_mut(|d| d.remove::<(usize, bool, f64)>(crate::donate_button::donate_status_id()));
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
    // Where the bar is, for the loupe that lifts its sample below it.
    ui.ctx().data_mut(|d| d.insert_temp(top_bar_rect_id(), out.response.rect));
    // The bar never closes the window: File › Exit asks about unsaved work first.
    if out.close_requested {
        asked.run = Some("file.exit");
    }
    asked
}

/// An icon button that shows whether what it opens is open: a sheet, a mode.
fn toggle_button(ui: &mut egui::Ui, icon: &'static str, on: bool, label: &str) -> bool {
    IconButton::new(IconId::new(icon)).label(label.to_owned()).tooltip(label.to_owned()).selected(on).show(ui).clicked()
}

/// An icon button for a command the top bar runs itself: greyed when the command's state says it cannot run.
fn command_button(ui: &mut egui::Ui, icon: &'static str, enabled: bool, label: &str) -> bool {
    IconButton::new(IconId::new(icon)).label(label.to_owned()).tooltip(label.to_owned()).enabled(enabled).show(ui).clicked()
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
                    right = toggle_button(ui, "ellipsis", false, t("Right Click"));
                    fine = toggle_button(ui, "scan", precise, t("Precise Pointer"));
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

/// The tool strip: the toolbar's slots as one row of `ToolRail` buttons, with the tools' flyouts on a hold. It reads the
/// same slots and the same remembered tools as the desktop rail, so both show the same tools in the same order and a
/// tool picked in one is the tool both show.
fn tool_strip(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    // The strip reads the slots and the tools the rail remembers the way the desktop palette does, so the two never
    // fall out of step. It has no room for the palette's footer (the colour chips and the drawer's button), and its
    // flyouts open over the picture, which is what a phone shows.
    let (slots, extras) = (app.toolbar_slots.get(&app.session.prefs), app.toolbar_slots.extras(&app.session.prefs));
    let remembered = app.toolbar_slots.remembered(panels::toolbar::last_used(&slots, &extras, &app.ui.group_tools));
    let current = app.ui.tool;
    let out = ToolRail::new(Label::Empty, &slots, &current, &remembered).extras(extras.as_ref()).opens(Side::End).show_rail(ui, |_, _| {});
    // A click reports the tool its command already ran; the report still keeps the tool's own memory, as the desktop
    // rail's does.
    if let Some(tool) = out.select {
        crate::tool_memory::select(app, tool);
    }
    // A double click on Hand fits the image on screen, Rotate View resets its angle, and Zoom shows it at 100%.
    match out.double_clicked {
        Some(Tool::Hand) => run(app, "view.fitOnScreen", json!({})),
        Some(Tool::Zoom) => run(app, "view.actualPixels", json!({})),
        Some(Tool::RotateView) => run(app, "view.resetView", json!({})),
        _ => {}
    }
}

/// The dock sheet: the group icons along its top, then the selected group's panels one after the other, each drawn by
/// the dock's own body for it, so the sheet and the desktop column never drift apart.
fn dock_sheet(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let chosen = app.ui.phone.group.min(SHEET_GROUPS.len() - 1);
    let (_, icon, name) = SHEET_GROUPS[chosen];
    // The group a press of this pass picks; the sheet shows the group it kept until then.
    let mut picked_group = chosen;
    let out = Dialog::new(Label::from(name))
        .title_icon(IconId::new(icon))
        .button_place(ButtonPlace::Foot)
        .buttons([FooterButton::new(t("Close").to_owned(), DialogRole::Cancel)])
        .show(ui, |ui, _cx| {
            Row::new().show(ui, |ui, _cx| {
                for (at, (_, icon, name)) in SHEET_GROUPS.iter().enumerate() {
                    if toggle_button(ui, icon, at == chosen, t(name)) {
                        picked_group = at;
                    }
                }
            });
            for id in SHEET_GROUPS[picked_group].0 {
                // The panel's own body, under the name the dock's column gives it.
                if let Some(entry) = panels::registry::entry(id) {
                    Panel::new((entry.label)()).titled().show(ui, |ui, _cx| {
                        crate::panels::panel_docking::body(app, ui, id);
                    });
                }
            }
        });
    app.ui.phone.group = picked_group;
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
    let out = Dialog::new(title)
        .button_place(ButtonPlace::Foot)
        .buttons([FooterButton::new(t("Back").to_owned(), DialogRole::Cancel)])
        .show(ui, {
            let ask = Rc::clone(&ask);
            move |ui, _cx| {
                let mut ask = ask.borrow_mut();
                if path.is_empty() {
                    for title in titles.take().unwrap_or_default() {
                        // English text is the fallback: the layout above already translated what it could.
                        if Button::new(t(&title).to_owned()).show(ui).clicked() {
                            ask.go = Some(vec![title]);
                        }
                    }
                } else {
                    if IconButton::new(IconId::new("chevron-left")).label(t("Back").to_owned()).show(ui).clicked() {
                        ask.go = Some(path[..path.len() - 1].to_vec());
                    }
                    for node in level.take().unwrap_or_default() {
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
                                    ask.picked = Some((item.command.id, item.command.params));
                                }
                            }
                            Node::Submenu { label, enabled, .. } => {
                                let shown = t(&label).to_owned();
                                if Button::new(shown).enabled(enabled).show(ui).clicked() {
                                    let mut next = path.clone();
                                    next.push(label);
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
    let (go, picked) = {
        let ask = ask.borrow();
        (ask.go.clone(), ask.picked.clone())
    };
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

/// What a pass of the menu sheet's body asked for: a page deeper (or shallower), or the command a row runs.
#[derive(Default)]
struct MenuAsk {
    go: Option<Vec<String>>,
    picked: Option<(String, Value)>,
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
