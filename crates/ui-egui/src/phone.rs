//! The phone layout: the editor arranged for a narrow touch screen, built on the craft framework's shell.
//!
//! The desktop chrome — the menus and the document title at the top, the options bar above the canvas, the dock's tool
//! column, the status bar — leaves almost no room for the picture on a phone. This layout keeps the same editor and the
//! same commands, in other places:
//!
//! - a **top bar** in the window's title slot: the menus, phone settings, the donation button, undo, redo, and the four
//!   toggles of the virtual mouse, the magnifier, the virtual keyboard and the panels sheet;
//! - the **options of the active tool** in the shell's options slot, docked at the bottom (the shell moves that slot
//!   for [`OptionsBarPlace`]) and sized as a narrow window's;
//! - the **tool strip** in a bottom slot under it: the same toolbar slots the desktop rail shows, one row, so a
//!   customized toolbar fits both, with each slot's flyout on a hold (`ToolRail::show_rail`);
//! - the **dock sheet** and the **menu sheet** over the picture: one dock group, or one menu level, at a time.
//!
//! The canvas keeps whatever room those leave. Off the phone none of this runs: the desktop and the web keep their
//! chrome, their status bar and their mouse, because [`active`] is the only thing that decides, and it needs both the
//! host's flag ([`PhotocraftApp::phone_layout`], which the Android shell sets) and a window whose shorter side is under
//! [`PHONE_MAX_SIDE`].
//!
//! # What is not here yet
//!
//! `mobile.rs`, `virtual_input.rs`, `virtual_mouse.rs`, `touch_guard.rs`, `phone_sheet_layout.rs`, `swipe_cadence.rs`
//! and `donate_button.rs` are kept in this crate unreferenced, and none of them is a module of the crate yet: they are
//! the specification for the parts of the old layout this one does not draw — the virtual keyboard band over the
//! picture, the touch gestures, the virtual mouse and its loupe, the donation dialog, and the old sheet's own body.
//! Each needs its state back on [`PhotocraftApp`] and its drawing ported onto the framework's components;
//! `docs/phone-ui-rebuild.md` maps them and sets the order, so the old layout's capabilities arrive here one at a time
//! instead of all at once. The top bar's three toggles for the mouse, the magnifier and the keyboard come with them.

use craft::behavior::IconId;
use craft::menu::{ItemKind, MenuBar, Node, Platforms};
use craft::ui::buttons::{Button, ButtonChord, IconButton};
use craft::ui::contract::{Bind, Props as _, Show as _};
use craft::ui::dialog::{ButtonPlace, Dialog};
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::layout_components::Row;
use craft::ui::rails::ToolRail;
use craft::ui::runtime::env::{Label, SlotKey, WindowKey};
use craft::ui::shell::{AppShell, OptionsBarPlace, Slot, SlotSize, Title, TitleBar};
use serde_json::{Value, json};

use crate::state::Tool;
use crate::{PhotocraftApp, panels};

/// A window whose shorter side is under this many points gets the phone layout.
pub const PHONE_MAX_SIDE: f32 = 600.0;
/// The key of the tool strip's slot.
const TOOL_STRIP_SLOT: SlotKey = "phone-tools";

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

/// The dock groups the sheet offers, in order: the panels, the group's icon and its name. They are the dock's own
/// groups (`panel_docking`'s `LEGACY_GROUPS`), in the order a phone wants them: the two an edit uses most first.
const SHEET_GROUPS: [(&[&str], &str, &str); 7] = [
    (&["layers", "channels", "paths"], "layers", "Layers"),
    (&["history", "actions", "layerComps"], "clock", "History"),
    (&["color", "swatches", "gradients", "patterns"], "palette", "Color & Swatches"),
    (&["properties", "adjustments"], "sliders-horizontal", "Properties"),
    (&["navigator", "histogram", "info"], "navigation", "Navigator"),
    (&["character", "paragraph"], "type", "Type"),
    (&["brushes"], "brush", "Brushes"),
];

