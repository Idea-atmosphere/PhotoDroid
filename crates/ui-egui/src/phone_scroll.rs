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
//!
//! Four things had to hold for that to work, and the first three did not (§6.13, §6.14 of `docs/phone-ui-rebuild.md`):
//!
//! 1. **The press has to reach a region.** The regions are recorded by the chrome, at the end of a pass, and read by the
//!    *next* pass's input hook. A pass that drew no chrome (the first one of a frame, or every frame of a screen whose
//!    body is memoized away) read nothing and folded nothing.
//! 2. **The wheel has to be delivered to a taker.** The framework hands the wheel to the layer under the pointer
//!    (`overlay::layer_under`), and a pointer that the gesture sent off the screen is on no layer at all: every share was
//!    dropped before a scroll region could see it. The pointer now stays where the finger is.
//! 3. **A swipe must not also be a click.** Because the pointer stays, the press it ends has to end *past* the click
//!    slop, or the row the swipe started on fires its click too. See [`SLOP`].
//! 4. **The regions must be the right ones**, and each must take the **axis it scrolls on**. Home is the page's own
//!    vertical region in the body's rect, a sheet is the sheet's column, the options row is a sideways bar, and the tool
//!    strip scrolls sideways in its own part (`strip_scroll`) without being a region at all. A sideways region handed a
//!    finger's vertical travel scrolled its own body down inside a clipping slot — the row's controls drifted out of
//!    reach and some of them seemed to vanish (§6.16).

use egui::{Event, Pos2, Rect, TouchPhase, Vec2, pos2, vec2};

/// The distance a finger must travel before its press is a scroll rather than a tap, in points.
///
/// egui has its own click slop (`InputOptions::max_click_dist`, 6 pt): a press released within it of where it went down is
/// a click, whatever the widget did in between. So a drag recognised at 4 pt would scroll *and* click the row it started
/// on. Recognising the drag a little past egui's slop keeps that from happening: by the time the wheel starts, egui has
/// already decided the press is a drag and will put no click to its release. Nine also leaves a thumb's drift on a 44 pt
/// button (a couple of points) a tap, which it has to be.
const SLOP: f32 = 9.0;

/// Where the press that may become a scroll went, kept between passes: the events of one pass never hold a whole
/// gesture.
#[derive(Clone, Copy, Debug)]
struct Drag {
    /// Where the press landed, while it is still a press.
    origin: Option<Pos2>,
    /// The finger's last position, which the next move's travel is measured from.
    last: Pos2,
    /// The finger has travelled past [`SLOP`]: the press is a scroll.
    dragging: bool,
    /// The press was ended where the finger left it, past the click slop: the release that would have made it a click is
    /// not sent again, and the lift ends the wheel's gesture.
    ended: bool,
    /// The region the press landed in, and with it the axis the finger's travel is spent on (§6.16). `None` while no
    /// gesture is armed.
    region: Option<Region>,
    /// The touch the gesture follows, and `None` while a mouse's press is the one followed. A gesture belongs to one
    /// contact: the phone's hands-on runs land two and three fingers at once, and a stray thumb's moves and lifts must
    /// not take the row over mid-scroll or end the gesture under the finger that is scrolling it (§6.23). The tool
    /// strip's own tracker has kept the same rule since §6.18.
    finger: Option<egui::TouchId>,
    /// Which way a scroll that could go both ways was locked when it began: `Some(true)` sideways, `Some(false)` up
    /// and down. Without the lock a thumb's wobble moved the rows from side to side while the page scrolled.
    sideways: Option<bool>,
}

impl Default for Drag {
    fn default() -> Self {
        Drag { origin: None, last: Pos2::ZERO, dragging: false, ended: false, region: None, finger: None, sideways: None }
    }
}

/// The id the drag is kept under: one gesture at a time, so one slot.
fn drag_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-scroll-drag")
}

/// The id the swipe's own line is kept under: where it began, and how far it has gone.
fn trail_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-scroll-trail")
}

/// Adds one step of the finger's travel to the swipe's line — the origin it began at, and the travel so far.
fn carry(ctx: &egui::Context, at: Pos2, travel: Vec2) {
    ctx.data_mut(|d| {
        let (origin, total) = d.get_temp::<(Pos2, Vec2)>(trail_id()).unwrap_or((at, Vec2::ZERO));
        d.insert_temp(trail_id(), (origin, total + travel));
    });
}

/// The swipe that just happened, once: where it began and how far it went. The log reads it (`avatar`), and nothing
/// else does; reading it here rather than in `fold` keeps one writer per line, so a swipe is in the file exactly once.
pub(crate) fn taken(ctx: &egui::Context) -> Option<(Pos2, Vec2)> {
    ctx.data_mut(|d| d.remove_temp::<(Pos2, Vec2)>(trail_id()))
}

