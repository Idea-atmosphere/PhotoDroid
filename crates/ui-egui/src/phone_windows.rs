//! The phone's dialogs (§6.35).
//!
//! Every window a phone shows has to be **wholly on its screen**, with its parts at a size a finger can see and hit.
//! Two things do that, and neither scales anything down:
//!
//! 1. **The dialogs lay themselves out for the screen.** The phone's theme sizes
//!    (`app/sizes_phone.json`, `app/sizes_phone_narrow.json`) set a dialog's least width and its paragraph wrap to
//!    what the screen holds, narrow the fields and the Color Picker's square with them, and give the footer's buttons
//!    a finger's height. A dialog is then built at that width, so nothing in it is squeezed or shrunk to fit.
//! 2. **A dialog opens as a sheet, filling the screen** ([`keep_on_screen`]). The framework's dialogs place
//!    themselves *centred* and are capped at four fifths of the screen by the library's own `DIALOG_SHARE`, and
//!    the app cannot ask a host-run dialog to place itself differently — the host has no such call. What the app
//!    does hold is the layer the dialog is drawn on, so it scales that layer up until the window fills the screen
//!    and centres it there. Nothing is ever scaled *down*: a squeezed dialog is exactly what was rejected.
//! 3. **Whatever still hangs out is moved in.** [`keep_on_screen`] shifts every other floating window back inside
//!    the screen, so nothing is cut off at an edge.

use crate::PhotocraftApp;

fn dialog_rect_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-rect")
}

/// The layer the dialog on top was found on, kept between frames so a sheet cannot flicker: the window is
/// recognised by where it stands the first time, and by its layer id afterwards.
fn dialog_layer_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-layer")
}

/// The most a centred dialog is grown to fill the screen. A phone's dialogs are laid out at the screen's width
/// already, so this rarely binds; it is here so that one small question ("delete this layer?") cannot become a
/// poster. Every sheet's scale is written to the diagnostic log, so this number can be set from what a device
/// actually did rather than from a guess.
const SHEET_MAX_SCALE: f32 = 1.8;

/// Where the dialog over the phone's picture stands now, once it was moved onto the screen (`None` when none is up).
/// The bars keep clear of it, and a swipe inside it is the dialog's.
pub fn dialog_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(dialog_rect_id()))
}

/// One pass of the phone's windows, after the framework's host has drawn every dialog it holds.
pub(crate) fn run(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    crate::phone::set_on(&ctx, true);
    let screen = ctx.content_rect();
    keep_on_screen(&ctx, screen);
    crate::phone_extra::color_buttons(app, &ctx);
}

/// The rect of the dialog on top, as the framework's overlay stack reports it (`None` when no dialog is up).
fn modal_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    use craft::ui::runtime::overlay::{self, Rank};
    let mut entry = overlay::entry(ctx, overlay::top(ctx)?)?;
    if !matches!(entry.rank, Rank::Modal { .. } | Rank::ModalChrome) || entry.exiting {
        return None;
    }
    while let Some(parent) = entry.parent.and_then(|parent| overlay::entry(ctx, parent)) {
        entry = parent;
    }
    Some(entry.rect)
}

