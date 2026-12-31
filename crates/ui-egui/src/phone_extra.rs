//! The phone's own pieces for what the desktop's widgets cannot do on a narrow screen:
//!
//! - a large **font sheet** in place of the small font popups, with "Import Font", which copies the
//!   picked files into `Download/PhotoDroid/Fonts`, the same folder fonts dropped there from
//!   outside are read from;
//! - the **layer menu's button** in the Layers drawer's footer, at the left of the other buttons;
//! - the **Color Picker's buttons**: the picker's own OK and Cancel stand in a column a phone's screen cuts off, so a
//!   large row with both, and the colour it opened with beside the one picked now, is drawn at the screen's foot.
//!
//! The dialogs themselves are not drawn here: `phone_windows.rs` keeps every one of them on the screen.

use craft::behavior::{EditEvent, IconId, Mixed};
use craft::layers::ui::panel::{LayersEvent, MenuTarget};
use craft::layers::ui::tree::LayerRowKey;
use craft::text::ui::character::CharacterChange;
use craft::ui::buttons::IconButton;
use craft::ui::layout_components::Stack;
use craft::ui::contract::overlay::{SizeLimits, Trigger};
use craft::ui::menu::{Menu, MenuItem, menu_rows};
use photocraft_doc::LayerId;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::color_ui::ui::ColorPickerDialog;
use craft::ui::dialog::{ButtonPlace, Dialog, DialogId};
use craft::ui::sections::{DialogRole, FooterButton};

use crate::i18n::t;
use crate::panels::layers_tree::PhotoLayers;
use crate::phone::{self, Sheet};
use crate::PhotocraftApp;

fn layer_menu_rect_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-layer-menu")
}

/// Where the Layers sheet's ⋮ button was last drawn, for the tests.
pub fn layer_menu_button_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(layer_menu_rect_id()))
}

/// The ⋮ button under the Layers panel: the selected layer's right-click menu. It is lit while a layer is selected.
pub(crate) fn layer_menu_button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let active = app.session.active().and_then(|st| st.active_layer);
    let mut command: Option<(LayerId, bool, String)> = None;
    let mut color: Option<&'static str> = None;
    // Centred in the cell the sheet gives it — both ways, not just across. `vertical_centered` left the button at the
    // top of a finger-high cell, so its centre stood 6 pt above the footer icons' row it is meant to lead (§6.47).
    ui.with_layout(egui::Layout::centered_and_justified(egui::Direction::TopDown), |ui| {
        let button = IconButton::new(IconId::new("ellipsis"))
            .label(t("Layer Menu").to_owned())
            .enabled(active.is_some())
            .sizing(Sizing::Fill)
            .show(ui);
        ui.ctx().data_mut(|d| d.insert_temp(layer_menu_rect_id(), button.rect));
        if button.clicked() {
            crate::diag_line(|| "ui: the layer menu button is tapped".to_string());
        }
        let Some(id) = active else { return };
        let app = &*app;
        Menu::new(t("Layer").to_owned()).opened_by(&button, Trigger::Click).show(ui, |ui, _| {
            let Some(st) = app.session.active() else { return };
            let picked = crate::smart_ui::selected(&app.smart_filter_picks, &st.doc, st.active_layer);
            let tree = PhotoLayers::new(app, st, &app.ui.layer_filter, false, picked);
            let mut target = MenuTarget::new(Some(LayerRowKey::Layer(id)));
            target.on_selection = st.selected_layers().len() > 1;
            let rows = crate::panels::layers_tree::row_menu_rows(app, &tree, &target);
            if let Some(ran) = menu_rows(ui, &rows) {
                command = Some((id, target.on_selection, ran));
            }
            let _ = Menu::submenu_row(ui, t("Label Color").to_owned(), |ui, _| {
                for label in photocraft_doc::LabelColor::ALL {
                    let name = if label == photocraft_doc::LabelColor::None { t("None") } else { crate::layer_menu_ui::color_name(label) };
                    if MenuItem::new(name.to_owned()).show(ui).ran {
                        color = Some(label.id());
                    }
                }
            });
        });
    });
    if let Some((id, on_selection, ran)) = command {
        crate::diag_line({
            let ran = ran.clone();
            move || format!("ui: the layer menu runs {ran}")
        });
        let mut target = MenuTarget::new(Some(LayerRowKey::Layer(id)));
        target.on_selection = on_selection;
        let ctx = ui.ctx().clone();
        crate::panels::layers_events::apply_layers_events(app, &ctx, vec![LayersEvent::menu(target, ran)]);
    } else if let Some(color) = color
        && let Err(e) = app.run("layer.setLabelColor", serde_json::json!({ "color": color }))
    {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

fn access_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-font-access")
}

