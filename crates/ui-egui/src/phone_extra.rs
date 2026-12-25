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

use craft::layers::ui::panel::{LayersEvent, MenuTarget};
use craft::layers::ui::tree::LayerRowKey;
use craft::ui::buttons::IconButton;
use craft::ui::contract::overlay::Trigger;
use craft::behavior::IconId;
use craft::ui::menu::{Menu, MenuItem, menu_rows};
use photocraft_doc::LayerId;
use craft::ui::buttons::Button;
use craft::ui::contract::overlay::OverlayFit;
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::color_ui::ui::ColorPickerDialog;
use craft::ui::dialog::{ButtonPlace, Dialog};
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
    ui.vertical_centered(|ui| {
        let button = IconButton::new(IconId::new("ellipsis")).label(t("Layer Menu").to_owned()).enabled(active.is_some()).show(ui);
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

/// The font sheet: the folder's buttons over every font family, one large row each.
pub(crate) fn font_sheet(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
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
    let mut picked: Option<String> = None;
    let room = ui.max_rect();
    let share = phone::margin_share(ui);
    let out = Dialog::new(t("Fonts").to_owned())
        .opened(Bind::bound(&mut open))
        .overlay(|overlay| overlay.fit(OverlayFit::ContentCapped(share)))
        .button_place(ButtonPlace::Foot)
        .buttons([FooterButton::new(t("Close").to_owned(), DialogRole::Cancel)])
        .show(ui, |ui, _cx| {
            // As wide as the sheet's room: every row of the list stands as wide as the screen, so every name is fully
            // on it and a finger has a long row to tap.
            let field_width = (room.width() - 32.0).clamp(240.0, (room.width() - 24.0).max(240.0));
            ui.set_min_width(field_width);
            ui.set_max_width(field_width);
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
            picked = family_rows(app, ui, &current);
        });
    if let Some(action) = action {
        folder(app, action);
        ctx.data_mut(|d| d.remove::<bool>(access_id()));
        if action != "rescan" {
            app.ui.phone.sheet = Sheet::Closed;
            forget_font_query(&ctx);
        }
    } else if let Some(family) = picked {
        let name = family.clone();
        crate::diag_line(move || format!("ui: the font {name:?} is picked"));
        app.ui.phone.sheet = Sheet::Closed;
        forget_font_query(&ctx);
        crate::tools::type_tool::choose_family(app, &family);
    } else if out.output.closed.is_some() || !open {
        app.ui.phone.sheet = Sheet::Closed;
        forget_font_query(&ctx);
    }
}

/// The egui temp key of the search query of the sheet's family list.
fn font_query_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-font-query")
}

/// Forgets the search query, so reopening the sheet starts from every family.
fn forget_font_query(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<String>(font_query_id()));
}

/// The sheet's family list: a search box over one long row per family, as wide as the sheet's room. The
/// framework's list capped its width at half the screen and, laid out wider than the screen, ran past its right
/// edge with the family names cut off; the sheet draws the list itself, across the whole phone.
fn family_rows(app: &mut PhotocraftApp, ui: &mut egui::Ui, current: &str) -> Option<String> {
    let ctx = ui.ctx().clone();
    let query_id = font_query_id();
    let mut query = ctx.data(|d| d.get_temp::<String>(query_id)).unwrap_or_default();
    let mut picked: Option<String> = None;
    let mut favourite: Option<(String, bool)> = None;
    let families = crate::tools::type_tool::families();
    let recent = app.ui.recent_fonts.clone();
    let favourites = photocraft_engine::font_library_cmds::favorite_fonts(&app.session);

    // A search box over the list: a finger high and as wide as the list, filtering every family by name.
    ui.add(
        egui::TextEdit::singleline(&mut query)
            .hint_text(t("Search fonts…"))
            .margin(egui::Margin::symmetric(12, 12))
            .font(egui::TextStyle::Button)
            .desired_width(f32::INFINITY),
    );
    ctx.data_mut(|d| d.insert_temp(query_id, query.clone()));

    let needle = query.trim().to_lowercase();
    let found = |list: &[String]| {
        list.iter().filter(|family| needle.is_empty() || family.to_lowercase().contains(&needle)).cloned().collect::<Vec<String>>()
    };
    let recent = found(&recent);
    let all = found(&families);
    let height = 48.0;
    // One long row per family: name on the line's start, the star for the favourites at its end, the row itself
    // the target. The whole list scrolls, so the screen holds as many names as it can at once.
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let mut row = |ui: &mut egui::Ui, family: &str| {
            let is_current = family == current;
            ui.horizontal(|ui| {
                ui.spacing_mut().button_padding = egui::vec2(16.0, 8.0);
                let width = (ui.available_width() - 56.0 - ui.spacing().item_spacing.x).max(120.0);
                let name = ui.add_sized([width, height], egui::Button::selectable(is_current, family));
                let fav = favourites.iter().any(|other| other == family);
                let star = IconButton::new(IconId::new("star-filled"))
                    .label(format!("{} {family}", t("Favorite")))
                    .selected(fav)
                    .show(ui);
                if star.clicked() {
                    favourite = Some((family.to_owned(), !fav));
                } else if name.clicked() {
                    picked = Some(family.to_owned());
                }
            });
        };
        if !recent.is_empty() {
            ui.weak(t("Recently used"));
            for family in &recent {
                row(ui, family);
            }
            ui.separator();
        }
        if !all.is_empty() {
            if !recent.is_empty() {
                ui.weak(t("All fonts"));
            }
            for family in &all {
                row(ui, family);
            }
        } else if recent.is_empty() {
            ui.weak(t("No fonts match the search"));
        }
    });

    if let Some((family, on)) = favourite {
        if let Err(e) = app.run("type.font.favorite", serde_json::json!({ "family": family, "on": on })) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
    if let Some(family) = &picked {
        // The pick moves to the front of the recents, capped by the preference (and the picker's own cap), as the
        // picker kept them.
        let cap = (app.session.prefs().type_.recent_fonts as usize).min(100);
        if cap > 0 {
            let mut list = vec![family.clone()];
            for other in app.ui.recent_fonts.iter() {
                if other != family {
                    list.push(other.clone());
                }
            }
            list.truncate(cap);
            app.ui.recent_fonts = list;
        }
    }
    picked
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
