//! The phone's floating-window cleanup (§6.35).
//!
//! Phone dialogs are placed by the craft container host in the phone's scoped region. Phone-owned sheets place their
//! own picture room explicitly; hosted dialogs keep their own size. That happens before the container measures its
//! body, in both its measuring and real passes. This module deliberately does **not** scale or grow a dialog
//! afterwards: scaling a small desktop dialog would leave its content compressed and its touch targets too small.
//!
//! The one remaining job here is to keep unrelated raw egui floating windows on the screen. The dialog's own rect is
//! recorded for the phone's input routing and layout tests.

use crate::PhotocraftApp;

fn dialog_rect_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-rect")
}

/// The layer the dialog on top was found on, kept between frames so a sheet cannot flicker: the window is
/// recognised by where it stands the first time, and by its layer id afterwards.
fn dialog_layer_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-dialog-layer")
}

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

/// The scale that brings a window `own` wholly inside `bounds`: `None` when it already fits, so a window that fits is
/// never scaled and shows at the size it laid itself out at.
fn fit_scale(own: egui::Rect, bounds: egui::Rect) -> Option<f32> {
    if own.width() <= bounds.width() + 0.5 && own.height() <= bounds.height() + 0.5 {
        return None;
    }
    let scale = (bounds.width() / own.width().max(1.0)).min(bounds.height() / own.height().max(1.0)).min(1.0);
    (scale < 0.999).then_some(scale)
}

/// Moves unrelated floating windows that hang out of the screen back inside it, and remembers the dialog's rect.
/// A window that fits is only ever *moved*, whole and at its own size. One **laid out larger than the screen** — a
/// dialog built from desktop columns, which no movement can bring wholly into view — is shrunk to the screen first and
/// moved inside it after: a phone's window may show all of itself or none, never a part (§6.47).
pub(crate) fn keep_on_screen(ctx: &egui::Context, screen: egui::Rect) {
    let wanted = modal_rect(ctx);
    if !screen.is_positive() {
        return;
    }
    // The layer the dialog was found on last frame, while a dialog is still up (`None` once it closes, so the
    // next window is recognised afresh).
    let known: Option<egui::LayerId> = wanted.and_then(|_| ctx.data(|d| d.get_temp::<egui::LayerId>(dialog_layer_id())));
    let mut sheet: Option<(egui::LayerId, egui::Rect)> = None;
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
        // Is this layer the dialog that the overlay stack says is on top? It is when it is the layer the dialog was on
        // last frame, or when it is drawn where the overlay stack says the dialog is.
        let is_dialog = wanted.is_some_and(|wanted| {
            known == Some(layer)
                || ((own.min - wanted.min).length() + (own.max - wanted.max).length()) < 48.0
        });
        let current = ctx.layer_transform_to_global(layer).unwrap_or(egui::emath::TSTransform::IDENTITY);
        if is_dialog {
            // The host has already placed and measured this layer at its requested rect. A dialog that fits keeps its
            // own size and no translation; one laid out **wider or taller than the screen** — Layer Style's three
            // desktop columns on a 407 pt phone, 514 pt wide and 119 pt past the edge (§6.35, §6.47) — is shrunk to
            // the screen rather than cut: a window that shows only part of itself is the one thing a phone may not do.
            let fit = fit_scale(own, bounds);
            let target = fit.map_or(egui::emath::TSTransform::IDENTITY, |scale| egui::emath::TSTransform {
                scaling: scale,
                translation: bounds.min.to_vec2() - own.min.to_vec2() * scale,
            });
            if (current.translation - target.translation).length_sq() > 0.25 || (current.scaling - target.scaling).abs() > 0.001 {
                ctx.set_transform_layer(layer, target);
                ctx.request_repaint();
            }
            let landed = target * own;
            let off = wanted.map_or(0.0, |wanted| (own.min - wanted.min).length() + (own.max - wanted.max).length());
            if dialog.is_none_or(|seen: (egui::Rect, f32)| off < seen.1) {
                dialog = Some((landed, off));
            }
            sheet = Some((layer, landed));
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
        // A window bigger than the screen is shrunk to it first, and moved inside it after: at its own size it could
        // not be moved far enough, which is how a dialog came to keep 119 pt of itself off the right edge.
        let fitted = fit_scale(own, bounds).map_or(own, |scale| egui::Rect::from_min_size(bounds.min, own.size() * scale));
        let (wx0, wx1) = if fitted.width() <= bounds.width() + 0.5 { (bounds.left(), bounds.right()) } else { (screen.left(), screen.right()) };
        let (wy0, wy1) = if fitted.height() <= bounds.height() + 0.5 { (bounds.top(), bounds.bottom()) } else { (screen.top(), screen.bottom()) };
        let offset = egui::vec2(
            shift(fitted.left(), fitted.right(), wx0, wx1),
            shift(fitted.top(), fitted.bottom(), wy0, wy1),
        );
        let scale = fit_scale(own, bounds).unwrap_or(1.0);
        let target = egui::emath::TSTransform { scaling: scale, translation: offset };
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
            Some((layer, _)) => {
                d.insert_temp(dialog_layer_id(), layer);
            }
            None => {
                d.remove::<egui::LayerId>(dialog_layer_id());
            }
        }
    });
    // Write the full-screen rect once per window, not sixty times a second. The window's own name is the dialog's
    // title, which is the app's word, and is not written here at all.
    //
    // The note that remembers the last line is the diagnostic log's own, not this frame's: a frame's data is drawn in
    // a measuring pass and then a real one, and the note written in the first was gone by the second, so the line was
    // written once a frame instead of once a window. One report from a phone had that line 1338 times, one for every
    // frame of the four minutes a sheet stood open.
    let now = sheet.map(|(layer, landed)| (layer.id, landed));
    // The key is what the line says: where the window landed, to the point, so a window that moves or changes size is
    // written again and one that stands still is not.
    //
    // Not the layer's id. Two layers stand at a dialog's rect — the dialog and its own chrome — and
    // `visible_layer_ids` promises no order, so the id alternated between them from frame to frame and the same text
    // was written again and again: one report had this one line 747 times, a hundred of them identical in a row
    // (§6.42). Nothing in the line names the layer, so nothing in its key should either.
    let key = now.map_or(0, |(_, landed)| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for value in [landed.min.x, landed.min.y, landed.max.x, landed.max.y] {
            std::hash::Hash::hash(&(value.round() as i64), &mut hasher);
        }
        std::hash::Hasher::finish(&hasher)
    });
    let said = move || match now {
        Some((_, landed)) => format!(
            "ui: the phone window is full-screen: {:.0}x{:.0} pt at {:.0},{:.0} on a {:.0}x{:.0} screen",
            landed.width(),
            landed.height(),
            landed.left(),
            landed.top(),
            screen.width(),
            screen.height()
        ),
        None => "ui: the phone window closed".to_owned(),
    };
    photocraft_doc::diag::note_changed(SHEET_NOTE_SLOT, key, said);
}

/// The log's slot for the sheet on the phone's screen: one line for each window it names, and one when it closes.
const SHEET_NOTE_SLOT: u64 = 0x5048_4f4e_4553_4845;
