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
    // A dialog whose window is taller than the screen keeps its own OK and Cancel below the glass; the phone answers them
    // in a row at the screen's foot (§6.53).
    crate::phone_extra::oversized_dialog_buttons(app, &ctx);
}

/// The rect of the dialog on top, as the framework's overlay stack reports it (`None` when no dialog is up).
fn modal_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    modal_entry(ctx).map(|(rect, _)| rect)
}

/// The top modal's rect and the id of its actual egui area. The area id is derived by craft's overlay host as
/// `sub(entry.id, "area")`; using it avoids mistaking a modal's cover or chrome for the window that owns the title band.
fn modal_entry(ctx: &egui::Context) -> Option<(egui::Rect, egui::Id)> {
    use craft::ui::runtime::overlay::{self, Rank};
    let mut entry = overlay::entry(ctx, overlay::top(ctx)?)?;
    if !matches!(entry.rank, Rank::Modal { .. } | Rank::ModalChrome) || entry.exiting {
        return None;
    }
    while let Some(parent) = entry.parent.and_then(|parent| overlay::entry(ctx, parent)) {
        entry = parent;
    }
    let area = craft::ui::runtime::memory::sub(entry.id, "area");
    Some((entry.rect, area))
}

/// The foreground/tooltip areas the framework shown last pass left in egui's memory, with their rects in their own
/// layer space. Before the dialogs run those are last pass's rects; afterwards they include the pass just drawn.
fn shown_layers(ctx: &egui::Context) -> Vec<(egui::LayerId, egui::Rect)> {
    ctx.memory(|memory| {
        memory.areas().visible_layer_ids().into_iter()
            .filter(|layer| matches!(layer.order, egui::Order::Foreground | egui::Order::Tooltip))
            .filter_map(|layer| Some((layer, memory.area_rect(layer.id)?)))
            .collect()
    })
}

/// Select one layer for the dialog before applying any transform. A modal can have a cover and a chrome layer with the
/// same or a nearby rect; letting each of them claim `is_dialog` would zoom one and report another as the dialog's rect.
fn identify_dialog(
    ctx: &egui::Context,
    shown: &[(egui::LayerId, egui::Rect)],
    wanted: Option<egui::Rect>,
    wanted_area: Option<egui::Id>,
) -> Option<egui::LayerId> {
    // The layer the dialog was found on last frame, while a dialog is still up (`None` once it closes, so the
    // next window is recognised afresh). It is only a fallback: the overlay entry's own area id is authoritative.
    let known: Option<egui::LayerId> = wanted.and_then(|_| ctx.data(|d| d.get_temp::<egui::LayerId>(dialog_layer_id())));
    let identified = wanted_area.and_then(|area| shown.iter().find(|(layer, _)| layer.id == area).map(|(layer, _)| *layer));
    let mut nearest: Option<(f32, egui::LayerId)> = None;
    if identified.is_none() {
        for (layer, own) in shown {
            if let Some(wanted) = wanted {
                let off = (own.min - wanted.min).length() + (own.max - wanted.max).length();
                if off < 48.0 && nearest.is_none_or(|(best, _)| off < best) {
                    nearest = Some((off, *layer));
                }
            }
        }
    }
    identified
        .or_else(|| nearest.map(|(_, layer)| layer))
        .or_else(|| known.filter(|known| shown.iter().any(|(layer, _)| layer == known)))
}

/// Applies the dialog's pinch-zoom transform **before** the host lays out and clips the dialog.
///
/// `set_transform_layer` is sticky in egui's memory, so the host's `show_layer` reads it to un-transform the layer's
/// clip rect before the dialog's widgets are laid out. Applying the new zoom after `run_dialogs` left that clip one
/// frame behind the transform egui used to paint the shapes, so the first frame of a pinch/zoom still cropped the
/// desktop-sized dialog to the unscaled phone screen.
pub(crate) fn before_dialogs(ctx: &egui::Context) {
    crate::phone::set_on(ctx, true);
    let screen = ctx.content_rect();
    if !screen.is_positive() {
        return;
    }
    let wanted = modal_rect(ctx);
    let wanted_area = wanted.and_then(|_| modal_entry(ctx).map(|(_, area)| area));
    let shown = shown_layers(ctx);
    let Some(layer) = identify_dialog(ctx, &shown, wanted, wanted_area) else { return; };
    let Some(own) = shown.iter().find(|(shown_layer, _)| *shown_layer == layer).map(|(_, own)| *own) else { return; };
    let target = dialog_transform(ctx, screen, layer, own);
    let current = ctx.layer_transform_to_global(layer).unwrap_or(egui::emath::TSTransform::IDENTITY);
    if (current.translation - target.translation).length_sq() > 0.25 || (current.scaling - target.scaling).abs() > 0.001 {
        ctx.set_transform_layer(layer, target);
        ctx.request_repaint();
    }
    ctx.data_mut(|d| {
        d.insert_temp(dialog_layer_id(), layer);
        d.insert_temp(dialog_rect_id(), target * own);
    });
}

