//! The phone's avatar: everything the UI does, written as a log a person can send back.
//!
//! The diagnostic log (`photocraft_doc::diag`) records what the *engine* did — a decode, a render, a stroke committed —
//! and the phone's shell adds a line per touch. What it never recorded was the *interface*: which button was pressed,
//! which sheet opened, which panel the dock showed, where a swipe went, whether a scroll moved anything. So a report
//! like "the scroll does not work" arrived with a log that said nothing at all about it, and every round of this rebuild
//! began by guessing.
//!
//! This is the missing half. Every frame it compares a snapshot of the interface's state with the last one and writes
//! the difference: the tool, the sheet and its menu page, the panels, the keyboard, the pointer, the documents, the
//! status line, and the bar's rects and the room the bands left. A press is written where it lands, with the rects it
//! was in. A drag is written as its travel and what it scrolled. Draws of a panel, a dialog and a menu are recorded by
//! their titles, so the log says which of them showed and when.
//!
//! **What it never records**: a file's path, name or contents, a typed word, a layer's or a document's name, a colour,
//! a font family — anything a document holds. Ids are printed, names are not. The log it writes is a record of the
//! *interface*, not of the person's work.

use crate::PhotocraftApp;

/// How many pointer presses and drags of one frame are written; a stray finger storm is not worth a page of log.
const PER_FRAME: usize = 6;

/// The interface's state at the end of one frame, as the next frame compares it. Every field is a number, a flag or an
/// id: nothing here is a document's text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Snapshot {
    frame: u64,
    tool: String,
    sheet: String,
    menu_path: usize,
    home: bool,
    documents: usize,
    layers: usize,
    dock_group: usize,
    keys_on: bool,
    /// The keyboard's modifier holds, and its language and page: four small numbers, never a typed word.
    key_ctrl: bool,
    key_shift: bool,
    key_alt: bool,
    key_lang: String,
    key_page: String,
    mouse: bool,
    lens: bool,
    status: String,
    status_error: bool,
    bar: Option<[i32; 4]>,
    body: Option<[i32; 4]>,
    strip: Option<[i32; 4]>,
    options: Option<[i32; 4]>,
    bar_glyphs: usize,
}

/// Rounds a rect to whole points, so a frame that moved nothing writes nothing: `[left, top, width, height]`.
fn rect(rect: Option<egui::Rect>) -> Option<[i32; 4]> {
    rect.filter(|rect| rect.is_positive()).map(|r| {
        [
            r.left().round() as i32,
            r.top().round() as i32,
            r.width().round() as i32,
            r.height().round() as i32,
        ]
    })
}

fn named(value: impl std::fmt::Debug) -> String {
    format!("{value:?}")
}

/// The interface's state now: what the next frame compares against.
pub(crate) fn snapshot(app: &mut PhotocraftApp, ctx: &egui::Context, frame: u64) -> Snapshot {
    let (documents, layers) = {
        // The active document's layers, counted from the tree the layer panel walks. No name of any of them is read.
        let layers = app.session.active().map_or(0, |state| state.doc.walk().len());
        (app.session.documents().len(), layers)
    };
    Snapshot {
        frame,
        tool: named(app.ui.tool),
        sheet: named(app.ui.phone.sheet),
        menu_path: app.ui.phone.menu_path.len(),
        home: app.home_screen_up(),
        documents,
        layers,
        dock_group: app.ui.phone.group,
        keys_on: app.virtual_input.keyboard_on(),
        key_ctrl: app.virtual_input.hold(crate::virtual_input::Modifier::Ctrl) != crate::virtual_input::Hold::Off,
        key_shift: app.virtual_input.hold(crate::virtual_input::Modifier::Shift) != crate::virtual_input::Hold::Off,
        key_alt: app.virtual_input.hold(crate::virtual_input::Modifier::Alt) != crate::virtual_input::Hold::Off,
        key_lang: named(app.virtual_input.lang()),
        key_page: named(app.virtual_input.page()),
        mouse: app.virtual_mouse.is_on(),
        lens: app.virtual_mouse.magnifier_on(),
        // The status line's text is the app's own words, an error's message included — and a command does put a
        // document's name in it ("Recovered …", "Saved …"), which this log promised never to carry. The words stay,
        // the names in them do not (`diag::redact_in_text`).
        status: truncate(&photocraft_doc::diag::redact_in_text(&app.ui.status), 160),
        status_error: app.ui.status_error,
        bar: rect(crate::phone::top_bar_rect(ctx)),
        body: rect(crate::phone::body_rect(ctx)),
        strip: rect(crate::phone::tool_strip_rect(ctx)),
        options: rect(crate::phone::options_rect(ctx)),
        bar_glyphs: crate::phone::bar_glyphs(),
    }
}