/// Opens the font sheet. Whether the public folder may be read is asked once, here.
pub(crate) fn open_fonts(app: &mut PhotocraftApp, ctx: &egui::Context) {
    app.ui.phone.sheet = Sheet::Fonts;
    ctx.data_mut(|d| d.remove::<bool>(access_id()));
    crate::diag_line(|| "ui: the font sheet opens".to_string());
}

/// Asks the platform for one of the font folder's actions; a failure shows in the status line.
fn folder(app: &mut PhotocraftApp, action: &str) -> Option<String> {
    let call = app.services.font_folder.as_mut()?;
    let result = call(action);
    let action = action.to_owned();
    match result {
        Ok(reply) => {
            let shown = reply.clone();
            crate::diag_line(move || format!("fonts: {action} answered {shown:?}"));
            Some(reply)
        }
        Err(e) => {
            let why = e.clone();
            crate::diag_line(move || format!("fonts: {action} failed: {why}"));
            app.ui.status = e;
            app.ui.status_error = true;
            None
        }
    }
}

/// The font sheet: the folder's buttons over PhotoCraft's standard family picker. The picker keeps the desktop's
/// search, preview banner, favourites, family samples, styles, recents and filter controls. The sheet places its
/// standard content in the picture's room instead of hiding options or shrinking the samples.
pub(crate) fn font_sheet(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let mut fonts = crate::tools::type_tool::font_state(app);
    let current = app.ui.tool_options.type_font.clone();
    let current = crate::tools::type_tool::shown_family(app).unwrap_or(current);
    let has_folder = app.services.font_folder.is_some();
    let access = match ctx.data(|d| d.get_temp::<bool>(access_id())) {
        Some(known) => known,
        None => {
            let known = !has_folder || folder(app, "access").is_none_or(|reply| reply != "0");
            ctx.data_mut(|d| d.insert_temp(access_id(), known));
            known
        }
    };
    let mut open = true;
    let mut action: Option<&'static str> = None;
    let mut family = current.clone();
    let mut picker_output: Option<craft::font_manager::picker::FontPickerOutput> = None;
    // The room the menu sheet stands in as well (`phone::sheet_room`): the picture's room, cut to the screen and
    // inset by the screen's margin. The body fills exactly that, so the picker's list and its rows cannot reach past
    // the screen's edge.
    let room = phone::sheet_room(&ctx);
    let out = Dialog::new(t("Fonts").to_owned())
        .opened(Bind::bound(&mut open))
        // Placed at the room and held to exactly its size: a sheet whose width follows its content wobbled by a point or
        // two whenever a scrollbar came and went (§6.44's 4–5 pt, §6.47).
        .overlay(|overlay| {
            overlay
                .placed(room)
                .size_limits(SizeLimits::new(room.size(), room.size()))
                .movable(false)
                .resizable(false)
        })
        .button_place(ButtonPlace::Foot)
        .buttons([FooterButton::new(t("Close").to_owned(), DialogRole::Cancel)])
        .show(ui, |ui, _cx| {
            // The placed sheet gives the standard picker its whole body. Do not cap the field or dropdown to the old
            // narrow dialog width: the filter controls and family samples need the picker's room, and the preview
            // banner stays with them.
            if has_folder {
                ui.horizontal_wrapped(|ui| {
                    if Button::new(t("Import Font…").to_owned()).show(ui).clicked() {
                        action = Some("import");
                    }
                    if !access && Button::new(t("Allow the Fonts Folder…").to_owned()).show(ui).clicked() {
                        action = Some("grant");
                    }
                    if Button::new(t("Reload Fonts").to_owned()).show(ui).clicked() {
                        action = Some("rescan");
                    }
                });
                ui.weak("Download/PhotoDroid/Fonts");
                ui.separator();
            }
            // The body scrolls: the picker is the desktop's whole sheet — search, preview banner, favourites, the
            // families, their styles and the recent ones — and a phone's room holds no more than half of it at a
            // finger's size. Without a scroll the rows past the fold were drawn nowhere: "for fonts you cannot scroll
            // on it now" (§6.42). The cap is the body's own height, so the sheet never grows past the room it was
            // placed in.
            // The body cannot scroll the standard picker: the picker's family list is a collection, and a collection
            // owns its scroll — inside a body that scrolls along its rows the framework refuses it (its own assertion,
            // `a collection owns its scroll`, §6.49). The sheet shows the picker at its natural height and the *list*
            // scrolls inside the room it is given.
            let mut shown: Option<craft::font_manager::picker::FontPickerOutput> = None;
            Stack::new().fill().show(ui, |ui, _| {
                shown = Some(fonts.picker(Bind::bound(&mut family)).sizing(Sizing::FillWidth).show(ui));
            });
            // A dialog body can be run once to cost itself and once to draw. Only the real pass's output belongs to
            // this frame; a measuring pass must not overwrite it with an empty response.
            if !ui.is_sizing_pass() && !craft::ui::runtime::measure::active(ui.ctx()) {
                picker_output = shown;
            }
        });
    crate::tools::type_tool::finish_font_state(app, fonts);
    let picked = picker_output.as_ref().and_then(|out| out.picked.clone());
    if let Some(action) = action {
        folder(app, action);
        ctx.data_mut(|d| d.remove::<bool>(access_id()));
        if action != "rescan" {
            app.ui.phone.sheet = Sheet::Closed;
        }
    } else {
        // The desktop's family field maps committed/set family edits to CharacterChange::Family and a picked style
        // row to CharacterChange::Style. Forward the live preview and the rested family separately, as the options
        // bar and Character panel do. `picked` remains the sheet's close signal; it is not applied a second time.
        if let Some(mut output) = picker_output {
            let picked_style = output.picked_style.clone();
            let preview = output.preview.clone();
            let rested = output.rested.clone();
            let events = std::mem::take(&mut output.edit.events);
            let mut edits: Vec<EditEvent<CharacterChange>> = events
                .into_iter()
                .filter(|event| matches!(event, EditEvent::Commit { .. } | EditEvent::Set { .. }))
                .map(|event| event.map(CharacterChange::Family))
                .collect();
            let family_edit = !edits.is_empty();
            // A pick of the family already shown can be reported without a new edit. Keep the old sheet's useful
            // fallback for that case, then let any picked style refine the choice.
            if !family_edit
                && let Some(family) = picked.as_deref()
            {
                crate::tools::type_tool::choose_family(app, family);
            }
            if let Some(style) = picked_style {
                edits.push(EditEvent::set(
                    Mixed::Mixed,
                    CharacterChange::Style(style),
                    std::sync::Arc::from(crate::i18n::t("Style")),
                    None,
                ));
            }
            crate::tools::type_tool::apply_character_events(app, &edits);
            crate::tools::type_tool::follow_family(app, preview, rested.as_deref());
        }
        if let Some(family) = picked {
            let name = family.clone();
            crate::diag_line(move || format!("ui: the font {name:?} is picked"));
            app.ui.phone.sheet = Sheet::Closed;
        } else if out.output.closed.is_some() || !open {
            app.ui.phone.sheet = Sheet::Closed;
        }
    }
}

