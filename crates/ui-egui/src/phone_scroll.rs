//! A finger's drag on the phone is a scroll.
//!
//! The framework's scroll regions move with the wheel, with a scroll bar's thumb or track, with the scroll strips and
//! with a drag in an edge band — never with a finger dragged across their content (8.6: scrolling is scroll parts, and
//! `egui::ScrollArea`, whose own drag-to-scroll is the exception, is refused by the contract). So on the phone a swipe
//! across the Home page or a sheet moved nothing at all: a tester reported that scrolling did not work, "in many other
//! places too".
//!
//! The bridge reads a pass's events before egui does and turns a finger's drag over a region the phone says scrolls into
//! the wheel those regions take. A drag that stays under [`SLOP`] is a tap and passes untouched, so every button, row and
//! slider on the phone keeps its press. A drag past the slop ends the press outside the screen — the widget under the
//! finger therefore fires no click, as a list on a phone does not select the row a swipe started on — and the rest of the
//! gesture's pointer events are swallowed, so the finger only scrolls.

use egui::{Event, Pos2, Rect, TouchPhase, Vec2, pos2, vec2};

/// The distance a finger must travel before its press is a scroll rather than a tap, in points. The old layout's strip
/// used 11; a page's scroll wants a little less, so a slow swipe still scrolls.
const SLOP: f32 = 8.0;

/// Where the press that may become a scroll went, kept between passes: the events of one pass never hold a whole
/// gesture.
#[derive(Clone, Copy, Debug, Default)]
struct Drag {
    /// Where the press landed, while it is still a press.
    origin: Option<Pos2>,
    /// The finger's last position, which the next move's travel is measured from.
    last: Pos2,
    /// The finger has travelled past [`SLOP`]: the press is a scroll.
    dragging: bool,
    /// The press was ended off-screen, so the release that would have made it a click is not sent again.
    ended: bool,
}

/// The id the drag is kept under: one gesture at a time, so one slot.
fn drag_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-scroll-drag")
}

/// The id the scrollable regions are kept under.
fn regions_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-scroll-regions")
}

/// Records the regions a finger's drag scrolls this pass: the whole room under a sheet, and the picture's room (the Home
/// page) when no sheet is up. The canvas is never one of them — a drag there is the tool's, and the virtual mouse's.
pub(crate) fn record(ctx: &egui::Context, regions: Vec<Rect>) {
    ctx.data_mut(|d| d.insert_temp(regions_id(), regions));
}

/// This pass's events, with a finger's drag over the regions of the last pass become the wheel a scroll region takes.
pub(crate) fn fold_recorded(ctx: &egui::Context, events: Vec<Event>) -> Vec<Event> {
    let regions = regions(ctx);
    if events.is_empty() || regions.is_empty() {
        return events;
    }
    fold(ctx, events, &regions)
}

/// The regions recorded by the last pass.
fn regions(ctx: &egui::Context) -> Vec<Rect> {
    ctx.data(|d| d.get_temp::<Vec<Rect>>(regions_id())).unwrap_or_default()
}

/// Whether a press at `at` landed in a region a finger's drag scrolls. A press with no region recorded yet — the first
/// pass, before the chrome ran — scrolls nothing.
fn scrolls_at(regions: &[Rect], at: Pos2) -> bool {
    regions.iter().any(|region| region.contains(at))
}

/// A press ended off the screen: the widget that took the press does not see the release where it began, so the drag
/// that scrolled is not also a click on whatever the finger started on.
fn off_screen() -> Pos2 {
    pos2(-10_000.0, -10_000.0)
}

/// The wheel one step of a finger's travel asks for: the content moves with the finger, so the delta is the finger's own.
fn wheel(delta: Vec2, phase: TouchPhase) -> Event {
    Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase, modifiers: Default::default(), source: egui::MouseWheelSource::Trackpad }
}

/// Turns this pass's `events` into what egui should see: the same events, with a finger's drag over a scrollable region
/// become the wheel a scroll region takes. `regions` are the ones [`record`] kept from the last pass.
pub(crate) fn fold(ctx: &egui::Context, events: Vec<Event>, regions: &[Rect]) -> Vec<Event> {
    let mut drag: Drag = ctx.data(|d| d.get_temp(drag_id())).unwrap_or_default();
    let mut out: Vec<Event> = Vec::with_capacity(events.len());
    // Whether the gesture ended in this pass: a tap's lift, or the scroll's.
    let mut lift = false;
    for event in events {
        match event {
            // A finger's press arms the gesture, if it landed in a region that scrolls.
            Event::Touch { phase: TouchPhase::Start, pos, .. } | Event::PointerButton { pos, pressed: true, .. } => {
                if drag.origin.is_none() && scrolls_at(regions, pos) {
                    drag = Drag { origin: Some(pos), last: pos, dragging: false, ended: false };
                }
                out.push(event);
            }
            // A finger's move is the scroll while the press is one.
            Event::Touch { phase: TouchPhase::Move, pos, .. } if drag.origin.is_some() => {
                if drag.dragging {
                    advance(&mut drag, pos, &mut out, ctx);
                } else {
                    out.push(event);
                }
            }
            Event::PointerMoved(pos) if drag.origin.is_some() && drag.dragging => advance(&mut drag, pos, &mut out, ctx),
            // The lift: a scroll's is swallowed and closes the wheel's gesture; a tap's passes both its halves on.
            Event::Touch { phase: TouchPhase::End | TouchPhase::Cancel, .. } | Event::PointerButton { pressed: false, .. } if drag.dragging => {
                lift = true;
                if drag.ended {
                    // The press was ended off the screen already; its own lift is the last thing egui needs.
                    out.push(event);
                    drag.ended = false;
                } else {
                    out.push(wheel(Vec2::ZERO, TouchPhase::End));
                    out.push(Event::PointerGone);
                }
            }
            other => {
                if matches!(other, Event::Touch { phase: TouchPhase::End | TouchPhase::Cancel, .. } | Event::PointerButton { pressed: false, .. }) {
                    lift = true;
                }
                out.push(other);
            }
        }
    }
    if lift {
        drag = Drag::default();
    }
    ctx.data_mut(|d| d.insert_temp(drag_id(), drag));
    out
}