/// The id the scrollable regions are kept under.
fn regions_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-scroll-regions")
}

/// A region a finger's drag scrolls, and the axis it scrolls on.
///
/// **The axis is the whole point** (§6.16). A bar across the screen — the options row — scrolls sideways: it lays its
/// members out in a row and hands the rest to a horizontal scroll. Handing it a finger's vertical travel too moved the
/// row *down*, out of a 56 pt slot that clips it: in the screenshot the whole row is dragged half its height above the
/// slot's top edge and its controls sit on a line nothing can reach. The tool strip never showed it, because the strip
/// is not a scroll region of the framework at all (it tracks its own drag), which is exactly why the user saw the strip
/// swipe work and the row above it fall apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Region {
    pub(crate) rect: Rect,
    /// The region's body takes the finger's sideways travel.
    pub(crate) horizontal: bool,
    /// The region's body takes the finger's up-and-down travel.
    pub(crate) vertical: bool,
}

impl Region {
    /// A region that scrolls vertically, as a page does.
    pub(crate) const fn down(rect: Rect) -> Region {
        Region { rect, horizontal: false, vertical: true }
    }

    /// A region that scrolls sideways, as a bar of members does.
    pub(crate) const fn across(rect: Rect) -> Region {
        Region { rect, horizontal: true, vertical: false }
    }

    /// A region that scrolls both ways, as a sheet's column does: the panels up and down, their rows sideways when
    /// they run past the room (§6.17). Both axes may be sent because the framework's wheel split hands each one to its
    /// own taker — the sideways body takes the x share and the panels' own scrollers the y (craft-libs `wheel::split_at` builds one axis-pure share per axis) — and each scroller consumes only the axes its `Scroll` turns on.
    pub(crate) const fn both(rect: Rect) -> Region {
        Region { rect, horizontal: true, vertical: true }
    }
}

/// Records the regions a finger's drag scrolls this pass: the whole room under a sheet, the picture's room (the Home
/// page) when no sheet is up, and a bar that scrolls sideways. The canvas is never one of them — a drag there is the
/// tool's, and the virtual mouse's.
pub(crate) fn record(ctx: &egui::Context, regions: Vec<Region>) {
    ctx.data_mut(|d| d.insert_temp(regions_id(), regions));
}

/// The id the value controls' rects are kept under, one list per part of the screen.
fn controls_id(part: &'static str) -> egui::Id {
    egui::Id::unique(("photocraft-phone-scroll-controls", part))
}

/// The components a finger drags to set a value: sliders, colour fields and the like. They also take the wheel, so a
/// scroll made of a drag that began on one turned its value the wrong way round and cut the drag short.
fn is_value_control(component: &str) -> bool {
    let name = component.split('<').next().unwrap_or(component);
    matches!(
        name,
        "Slider"
            | "RangeSlider"
            | "ThumbnailSlider"
            | "SliderField"
            | "NumberField"
            | "Spinner"
            | "AngleDial"
            | "ColorArea"
            | "ColorRamp"
            | "ColorWheel"
            | "ColorStrip"
            | "ColorDisc"
            | "HarmonyWheel"
            | "GradientBar"
    )
}

/// Shows `body` and records where its value controls are: a drag that begins on one is the control's, not a scroll's.
pub(crate) fn record_controls<R>(ui: &mut egui::Ui, part: &'static str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    let (out, recorded) = craft::ui::runtime::inspect::record(ui, egui::Id::unique(("photocraft-phone-controls", part)), body);
    if let Some(recorded) = recorded {
        let mut rects: Vec<Rect> = recorded
            .elements
            .iter()
            .filter(|element| is_value_control(element.component))
            .flat_map(|element| {
                let hits = recorded.hits.iter().filter(move |hit| hit.owner == element.id).map(|hit| hit.rect);
                std::iter::once(element.rect).chain(hits)
            })
            .collect();
        // A dialog's title is a move band, not a scroll region. Without this exclusion the bridge turns the first
        // title drag into a wheel and the window never moves (§6.57). The band is pointer-only, so it is in the hit
        // areas rather than the access elements; `bounds` is its actual title strip, before the minimum touch size
        // grows it. The record has already mapped this geometry through the dialog's layer transform. Keep the
        // pointer-only records on the dialog path only: a chrome-wide move band must not swallow a menu's swipe.
        if part == "dialogs" {
            rects.extend(
                recorded
                    .hits
                    .iter()
                    .filter(|hit| hit.part.is_some_and(|part| part.key.name() == "move_band"))
                    .map(|hit| hit.bounds),
            );
        } else {
            rects.extend(
                recorded
                    .elements
                    .iter()
                    .filter(|element| element.part.is_some_and(|part| part.key.name() == "move_band"))
                    .map(|element| element.rect),
            );
        }
        ctx.data_mut(|d| d.insert_temp(controls_id(part), rects));
        if part == "chrome" {
            // The options row's font field, which the phone answers with its own large sheet.
            let field = recorded.elements.iter().find(|element| element.component.split('<').next() == Some("FontPicker")).map(|element| element.rect);
            ctx.data_mut(|d| match field {
                Some(rect) => {
                    d.insert_temp(font_field_id(), rect);
                }
                None => d.remove::<Rect>(font_field_id()),
            });
        }
    }
    out
}