/// The options row's font field opens the sheet too, where the same field has the room of the screen.
pub(crate) fn font_field(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if app.ui.phone.sheet != Sheet::Closed || !app.framework.dialogs.stack().is_empty() || phone::popup_over(ctx).is_some() {
        return;
    }
    if !app.ui.tool.is_type() {
        return;
    }
    let (Some(row), Some(field)) = (phone::options_rect(ctx), crate::phone_scroll::font_field_rect(ctx)) else {
        return;
    };
    let shown = field.intersect(row);
    if shown.width() < 24.0 || shown.height() < 16.0 {
        return;
    }
    let clicked = egui::Area::new(egui::Id::unique("photocraft-phone-font-field"))
        .order(egui::Order::Foreground)
        .fixed_pos(shown.min)
        .constrain(false)
        .show(ctx, |ui| ui.allocate_exact_size(shown.size(), egui::Sense::click()).1.clicked())
        .inner;
    if clicked {
        open_fonts(app, ctx);
    }
}

fn confirm_rects_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-color-buttons")
}

/// Where the Color Picker's phone buttons were last drawn, `[cancel, ok]`, for the tests.
pub fn color_button_rects(ctx: &egui::Context) -> Option<[egui::Rect; 2]> {
    ctx.data(|d| d.get_temp::<[egui::Rect; 2]>(confirm_rects_id()))
}

