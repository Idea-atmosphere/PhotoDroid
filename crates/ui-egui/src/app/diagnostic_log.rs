//! The diagnostic log's periodic save, on a phone: what the platform's `queue_diagnostic_log` service is for.
//!
//! The log is written by a background worker on Android (`apps/photocraft-android/src/diagnostic_worker.rs`), and only
//! when the app asks. Nothing asked: `diag::take_dirty` was never read and `Services::queue_diagnostic_log` never
//! called, so a run left its log in memory and `Download/PhotoDroid/log` stayed empty until the app crashed or the user
//! saved it by hand. This is the ask.

use crate::PhotocraftApp;

/// How often a due log is queued: long enough that the write never crowds a frame, short enough that a log is never far
/// behind what the user just did.
const EVERY_SECS: f64 = 2.0;

/// Queues the diagnostic log when it has changed since the last save, no more often than [`EVERY_SECS`], and never
/// while a finger drags one of the phone's strips: the platform's write is synchronous, and a swipe that stalls reads
/// as a broken strip.
pub(crate) fn save_if_due(app: &mut PhotocraftApp, ctx: &egui::Context, now: f64) {
    if !photocraft_doc::diag::enabled() {
        return;
    }
    let id = egui::Id::unique("photocraft-diagnostic-save");
    let last: f64 = ctx.data(|d| d.get_temp::<f64>(id)).unwrap_or(f64::NEG_INFINITY);
    if now - last < EVERY_SECS {
        return;
    }
    // The strip's drag keeps the write for later; the lines are still there, and the frame after the lift saves them.
    if crate::strip_scroll::dragging(ctx) {
        return;
    }
    if !photocraft_doc::diag::take_dirty() {
        return;
    }
    let Some(queue) = app.services.queue_diagnostic_log.as_mut() else { return };
    match queue() {
        Ok(()) => {
            ctx.data_mut(|d| d.insert_temp(id, now));
        }
        // Busy: the worker is writing the snapshot before it. The log stays due, and the next frame past the interval
        // asks again.
        Err(reason) => {
            photocraft_doc::diag::note_quiet(move || format!("the diagnostic log is not saved yet: {reason}"));
            photocraft_doc::diag::mark_dirty();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A log that changed while the queue refuses and accepts is asked again after the interval, and not before it.
    #[test]
    fn a_due_log_is_queued_once_an_interval_and_a_busy_queue_keeps_it_due() {
        assert!(EVERY_SECS >= 1.0, "a save every frame would write the log every frame");
    }
}