/// The screen transform of the pinch-zoomed dialog layer `layer`, whose own rect is `own`.
///
/// §6.47 tried scaling a window laid out larger than the screen (Layer Style is 647 pt wide on a 407 pt phone). It
/// scaled the *chrome* layer and left the window's own, so the dialog was drawn at 391 pt from a 647 pt layout — the
/// page column clipped away rather than brought into view — and `popup_over`, which the swipe bridge trusts, began
/// reporting the scaled rect instead of the window's, so a finger's swipe on the dialog's right side was not a swipe
/// at all and the rows under it took the drag (§6.48). A window made to fit has to be laid out to fit; it cannot be
/// squeezed after.
/// The user's own zoom (§6.54): the whole window — title, body and buttons — scales about its top-left corner, so a
/// window too big for the phone can be made small enough to see whole, by the user's hand, on the user's terms. The
/// rect the rest of the phone reasons about is the screen-space one, `target * own`, and egui maps the finger into the
/// layer's own space from the same transform, so a scaled window is as pressable as an unscaled one — which is what
/// §6.47 got wrong when it scaled one layer and reported the other's rect.
fn dialog_transform(ctx: &egui::Context, screen: egui::Rect, layer: egui::LayerId, own: egui::Rect) -> egui::emath::TSTransform {
    let margin = 8.0;
    let bounds = if screen.width() > margin * 4.0 && screen.height() > margin * 4.0 { screen.shrink(margin) } else { screen };
    let current = ctx.layer_transform_to_global(layer).unwrap_or(egui::emath::TSTransform::IDENTITY);
    let zoom = crate::phone_extra::dialog_zoom(ctx);
    let touching = ctx.input(|i| i.any_touches());
    // The pinch (§6.57): two fingers over the window scale it as a photo is scaled — the point between the
    // fingers stays between them, and the fingers' travel carries the window with them. The pinch is the
    // window's own zoom now; the row's `−` and `+` are gone (§6.55).
    if let Some(multi) = ctx.input(|i| i.multi_touch()) {
        // The last displayed rect is the hit target the fingers saw. Craft may already have changed the
        // layer's raw placement for a title-band drag this pass; `current * own` would then describe a
        // different rectangle from the one the pinch started on, and a valid pinch would be ignored.
        let landed_now = dialog_rect(ctx).unwrap_or(current * own);
        let center = multi.center_pos;
        if landed_now.is_positive() && landed_now.expand(8.0).contains(center) {
            let zoom_new = (zoom * multi.zoom_delta).clamp(crate::phone_extra::ZOOM_MIN, crate::phone_extra::ZOOM_MAX);
            // Do not snap in the middle of a gesture. If this delta crosses `1`, the next delta must multiply
            // the accumulated zoom, not start again from the snapped value; otherwise the last steps of a
            // spread are lost and the window is left slightly off its own size. The snap below runs after the
            // last contact lifts instead.
            crate::phone_extra::set_dialog_zoom(ctx, zoom_new);
            if (zoom_new - 1.0).abs() >= 0.001 {
                // The window's own point the fingers' centre stood over last frame, and the screen point the
                // new scale must keep it at — the centre the fingers have moved it to.
                let centre_prev = center - multi.translation_delta;
                let point = (centre_prev.to_vec2() - current.translation) / current.scaling;
                let anchor = (center.to_vec2() - point * zoom_new) / (1.0 - zoom_new);
                crate::phone_extra::set_dialog_zoom_anchor(ctx, Some(anchor.to_pos2()));
            }
            ctx.request_repaint();
        }
    }
    if !touching && (crate::phone_extra::dialog_zoom(ctx) - 1.0).abs() < 0.001 {
        crate::phone_extra::reset_dialog_zoom(ctx);
    }
    let zoom = crate::phone_extra::dialog_zoom(ctx);
    let zoomed = (zoom - 1.0).abs() >= 0.001;
    let mut target = if !zoomed {
        egui::emath::TSTransform::IDENTITY
    } else {
        // The zoom keeps the anchor still — the pinch's own centre — or, when no pinch set one, the middle of
        // the part of the window the screen shows. A window made smaller gathers toward what the user is
        // looking at, never toward a corner it was dragged past: the device log's zoomed window stood at
        // −117, 43 at every scale, cut on both edges however small it went (§6.57).
        let visible = (current * own).intersect(screen);
        let at = crate::phone_extra::dialog_zoom_anchor(ctx)
            .unwrap_or_else(|| if visible.is_positive() { visible.center() } else { own.center() });
        egui::emath::TSTransform::new(at.to_vec2() * (1.0 - zoom), zoom)
    };
    let mut landed = target * own;
    if zoomed {
        // Once the scaled window fits, keep it wholly on the glass, just as picture zoom keeps the picture in
        // view. Preserving the pinch centre alone could leave its left edge at −117 after every zoom-out.
        // Change the anchor with the translation, or the next pass would compute the unclamped rect again.
        if landed.width() <= bounds.width() {
            let dx = if landed.left() < bounds.left() {
                bounds.left() - landed.left()
            } else if landed.right() > bounds.right() {
                bounds.right() - landed.right()
            } else {
                0.0
            };
            target.translation.x += dx;
            landed = target * own;
        }
        if landed.height() <= bounds.height() {
            let dy = if landed.top() < bounds.top() {
                bounds.top() - landed.top()
            } else if landed.bottom() > bounds.bottom() {
                bounds.bottom() - landed.bottom()
            } else {
                0.0
            };
            target.translation.y += dy;
            landed = target * own;
        }
        crate::phone_extra::set_dialog_zoom_anchor(ctx, Some((target.translation / (1.0 - zoom)).to_pos2()));
    }
    target
}