fn bar_rects_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-buttons")
}

fn zoom_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-zoom")
}

fn bar_hidden_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-bar-hidden")
}

/// Where the phone's own dialog bar was last drawn, `[cancel, ok]`, for the tests.
pub fn dialog_button_rects(ctx: &egui::Context) -> Option<[egui::Rect; 2]> {
    ctx.data(|d| d.get_temp::<[egui::Rect; 2]>(bar_rects_id()))
}

/// The scale the phone's dialog is drawn at: 1 is its own size, and a pinch makes the whole window smaller and bigger,
/// as a photo is scaled.
pub(crate) fn dialog_zoom(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(zoom_id())).unwrap_or(1.0)
}

/// The range a user's pinch scales a phone's window over, as a photo is scaled: half its own size to twice it.
pub(crate) const ZOOM_MIN: f32 = 0.5;
pub(crate) const ZOOM_MAX: f32 = 2.0;

pub(crate) fn set_dialog_zoom(ctx: &egui::Context, zoom: f32) {
    ctx.data_mut(|d| d.insert_temp(zoom_id(), zoom.clamp(ZOOM_MIN, ZOOM_MAX)));
}

/// The screen point the zoom keeps where it stands — the pinch's own centre, so the window gathers toward what the
/// user is looking at and never toward a corner it was dragged past. `None` at the window's own size.
pub(crate) fn dialog_zoom_anchor(ctx: &egui::Context) -> Option<egui::Pos2> {
    ctx.data(|d| d.get_temp::<egui::Pos2>(zoom_anchor_id()))
}

pub(crate) fn set_dialog_zoom_anchor(ctx: &egui::Context, at: Option<egui::Pos2>) {
    ctx.data_mut(|d| {
        match at {
            Some(at) => { d.insert_temp(zoom_anchor_id(), at); }
            None => { d.remove::<egui::Pos2>(zoom_anchor_id()); }
        }
    });
}

/// A window the size it opened at: its zoom is 1 and no anchor stands.
pub(crate) fn reset_dialog_zoom(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.insert_temp(zoom_id(), 1.0);
        d.remove::<egui::Pos2>(zoom_anchor_id());
    });
}

fn zoom_anchor_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-zoom-anchor")
}

/// Whether the user dragged the phone's dialog bar down out of the way.
pub(crate) fn dialog_bar_hidden(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(bar_hidden_id())).unwrap_or(false)
}