fn truncate(text: &str, most: usize) -> String {
    let mut cut: String = text.chars().take(most).collect();
    if text.chars().count() > most {
        cut.push('…');
    }
    cut
}

/// Writes a snapshot's differences from `before` as log lines. The first line of a run says what the interface is;
/// after that only what changed is written, so a frame with no change costs nothing.
pub(crate) fn write(snapshot: &Snapshot, before: Option<&Snapshot>) {
    let Some(before) = before else {
        // Written once per run, with the screen's own numbers: the first thing a report needs.
        let (frame, tool, sheet) = (snapshot.frame, snapshot.tool.clone(), snapshot.sheet.clone());
        let (home, documents, keys) = (snapshot.home, snapshot.documents, snapshot.keys_on);
        let (bar, body, strip, options) = (snapshot.bar, snapshot.body, snapshot.strip, snapshot.options);
        crate::diag_line(move || {
            format!(
                "ui: interface at frame {frame} — tool {tool}, sheet {sheet}, home {home}, documents {documents}, keys {keys}; \
                 top bar {bar:?}, picture {body:?}, options {options:?}, strip {strip:?}"
            )
        });
        return;
    };
    if snapshot.tool != before.tool {
        crate::diag_line(|| format!("ui: tool {} (was {})", snapshot.tool, before.tool));
    }
    if snapshot.sheet != before.sheet {
        crate::diag_line(|| format!("ui: sheet {} (was {})", snapshot.sheet, before.sheet));
    }
    if snapshot.menu_path != before.menu_path {
        crate::diag_line(|| format!("ui: menu page depth {} (was {})", snapshot.menu_path, before.menu_path));
    }
    if snapshot.home != before.home {
        crate::diag_line(|| format!("ui: screen {}", if snapshot.home { "Home" } else { "document" }));
    }
    if snapshot.documents != before.documents || snapshot.layers != before.layers {
        crate::diag_line(|| {
            format!(
                "ui: documents {} (was {}), layers of the active document {} (was {})",
                snapshot.documents, before.documents, snapshot.layers, before.layers
            )
        });
    }
    if snapshot.dock_group != before.dock_group {
        crate::diag_line(|| format!("ui: panels sheet group {} (was {})", snapshot.dock_group, before.dock_group));
    }
    if snapshot.keys_on != before.keys_on {
        crate::diag_line(|| format!("ui: the virtual keyboard is {}", if snapshot.keys_on { "shown" } else { "hidden" }));
    }
    if snapshot.key_shift != before.key_shift {
        crate::diag_line(|| format!("ui: keyboard shift {}", if snapshot.key_shift { "down" } else { "up" }));
    }
    if snapshot.key_ctrl != before.key_ctrl || snapshot.key_alt != before.key_alt {
        crate::diag_line(|| format!("ui: keyboard modifiers ctrl {} alt {}", snapshot.key_ctrl, snapshot.key_alt));
    }
    if snapshot.key_lang != before.key_lang || snapshot.key_page != before.key_page {
        crate::diag_line(|| format!("ui: the keyboard shows {} / {} (was {} / {})", snapshot.key_lang, snapshot.key_page, before.key_lang, before.key_page));
    }
    if snapshot.mouse != before.mouse {
        crate::diag_line(|| format!("ui: the virtual mouse is {}", if snapshot.mouse { "on" } else { "off" }));
    }
    if snapshot.lens != before.lens {
        crate::diag_line(|| format!("ui: the magnifier is {}", if snapshot.lens { "on" } else { "off" }));
    }
    if snapshot.status != before.status || snapshot.status_error != before.status_error {
        crate::diag_line(|| {
            format!("ui: the status line says {:?}{}", snapshot.status, if snapshot.status_error { " (an error)" } else { "" })
        });
    }
    for (what, now, was) in [
        ("the top bar", snapshot.bar, before.bar),
        ("the picture's room", snapshot.body, before.body),
        ("the tool strip", snapshot.strip, before.strip),
        ("the options row", snapshot.options, before.options),
    ] {
        if now != was {
            crate::diag_line(|| format!("ui: {what} is {now:?} (was {was:?})"));
        }
    }
    if snapshot.bar_glyphs != before.bar_glyphs {
        crate::diag_line(|| format!("ui: the top bar drew {} of 8 glyphs", snapshot.bar_glyphs));
    }
}