/// One step of a finger's travel: past the slop it becomes a scroll — the press ends off the screen so no widget under
/// it runs a click, and every step after it is a wheel of the finger's own travel.
fn advance(drag: &mut Drag, pos: Pos2, out: &mut Vec<Event>, ctx: &egui::Context) {
    let Some(origin) = drag.origin else { return };
    if !drag.dragging {
        let travel = pos - origin;
        if travel.length() > SLOP {
            drag.dragging = true;
            drag.last = pos;
            out.push(wheel(travel, TouchPhase::Start));
            out.push(Event::PointerButton { pos: off_screen(), button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
            out.push(Event::PointerGone);
            drag.ended = true;
            ctx.request_repaint();
        } else {
            out.push(Event::PointerMoved(pos));
        }
        return;
    }
    let travel = pos - drag.last;
    drag.last = pos;
    if travel != Vec2::ZERO {
        out.push(wheel(travel, TouchPhase::Move));
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> egui::Context {
        egui::Context::default()
    }

    fn touch(phase: TouchPhase, pos: Pos2) -> Event {
        Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None }
    }

    fn press(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
    }

    fn wheels(events: &[Event]) -> Vec<f32> {
        events
            .iter()
            .filter_map(|event| match event {
                Event::MouseWheel { delta, .. } => Some(delta.y),
                _ => None,
            })
            .collect()
    }

    /// A press that stays put is a tap: every event reaches egui as it came, and no wheel is made.
    #[test]
    fn a_tap_is_not_a_scroll() {
        let ctx = ctx();
        let region = Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0));
        let at = pos2(200.0, 300.0);
        let first = fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[region]);
        assert!(wheels(&first).is_empty(), "no wheel before the finger moves: {first:?}");
        let second = fold(&ctx, vec![Event::PointerMoved(at + vec2(0.0, 3.0))], &[region]);
        assert!(wheels(&second).is_empty(), "a drift under the slop is still a tap: {second:?}");
        assert!(second.iter().any(|e| matches!(e, Event::PointerMoved(_))), "the tap's move reaches egui: {second:?}");
    }

    /// A drag over a scrollable region is a wheel of the finger's travel, and the press that started it ends off-screen
    /// so the row under the finger is not also clicked.
    #[test]
    fn a_drag_scrolls_and_does_not_click() {
        let ctx = ctx();
        let region = Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0));
        let at = pos2(200.0, 500.0);
        fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[region]);
        // The finger moves up the screen by 40 pt: the content follows it up, so the wheel is up too.
        let moved = fold(&ctx, vec![touch(TouchPhase::Move, at - vec2(0.0, 40.0)), Event::PointerMoved(at - vec2(0.0, 40.0))], &[region]);
        assert_eq!(wheels(&moved), vec![-40.0], "the drag is the wheel of the finger's travel: {moved:?}");
        assert!(
            moved.iter().any(|e| matches!(e, Event::PointerButton { pressed: false, pos, .. } if *pos == off_screen())),
            "the press ends off the screen, so no click fires: {moved:?}"
        );
        assert!(!moved.iter().any(|e| matches!(e, Event::PointerMoved(_))), "the finger's own moves do not reach egui while it scrolls: {moved:?}");
        // The lift closes the gesture without any more travel.
        let lifted = fold(&ctx, vec![touch(TouchPhase::End, at - vec2(0.0, 40.0)), press(at - vec2(0.0, 40.0), false)], &[region]);
        assert!(wheels(&lifted).iter().all(|dy| *dy == 0.0), "the lift adds no travel: {lifted:?}");
    }

    /// A drag that starts off a scrollable region — the canvas, or a bar — is the tool's or the bar's, and no wheel.
    #[test]
    fn a_drag_outside_the_regions_scrolls_nothing() {
        let ctx = ctx();
        let region = Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0));
        let at = pos2(200.0, 40.0);
        fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[region]);
        let moved = fold(&ctx, vec![Event::PointerMoved(at - vec2(0.0, 60.0))], &[region]);
        assert!(wheels(&moved).is_empty(), "a press above the region is not a scroll: {moved:?}");
        assert!(moved.iter().any(|e| matches!(e, Event::PointerMoved(_))), "and its move reaches egui: {moved:?}");
    }
}