/// The row the phone draws over a dialog of its own: **zoom out and in**, and — when the window's foot stands below the
/// glass — its OK and Cancel.
///
/// Two rules of the user's meet here. A window too big for the phone must be able to become smaller *by the user's own
/// hand* — "with zoom in and out the window should be able to get smaller" (§6.54) — so the row carries `−` and `+`,
/// which scale the whole window (title, body, buttons) about its top-left corner. And the row itself must not steal the
/// screen: it is dragged down out of the way by its handle, and a tab at the foot of the screen brings it back.
/// The row's state as the tests read it: written when it moves, so a failing run says which way the row went.
#[cfg(test)]
fn bar_trace(ctx: &egui::Context, path: &str, rect: Option<egui::Rect>) {
    let said = format!(
        "{path} rect={rect:?} hidden={} zoom={}",
        dialog_bar_hidden(ctx),
        dialog_zoom(ctx)
    );
    let key = egui::Id::unique("photocraft-phone-bar-trace");
    if ctx.data(|d| d.get_temp::<String>(key)).as_deref() != Some(said.as_str()) {
        eprintln!("phone bar: {said}");
        ctx.data_mut(|d| d.insert_temp(key, said));
    }
}

fn zoom_owner_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-zoom-owner")
}

pub(crate) fn oversized_dialog_buttons(app: &mut PhotocraftApp, ctx: &egui::Context) {
    // The pinch's zoom belongs to the window it pinched: a new dialog on top — or no dialog at all — opens at its own
    // size, and the window the user pinched keeps its scale while it stays the top (§6.57).
    let owner = app.top_dialog();
    let known: Option<DialogId> = ctx.data(|d| d.get_temp(zoom_owner_id()));
    if known != owner {
        crate::phone_extra::reset_dialog_zoom(ctx);
        ctx.data_mut(|d| {
            match owner {
                Some(id) => { d.insert_temp(zoom_owner_id(), id); }
                None => { d.remove::<DialogId>(zoom_owner_id()); }
            }
        });
    }
    let clear = |ctx: &egui::Context| {
        ctx.data_mut(|d| {
            d.remove::<[egui::Rect; 2]>(bar_rects_id());
            d.remove::<Vec<egui::Rect>>(bar_controls_id());
        });
    };
    // The Color Picker has a row of its own (`color_buttons`), and a picker over a picker is no good.
    if crate::color_picker_ui::top(app).is_some() {
        #[cfg(test)]
        bar_trace(ctx, "clear: the picker is up", crate::phone_windows::dialog_rect(ctx));
        clear(ctx);
        return;
    }
    let (Some(id), Some(rect)) = (owner, crate::phone_windows::dialog_rect(ctx)) else {
        #[cfg(test)]
        bar_trace(ctx, "clear: no dialog or no rect", crate::phone_windows::dialog_rect(ctx));
        clear(ctx);
        return;
    };
    let screen = ctx.content_rect();
    if !screen.is_positive() {
        clear(ctx);
        return;
    }
    // A window that reaches past the screen's edge on either axis gets the row: `−` and `+` to size it by hand, and —
    // A window that fits the screen **on every edge** needs no row: its own foot is on the glass and nothing was cut
    // away. One that hangs past the LEFT edge or the top still needs its row — the user dragged it aside to work on
    // the part that shows (§6.51), and the OK and Cancel remain the easy reach for it. The old check looked only at
    // the foot and the right edge, so a window dragged left counted as "fits", the row went away, and with it the `+`
    // that would have brought the window back to its own size (§6.55, the zoom stuck at 0.9 with no row to restore).
    let foot_cut = rect.bottom() > screen.bottom() + 1.0;
    let fits = rect.left() >= screen.left() - 1.0
        && rect.right() <= screen.right() + 1.0
        && rect.top() >= screen.top() - 1.0
        && !foot_cut;
    if fits {
        #[cfg(test)]
        bar_trace(ctx, "clear: the window fits", Some(rect));
        clear(ctx);
        return;
    }
    #[cfg(test)]
    bar_trace(ctx, "row", Some(rect));
    let mut hidden = dialog_bar_hidden(ctx);
    if hidden {
        #[cfg(test)]
        bar_trace(ctx, "hidden: only the tab", Some(rect));
        // A tab at the screen's foot brings the row back.
        let size = egui::vec2(56.0, 28.0);
        let at = egui::pos2(screen.right() - size.x - 8.0, screen.bottom() - size.y - 4.0);
        let tapped = egui::Area::new(egui::Id::unique("photocraft-phone-dialog-bar-tab"))
            .order(egui::Order::Tooltip)
            .fixed_pos(at)
            .constrain(false)
            .show(ctx, |ui| {
                let (tab, response) = ui.allocate_exact_size(size, egui::Sense::click());
                let visuals = ui.visuals().clone();
                ui.painter().rect_filled(tab, 8.0, visuals.window_fill);
                ui.painter().rect_stroke(tab, 8.0, visuals.window_stroke, egui::StrokeKind::Inside);
                ui.painter().text(tab.center(), egui::Align2::CENTER_CENTER, "\u{2303}", egui::FontId::proportional(17.0), visuals.text_color());
                ui.ctx().data_mut(|d| d.insert_temp(bar_controls_id(), vec![tab]));
                response.clicked()
            })
            .inner;
        if tapped {
            ctx.data_mut(|d| d.insert_temp(bar_hidden_id(), false));
            ctx.request_repaint();
        }
        ctx.data_mut(|d| d.remove::<[egui::Rect; 2]>(bar_rects_id()));
        return;
    }
    let size = egui::vec2((screen.width() - 16.0).max(160.0), 52.0);
    let at = egui::pos2(screen.center().x - size.x / 2.0, screen.bottom() - 8.0 - size.y);
    let (mut ok, mut cancel, mut hide) = (false, false, false);
    egui::Area::new(egui::Id::unique("photocraft-phone-dialog-buttons-area"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at)
        .constrain(false)
        .show(ctx, |ui| {
            let (row, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let visuals = ui.visuals().clone();
            let painter = ui.painter().clone();
            painter.rect_filled(row.expand(6.0), 8.0, visuals.window_fill);
            painter.rect_stroke(row.expand(6.0), 8.0, visuals.window_stroke, egui::StrokeKind::Inside);
            // The whole row goes down by the drag, and the band above it with it: a finger anywhere on the row that is
            // not a button takes it, not only a 14 pt band (§6.57 — the band stood over the dialog, and the swipe's
            // bridge turned a drag there into the page's scroll before the row ever saw it; the user's readout was
            // "the floating part cannot go down").
            let band = egui::Rect::from_min_size(row.min - egui::vec2(0.0, 14.0), egui::vec2(row.width(), 14.0));
            let take = band.union(row);
            let drag = ui.interact(take, ui.id().with("row"), egui::Sense::drag());
            painter.rect_filled(egui::Rect::from_center_size(band.center(), egui::vec2(36.0, 3.0)), 2.0, visuals.widgets.inactive.fg_stroke.color);
            hide = drag.dragged_by(egui::PointerButton::Primary) && drag.drag_delta().y > 6.0;
            #[cfg(test)]
            if ctx.input(|i| {
                i.pointer.interact_pos().is_some_and(|p| p.y >= 800.0)
                    || i.raw.events.iter().any(|event| match event {
                        egui::Event::Touch { pos, .. }
                        | egui::Event::PointerMoved(pos)
                        | egui::Event::PointerButton { pos, .. } => pos.y >= 800.0,
                        _ => false,
                    })
            }) {
                let input = ctx.input(|i| {
                    (
                        i.pointer.interact_pos(),
                        i.pointer.latest_pos(),
                        i.pointer.any_down(),
                        i.pointer.button_down(egui::PointerButton::Primary),
                        i.pointer.delta(),
                        i.any_touches(),
                        i.multi_touch().map(|touch| touch.num_touches),
                    )
                });
                eprintln!(
                    "phone row trace: input={input:?} id={:?} rect={:?} interact={:?} contains={} down_on={} dragged={} delta={:?} total={:?} hide={hide} layer={:?}",
                    drag.id,
                    drag.rect,
                    drag.interact_rect,
                    drag.contains_pointer(),
                    drag.is_pointer_button_down_on(),
                    drag.dragged(),
                    drag.drag_delta(),
                    drag.total_drag_delta(),
                    ctx.layer_id_at(row.center()),
                );
            }
            let mut button = |rect: egui::Rect, text: &str, strong: bool| {
                let response = ui.interact(rect, ui.id().with(text), egui::Sense::click());
                let fill = if strong { visuals.selection.bg_fill } else { visuals.widgets.inactive.bg_fill };
                let ink = if strong { egui::Color32::WHITE } else { visuals.text_color() };
                ui.painter().rect_filled(rect, 8.0, fill);
                ui.painter().rect_stroke(rect, 8.0, visuals.widgets.inactive.fg_stroke, egui::StrokeKind::Inside);
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(17.0), ink);
                response.clicked()
            };
            // OK and Cancel are the row's own: the user asked for them to be the easy reach, whether or not the
            // window's foot is on the screen — they answer the dialog's own two, and the window's are the ones a phone's
            // hand cannot get to (§6.55). The middle between them stays the row's grab: the drag down takes the row
            // away, and a tab at the foot of the screen brings it back.
            let width = ((row.width() - 72.0) / 2.0).max(60.0);
            let ok_rect = egui::Rect::from_min_size(egui::pos2(row.right() - width, row.top()), egui::vec2(width, row.height()));
            let cancel_rect = egui::Rect::from_min_size(egui::pos2(ok_rect.left() - width - 8.0, row.top()), egui::vec2(width, row.height()));
            cancel = button(cancel_rect, t("Cancel"), false);
            ok = button(ok_rect, t("OK"), true);
            ui.ctx().data_mut(|d| d.insert_temp(bar_rects_id(), [cancel_rect, ok_rect]));
            // The row and the band above it are the phone's own controls: a finger that presses there must not become
            // a swipe's wheel — the drag down is the row's going away, not the page's scroll.
            let controls = vec![take, cancel_rect, ok_rect];
            ui.ctx().data_mut(|d| d.insert_temp(bar_controls_id(), controls));
        });
    if hidden {
        ctx.data_mut(|d| d.insert_temp(bar_hidden_id(), true));
        ctx.request_repaint();
        return;
    }
    if ok {
        crate::diag_line(|| "ui: the phone's OK for a dialog taller than the screen".to_string());
        let _ = crate::dialogs::confirm(app, ctx, id);
    } else if cancel {
        crate::diag_line(|| "ui: the phone's Cancel for a dialog taller than the screen".to_string());
        let _ = crate::dialogs::cancel(app, ctx, id);
    }
    #[cfg(test)]
    if ok || cancel {
        eprintln!(
            "phone bar: clicks ok={ok} cancel={cancel} zoom now {}",
            dialog_zoom(ctx)
        );
    }
}

fn bar_controls_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-buttons-controls")
}