/// Every window, popup, menu and dialog on the screen, by its egui layer: a line when one appears, changes size or
/// goes, with its place, its size, the screen's size and how far it sticks out of the screen. A report of a window
/// that does not fit then carries the numbers.
fn log_windows(ctx: &egui::Context, drawer: Option<egui::Rect>) {
    let screen = ctx.content_rect();
    let mut shown: std::collections::BTreeMap<String, [i32; 4]> = ctx.memory(|memory| {
        memory
            .areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|layer| layer.order != egui::Order::Background)
            .filter_map(|layer| {
                let rect = memory.area_rect(layer.id)?;
                // A scrim, an anchor or a loupe's dot is no window.
                (rect.width() >= 40.0 && rect.height() >= 40.0).then(|| {
                    let name = format!("{:?} {}", layer.order, layer.id.short_debug_format());
                    (name, [rect.min.x, rect.min.y, rect.width(), rect.height()].map(|v| v.round() as i32))
                })
            })
            .collect()
    });
    // The panels drawer is a band of the screen, not a layer of its own.
    if let Some(rect) = drawer {
        shown.insert("the panels drawer".to_string(), [rect.min.x, rect.min.y, rect.width(), rect.height()].map(|v| v.round() as i32));
    }
    let id = egui::Id::unique("photocraft-log-windows");
    let before = ctx.data(|d| d.get_temp::<std::collections::BTreeMap<String, [i32; 4]>>(id)).unwrap_or_default();
    // Moving is no news: a window that follows a finger would fill the file.
    let size = |map: &std::collections::BTreeMap<String, [i32; 4]>, name: &str| map.get(name).map(|[_, _, w, h]| [*w, *h]);
    for (name, [x, y, w, h]) in &shown {
        if size(&before, name) == Some([*w, *h]) {
            continue;
        }
        let out = [
            ("left", screen.left().round() as i32 - x),
            ("top", screen.top().round() as i32 - y),
            ("right", x + w - screen.right().round() as i32),
            ("bottom", y + h - screen.bottom().round() as i32),
        ];
        let over: String = out.iter().filter(|(_, by)| *by > 0).map(|(side, by)| format!(", {by} past the {side}")).collect();
        let what = if before.contains_key(name) { "is now" } else { "opens" };
        let line = format!("ui: window {name} {what} {w}x{h} at {x},{y} on a {:.0}x{:.0} screen{over}", screen.width(), screen.height());
        crate::diag_line(move || line);
    }
    for name in before.keys().filter(|name| !shown.contains_key(*name)) {
        let line = format!("ui: window {name} is gone");
        crate::diag_line(move || line);
    }
    if before != shown {
        ctx.data_mut(|d| d.insert_temp(id, shown));
    }
}