fn font_field_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-font-field-rect")
}

/// Where the chrome's font field was last drawn.
pub(crate) fn font_field_rect(ctx: &egui::Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Rect>(font_field_id()))
}

/// The value controls of the last pass, in every part of the screen that records them.
fn controls(ctx: &egui::Context) -> Vec<Rect> {
    let parts = ["chrome", "dialogs"]
        .into_iter()
        .filter_map(|part| ctx.data(|d| d.get_temp::<Vec<Rect>>(controls_id(part))))
        .flatten();
    // The row of buttons the phone draws over a tall dialog is its own, not a scroll's.
    parts.chain(crate::phone_extra::bar_controls(ctx)).collect()
}

/// Whether `at` is on a value control of the last pass.
fn on_control(ctx: &egui::Context, at: Pos2) -> bool {
    controls(ctx).iter().any(|rect| rect.contains(at))
}

/// A place near `at`, inside `region`, that is **not** on a value control: where the wheel a swipe asks for is sent.
///
/// A slider or a number field takes the wheel as well as a drag (it is why [`is_value_control`] exists), so a swipe whose
/// finger lay on one turned *its value* and scrolled nothing — the Layer Style page the user reported: "the middle part,
/// when you scroll it some values change and it does not scroll" (§6.52). The finger stays where it is on screen; only the
/// pointer the framework finds the wheel's taker by steps aside for that one event, as far as the nearest point clear of
/// a control within the region the finger scrolls.
fn clear_of_controls(ctx: &egui::Context, region: Region, at: Pos2) -> Pos2 {
    let rects = controls(ctx);
    if !rects.iter().any(|rect| rect.contains(at)) {
        return at;
    }
    for step in [44.0, 88.0, 132.0, 176.0, 220.0, 280.0, 340.0] {
        for direction in [-1.0, 1.0] {
            let try_at = at + vec2(0.0, direction * step);
            if region.rect.contains(try_at) && !rects.iter().any(|rect| rect.contains(try_at)) {
                return try_at;
            }
        }
    }
    at
}

fn pinch_gesture_id() -> egui::Id {
    egui::Id::unique("photocraft-phone-scroll-pinch")
}

/// Keeps a two-finger gesture out of the one-finger scroll bridge. egui must see both contacts to calculate its
/// `multi_touch` delta; once the bridge turns the followed finger's move into a wheel, that delta is lost. The latch
/// also covers the usual device sequence where the second finger lands in a later pass than the first.
fn pinch_gate(ctx: &egui::Context, events: &[Event]) -> bool {
    let starts = events
        .iter()
        .filter(|event| matches!(event, Event::Touch { phase: TouchPhase::Start, .. }))
        .count();
    let (touches, multi) = ctx.input(|input| (input.any_touches(), input.multi_touch().is_some()));
    let latched = ctx.data(|d| d.get_temp::<bool>(pinch_gesture_id())).unwrap_or(false);
    if !latched && !multi && starts < 2 && !(starts > 0 && touches) {
        return false;
    }
    let active = touches
        || events.iter().any(|event| {
            matches!(event, Event::Touch { phase: TouchPhase::Start | TouchPhase::Move, .. })
        });
    ctx.data_mut(|d| {
        // A single-finger scroll must not continue underneath the pinch.
        d.insert_temp(drag_id(), Drag::default());
        if active {
            d.insert_temp(pinch_gesture_id(), true);
        } else {
            d.remove::<bool>(pinch_gesture_id());
        }
    });
    true
}

/// A batched first contact and second contact can carry the first contact's emulated primary press in the same pass.
/// Craft checks a gesture cancellation before it consumes that press, so the press would open a fresh widget press (and
/// a popup) after the cancellation. A dialog pinch must keep the contacts for egui's `multi_touch`, but not start that
/// press. Leave an ordinary single-finger press and the canvas's own virtual-mouse input alone.
pub(crate) fn without_dialog_pinch_press(events: Vec<Event>, dialog_open: bool) -> Vec<Event> {
    if !dialog_open {
        return events;
    }
    let starts: Vec<Pos2> = events
        .iter()
        .filter_map(|event| match event {
            Event::Touch { phase: TouchPhase::Start, pos, .. } => Some(*pos),
            _ => None,
        })
        .collect();
    if starts.len() < 2 {
        return events;
    }
    events
        .into_iter()
        .filter(|event| {
            !matches!(
                event,
                Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, pos, .. } if starts.contains(pos)
            )
        })
        .collect()
}