/// What the top bar asked for this pass. Applied after the slot runs, so a press changes the app once.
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
        .body(|ui, cx, app| {
            // The body runs every pass; the dock's columns and the document area replay while their versions hold.
            crate::canvas::document_area::each_pass(app, ui.ctx());
            if home {
                crate::canvas::document_area(app, ui);
            } else {
                // Shift+Tab hides the panels and keeps the tools, as on the desktop.
                let panels_hidden = cx.shell().is_some_and(|shell| shell.panels_hidden());
                crate::panel_docking::show(app, ui, panels_hidden);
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
    let out = TitleBar::new().show_titled(
        ui,
        Title::new(String::new()),
        |ui, _cx| {
            let mut toggle = |ui: &mut egui::Ui, icon: &str, on: bool, label: &str| -> bool {
                IconButton::new(IconId::new(icon.to_owned())).label(label.to_owned()).tooltip(label.to_owned()).selected(on).show(ui).clicked()
            };
            if toggle(ui, "menu", sheet == Sheet::Menu, tl!("Menus")) {
                asked.sheet = Some(sheet.toggled(Sheet::Menu));
            }
            if toggle(ui, "settings", false, tl!("Phone settings")) {
                // The phone's settings are the desktop's Preferences, on their General page.
                asked.run = Some("edit.preferences.general");
            }
            let (can_undo, can_redo) = (crate::menus::is_enabled(app, "edit.undo"), crate::menus::is_enabled(app, "edit.redo"));
            if command_button(ui, "undo-2", can_undo, tl!("Undo")) {
                asked.run = Some("edit.undo");
            }
            if command_button(ui, "redo-2", can_redo, tl!("Redo")) {
                asked.run = Some("edit.redo");
            }
            // The virtual mouse, the magnifier and the virtual keyboard's toggles stand here in the old layout's bar.
            // They need `virtual_mouse` and `virtual_input` back in the build first (see the module note and
            // `docs/phone-ui-rebuild.md`), so the bar carries the controls the layout itself uses until then.
            if toggle(ui, "layers", sheet == Sheet::Panels, tl!("Panels")) {
                asked.sheet = Some(sheet.toggled(Sheet::Panels));
            }
        },
        |_, _| {},
    );
    // The bar never closes the window: File › Exit asks about unsaved work first.
    if out.close_requested {
        asked.run = Some("file.exit");
    }
    asked
}

/// An icon button for a command the top bar runs itself: greyed when the command's state says it cannot run.
fn command_button(ui: &mut egui::Ui, icon: &str, enabled: bool, label: &str) -> bool {
    IconButton::new(IconId::new(icon.to_owned())).label(label.to_owned()).tooltip(label.to_owned()).enabled(enabled).show(ui).clicked()
}

/// The tool strip: the toolbar's slots as one row of `ToolRail` buttons, with the tools' flyouts on a hold. It reads the
/// same slots and the same remembered tools as the desktop rail, so both show the same tools in the same order and a
/// tool picked in one is the tool both show.
fn tool_strip(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let slots = app.toolbar_slots.get(&app.session.prefs);
    let extras = app.toolbar_slots.extras(&app.session.prefs);
    let remembered = app.toolbar_slots.remembered(panels::toolbar::last_used(&slots, &extras, &app.ui.group_tools));
    let current = app.ui.tool;
    let out = ToolRail::new(Label::Empty, &slots, &current, &remembered).show_rail(ui, |_, _| {});
    // A click reports the tool its command already selected; the report still keeps the tool's own memory, as the
    // desktop rail's does.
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
    let mut chosen = app.ui.phone.group.min(SHEET_GROUPS.len() - 1);
    let (_, icon, name) = SHEET_GROUPS[chosen];
    let mut close = false;
    let out = Dialog::new(name.to_owned())
        .title_icon(IconId::new(icon.to_owned()))
        .button_place(ButtonPlace::Foot)
        .buttons([FooterButton::new(tl!("Close"), DialogRole::Cancel)])
        .show(ui, |ui, _cx| {
            Row::new().show(ui, |ui, _cx| {
                for (at, (_, icon, name)) in SHEET_GROUPS.iter().enumerate() {
                    if IconButton::new(IconId::new((*icon).to_owned()))
                        .label((*name).to_owned())
                        .tooltip((*name).to_owned())
                        .selected(at == chosen)
                        .show(ui)
                        .clicked()
                    {
                        chosen = at;
                    }
                }
            });
            for id in SHEET_GROUPS[chosen].0 {
                // The panel's own body, under the section title the dock's column gives it.
                if let Some(entry) = panels::registry::entry(id) {
                    craft::ui::sections::Panel::new(entry.label().to_owned()).titled().show(ui, |ui, _cx| {
                        panels::panel_docking::body(app, ui, id);
                    });
                }
            }
        });
    if out.closed.is_some() {
        close = true;
    }
    app.ui.phone.group = chosen;
    if close {
        app.ui.phone.sheet = Sheet::Closed;
    }
}

/// The menu sheet: one menu level at a time. The first page lists the menus, a later page the level's items and
/// submenus, and a Back button returns to the level above. An item runs the command the menu bar's row runs, with the
/// row's parameters.
fn menu_sheet(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    // The model borrows the app to derive itself; the page reads an owned copy, so the app stays free for the rows.
    let mut bar = {
        let ctx = ui.ctx().clone();
        let model = crate::menus::model(app, &ctx);
        model.source().clone()
    };
    prune(&mut bar);
    let mut path = app.ui.phone.menu_path.clone();
    let mut close = false;
    let mut picked: Option<(String, Value)> = None;
    let mut go: Option<Vec<String>> = None;
    let out = Dialog::new(path.last().cloned().unwrap_or_else(|| tl!("Menus").to_owned()))
        .button_place(ButtonPlace::Foot)
        .buttons([FooterButton::new(tl!("Back"), DialogRole::Cancel)])
        .show(ui, |ui, _cx| {
            if path.is_empty() {
                for menu in &bar.menus {
                    if Button::new(menu.title.clone()).show(ui).clicked() {
                        go = Some(vec![menu.title.clone()]);
                    }
                }
            } else {
                if IconButton::new(IconId::new("chevron-left")).label(tl!("Back")).show(ui).clicked() {
                    go = Some(path[..path.len() - 1].to_vec());
                }
                for node in nodes_at(&bar, &path) {
                    match node {
                        Node::Item(item) => {
                            let checked = item.kind != ItemKind::Plain && item.kind.checked() == Some(true);
                            let shown = Button::new(item.label.clone())
                                .enabled(item.enabled)
                                .selected(checked)
                                .chord(ButtonChord::Trailing)
                                .show(ui);
                            if shown.clicked() {
                                picked = Some((item.command.id.clone(), item.command.params.clone()));
                            }
                        }
                        Node::Submenu { label, enabled, .. } => {
                            if Button::new(label.clone()).enabled(*enabled).show(ui).clicked() {
                                let mut next = path.clone();
                                next.push(label.clone());
                                go = Some(next);
                            }
                        }
                        Node::Heading(text) => {
                            ui.label(text.as_str());
                        }
                        Node::Separator => {
                            ui.separator();
                        }
                        // The AppKit items (Services, Zoom, …) belong to macOS; a phone never sees one.
                        Node::Standard { .. } => {}
                    }
                }
            }
        });
    if out.closed.is_some() {
        close = true;
    }
    if let Some(next) = go {
        app.ui.phone.menu_path = next;
    }
    if let Some((id, params)) = picked {
        run(app, &id, if params.is_null() { json!({}) } else { params });
        close = true;
    }
    if close {
        app.ui.phone.sheet = Sheet::Closed;
    }
}

/// The nodes of the menu at `path`: a title's children, then each submenu's on the way down.
fn nodes_at<'a>(bar: &'a MenuBar, path: &[String]) -> Vec<&'a Node> {
    let Some((first, rest)) = path.split_first() else { return Vec::new() };
    let Some(menu) = bar.menus.iter().find(|menu| menu.title == *first) else { return Vec::new() };
    let mut nodes: &[Node] = &menu.children;
    for step in rest {
        let next = nodes.iter().find_map(|node| match node {
            Node::Submenu { label, children, .. } if label == step => Some(children.as_slice()),
            _ => None,
        });
        match next {
            Some(children) => nodes = children,
            None => return Vec::new(),
        }
    }
    nodes.iter().collect()
}