/// What the pass's input was: presses, drags, keys and the wheel, with where each one went and what it was over. Read
/// before the chrome runs, so it records what the pass asked for and not what a widget made of it.
pub(crate) fn write_input(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if !photocraft_doc::diag::enabled() {
        return;
    }
    let (events, press_origin, wheel_sum) = ctx.input(|i| (i.events.clone(), i.pointer.press_origin(), i.smooth_scroll_delta));
    let mut presses = 0;
    let mut drags = 0;
    let bar = crate::phone::top_bar_rect(ctx);
    let strip = crate::phone::tool_strip_rect(ctx);
    let options = crate::phone::options_rect(ctx);
    let sheet = app.ui.phone.sheet;
    // The popup or dialog over everything, and how the picture stands under it: each change is a line, so a picture
    // that shakes or jumps under a finger is in the file with the frame it moved in.
    // A popup is logged when it appears, changes size or goes, not each time it moves.
    let popup = crate::phone::popup_over(ctx).map(|(rect, _)| rect);
    let shown_popup = popup.map(|r| [r.width().round() as i32, r.height().round() as i32]);
    let popup_id = egui::Id::unique("photocraft-log-popup");
    if ctx.data(|d| d.get_temp::<Option<[i32; 2]>>(popup_id)).unwrap_or_default() != shown_popup {
        ctx.data_mut(|d| d.insert_temp(popup_id, shown_popup));
        match popup {
            Some(r) => crate::diag_line(move || format!("ui: a popup at {:.0},{:.0} sized {:.0}x{:.0}", r.min.x, r.min.y, r.width(), r.height())),
            None => crate::diag_line(|| "ui: the popup is gone".to_string()),
        }
    }
    log_windows(ctx, (app.ui.phone.sheet == crate::phone::Sheet::Panels).then(|| crate::phone::sheet_panel_rect(ctx)).flatten());
    if let Some(view) = app.session.active_index().and_then(|index| app.ui.views.get(index)) {
        let now = (view.zoom, view.center);
        let view_id = egui::Id::unique("photocraft-log-view");
        // At most four lines a second while the view moves.
        let time = ctx.input(|i| i.time);
        let last = ctx.data(|d| d.get_temp::<((f32, [f32; 2]), f64)>(view_id));
        if last.is_none_or(|(view, at)| view != now && time - at >= 0.25) {
            ctx.data_mut(|d| d.insert_temp(view_id, (now, time)));
            let (zoom, [x, y]) = now;
            crate::diag_line(move || format!("ui: the view is at zoom {zoom:.3}, centre {x:.1},{y:.1}"));
        }
    }
    // What a point is over, in the phone's own words: the bands, a sheet, or the picture.
    let over = |at: egui::Pos2| -> &'static str {
        if popup.is_some_and(|popup| popup.contains(at)) {
            "a popup"
        } else if bar.is_some_and(|bar| bar.contains(at)) {
            "the top bar"
        } else if strip.is_some_and(|strip| strip.contains(at)) {
            "the tool strip"
        } else if options.is_some_and(|options| options.contains(at)) {
            "the options row"
        } else if sheet != crate::phone::Sheet::Closed {
            "a sheet"
        } else if crate::phone::screen_is_canvas(app, at) {
            "the picture"
        } else {
            "a bar"
        }
    };
    for event in &events {
        let (what, at) = match event {
            egui::Event::Touch { phase, pos, .. } => {
                let what = match phase {
                    egui::TouchPhase::Start => "down",
                    egui::TouchPhase::Move => "drag",
                    egui::TouchPhase::End => "up",
                    egui::TouchPhase::Cancel => "cancel",
                };
                (what, *pos)
            }
            egui::Event::PointerButton { pos, pressed, .. } => (if *pressed { "press" } else { "release" }, *pos),
            egui::Event::Key { key, pressed, repeat, .. } => {
                if !*pressed || *repeat {
                    continue;
                }
                // A key's name is the keyboard's own, never a typed word.
                let named = format!("{key:?}");
                crate::diag_line(move || format!("ui: key {named}"));
                continue;
            }
            _ => continue,
        };
        if what == "drag" {
            drags += 1;
            continue;
        }
        presses += 1;
        if presses > PER_FRAME {
            continue;
        }
        let over_what = over(at);
        crate::diag_line(move || format!("ui: {what} at {:.0},{:.0} over {over_what}", at.x, at.y));
    }
    // One line a gesture, not one a frame: a finger held on the screen moves in every frame of it, and that line filled
    // a report with 601 copies of itself while the swipe lines beside it said everything it did (§6.42).
    let moving = egui::Id::unique("photocraft-log-finger-moving");
    let was_moving = ctx.data(|d| d.get_temp::<bool>(moving)).unwrap_or(false);
    ctx.data_mut(|d| d.insert_temp(moving, drags > 0));
    if drags > 0 && drags <= PER_FRAME && !was_moving {
        crate::diag_line(move || format!("ui: the finger moves ({drags} in this frame, and more until it lifts)"));
    }
    if wheel_sum != egui::Vec2::ZERO {
        let (x, y) = (wheel_sum.x, wheel_sum.y);
        crate::diag_line(move || format!("ui: the wheel {x:.0},{y:.0} scrolled"));
    }
    // The phone's own drag bridge: what a swipe scrolled, and where — the answer to "the scroll does nothing" in the
    // file itself, without a finger on the phone. The origin says the region; the travel says whether a wheel was made.
    if let Some((at, travel)) = crate::phone_scroll::taken(ctx) {
        let over_what = over(at);
        let (x, y) = (travel.x, travel.y);
        crate::diag_line(move || format!("ui: a swipe of {x:.0},{y:.0} over {over_what} scrolls"));
    }
    // Once for each place the press comes over, not once a frame.
    let held = press_origin.map(over);
    let held_id = egui::Id::unique("photocraft-log-press-over");
    let changed = ctx.data(|d| d.get_temp::<Option<&'static str>>(held_id)).unwrap_or_default() != held;
    ctx.data_mut(|d| d.insert_temp(held_id, held));
    if let Some(what) = held.filter(|_| changed) {
        crate::diag_line(move || format!("ui: the press is over {what}"));
    }
}

/// Writes the frame's cost when it was slow: a band that hitches on a phone is a band a finger drags and sees nothing.
pub(crate) fn write_slow_frame(frame: u64, took_ms: f64, fps: f32, changes: u64) {
    if took_ms < 60.0 {
        return;
    }
    let ms = took_ms.round() as i64;
    crate::diag_line(move || format!("ui: frame {frame} took {ms} ms (running at {fps:.0} fps, {changes} changes so far)"));
}


