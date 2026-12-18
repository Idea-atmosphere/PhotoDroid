//! Whether a finger is dragging one of the phone's strips sideways. The strips scroll with an egui `ScrollArea`, which
//! keeps its own drag; what a caller outside the strip's pass needs is that one bit, kept in the context's data.

/// The id a strip's drag is recorded under.
fn dragging_id() -> egui::Id {
    egui::Id::unique("photocraft-strip-dragging")
}

/// Records that a strip is (`on`) or is not being dragged, for this frame.
pub(crate) fn set_dragging(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| {
        if on {
            d.insert_temp(dragging_id(), true);
        } else {
            d.remove::<bool>(dragging_id());
        }
    });
}

/// Whether a finger is dragging a strip now.
pub(crate) fn dragging(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(dragging_id())).unwrap_or(false)
}