/// Moves floating windows that fit the screen back inside it, and remembers the dialog's rect.
/// The dialog's transform was already applied by [`before_dialogs`]; here its rect is read from the pass just drawn,
/// and a window that is not the dialog is only ever *moved*, and only while it fits: one **larger than the screen** is
/// left exactly where the user put it, so a phone's window is a floating window that is dragged to the side it is
/// wanted on (§6.49).
pub(crate) fn keep_on_screen(ctx: &egui::Context, screen: egui::Rect) {
    let wanted = modal_rect(ctx);
    let wanted_area = wanted.and_then(|_| modal_entry(ctx).map(|(_, area)| area));
    if !screen.is_positive() {
        return;
    }
    let mut sheet: Option<(egui::LayerId, egui::Rect)> = None;
    let margin = 8.0;
    let bounds = if screen.width() > margin * 4.0 && screen.height() > margin * 4.0 { screen.shrink(margin) } else { screen };
    let shown = shown_layers(ctx);
    let dialog_layer = identify_dialog(ctx, &shown, wanted, wanted_area);
    let mut dialog = None;
    for (layer, own) in shown {
        let current = ctx.layer_transform_to_global(layer).unwrap_or(egui::emath::TSTransform::IDENTITY);
        if dialog_layer == Some(layer) {
            let landed = current * own;
            let off = wanted.map_or(0.0, |wanted| (own.min - wanted.min).length() + (own.max - wanted.max).length());
            dialog = Some((landed, off));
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
        // A window **larger than the screen** is left where the user put it (§6.49). Moving it to an edge was the
        // phone's old answer to an overhanging window, and it made the window *unmoveable*: every drag towards the other
        // edge was undone on the next pass, so the half of the dialog that stood off the screen could not be reached at
        // all. A dialog on a phone is a floating window, as on a desktop: it is dragged to the side it is needed on,
        // its title band always left to grab.
        if own.width() > bounds.width() + 0.5 || own.height() > bounds.height() + 0.5 {
            continue;
        }
        let (wx0, wx1) = (bounds.left(), bounds.right());
        let (wy0, wy1) = (bounds.top(), bounds.bottom());
        let offset = egui::vec2(
            shift(own.left(), own.right(), wx0, wx1),
            shift(own.top(), own.bottom(), wy0, wy1),
        );
        let target = egui::emath::TSTransform::from_translation(offset);
        if (current.translation - target.translation).length_sq() > 0.25 || current.scaling != target.scaling {
            ctx.set_transform_layer(layer, target);
            ctx.request_repaint();
        }
        let _landed = target * own;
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