/// Moves every floating window that hangs out of the screen back inside it, and remembers where the dialog on top
/// stands afterwards. The windows are placed by the size they had when they first showed, so one that grew afterwards
/// — a dialog whose rows appeared, a popup opened near an edge — was left past the screen's edge, where its buttons
/// could not be reached. A window that is not the dialog is only ever *moved*: one that fits is moved whole, and one
/// larger than the screen keeps its start (its title and its first rows) in sight. **The dialog itself is grown**
/// to fill the picture's room as a sheet (below).
pub(crate) fn keep_on_screen(ctx: &egui::Context, screen: egui::Rect) {
    let wanted = modal_rect(ctx);
    if !screen.is_positive() {
        return;
    }
    // The room a sheet fills: the picture's own room between the phone's bars, so a dialog grown to fill it
    // opens like a drawer *inside* the app and leaves the top bar and the dock where the finger expects them. The
    // screen itself only when the bars have not said what they left.
    let room = crate::phone::body_rect(ctx).filter(|r| r.is_positive()).unwrap_or(screen);
    // The layer the dialog was found on last frame, while a dialog is still up (`None` once it closes, so the
    // next window is recognised afresh).
    let known: Option<egui::LayerId> = wanted.and_then(|_| ctx.data(|d| d.get_temp::<egui::LayerId>(dialog_layer_id())));
    let mut sheet: Option<(egui::LayerId, egui::Rect, f32)> = None;
    let margin = 8.0;
    let bounds = if screen.width() > margin * 4.0 && screen.height() > margin * 4.0 { screen.shrink(margin) } else { screen };
    let shown: Vec<(egui::LayerId, egui::Rect)> = ctx.memory(|memory| {
        memory.areas().visible_layer_ids().into_iter()
            .filter(|layer| matches!(layer.order, egui::Order::Foreground | egui::Order::Tooltip))
            .filter_map(|layer| Some((layer, memory.area_rect(layer.id)?)))
            .collect()
    });
    let mut dialog = None;
    for (layer, own) in shown {
        // Is this layer the dialog that is standing in the middle of the screen? It is when it is the layer the
        // dialog was on last frame, or when it is drawn where the overlay stack says the dialog is.
        let is_dialog = wanted.is_some_and(|wanted| {
            known == Some(layer)
                || ((own.min - wanted.min).length() + (own.max - wanted.max).length()) < 48.0
        });
        if is_dialog {
            // **A dialog on the phone is a sheet.** It is grown until it fills the picture's room and centred there,
            // so it opens like a drawer rather than floating small in the middle, and its rows and buttons are at a
            // size a finger can see. Only ever grown, never shrunk, and no more than `SHEET_MAX_SCALE`.
            let (w, h) = (own.width().max(1.0), own.height().max(1.0));
            // If a dialog fits in `room`, center it there and grow it as a sheet. If it is taller or wider than
            // `room`, place it within the screen (minus margin) so its OK/Cancel footer stays above the dock.
            let fits_room = w <= room.width() + 0.5 && h <= room.height() + 0.5;
            let target_room = if fits_room {
                room
            } else if w <= bounds.width() + 0.5 && h <= bounds.height() + 0.5 {
                bounds
            } else {
                screen
            };
            let fit = (room.width() / w).min(room.height() / h);
            let scale = if fits_room { fit.clamp(1.0, SHEET_MAX_SCALE) } else { 1.0 };
            let size = egui::vec2(w * scale, h * scale);
            let mut min = target_room.center() - size * 0.5;
            min.x = min.x.clamp(target_room.left(), (target_room.right() - size.x).max(target_room.left()));
            min.y = min.y.clamp(target_room.top(), (target_room.bottom() - size.y).max(target_room.top()));
            let target = egui::emath::TSTransform { scaling: scale, translation: min.to_vec2() - own.min.to_vec2() * scale };
            let current = ctx.layer_transform_to_global(layer).unwrap_or(egui::emath::TSTransform::IDENTITY);
            if (current.translation - target.translation).length_sq() > 0.25 || (current.scaling - target.scaling).abs() > 0.001 {
                ctx.set_transform_layer(layer, target);
                ctx.request_repaint();
            }
            let landed = target * own;
            sheet = Some((layer, landed, scale));
            dialog = Some((landed, 0.0));
            continue;
        }
        let shift = |min: f32, max: f32, from: f32, to: f32| {
            if min >= from - 0.5 && max <= to + 0.5 { 0.0 }
            else if max - min <= to - from { (to - max).min(0.0).max(from - min) }
            else { from - min }
        };
        // The margin is only for a window small enough to keep it. One that is as big as the screen itself cannot
        // stand 8 pt inside it: aligned to the margin's start it would hang 8 pt off the far edge, which is the
        // overhang this whole function exists to prevent. Such a one is moved against the screen's own edges.
        let (wx0, wx1) = if own.width() <= bounds.width() + 0.5 { (bounds.left(), bounds.right()) } else { (screen.left(), screen.right()) };
        let (wy0, wy1) = if own.height() <= bounds.height() + 0.5 { (bounds.top(), bounds.bottom()) } else { (screen.top(), screen.bottom()) };
        let offset = egui::vec2(
            shift(own.left(), own.right(), wx0, wx1),
            shift(own.top(), own.bottom(), wy0, wy1),
        );
        let target = egui::emath::TSTransform::from_translation(offset);
        let current = ctx.layer_transform_to_global(layer).unwrap_or(egui::emath::TSTransform::IDENTITY);
        if (current.translation - target.translation).length_sq() > 0.25 || current.scaling != target.scaling {
            ctx.set_transform_layer(layer, target);
            ctx.request_repaint();
        }
        let landed = target * own;
        // The window the overlay stack names as the dialog: the layer shown nearest the rect it reports.
        if let Some(wanted) = wanted {
            let off = (own.min - wanted.min).length() + (own.max - wanted.max).length();
            if off < 48.0 && dialog.is_none_or(|seen: (egui::Rect, f32)| off < seen.1) {
                dialog = Some((landed, off));
            }
        }
    }
    ctx.data_mut(|d| {
        if let Some((rect, _)) = dialog {
            d.insert_temp(dialog_rect_id(), rect);
        } else {
            d.remove::<egui::Rect>(dialog_rect_id());
        }
        match sheet {
            Some((layer, _, _)) => {
                d.insert_temp(dialog_layer_id(), layer);
            }
            None => {
                d.remove::<egui::LayerId>(dialog_layer_id());
            }
        }
    });
    // What became of the window in the middle of the screen, once per window rather than every frame: whether it
    // was made a sheet, how big it was before and after, and by how much it was grown. The window's own name is
    // the dialog's title, which is the app's word, and it is not written here at all — the rect and the scale say
    // what the system did.
    let now = sheet.map(|(layer, landed, scale)| (layer.id, landed, scale));
    let before: Option<(egui::Id, egui::Rect, f32)> = ctx.data(|d| d.get_temp(sheet_note_id()));
    if now.map(|(id, _, _)| id) != before.map(|(id, _, _)| id) || now.map(|(_, _, s)| s) != before.map(|(_, _, s)| s) {
        let said = match now {
            Some((_, landed, scale)) => format!(
                "ui: the window in the middle of the screen is a sheet now: {:.0}x{:.0} pt at {:.0},{:.0}, in a room of {:.0}x{:.0} on a {:.0}x{:.0} screen, grown x{scale:.3}",
                landed.width(),
                landed.height(),
                landed.left(),
                landed.top(),
                room.width(),
                room.height(),
                screen.width(),
                screen.height()
            ),
            None => "ui: the window in the middle of the screen closed".to_owned(),
        };
        crate::diag_line(move || said);
        ctx.data_mut(|d| match now {
            Some(value) => {
                d.insert_temp(sheet_note_id(), value);
            }
            None => {
                d.remove::<(egui::Id, egui::Rect, f32)>(sheet_note_id());
            }
        });
    }
}

/// The sheet last written to the diagnostic log, so each window is written once and not sixty times a second.
fn sheet_note_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-sheet-note")
}