/// This pass's events, with a finger's drag over the regions of the last pass become the wheel a scroll region takes.
pub(crate) fn fold_recorded(ctx: &egui::Context, events: Vec<Event>) -> Vec<Event> {
    // This gate also runs on an empty pass, so its latch is released after the last finger has lifted.
    if pinch_gate(ctx, &events) {
        return events;
    }
    let regions = regions(ctx);
    if events.is_empty() || regions.is_empty() {
        return events;
    }
    fold(ctx, events, &regions)
}

/// The regions recorded by the last pass.
fn regions(ctx: &egui::Context) -> Vec<Region> {
    ctx.data(|d| d.get_temp::<Vec<Region>>(regions_id())).unwrap_or_default()
}

/// The region a press at `at` landed in. A press with no region recorded yet — the first pass, before the chrome ran —
/// scrolls nothing.
fn region_at(regions: &[Region], at: Pos2) -> Option<Region> {
    regions.iter().copied().find(|region| region.rect.contains(at))
}

/// Where the press that became a scroll ends: far off the screen, where it lands on no widget at all.
///
/// It once ended ten thousand points away so that egui would count no click, but the pointer then hovered nothing and
/// the framework's wheel split found no layer for the wheel, so the swipe scrolled nothing (§6.14). Ending at the finger
/// fixed that and brought the opposite fault: **a widget sees a press and a release on itself and fires, however far the
/// finger went in between.** Two reports have it in the same frame — `a swipe of -1,-18 over a popup scrolls`, then
/// `menu item window.panel.paragraph tapped`, then `sheet Closed (was Menu)`: scrolling the hamburger's sheet ran the
/// row under the thumb and shut the sheet (§6.42). A release with no widget under it fires nothing, and the pointer is
/// brought back to the finger in the same step ([`fold`]), so the next wheel still has the layer it scrolls.
fn ended_at(pos: Pos2) -> Pos2 {
    pos + vec2(-10_000.0, -10_000.0)
}

/// The wheel one step of a finger's travel asks for: the content moves with the finger, so the delta is the finger's own.
fn wheel(delta: Vec2, phase: TouchPhase) -> Event {
    Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase, modifiers: Default::default(), source: egui::MouseWheelSource::Trackpad }
}