/// The value controls the phone draws itself (its row over a dialog): a press on one is not a scroll's.
pub(crate) fn bar_controls(ctx: &egui::Context) -> Vec<egui::Rect> {
    ctx.data(|d| d.get_temp::<Vec<egui::Rect>>(bar_controls_id())).unwrap_or_default()
}

/// OK and Cancel for the Color Picker, in a row of their own at the screen's foot.
///
/// The picker's own two stand in a column at its right-hand side, which a phone's screen has no room for, so on the
/// phone the picker could not be answered at all. This row is drawn whenever a picker is the top dialog, whatever
/// rect the picker's window has: it is opaque, it is a finger high, and it carries the colour the picker opened with
/// beside the one picked now.
pub(crate) fn color_buttons(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(id) = crate::color_picker_ui::top(app) else {
        ctx.data_mut(|d| d.remove::<[egui::Rect; 2]>(confirm_rects_id()));
        return;
    };
    let picker = app.framework.dialogs.get_by_id::<ColorPickerDialog>(id);
    let new = picker.and_then(ColorPickerDialog::current).map(|c| c.color);
    let old = picker.and_then(ColorPickerDialog::opening).map(|c| c.color);
    let screen = ctx.content_rect();
    let size = egui::vec2((screen.width() - 24.0).max(160.0), 52.0);
    let at = egui::pos2(screen.center().x - size.x / 2.0, screen.bottom() - 12.0 - size.y);
    let mut ok = false;
    let mut cancel = false;
    egui::Area::new(egui::Id::unique("photocraft-phone-color-buttons-area"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at)
        .constrain(false)
        .show(ctx, |ui| {
            let (row, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let visuals = ui.visuals().clone();
            let painter = ui.painter().clone();
            // The row's own ground: it stands over the picker, so the controls under it must not show through.
            painter.rect_filled(row.expand(6.0), 8.0, visuals.window_fill);
            painter.rect_stroke(row.expand(6.0), 8.0, visuals.window_stroke, egui::StrokeKind::Inside);
            // The colour it opened with beside the one picked now.
            let swatch_w = (row.width() * 0.24).clamp(52.0, 80.0);
            let swatch = egui::Rect::from_min_size(row.min, egui::vec2(swatch_w, row.height()));
            let paint = |rect: egui::Rect, color: Option<craft::theme::Srgba>| {
                if let Some(color) = color {
                    let [r, g, b] = color.to_rgb_array().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                    painter.rect_filled(rect, 0.0, egui::Color32::from_rgb(r, g, b));
                }
            };
            let (left, right) = swatch.split_left_right_at_fraction(0.5);
            paint(left, old);
            paint(right, new);
            painter.rect_stroke(swatch, 0.0, visuals.widgets.noninteractive.fg_stroke, egui::StrokeKind::Inside);
            let width = ((row.width() - swatch.width() - 24.0) / 2.0).max(60.0);
            let ok_rect = egui::Rect::from_min_size(egui::pos2(row.right() - width, row.top()), egui::vec2(width, row.height()));
            let cancel_rect = ok_rect.translate(egui::vec2(-width - 8.0, 0.0));
            let button = |ui: &mut egui::Ui, rect: egui::Rect, text: &str, strong: bool| {
                let response = ui.interact(rect, ui.id().with(text), egui::Sense::click());
                let fill = if strong { visuals.selection.bg_fill } else { visuals.widgets.inactive.bg_fill };
                let ink = if strong { egui::Color32::WHITE } else { visuals.text_color() };
                ui.painter().rect_filled(rect, 8.0, fill);
                ui.painter().rect_stroke(rect, 8.0, visuals.widgets.inactive.fg_stroke, egui::StrokeKind::Inside);
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(17.0), ink);
                response.clicked()
            };
            cancel = button(ui, cancel_rect, t("Cancel"), false);
            ok = button(ui, ok_rect, t("OK"), true);
            ui.ctx().data_mut(|d| d.insert_temp(confirm_rects_id(), [cancel_rect, ok_rect]));
        });
    if ok {
        crate::diag_line(|| "ui: the Color Picker's OK".to_string());
        crate::color_picker_ui::confirm(app, ctx, id);
    } else if cancel {
        crate::diag_line(|| "ui: the Color Picker's Cancel".to_string());
        app.framework.dialogs.cancel_by_id(ctx, id);
    }
}
