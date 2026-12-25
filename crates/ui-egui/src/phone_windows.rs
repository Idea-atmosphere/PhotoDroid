//! The phone's dialogs (§6.35).
//!
//! Every window a phone shows has to be **wholly on its screen**, with its parts at a size a finger can see and hit.
//! Two things do that, and neither scales anything down:
//!
//! 1. **The dialogs lay themselves out for the screen.** The phone's theme sizes
//!    (`app/sizes_phone.json`, `app/sizes_phone_narrow.json`) set a dialog's least width and its paragraph wrap to
//!    what the screen holds, narrow the fields and the Color Picker's square with them, and give the footer's buttons
//!    a finger's height. A dialog is then built at that width, so nothing in it is squeezed or shrunk to fit.
//! 2. **Whatever still hangs out is moved in.** [`keep_on_screen`] shifts every floating window back inside the
//!    screen, so nothing is cut off at an edge.
//!
//! The phone's own two dialogs — the menu sheet and the font sheet — are placed at the screen's room outright
//! ([`full_screen`]).

use crate::PhotocraftApp;

/// The rect the phone's own dialogs are shown at: the room they are drawn in, so they open over the whole picture
/// instead of a small box in its middle.
pub(crate) fn full_screen(room: egui::Rect) -> impl FnOnce(craft::ui::contract::Overlay) -> craft::ui::contract::Overlay {
    move |overlay| overlay.placed(room).movable(false).resizable(false)
}

fn dialog_rect_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-rect")
}

/// Where the dialog over the phone's picture stands now, once it was moved onto the screen (`None` when none is up).
/// The bars keep clear of it, and a swipe inside it is the dialog's.
pub fn dialog_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(dialog_rect_id()))
}

/// One pass of the phone's windows, after the framework's host has drawn every dialog it holds.
pub(crate) fn run(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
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
/// could not be reached. Nothing is scaled: a window that fits is moved whole, and one larger than the screen keeps
/// its start (its title and its first rows) in sight.
pub(crate) fn keep_on_screen(ctx: &egui::Context, screen: egui::Rect) {
    let wanted = modal_rect(ctx);
    if !screen.is_positive() {
        return;
    }
    let shown: Vec<(egui::LayerId, egui::Rect, egui::Rect)> = ctx.memory(|memory| {
        memory
            .areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|layer| matches!(layer.order, egui::Order::Foreground | egui::Order::Tooltip))
            .filter_map(|layer| {
                // The rect the layer asks for, and the one it is shown at under the shift it was already given.
                let own = memory.area_rect(layer.id)?;
                let now = memory.to_global.get(&layer).map_or(own, |by| *by * own);
                Some((layer, own, now))
            })
            .collect()
    });
    let mut dialog = None;
    for (layer, own, now) in shown {
        let shift = |min: f32, max: f32, from: f32, to: f32| {
            if min >= from - 0.5 && max <= to + 0.5 {
                0.0
            } else if max - min <= to - from {
                (to - max).min(0.0).max(from - min)
            } else {
                // Larger than the screen: its start, with the title, stays in sight.
                from - min
            }
        };
        let by = egui::vec2(
            shift(now.left(), now.right(), screen.left(), screen.right()),
            shift(now.top(), now.bottom(), screen.top(), screen.bottom()),
        );
        let mut landed = now;
        if by != egui::Vec2::ZERO {
            let by = egui::emath::TSTransform::from_translation(by);
            if ctx.layer_transform_to_global(layer).unwrap_or(egui::emath::TSTransform::IDENTITY) != by {
                ctx.set_transform_layer(layer, by);
                ctx.request_repaint();
            }
            landed = by * now;
        }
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
    });
}