/// The platform a phone counts as: the Linux desktop's items, as Android has no AppKit or Win32 rows of its own, and
/// the Linux layout's Preferences submenu is the one the preferences window opens from.
fn here() -> Platforms {
    Platforms::LINUX
}

/// `bar` without the items and submenus of another platform's shell, as the in-window bar drops them. A submenu left
/// with nothing to choose is greyed rather than shown empty.
fn prune(bar: &mut MenuBar) {
    let here = here();
    for menu in &mut bar.menus {
        walk(&mut menu.children, here);
    }
}

fn walk(nodes: &mut Vec<Node>, here: Platforms) {
    nodes.retain(|node| match node {
        Node::Item(item) => item.platforms.contains(here),
        Node::Submenu { platforms, .. } => platforms.contains(here),
        _ => true,
    });
    for node in nodes.iter_mut() {
        if let Node::Submenu { children, enabled, .. } = node {
            walk(children, here);
            if children.iter().all(|child| !matches!(child, Node::Item(_) | Node::Submenu { .. })) {
                *enabled = false;
            }
        }
    }
}

/// Runs a command and keeps a refusal for the status line, as the menu bar's own rows do.
fn run(app: &mut PhotocraftApp, id: &str, params: Value) {
    if let Err(e) = app.run(id, params) {
        app.ui.status = e;
    }
}