/// Turns this pass's `events` into what egui should see: the same events, with a finger's drag over a scrollable region
/// become the wheel a scroll region takes. `regions` are the ones [`record`] kept from the last pass.
pub(crate) fn fold(ctx: &egui::Context, events: Vec<Event>, regions: &[Region]) -> Vec<Event> {
    let mut drag: Drag = ctx.data(|d| d.get_temp(drag_id())).unwrap_or_default();
    let mut out: Vec<Event> = Vec::with_capacity(events.len());
    // Whether the gesture ended in this pass: a tap's lift, or the scroll's.
    let mut lift = false;
    for event in events {
        match event {
            // A finger's press arms the gesture, if it landed in a region that scrolls — and it is that finger's
            // gesture from then on (§6.23): a second contact's press never re-arms it.
            Event::Touch { phase: TouchPhase::Start, pos, id, .. } => {
                if drag.origin.is_none()
                    && let Some(region) = region_at(regions, pos)
                    && !on_control(ctx, pos)
                {
                    drag = Drag { origin: Some(pos), last: pos, dragging: false, ended: false, region: Some(region), finger: Some(id), sideways: None };
                    ctx.data_mut(|d| d.insert_temp(trail_id(), (pos, Vec2::ZERO)));
                }
                out.push(event);
            }
            Event::PointerButton { pos, pressed: true, .. } => {
                if drag.origin.is_none() && drag.finger.is_none()
                    && let Some(region) = region_at(regions, pos)
                    && !on_control(ctx, pos)
                {
                    drag = Drag { origin: Some(pos), last: pos, dragging: false, ended: false, region: Some(region), finger: None, sideways: None };
                    ctx.data_mut(|d| d.insert_temp(trail_id(), (pos, Vec2::ZERO)));
                }
                out.push(event);
            }
            // The followed finger's move is the scroll while the press is one — and the move that passes the slop is
            // what makes the press one, so the armed gesture goes to `advance` too, not only a drag already under way.
            // A stray thumb's moves are not the gesture's: they pass on untouched (§6.23).
            Event::Touch { phase: TouchPhase::Move, pos, id, .. } if drag.origin.is_some() && drag.finger == Some(id) => {
                // The gesture's travel so far, whatever comes of it: a lift that says "this crossed the screen and
                // scrolled nothing" is the only line the bug of §6.15 ever needed.
                if let Some(origin) = drag.origin {
                    let travel = pos - origin;
                    ctx.data_mut(|d| d.insert_temp(trail_id(), (origin, travel)));
                }
                advance(&mut drag, pos, &mut out, ctx);
            }
            // A pointer's move under a followed touch is that touch's emulated one: the touch's own move above already
            // asked the scroll, so the twin is swallowed and asks nothing again — the one move the gesture adds is the
            // pointer that follows the finger (§6.23). A mouse's move is the gesture's own step. A tap's moves pass on:
            // nothing scrolls, and the row under the finger sees them.
            Event::PointerMoved(pos) if drag.origin.is_some() && drag.dragging && drag.finger.is_some() => {
                let _ = pos;
            }
            Event::PointerMoved(pos) if drag.origin.is_some() && drag.dragging => advance(&mut drag, pos, &mut out, ctx),
            // The lift: a scroll's is swallowed and closes the wheel's gesture; a tap's passes both its halves on. A
            // stray's lift is no lift of the gesture under another finger (§6.23).
            Event::Touch { phase: TouchPhase::End | TouchPhase::Cancel, id, .. } if drag.finger == Some(id) && drag.dragging => {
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
            Event::PointerButton { pressed: false, .. } if drag.finger.is_none() && drag.dragging => {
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
                // The followed contact's own end closes an armed gesture that never dragged (a tap). A stray touch's
                // end closes nothing (§6.23); a mouse's release closes whatever it began.
                if matches!(other, Event::Touch { phase: TouchPhase::End | TouchPhase::Cancel, id, .. } if drag.finger == Some(id))
                    || matches!(other, Event::PointerButton { pressed: false, .. } if drag.finger.is_none())
                {
                    lift = true;
                }
                out.push(other);
            }
        }
    }
    if lift {
        // An armed gesture that lifted without ever becoming a drag is the shape of the bug of run `48834073225`: a
        // finger crossed the screen and the bridge never once entered `advance`. The file has to be able to say that,
        // so a gesture that ended as a tap after real travel is written with its travel and a word for what it was.
        if let Some((at, travel)) = ctx.data(|d| d.get_temp::<(Pos2, Vec2)>(trail_id()))
            && !drag.dragging
            && drag.region.is_some_and(|region| passes_slop(region, travel))
        {
            let axis = match drag.region {
                Some(region) if region.horizontal && !region.vertical => "sideways",
                Some(region) if region.vertical && !region.horizontal => "up and down",
                Some(_) => "both ways",
                None => "no region",
            };
            crate::diag_line(move || {
                format!("ui: a swipe of {:.0},{:.0} from {:.0},{:.0} scrolled nothing (a region that scrolls {axis})", travel.x, travel.y, at.x, at.y)
            });
        }
        drag = Drag::default();
    }
    ctx.data_mut(|d| d.insert_temp(drag_id(), drag));
    out
}

/// The travel a step of a finger asks of its region: the finger's own, on the axis the region scrolls on and none on the
/// other (§6.16).
///
/// A bar of members scrolls sideways. Handed the vertical part of a diagonal finger's travel as well, its body scrolled
/// *down* — inside a 56 pt slot that clips it — and the row ended a fraction of its height above the slot's top edge,
/// with nothing left to press. Keeping the axis is what a finger's drag means on a scroller: the one it can move.
fn along(region: Region, travel: Vec2) -> Vec2 {
    Vec2::new(if region.horizontal { travel.x } else { 0.0 }, if region.vertical { travel.y } else { 0.0 })
}

/// The travel on the axis a scroll is locked to.
fn locked(sideways: Option<bool>, travel: Vec2) -> Vec2 {
    match sideways {
        Some(true) => vec2(travel.x, 0.0),
        Some(false) => vec2(0.0, travel.y),
        None => travel,
    }
}

/// Whether a step's travel is past the point where a press becomes a scroll on its region's axis. The slop is measured
/// on that axis, so a sideways bar's diagonal drag is judged by its sideways part and a page by its vertical one.
fn passes_slop(region: Region, travel: Vec2) -> bool {
    along(region, travel).length() > SLOP
}

/// One step of a finger's travel: past the slop it becomes a scroll — the press ends where the finger is, so no widget
/// under it runs a click — and every step after it is a wheel of the finger's own travel on the region's axis.
fn advance(drag: &mut Drag, pos: Pos2, out: &mut Vec<Event>, ctx: &egui::Context) {
    let (Some(origin), Some(region)) = (drag.origin, drag.region) else { return };
    if !drag.dragging {
        let travel = pos - origin;
        if passes_slop(region, travel) {
            let travel = along(region, travel);
            drag.sideways = (region.horizontal && region.vertical).then(|| travel.x.abs() > travel.y.abs());
            let travel = locked(drag.sideways, travel);
            drag.dragging = true;
            drag.last = pos;
            // The wheel first, so the pass's split runs with the pointer still on the layer the finger is on; then the
            // press ends there, past the click slop. egui takes no travel from a `Start` (§6.33): the gesture opens
            // empty and the travel so far is its first move, or a flick that crossed the slop in one step would
            // scroll nothing.
            out.push(wheel(Vec2::ZERO, TouchPhase::Start));
            // The wheel goes where no value control stands: one under the finger would turn its own value instead of
            // scrolling, and the user's swipe did both at once (§6.52).
            let clear = clear_of_controls(ctx, region, pos);
            if clear != pos {
                out.push(Event::PointerMoved(clear));
            }
            out.push(wheel(travel, TouchPhase::Move));
            if clear != pos {
                out.push(Event::PointerMoved(pos));
            }
            // The press ends away from every widget, and the pointer is back over the page in the same step: the wheel
            // above was sent while the pointer was still on the finger's layer, and the step after this one needs it
            // there again. See [`ended_at`] for the row a release under the finger used to fire.
            out.push(Event::PointerMoved(ended_at(pos)));
            out.push(Event::PointerButton { pos: ended_at(pos), button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
            out.push(Event::PointerMoved(pos));
            drag.ended = true;
            carry(ctx, origin, travel);
            ctx.request_repaint();
        } else {
            out.push(Event::PointerMoved(pos));
        }
        return;
    }
    // What this step asks of the region, on its axis alone: a bar dragged diagonally moves sideways by the sideways
    // part of the step and not at all the other way (§6.16).
    let travel = locked(drag.sideways, along(region, pos - drag.last));
    drag.last = pos;
    if travel != Vec2::ZERO {
        // The pointer keeps following the finger: the wheel's split finds the layer under it at the finger's place, and
        // the framework's own sensing (a hover, a row's highlight) follows the finger as a finger's should. It steps
        // aside only for the wheel itself where a value control stands under the finger, so the swipe scrolls the page
        // instead of turning that control's value (§6.52).
        let clear = clear_of_controls(ctx, region, pos);
        out.push(Event::PointerMoved(clear));
        out.push(wheel(travel, TouchPhase::Move));
        if clear != pos {
            out.push(Event::PointerMoved(pos));
        }
        carry(ctx, origin, travel);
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

    #[test]
    fn a_batched_dialog_pinch_does_not_start_a_widget_press() {
        let first = pos2(200.0, 300.0);
        let second = pos2(240.0, 300.0);
        let mouse = pos2(400.0, 400.0);
        let batch = || {
            vec![
                touch(TouchPhase::Start, first),
                Event::PointerMoved(first),
                press(first, true),
                Event::Touch {
                    device_id: egui::TouchDeviceId(1),
                    id: egui::TouchId(2),
                    phase: TouchPhase::Start,
                    pos: second,
                    force: None,
                },
                press(second, true),
                press(mouse, true),
            ]
        };
        let out = without_dialog_pinch_press(batch(), true);
        assert!(
            !out.iter().any(|event| matches!(
                event,
                Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, pos, .. }
                    if *pos == first || *pos == second
            )),
            "the two contacts' emulated presses must not open a widget: {out:?}"
        );
        assert!(out.iter().any(|event| matches!(
            event,
            Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, pos, .. } if *pos == mouse
        )), "an unrelated mouse press is not a touch twin: {out:?}");
        assert_eq!(out.iter().filter(|event| matches!(event, Event::Touch { phase: TouchPhase::Start, .. })).count(), 2);
        assert!(out.iter().any(|event| matches!(event, Event::PointerMoved(_))));

        let single = vec![touch(TouchPhase::Start, first), Event::PointerMoved(first), press(first, true)];
        assert!(without_dialog_pinch_press(single, true).iter().any(|event| matches!(
            event,
            Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, .. }
        )), "one finger still presses a dialog control");
        assert_eq!(without_dialog_pinch_press(batch(), false).len(), batch().len(), "the canvas keeps its own input");
    }

    /// The bug of the run `48834073225`: a finger's whole drag has to pass through the slop before any wheel exists, and
    /// the slop lives in `advance`. The armed-but-not-yet-dragging gesture reached only `out.push(event)`, so `dragging`
    /// stayed false for the whole gesture and every swipe on the device scrolled nothing — 109 gestures in the log, not
    /// one `a swipe` line. This walks a slow drag the way a thumb makes it: small moves, one pass at a time.
    #[test]
    fn a_slow_drag_passes_the_slop_and_becomes_a_wheel() {
        let ctx = ctx();
        let region = Region::down(Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0)));
        let at = pos2(200.0, 500.0);
        fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[region]);
        // Eight moves of 3 pt: past the 9 pt slop only on the fourth, as a real thumb's are.
        let mut wheels_seen = 0usize;
        for step in 1..=8 {
            let pos = at - vec2(0.0, 3.0 * step as f32);
            let out = fold(&ctx, vec![touch(TouchPhase::Move, pos), Event::PointerMoved(pos)], &[region]);
            wheels_seen += out.iter().filter(|e| matches!(e, Event::MouseWheel { .. })).count();
        }
        assert!(wheels_seen > 0, "a slow drag of 24 pt scrolls: the slot is not only a fast one");
    }

    #[test]
    fn a_flick_that_crosses_the_slop_in_one_step_still_scrolls() {
        // egui takes no travel from a wheel's `Start`, so the first step's travel has to be a `Move` (§6.33).
        let ctx = ctx();
        let region = Region::down(Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0)));
        let at = pos2(200.0, 500.0);
        fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[region]);
        let to = at - vec2(0.0, 200.0);
        let out = fold(&ctx, vec![touch(TouchPhase::Move, to), Event::PointerMoved(to)], &[region]);
        assert_eq!(wheels(&out), vec![-200.0], "{out:?}");
    }

    fn wheels(events: &[Event]) -> Vec<f32> {
        events
            .iter()
            .filter_map(|event| match event {
                Event::MouseWheel { delta, phase, .. } if *phase != TouchPhase::Start => Some(delta.y),
                _ => None,
            })
            .collect()
    }

    /// A swipe whose finger passes over a value control asks for its wheel where that control is not: a slider or a
    /// number field takes the wheel as well as a drag, and the user's swipe over Layer Style's page turned some of its
    /// values and scrolled nothing (§6.52).
    #[test]
    fn a_swipe_over_a_value_control_scrolls_clear_of_it() {
        let ctx = ctx();
        let region = Region::down(Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0)));
        let slider = Rect::from_min_size(pos2(100.0, 480.0), vec2(200.0, 40.0));
        ctx.data_mut(|d| d.insert_temp(controls_id("dialogs"), vec![slider]));
        let start = pos2(200.0, 300.0);
        fold(&ctx, vec![touch(TouchPhase::Start, start), Event::PointerMoved(start), press(start, true)], &[region]);
        let on_it = pos2(200.0, 500.0);
        let moved = fold(&ctx, vec![touch(TouchPhase::Move, on_it), Event::PointerMoved(on_it)], &[region]);
        let at = moved
            .iter()
            .position(|event| matches!(event, Event::MouseWheel { phase: TouchPhase::Move, .. }))
            .unwrap_or_else(|| panic!("the swipe asks for a wheel: {moved:?}"));
        let pointer = moved[..at]
            .iter()
            .rev()
            .find_map(|event| match event {
                Event::PointerMoved(at) => Some(*at),
                _ => None,
            })
            .unwrap_or_else(|| panic!("the pointer stands somewhere as the wheel is asked: {moved:?}"));
        assert!(!slider.contains(pointer), "the wheel is asked clear of the control {slider:?}, not at {pointer:?}: {moved:?}");
    }

    /// A press that stays put is a tap: every event reaches egui as it came, and no wheel is made.
    #[test]
    fn a_tap_is_not_a_scroll() {
        let ctx = ctx();
        let region = Region::down(Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0)));
        let at = pos2(200.0, 300.0);
        let first = fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[region]);
        assert!(wheels(&first).is_empty(), "no wheel before the finger moves: {first:?}");
        let second = fold(&ctx, vec![Event::PointerMoved(at + vec2(0.0, 3.0))], &[region]);
        assert!(wheels(&second).is_empty(), "a drift under the slop is still a tap: {second:?}");
        assert!(second.iter().any(|e| matches!(e, Event::PointerMoved(_))), "the tap's move reaches egui: {second:?}");
    }

    /// A drag over a scrollable region is a wheel of the finger's travel, and the press that started it ends **away from
    /// every widget**, so no row under the finger can answer a press and a release of its own; the pointer comes back to
    /// the finger in the same step, so the next wheel still reaches the page it scrolls (§6.42).
    #[test]
    fn a_drag_scrolls_and_does_not_click() {
        let ctx = ctx();
        let region = Region::down(Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0)));
        let at = pos2(200.0, 500.0);
        fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[region]);
        // The finger moves up the screen by 40 pt: the content follows it up, so the wheel is up too.
        let moved = fold(&ctx, vec![touch(TouchPhase::Move, at - vec2(0.0, 40.0)), Event::PointerMoved(at - vec2(0.0, 40.0))], &[region]);
        assert_eq!(wheels(&moved), vec![-40.0], "the drag is the wheel of the finger's travel: {moved:?}");
        let at_finger = at - vec2(0.0, 40.0);
        // The press ends on no widget: a row that answers a press and a release on itself fired on a scroll, and one
        // report had the hamburger's sheet close on the row the thumb was scrolling over.
        let release = moved
            .iter()
            .find_map(|e| match e {
                Event::PointerButton { pressed: false, pos, .. } => Some(*pos),
                _ => None,
            })
            .expect("the press that became a scroll ends");
        assert_eq!(release, ended_at(at_finger), "the release goes where `ended_at` says: {moved:?}");
        assert!(release.distance(at_finger) > 100.0, "and that is off every widget, not on the row the swipe began on: {moved:?}");
        // The pointer comes back to the finger: the wheel of the next step has to reach the layer the page is on.
        let moves: Vec<Pos2> = moved
            .iter()
            .filter_map(|e| match e {
                Event::PointerMoved(pos) => Some(*pos),
                _ => None,
            })
            .collect();
        assert_eq!(moves, vec![ended_at(at_finger), at_finger], "the pointer leaves for the release and returns to the finger: {moved:?}");
        assert!(SLOP > 6.0, "a drag must be recognised past egui's own click slop (6 pt) or it is a click as well");
        // The lift closes the gesture without any more travel.
        let lifted = fold(&ctx, vec![touch(TouchPhase::End, at - vec2(0.0, 40.0)), press(at - vec2(0.0, 40.0), false)], &[region]);
        assert!(wheels(&lifted).iter().all(|dy| *dy == 0.0), "the lift adds no travel: {lifted:?}");
    }

    /// The bug the screenshots of a phone showed (§6.16): the options row is a **sideways** scroller, and it was handed
    /// the vertical part of a diagonal finger's travel. Its body scrolled down inside a 56 pt slot that clips it, the row
    /// ended half above its slot's top edge, and its controls could not be pressed — "some of its things keep vanishing".
    /// A region's wheel carries its own axis and nothing on the other.
    #[test]
    fn a_sideways_region_takes_the_sideways_part_of_a_diagonal_drag() {
        let ctx = ctx();
        let bar = Region::across(Rect::from_min_size(pos2(0.0, 760.0), vec2(407.0, 56.0)));
        let at = pos2(200.0, 790.0);
        fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[bar]);
        // A finger that goes 120 pt up and 30 pt across: the bar moves 30 pt sideways and not a point up.
        let out = fold(&ctx, vec![touch(TouchPhase::Move, at + vec2(-30.0, -120.0)), Event::PointerMoved(at + vec2(-30.0, -120.0))], &[bar]);
        let deltas: Vec<Vec2> = out
            .iter()
            .filter_map(|e| match e {
                Event::MouseWheel { delta, phase, .. } if *phase != TouchPhase::Start => Some(*delta),
                _ => None,
            })
            .collect();
        assert_eq!(deltas, vec![vec2(-30.0, 0.0)], "the sideways part only, and no vertical wheel at all: {out:?}");
        // The slop is measured on the region's own axis too: a finger that barely moves across does not scroll, however
        // far it travels up the screen. A fresh context, so the first gesture's drag is not the one this reads.
        let fresh = self::ctx();
        fold(&fresh, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[bar]);
        let steep = fold(&fresh, vec![touch(TouchPhase::Move, at + vec2(2.0, -200.0)), Event::PointerMoved(at + vec2(2.0, -200.0))], &[bar]);
        assert!(wheels(&steep).is_empty(), "2 pt across is not a sideways drag: {steep:?}");
    }

    /// A sheet's column scrolls both ways, one at a time: the drag's first direction holds for the whole gesture.
    #[test]
    fn a_both_axes_region_locks_to_the_drags_main_axis() {
        let ctx = self::ctx();
        let sheet = Region::both(Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0)));
        let at = pos2(200.0, 500.0);
        fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[sheet]);
        let moved = fold(&ctx, vec![touch(TouchPhase::Move, at + vec2(-30.0, -120.0)), Event::PointerMoved(at + vec2(-30.0, -120.0))], &[sheet]);
        let deltas: Vec<Vec2> = moved
            .iter()
            .filter_map(|e| match e {
                Event::MouseWheel { delta, phase, .. } if *phase != TouchPhase::Start => Some(*delta),
                _ => None,
            })
            .collect();
        assert_eq!(deltas, vec![vec2(0.0, -120.0)], "a mostly upright drag scrolls up and down only: {moved:?}");
    }

    /// A drag that starts off a scrollable region — the canvas, or a bar — is the tool's or the bar's, and no wheel.
    #[test]
    fn a_drag_outside_the_regions_scrolls_nothing() {
        let ctx = ctx();
        let region = Region::down(Rect::from_min_size(pos2(0.0, 100.0), vec2(400.0, 600.0)));
        let at = pos2(200.0, 40.0);
        fold(&ctx, vec![touch(TouchPhase::Start, at), Event::PointerMoved(at), press(at, true)], &[region]);
        let moved = fold(&ctx, vec![Event::PointerMoved(at - vec2(0.0, 60.0))], &[region]);
        assert!(wheels(&moved).is_empty(), "a press above the region is not a scroll: {moved:?}");
        assert!(moved.iter().any(|e| matches!(e, Event::PointerMoved(_))), "and its move reaches egui: {moved:?}");
    }
}
