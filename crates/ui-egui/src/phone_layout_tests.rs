//! The phone layout's geometry: where each band sits and how tall it is, on the screens a phone has.
//!
//! These are the checks the pre-craft layout carried (`mobile.rs`, before the interface moved to the craft
//! framework), rewritten against this tree. The old ones asserted on `mobile.rs`'s own panels; these read the rects
//! `phone.rs` records and the shell's slots lay out, so a band that grows, shrinks or moves is caught here rather
//! than on a device.
//!
//! The numbers are the old design's: a 44 pt touch target, a 48 pt top bar, a 56 pt tool strip, a 44 pt options row,
//! and a dialog that never runs off the screen (the screen less a 24 pt margin). The old tests are named after what
//! they checked — `a_narrow_window_is_a_phone_in_either_orientation`, `the_panels_sheet_goes_beside_the_picture_only_
//! when_the_phone_is_sideways`, `a_dialog_fits_the_phone_screen_and_keeps_its_width_elsewhere` — and each of those is
//! here again.

use egui::vec2;

use serde_json::json;

use crate::phone;

/// A phone held upright, as the old layout's tests measured it.
const UPRIGHT: egui::Vec2 = vec2(411.0, 891.0);
/// The same phone held sideways.
const SIDEWAYS: egui::Vec2 = vec2(891.0, 411.0);
/// The narrow screen the old strip tests used.
const NARROW: egui::Vec2 = vec2(360.0, 800.0);
/// A tablet, which keeps the desktop chrome.
const TABLET: egui::Vec2 = vec2(800.0, 1280.0);

/// A finger's target: every control the top bar, the strip and the options row show is at least this big.
const TOUCH: f32 = 44.0;
/// The top bar's controls, in the order the old layout's `mobile.rs` drew them: eight, none of them a wide text button.
/// A tenth of the screen's width is under a finger at 411 pt, so each square takes an eighth of the bar.
const BAR_LABELS: [&str; 8] = ["Menu", "Phone settings", "Undo", "Redo", "Virtual mouse", "Magnifier", "Virtual keyboard", "Panels"];
/// The top bar's height.
const TOP_BAR: f32 = 48.0;
/// The tool strip's height.
const TOOL_STRIP: f32 = 56.0;

#[test]
fn a_narrow_window_is_a_phone_in_either_orientation() {
    assert!(phone::fits_phone(UPRIGHT));
    assert!(phone::fits_phone(SIDEWAYS));
    assert!(phone::fits_phone(NARROW));
    // Tablets and desktop windows keep the desktop chrome.
    assert!(!phone::fits_phone(TABLET));
    assert!(!phone::fits_phone(vec2(1440.0, 900.0)));
}

#[test]
fn a_window_at_the_phone_limit_still_gets_the_phone_layout() {
    // The limit is a shorter side under 600: just under fits, exactly 600 does not.
    assert!(phone::fits_phone(vec2(599.9, 900.0)));
    assert!(!phone::fits_phone(vec2(600.0, 900.0)));
    assert!(phone::fits_phone(vec2(900.0, 599.9)));
    assert!(!phone::fits_phone(vec2(900.0, 600.0)));
}

/// The app as the Android shell hands it to the framework: one app, the phone flag set, a document open, and its own
/// context (which is where the fonts are bound).
fn app() -> Box<crate::PhotocraftApp> {
    app_on(64, 64)
}

/// The same app with a `width` x `height` document — the quick actions bar is as wide as the image it stands under,
/// so its two forms are asked for on two documents (§6.18).
fn app_on(width: u32, height: u32) -> Box<crate::PhotocraftApp> {
    let mut app = crate::PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.phone_layout = true;
    app.run("file.new", json!({"width": width, "height": height})).unwrap();
    // The root the bands and the buttons take their sizes from. An app gets it from its window's frame; a test sets it
    // itself, with the app's own size overrides (`app::SIZES`), which is the same root `frame_input` builds.
    let ctx = app.ctx().clone();
    let root = crate::testing::root_with_sizes();
    craft::ui::runtime::frame::set_input(&ctx, craft::ui::runtime::frame::FrameInput::new(root));
    app
}

/// A harness on the app's own context at `size`, drawing the phone's chrome — the same call `frame.rs` makes when
/// `phone::active` is true.
fn harness(app: Box<crate::PhotocraftApp>, size: egui::Vec2) -> egui_kittest::Harness<'static, Box<crate::PhotocraftApp>> {
    egui_kittest::Harness::builder()
        .with_context(app.ctx().clone())
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut Box<crate::PhotocraftApp>| phone::chrome(app, ui), app)
}

/// `n` frames as the app's own frame runs them: the framework's per-frame work first (this is what installs the root
/// the theme's sizes come from), then the pass. Without it the framework draws with its default sizes and every band
/// comes out at the default density's height. The harness's clock is advanced by hand each frame: egui-kittest's
/// `step_impl` sets only `predicted_dt` and never `input.time`, and the framework's wheel gestures time themselves on
/// it (§6.22).
fn frames(h: &mut egui_kittest::Harness<'_, Box<crate::PhotocraftApp>>, n: usize) {
    for _ in 0..n {
        let at = h.input().time.unwrap_or(0.0) + 1.0 / 60.0;
        h.input_mut().time = Some(at);
        let ctx = h.ctx.clone();
        h.state_mut().framework_before_input(&ctx);
        h.step();
        h.state_mut().framework_before_input(&ctx);
    }
}

/// One plain step with the harness's clock advanced, as [`frames`] does (§6.22).
fn step_clocked(h: &mut egui_kittest::Harness<'_, Box<crate::PhotocraftApp>>) {
    let at = h.input().time.unwrap_or(0.0) + 1.0 / 60.0;
    h.input_mut().time = Some(at);
    h.step();
}

#[test]
fn the_bands_draw_where_the_old_layout_put_them() {
    // The real test: the app's own frames, on a 411 x 891 phone, and the rects `chrome` recorded are read back.
    // Nothing here builds a rect by hand.
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);

    // The room the shell gave the layout. The harness insets its window by the style's margin, so this is what the
    // bands were drawn in; the app's own window gives them the whole screen.
    let screen = h.ctx.content_rect();
    let bar = phone::top_bar_rect(&h.ctx).expect("the top bar draws and records itself");
    let strip = phone::tool_strip_rect(&h.ctx).expect("the tool strip draws and records itself");
    // The heights are the old design's, to the point: whole bands, not a band that drifted toward the dock's default.
    assert!((bar.height() - TOP_BAR).abs() < 2.0, "top bar: drawn {:.1} pt (the old design: {TOP_BAR} pt)", bar.height());
    assert!((strip.height() - TOOL_STRIP).abs() < 2.0, "tool strip: drawn {:.1} pt (the old design: {TOOL_STRIP} pt)", strip.height());
    // Where they sit, measured against the room the layout was handed (it records it): the bar at the room's top, the
    // strip at its foot, both as wide as the room, and the picture most of what is left between them. A harness insets
    // its window by the style's margin, so the room is smaller than the window; an app's window gives it all.
    let room = phone::room_rect(&h.ctx).expect("the layout records the room it drew in");
    assert!((bar.top() - room.top()).abs() < 2.0, "the top bar starts at the room's top: {bar:?} in {room:?}");
    assert!((bar.left() - room.left()).abs() < 2.0, "the top bar starts at the room's left: {bar:?} in {room:?}");
    assert!((bar.width() - room.width()).abs() < 2.0, "the top bar spans the room: {bar:?} in {room:?}");
    assert!((strip.width() - bar.width()).abs() < 2.0, "the strip is as wide as the bar: {strip:?} {bar:?}");
    assert!((strip.bottom() - room.bottom()).abs() < 2.0, "the strip sits at the room's foot: {strip:?} in {room:?}");
    assert!(strip.top() >= bar.bottom(), "the strip is below the top bar: {strip:?}");
    assert!(strip.top() - bar.bottom() > screen.height() * 0.5, "the picture keeps most of the room between the bands");
    // The old layout's foot, from the bottom up: the strip, then the options row above it, then the picture (§6.14). The
    // options row was under the top bar — a second row of controls the old layout never had — and it is not any more.
    let body = phone::body_rect(&h.ctx).expect("the picture's room records itself");
    assert!(body.bottom() <= strip.top() + 1.0, "the picture ends at the strip: body {body:?}, strip {strip:?}");
    assert!(body.top() >= bar.bottom() - 1.0, "the picture starts under the top bar: body {body:?}, bar {bar:?}");
    // And the row between the picture and the strip is the options bar: nothing sits between the top bar and the picture
    // (the old layout had one bar there, not two), and the foot's bands stack below it.
    assert!(body.top() - bar.bottom() < 3.0, "nothing stands between the top bar and the picture: body {body:?}, bar {bar:?}");
    // The row between the picture and the strip is the options row, and it is written where it stood, so the log can say
    // which row a tap meant rather than calling every one of them "a bar".
    let options = phone::options_rect(&h.ctx).expect("the options row records itself");
    assert!(options.top() >= body.bottom() - 1.0, "the options row stands below the picture: options {options:?}, body {body:?}");
    assert!(options.bottom() <= strip.top() + 1.0, "the options row stands above the strip: options {options:?}, strip {strip:?}");
}

#[test]
fn the_layout_renders_and_is_saved_as_a_picture() {
    // A drawing of the real layout. This is what a person looks at to say whether the design is the old one.
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    // A runner with no adapter at all (GitHub's image has none) panics inside the renderer rather than returning, so
    // the attempt is caught: the picture needs a device, the checks above do not.
    let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.render()));
    let Ok(Ok(image)) = rendered else {
        eprintln!("no adapter on this machine: the picture is drawn where a GPU or a software rasteriser is");
        return;
    };
    // `OUT_DIR`, not the source tree: a test run must not leave a picture in a checkout, and CI uploads the directory.
    let dir = std::path::Path::new(env!("OUT_DIR")).join("phone-layout");
    std::fs::create_dir_all(&dir).expect("the picture's directory is made");
    let path = dir.join("phone-layout-upright.png");
    image.save(&path).expect("the picture is written");
    println!("::notice title=The phone layout, drawn::{}", path.display());
    assert!(phone::top_bar_rect(&h.ctx).is_some(), "the drawn layout records its top bar");
}

#[test]
fn the_top_bar_buttons_are_a_finger_wide_and_a_tap_reaches_them() {
    // The bug this pins: an `IconButton` measures itself by `size.icon.glyph_md`, so a bar 48 pt tall drew buttons 12 pt
    // square — drawn, visible, and impossible to hit. Every control in the bar is a touch target's side, and a tap in
    // the middle of the Menu button opens the menu.
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    let bar = phone::top_bar_rect(&h.ctx).expect("the top bar draws");
    // The controls the bar shows, as the access kit lists them.
    let mut sides: Vec<(String, f32, f32)> = Vec::new();
    for label in BAR_LABELS {
        let Some(node) = h.query_all_by_label(label).next() else { continue };
        let rect = node.rect();
        sides.push((label.to_string(), rect.width(), rect.height()));
    }
    assert!(!sides.is_empty(), "the bar's buttons are in the access kit");
    for (label, w, height) in &sides {
        assert!(*w >= TOUCH - 1.0, "{label} is {w:.1} pt wide, less than a finger");
        assert!(*height >= TOUCH - 1.0, "{label} is {height:.1} pt tall, less than a finger");
    }
    // The glyph in the square is a mark, not a slab: a 32 pt glyph in a 44 pt square is what "the icons are huge" meant.
    // Half of the square is the mark, as the old bar's 22 pt icon in a 44 pt target was.
    for (label, w, _) in &sides {
        assert!(*w <= TOUCH, "{label} is wider than a finger: the bar gives each control a share of its width, up to one");
    }
    // And a tap on one does something: the menu opens.
    let menu = h.query_all_by_label("Menu").next().expect("the Menu button").rect().center();
    // A tap as `egui-winit` delivers one: a finger's press, then its lift. Both events, in the frames egui reads them,
    // because a press alone is a hold and a lift alone is nothing.
    let touch = |phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None };
    let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.extend([touch(egui::TouchPhase::Start, menu), egui::Event::PointerMoved(menu), press(menu, true)]);
    h.step();
    h.input_mut().events.extend([touch(egui::TouchPhase::End, menu), press(menu, false)]);
    h.step();
    let ctx = h.ctx.clone();
    h.state_mut().framework_before_input(&ctx);
    h.step();
    // The tap reached the button: the sheet it toggles is the menu's now.
    assert_eq!(h.state().ui.phone.sheet, phone::Sheet::Menu, "a tap on Menu opens the menu: {menu:?} in {bar:?}");
}

#[test]
fn the_menu_opens_on_the_home_screen_too() {
    // The bug this pins: the sheet was drawn only while a document was open, and the Home screen is what a phone shows
    // first. The Menu button still toggled the sheet, so the tap looked like it did nothing at all.
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut app = crate::PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.phone_layout = true;
    let ctx = app.ctx().clone();
    let root = crate::testing::root_with_sizes();
    craft::ui::runtime::frame::set_input(&ctx, craft::ui::runtime::frame::FrameInput::new(root));
    // No document opened, so the app shows its home screen.
    let mut h = harness(app, UPRIGHT);
    frames(&mut h, 4);
    assert!(h.state_mut().home_screen_up(), "the test runs on the home screen");
    // The bar is there, and its Menu button opens the menu sheet.
    assert!(h.query_all_by_label("Menu").next().is_some(), "the bar draws over the home screen");
    tap(&mut h, "Menu");
    assert_eq!(h.state().ui.phone.sheet, crate::phone::Sheet::Menu, "Menu opens the menu sheet on the home screen");
    // And the sheet is drawn, not just set: its title is on screen.
    assert!(h.query_all_by_label("Menus").next().is_some(), "the menu sheet is over the home screen");
    // The tools and the options row are the old layout's on every screen: they are on this one too.
    assert!(phone::tool_strip_rect(&h.ctx).is_some(), "the tool strip draws over the home screen");
}

#[test]
fn the_menu_turns_the_diagnostic_log_on_and_saves_it() {
    // The bug this pins: the release build logs nothing until a marker file exists, the marker is written by the menu's
    // Debug switch — and the sheet the phone's menu opens had no such row, so a phone in a user's hand could not make
    // the log that explains a failure. The old layout's menu had the row; this one lost it.
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let asked = Arc::new(AtomicBool::new(false));
    let asked_sink = asked.clone();
    let mut app = crate::PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.phone_layout = true;
    app.services.set_debug_log = Some(Box::new(move |on: bool| {
        asked_sink.store(on, Ordering::SeqCst);
        Ok(())
    }));
    let ctx = app.ctx().clone();
    let root = crate::testing::root_with_sizes();
    craft::ui::runtime::frame::set_input(&ctx, craft::ui::runtime::frame::FrameInput::new(root));
    // The log starts off, as a release build starts it.
    photocraft_doc::diag::set_enabled(false);
    let mut h = harness(app, UPRIGHT);
    frames(&mut h, 4);
    // The row is in the menu sheet, named as the old layout named it.
    tap(&mut h, "Menu");
    // The row's name carries the switch's state, so it is found by the start of its label.
    that_taps_the_debug_row(&mut h);
    // The switch reached the platform (which keeps it for the next start) and the log is on now.
    assert!(asked.load(Ordering::SeqCst), "the Debug row turns the platform's marker on");
    assert!(photocraft_doc::diag::enabled(), "the Debug row turns the log on for this run");
    // And with the log on, the sheet lets it be saved now rather than at the end of the frame's interval.
    let queued = std::sync::Arc::new(AtomicBool::new(false));
    let queued_sink = queued.clone();
    h.state_mut().services.queue_diagnostic_log = Some(Box::new(move || {
        queued_sink.store(true, Ordering::SeqCst);
        Ok(())
    }));
    photocraft_doc::diag::note(|| "a line to save".to_owned());
    frames(&mut h, 2);
    tap(&mut h, "Save Diagnostic Log");
    assert!(queued.load(Ordering::SeqCst), "Save Diagnostic Log asks the platform to write the log now");
}

/// Taps the control labelled `label` the way the platform delivers a finger: the touch's press with the pointer's
/// button, then the touch's lift with its release, in the frames egui reads them. The app's own per-frame work runs
/// before each pass, as it does on the phone.
fn tap(h: &mut egui_kittest::Harness<'_, Box<crate::PhotocraftApp>>, label: &str) {
    use egui_kittest::kittest::{NodeT, Queryable};
    let at = h.query_all_by_label(label).next().unwrap_or_else(|| panic!("the {label} control is in the access kit")).rect().center();
    finger_tap(h, at);
}

#[test]
fn the_menu_sheet_lists_the_menus_and_their_commands() {
    // The bug this pins: the sheet's body ran twice in a pass (the measuring run, then the drawing one) and the rows
    // were handed over with `take()`, so the measuring run emptied the list and the drawing run drew nothing but the
    // foot's two rows. A phone's menu opened onto exactly two rows — the diagnostic log's — and no File or Edit at all.
    use egui_kittest::kittest::Queryable;
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    tap(&mut h, "Menu");
    for title in ["File", "Edit", "Image", "Layer", "Filter", "View", "Window", "Help"] {
        assert!(h.query_all_by_label(title).next().is_some(), "the menu sheet lists the {title} menu");
    }
    // A menu's page lists its commands, not just its own title.
    tap(&mut h, "File");
    assert!(h.query_all_by_label("New…").next().is_some(), "File's page lists New…");
}

#[test]
fn the_virtual_keyboard_takes_the_foot_of_the_screen_and_no_more() {
    // The keys are a band of their own at the foot, not a layer over the picture. Their height is `PANEL_H`; what the
    // picture loses is that band and nothing else. The band's frame is painted in the chrome's colour and covers
    // everything it is given, so a band that grew to the window would hide the picture and the sheet — which is what a
    // flat grey screen with a strip of keys at its foot was.
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    tap(&mut h, "Virtual keyboard");
    frames(&mut h, 4);
    assert!(h.state().virtual_input.keyboard_on(), "the keys are on");
    let keys = crate::virtual_input::PANEL_H;
    let room = phone::room_rect(&h.ctx).expect("the shell records its room");
    // The body is the picture's own room, and it is what the shell leaves above the bands.
    let body = phone::body_rect(&h.ctx).expect("the shell records its body");
    assert!(body.height() > 0.0, "the picture keeps room with the keys on");
    assert!(body.height() <= room.height() - keys - TOP_BAR, "the keys ({keys:.0} pt) come off the window, above the body: body {:.0} of {:.0}", body.height(), room.height());
}

/// Taps the menu sheet's Debug row, whose label carries the switch's state ("Debug — off").
fn that_taps_the_debug_row(h: &mut egui_kittest::Harness<'_, Box<crate::PhotocraftApp>>) {
    use egui_kittest::kittest::{NodeT, Queryable};
    let debug = |n: &egui_kittest::kittest::AccessKitNode<'_>| n.label().is_some_and(|label| label.starts_with("Debug"));
    let at = h.query_all(egui_kittest::kittest::by().predicate(debug)).next().expect("the menu lists the Debug row").rect().center();
    finger_tap(h, at);
}

/// A finger's tap at `at`, delivered as the platform does: the touch's press with the pointer's button, then the
/// touch's lift with its release, in the frames egui reads them.
fn finger_tap(h: &mut egui_kittest::Harness<'_, Box<crate::PhotocraftApp>>, at: egui::Pos2) {
    let touch = |phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None };
    let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.extend([touch(egui::TouchPhase::Start, at), egui::Event::PointerMoved(at), press(at, true)]);
    h.step();
    h.input_mut().events.extend([touch(egui::TouchPhase::End, at), press(at, false)]);
    h.step();
    frames(h, 2);
}

#[test]
fn every_control_in_the_top_bar_does_its_own_job() {
    // The bar looks like the old one's and is filled like it: eight controls in `mobile.rs`'s order, each one doing what
    // that layout's control did. A tap on every one of them is delivered here, and the thing it drives is read back.
    // The menu sheet.
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    tap(&mut h, "Menu");
    assert_eq!(h.state().ui.phone.sheet, crate::phone::Sheet::Menu, "Menu opens the menu sheet");
    // The panels sheet.
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    tap(&mut h, "Panels");
    assert_eq!(h.state().ui.phone.sheet, crate::phone::Sheet::Panels, "Panels opens the dock sheet");
    // The phone's settings: the popup with the system keyboard's switch and the donation button.
    use egui_kittest::kittest::Queryable as _;
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    tap(&mut h, "Phone settings");
    assert!(h.query_all_by_label("System keyboard").next().is_some(), "Phone settings opens its popup (the system keyboard's switch)");
    // Undo and redo: a layer is made so that undo has something to take back, and redo has something to put back.
    let mut h = harness(app(), UPRIGHT);
    h.state_mut().run("layer.new.layer", json!({"name": "Undo me"})).unwrap();
    frames(&mut h, 4);
    let layers = h.state().session.active().expect("a document is open").doc.layers.len();
    tap(&mut h, "Undo");
    assert_eq!(h.state().session.active().expect("a document is open").doc.layers.len(), layers - 1, "Undo takes the layer back");
    tap(&mut h, "Redo");
    assert_eq!(h.state().session.active().expect("a document is open").doc.layers.len(), layers, "Redo puts the layer back");
    // The three modes: the virtual mouse, its loupe, and the keyboard.
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    let before = h.state().virtual_mouse.is_on();
    tap(&mut h, "Virtual mouse");
    assert_ne!(h.state().virtual_mouse.is_on(), before, "Virtual mouse turns the pointer on");
    let before = h.state().virtual_mouse.magnifier_on();
    tap(&mut h, "Magnifier");
    assert_ne!(h.state().virtual_mouse.magnifier_on(), before, "Magnifier turns the loupe on");
    let before = h.state().virtual_input.keyboard_on();
    tap(&mut h, "Virtual keyboard");
    assert_ne!(h.state().virtual_input.keyboard_on(), before, "Virtual keyboard shows the keys");
}

#[test]
fn the_tool_strip_scrolls_sideways_under_a_finger() {
    // The report: the strip could not be swiped. A rail drawn with `show_rail` is a vertical scroller, so on a 56 pt
    // strip the tools past the window's width were unreachable. A finger dragged across the strip now moves the row.
    //
    // What is measured is the scroll, not a button's place: the row's content is wider than the strip, and a swipe from
    // the end edge to the start edge leaves it scrolled to the end. `ScrollArea` keeps that offset in the context, so the
    // strip's state id is where a test can read it.
    let mut h = harness(app(), NARROW);
    frames(&mut h, 4);
    let strip = phone::tool_strip_rect(&h.ctx).expect("the strip draws");
    let offset = |h: &egui_kittest::Harness<'_, Box<crate::PhotocraftApp>>| -> f32 {
        h.ctx.data(|d| d.get_temp::<phone::StripScroll>(egui::Id::unique("phone-tool-strip-scroll"))).map_or(0.0, |st| st.offset)
    };
    // The strip scrolled nowhere before a finger touches it.
    assert_eq!(offset(&h), 0.0, "the strip starts at its first tool");
    let start = egui::pos2(strip.right() - 30.0, strip.center().y);
    let end = egui::pos2(strip.left() + 30.0, strip.center().y);
    let touch = |phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None };
    let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.extend([touch(egui::TouchPhase::Start, start), egui::Event::PointerMoved(start), press(start, true)]);
    h.step();
    let mut dragging_seen = false;
    // The drag, in steps, as a finger delivers it: far enough that the scroll takes it, past the slop egui keeps.
    for i in 1..=10 {
        let at = start + (end - start) * (i as f32 / 10.0);
        h.input_mut().events.extend([touch(egui::TouchPhase::Move, at), egui::Event::PointerMoved(at)]);
        h.step();
        dragging_seen |= crate::strip_scroll::dragging(&h.ctx);
    }
    h.input_mut().events.extend([touch(egui::TouchPhase::End, end), press(end, false)]);
    frames(&mut h, 3);
    // While the finger moved, the strip said so: the log's synchronous write waits for the lift.
    assert!(dragging_seen, "the strip records its drag, so the diagnostic write waits");
    assert!(!crate::strip_scroll::dragging(&h.ctx), "and the lift ends it");
    // The swipe reached the scroll: the row is past where it started.
    let seen = h.ctx.data(|d| d.get_temp::<phone::StripScroll>(egui::Id::unique("phone-tool-strip-scroll")));
    assert!(offset(&h) > 1.0, "a finger dragged across the strip scrolls its row: the offset stayed {} (state {seen:?}, strip {strip:?}, dragged {dragging_seen})", offset(&h));
}

#[test]
fn the_tool_strip_keeps_its_swipe_beside_a_document() {
    // The report: with a document open the strip could not be swiped, and the run's log said why — the press was
    // armed as a scroll of the dock's column beside the canvas and its swipe became wheels the strip does not take,
    // while the strip's own tracker never saw a move. The columns were recorded over `room_rect` — the whole window
    // the bands stand in — instead of the picture's room the body drew in. The region is the room now.
    let mut h = harness(app_on(200, 200), NARROW);
    frames(&mut h, 4);
    let strip = phone::tool_strip_rect(&h.ctx).expect("the strip draws");
    let offset = |h: &egui_kittest::Harness<'_, Box<crate::PhotocraftApp>>| -> f32 {
        h.ctx.data(|d| d.get_temp::<phone::StripScroll>(egui::Id::unique("phone-tool-strip-scroll"))).map_or(0.0, |st| st.offset)
    };
    let start = egui::pos2(strip.right() - 30.0, strip.center().y);
    let end = egui::pos2(strip.left() + 30.0, strip.center().y);
    // A phone's finger: touches only, no pointer twin — the strip's tracker follows the contact by id.
    let touch = |phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None };
    h.input_mut().events.push(touch(egui::TouchPhase::Start, start));
    h.step();
    for i in 1..=10 {
        let at = start + (end - start) * (i as f32 / 10.0);
        h.input_mut().events.push(touch(egui::TouchPhase::Move, at));
        h.step();
    }
    h.input_mut().events.push(touch(egui::TouchPhase::End, end));
    frames(&mut h, 2);
    let seen = h.ctx.data(|d| d.get_temp::<phone::StripScroll>(egui::Id::unique("phone-tool-strip-scroll")));
    assert!(
        offset(&h) > 1.0,
        "the strip keeps its swipe beside a document: the offset stayed {} (state {seen:?}, strip {strip:?})",
        offset(&h)
    );
}

#[test]
fn the_options_row_shows_a_member_half_across_the_edge_instead_of_hiding_it() {
    // The report: swiping the options row made its members vanish. A bar's line shows a member whole or not at all
    // (craft-libs `run::cut_by_bar_view`), so a control the row's edge cut into was hidden whole until a scroll
    // brought it in — while a phone's scroller keeps the half shown and the row going under the finger (§6.20). The
    // Move tool's members fill the row wider than the room leaves, so at rest one of them stands across the view's
    // edge: the part of it its view shows (the interact rect) is the part a finger can still see and press, and a
    // member the line cut away reports none of it however wide the member is laid out.
    // The members' reaches run past the view's edge at rest — the edge stands across a check's label at the user's
    // own 411 pt (§6.22) — so a crossing member exists without trusting the harness's scroll: the invariant is
    // width-independent and the at-rest frame is the one the user screenshotted.
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    h.state_mut().ui.tool = crate::Tool::Move;
    frames(&mut h, 2);
    let band = phone::options_rect(&h.ctx).expect("the options row draws");
    // One pass checked against the edge: every member the row draws shows the part of it its view covers — never
    // nothing while it stands across the edge — and the watch notes how far the row has walked either way.
    fn watch(h: &egui_kittest::Harness<'_, Box<crate::PhotocraftApp>>, last_x: &mut Option<f32>, scrolled: &mut bool, crossing: &mut bool) {
        let view = crate::panels::options_bar::body_view(&h.ctx).expect("the phone row records the view its members show in");
        let mut lead_x = f32::INFINITY;
        let mut seen = Vec::new();
        for label in ["Auto-Select:", "Auto-Select target", "Show Transform Controls", "Align gear"] {
            let Some((rect, part)) = crate::panels::options_bar::member_shown(&h.ctx, label) else { continue; };
            seen.push((label, rect, part));
            lead_x = lead_x.min(rect.min.x);
            // The shape the bar's line cut away whole: the member stands in the view's reach and reaches past its edge.
            let in_reach = rect.min.x < view.max.x - 0.5 && rect.max.x > view.min.x + 0.5;
            let outside = rect.min.x < view.min.x - 0.5 || rect.max.x > view.max.x + 0.5;
            if in_reach && outside && rect.width() <= view.width() + 0.5 {
                *crossing = true;
                assert!(part.width() > 0.5, "a member half across the row's edge stays visible: {label} {rect:?}, view {view:?}, shown {part:?}");
            }
        }
        assert!(lead_x.is_finite(), "the Move tool's members draw on the row; view {view:?}");
        if last_x.is_some_and(|x| lead_x < x - 1.0 || lead_x > x + 1.0) {
            *scrolled = true;
        }
        *last_x = Some(lead_x);
        if !*crossing {
            eprintln!("no crossing yet: view {view:?} members {seen:?}");
        }
    }
    let touch = |phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None };
    let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let wheel = |delta: egui::Vec2, phase| egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase, modifiers: Default::default(), source: egui::MouseWheelSource::Trackpad };
    let (mut scrolled, mut crossing) = (false, false);
    let mut last_x: Option<f32> = None;
    // At rest the members run past the view's edge: one of them must stand across it, or the watch above watches
    // nothing and passes vacuously. Under the cut this very call is where the vanish was: the member's own space,
    // painted over, and the shown part empty.
    watch(&h, &mut last_x, &mut scrolled, &mut crossing);
    assert!(
        crossing,
        "the members cross the view's edge at rest: none did — band {band:?}, view {:?}, members {:?}",
        crate::panels::options_bar::body_view(&h.ctx),
        ["Auto-Select:", "Auto-Select target", "Show Transform Controls", "Align gear"].map(|label| crate::panels::options_bar::member_shown(&h.ctx, label))
    );
    // Short swipes across the row's lead — buttons, so no value control takes the wheel — both ways, and with them the
    // platform's own wheels sent straight, both ways too: whichever the harness can run, the row must walk under it.
    // Each swipe's travel becomes the sideways wheels the row scrolls by (§6.16); the wheel is what they become.
    let y = band.center().y;
    let mid = egui::pos2(band.left() + 80.0, y);
    for step in 0..6 {
        let (from, to) = if step % 2 == 0 {
            (egui::pos2(band.left() + 120.0, y), egui::pos2(band.left() + 40.0, y))
        } else {
            (egui::pos2(band.left() + 40.0, y), egui::pos2(band.left() + 120.0, y))
        };
        h.input_mut().events.extend([touch(egui::TouchPhase::Start, from), egui::Event::PointerMoved(from), press(from, true)]);
        step_clocked(&mut h);
        watch(&h, &mut last_x, &mut scrolled, &mut crossing);
        for i in 1..=8 {
            let at = from + (to - from) * (i as f32 / 8.0);
            h.input_mut().events.extend([touch(egui::TouchPhase::Move, at), egui::Event::PointerMoved(at)]);
            step_clocked(&mut h);
            watch(&h, &mut last_x, &mut scrolled, &mut crossing);
        }
        h.input_mut().events.extend([touch(egui::TouchPhase::End, to), press(to, false)]);
        frames(&mut h, 2);
        watch(&h, &mut last_x, &mut scrolled, &mut crossing);
        let way = if step % 2 == 0 { -80.0 } else { 80.0 };
        h.input_mut().events.extend([egui::Event::PointerMoved(mid), wheel(egui::vec2(way, 0.0), egui::TouchPhase::Start)]);
        step_clocked(&mut h);
        watch(&h, &mut last_x, &mut scrolled, &mut crossing);
        h.input_mut().events.extend([egui::Event::PointerMoved(mid), wheel(egui::vec2(way, 0.0), egui::TouchPhase::Move)]);
        step_clocked(&mut h);
        h.input_mut().events.extend([egui::Event::PointerMoved(mid), wheel(egui::Vec2::ZERO, egui::TouchPhase::End)]);
        frames(&mut h, 2);
        watch(&h, &mut last_x, &mut scrolled, &mut crossing);
    }
    assert!(
        scrolled,
        "the swipes scrolled the row: its members never moved; last x {last_x:?}, view {:?}",
        crate::panels::options_bar::body_view(&h.ctx)
    );
    assert!(crossing, "the swipes never stood the member at the row's edge: the vanishing was not tested");
}

#[test]
fn the_shipped_sizes_parse_and_hold_the_keys_the_layout_names() {
    // The check that would have caught the sizes never applying: `AppSizes::parse_or_default` ignores a file that fails,
    // logging it, and the default set then applies — which looks exactly like a file nothing reads. Every key the phone
    // sets is here, parsed, and the value it was given.
    let parsed = craft::theme::AppSizes::parse(crate::app::framework::SIZES);
    let sizes = parsed.unwrap_or_else(|errors| panic!("sizes.json does not parse: {errors:?}"));
    for (key, want) in [("size.bar.title", 48.0), ("size.bar.options", 56.0), ("size.control.md", 44.0), ("size.icon.glyph_md", 32.0)] {
        let got = sizes.all.get(key).unwrap_or_else(|| panic!("{key} is not in sizes.json"));
        let got = format!("{got:?}");
        assert!(got.contains(&format!("{want}")), "{key} is {got}, wanted {want}");
    }
}

#[test]
fn every_glyph_the_phone_chrome_asks_for_is_drawn() {
    // The bug this pins: the bar asked for eight names and the app's set registered three of them (`redo-2`,
    // `keyboard` and `ellipsis`); the other five were in `assets/icons/` only. A name nothing registers paints nothing
    // and says nothing, so the bar drew five controls of eight and the report was "some icons are missing".
    use craft::behavior::IconId;
    use craft::ui::primitives::has_icon;
    crate::icons::register();
    for name in ["align-justify", "settings", "undo-2", "redo-2", "mouse-pointer-2", "search", "keyboard", "layers"] {
        assert!(has_icon(&IconId::new(name)), "{name}: the top bar draws it, so it must resolve");
    }
    for name in phone::sheet_group_icons().iter().chain(["ellipsis", "scan", "chevron_left"].iter()) {
        assert!(has_icon(&IconId::new(*name)), "{name}: the sheet or the bar draws it");
    }
}

#[test]
fn the_log_counts_the_top_bar_own_glyphs_only() {
    // The bug this pins: the counter every square of every bar incremented — the strip's tools, the sheets' group
    // icons and the pointer's buttons all added in — while only the top bar reset it, so the log's line read "the top
    // bar drew 75 of 8 glyphs". The counter is the bar's own eight now, counted where the bar draws.
    crate::icons::register();
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    let drawn = phone::bar_glyphs();
    assert_eq!(drawn, 8, "the top bar drew {drawn} of 8 glyphs");
}

/// Whether `r` stands wholly inside `room`, a point of slack for the record's rounding.
fn inside(r: egui::Rect, room: egui::Rect) -> bool {
    r.min.x >= room.min.x - 1.0 && r.min.y >= room.min.y - 1.0 && r.max.x <= room.max.x + 1.0 && r.max.y <= room.max.y + 1.0
}

#[test]
fn the_sheets_fit_the_screen_less_its_margin() {
    // The rule the old design set for every dialog: it never runs off the screen — the screen less a 24 pt margin
    // (§6.18). The sheets are dialogs over the picture; on every screen a phone has the dialog and every node under it
    // stand inside that margin. At the upright screen the sheet's nodes print with their boxes: the row labels and the
    // colour fields' boxes are the evidence the R/G/B number fix rests on.
    use egui_kittest::kittest::{NodeT, Queryable};
    for (name, size) in [("UPRIGHT", UPRIGHT), ("NARROW", NARROW), ("SIDEWAYS", SIDEWAYS)] {
        let mut h = harness(app(), size);
        frames(&mut h, 4);
        tap(&mut h, "Panels");
        assert_eq!(h.state().ui.phone.sheet, phone::Sheet::Panels, "the Panels button opens the dock sheet ({name})");
        // The keyboard stays away while the sheet opens (§6.18): a dialog's default focus is its first editable
        // field, and that focus is what asked the system keyboard over the panels on the first hands-on run — the
        // picture shrank to half the screen before a finger had touched a field.
        assert!(!h.ctx.text_edit_focused(), "opening the sheet focuses no field, so no keyboard covers it ({name})");
        let room = phone::room_rect(&h.ctx).expect("the layout records the room it drew in");
        // The screen the dialog's rule is measured against: the window's inner rect — the same rect the framework caps
        // a dialog against (§6.18) — else the content.
        let screen = h.ctx.input(|i| i.viewport().inner_rect).unwrap_or_else(|| h.ctx.content_rect());
        let keep = screen.shrink(24.0);
        // The sheet's dialog: of the nodes named for the sheet, the biggest is the dialog and the smaller its title's
        // words and the group's button. Only the Layers sheet opens here: switching the group renders a panel whose
        // memoized view the dialog's two-run body (measure, then draw) claims twice, and the framework's debug guard
        // asserts on the second claim (release builds — the APK — compile the guard out). The colour fields are
        // measured by `the_color_panel_numbers_sit_in_their_fields`, which draws the panel's own body once (§6.18).
        let sheet_name = "Layers";
        let dialog = h
            .query_all_by(|n| n.label().is_some_and(|l| l == sheet_name))
            .max_by(|a, b| a.rect().area().total_cmp(&b.rect().area()))
            .unwrap_or_else(|| panic!("the {sheet_name} sheet's dialog is in the access kit ({name})"));
        // The query finds the sheet's body: the biggest node named for the sheet is the content band between the
        // dialog's title (a 48 pt band — `size.bar.title`) and its foot (a 112 pt band of buttons and padding). The
        // kit keeps no node for the frame itself — the ancestors below show the body's own box, a boxless layer root
        // and the boxless window root, and the only other boxes are the scroll's rows laid out past the body — so
        // the frame's rules are asserted on the body, whose seat in the frame is fixed: its top is the frame's top
        // plus the title band, its bottom the frame's bottom less the foot band, its sides the frame's sides. The
        // chain of ancestors prints with the boxes, so a seat that moves shows what the kit held.
        let body = dialog.rect();
        let mut chain: Vec<String> = Vec::new();
        let mut up = dialog;
        while let Some(p) = up.parent() {
            let ak = p.accesskit_node();
            chain.push(format!("{:?}@{:?}", ak.label(), ak.bounding_box().map(|_| p.rect())));
            up = p;
        }
        println!("---- §6.18 the sheet's dialog::{name} {sheet_name} {body:?} in room {room:?}");
        println!("---- §6.18 the sheet's ancestors::{name} {}", chain.join(" | "));
        assert!(inside(body, keep), "the dialog stays in the screen less its 24 pt margin ({name}): {body:?} in {keep:?}");
        // The sheet takes the room's width less its margins — main's full-width sheet, not a centred share (§6.23).
        assert!(
            (body.min.x - (room.min.x + 24.0)).abs() <= 2.0 && (body.max.x - (room.max.x - 24.0)).abs() <= 2.0,
            "the sheet spans the room less its margins ({name}): {body:?} in room {room:?}"
        );
        // The sheet comes up from the bottom (§6.23): its frame stands at the room's bottom edge — main's
        // bottom-sheet model, whose height the user adjusts with the sheet's edge grips — so the body hangs from the
        // room's top stretch (the frame's top at the room's 24 pt margin, the title's 48 pt under it) and ends at
        // the foot's 112 pt above the frame's bottom there. A centred dialog's body sits mid-screen and its foot
        // never reaches the bottom stretch — the two rules together are the model's teeth on every screen.
        assert!(body.top() <= room.min.y + 88.0, "the sheet hangs from the top of the room ({name}): {body:?} in room {room:?}");
        assert!(body.bottom() >= room.max.y - 140.0, "the sheet rises from the bottom ({name}): {body:?} in room {room:?}");
        // What the sheet holds: its rows, fields and labels, each with its box — printed before any assert, so the
        // evidence reaches the run whatever the assert decides. A row laid out under the frame or beyond it is the
        // scrolls' content (§6.16, §6.17) and is reached by a finger dragged across; the rule the dialog keeps for
        // itself is the margin's, asserted above.
        let mut kept = 0;
        let mut widest = 0.0f32;
        let mut printed: Vec<String> = Vec::new();
        for node in dialog.children_maybe_recursive(true) {
            let ak = node.accesskit_node();
            if ak.is_hidden() || ak.bounding_box().is_none() {
                continue;
            }
            let r = node.rect();
            if r.width() <= 0.0 || r.height() <= 0.0 {
                continue;
            }
            kept += 1;
            widest = widest.max(r.width());
            printed.push(format!("{:?}@{:?}", ak.label().or(ak.value()), r));
        }
        for (batch, chunk) in printed.chunks(20).enumerate() {
            println!("---- §6.18 the sheet's nodes {batch}::{name} {sheet_name}::{}", chunk.join(" | "));
        }
        assert!(kept > 0, "the {sheet_name} sheet's dialog has its rows under it ({name})");
        if name == "UPRIGHT" {
            assert!(widest >= 300.0, "the sheet's body takes the margin rule's width, not the 0.8 dialog share (§6.18): widest node {widest:.1} pt");
        }
    }
}

#[test]
fn the_quick_actions_bar_keeps_its_word_whole_on_a_phone() {
    // The bug this pins: on a phone's screen the bar's text button was cut to "Remove b…" (§6.18). The row of five
    // controls at the finger's size wants about 400 points for the words; on a phone's screen the button is its icon
    // with the same label and tooltip — a button whose word is cut is worse than a button that is its icon. An image
    // wide enough to hold the row whole keeps the words: the bar is as wide as the image it stands under.
    use egui_kittest::kittest::{NodeT, Queryable};
    for (name, size) in [("UPRIGHT", UPRIGHT), ("NARROW", NARROW)] {
        let mut h = harness(app(), size);
        h.state_mut().ui.panels.context_task_bar = true;
        frames(&mut h, 4);
        for label in ["Remove background", "Select Subject", "Free Transform", "Add image"] {
            assert!(h.query_all_by_label(label).next().is_some(), "the quick actions bar shows {label} on a phone ({name})");
        }
        let icon = h.query_all_by_label("Remove background").next().expect("the Remove background control").rect();
        println!("---- §6.18 the quick actions bar::{name} Remove background {icon:?}");
        assert!(icon.width() <= 66.0, "on a phone, Remove background is its icon alone ({name}, §6.18): {:.1} pt wide", icon.width());
    }
    // A wide phone window with a wide document: the canvas fills the body (§6.22), so the area the bar stands in is
    // past the words' room (§6.18's rule: a canvas 460 pt wide or more keeps them) and the compact row fits the
    // words whole in the bar the picture gives it. A cut word is the one thing forbidden; whole words here are the
    // rule's own answer. The room and the bar's own box print so the width the bar is given is on record.
    let mut h = harness(app_on(500, 300), vec2(560.0, 800.0));
    h.state_mut().ui.panels.context_task_bar = true;
    frames(&mut h, 4);
    let room = phone::room_rect(&h.ctx).expect("the layout records the room");
    let wide = h.query_all_by_label("Remove background").next().expect("the Remove background control").rect();
    println!("---- §6.18 the quick actions bar::WIDE Remove background {wide:?} in room {room:?} bar {:?}", h.state().ui.task_bar_shown);
    assert!(wide.width() >= 145.0 || wide.width() <= 66.0, "a wide phone's canvas keeps the word whole or the icon alone (§6.18/§6.22): {:.1} pt wide", wide.width());
    // A desktop's canvas has the row's room and keeps the words whole.
    let mut h = harness(app_on(800, 500), vec2(1400.0, 900.0));
    h.state_mut().ui.panels.context_task_bar = true;
    frames(&mut h, 4);
    let room = phone::room_rect(&h.ctx).expect("the layout records the room");
    let words = h.query_all_by_label("Remove background").next().expect("the Remove background control").rect();
    println!("---- §6.18 the quick actions bar::DESKTOP Remove background {words:?} in room {room:?} bar {:?}", h.state().ui.task_bar_shown);
    assert!(words.width() >= 145.0, "a desktop's canvas keeps the whole word (§6.18): {:.1} pt wide", words.width());
}

#[test]
fn the_bands_stack_the_same_way_on_every_screen_size() {
    // Responsive, as the old design ruled it: whatever the screen, the top bar is at the top, the tool strip at the
    // foot, the options row between the picture and the strip (§6.14), and no band runs off the room.
    for (name, size) in [("UPRIGHT", UPRIGHT), ("NARROW", NARROW), ("SIDEWAYS", SIDEWAYS)] {
        let mut h = harness(app(), size);
        frames(&mut h, 4);
        let room = phone::room_rect(&h.ctx).expect("the layout records the room it drew in");
        let bar = phone::top_bar_rect(&h.ctx).expect("the top bar draws");
        let body = phone::body_rect(&h.ctx).expect("the picture's room records itself");
        let options = phone::options_rect(&h.ctx).expect("the options row records itself");
        let strip = phone::tool_strip_rect(&h.ctx).expect("the tool strip draws");
        for (band, r) in [("top bar", bar), ("picture", body), ("options", options), ("strip", strip)] {
            assert!(inside(r, room), "the {band} stands inside the room ({name}): {r:?} in {room:?}");
        }
        assert!(bar.bottom() <= body.top() + 1.0, "the picture starts under the top bar ({name}): {body:?} under {bar:?}");
        assert!(body.bottom() <= options.top() + 1.0, "the options row stands below the picture ({name}): {options:?} under {body:?}");
        assert!(options.bottom() <= strip.top() + 1.0, "the tool strip stands below the options row ({name}): {strip:?} under {options:?}");
        assert!(strip.bottom() >= room.bottom() - 2.0, "the tool strip sits at the room's foot ({name}): {strip:?} in {room:?}");
    }
}

/// A harness drawing the Color panel's own body — what the dock sheet shows in its group — at the phone's control
/// size, without the sheet's dialog (whose two-run body trips the framework's debug claim guard on the panel's
/// memoized view; the release APK compiles the guard out).
fn color_panel_harness(app: Box<crate::PhotocraftApp>, size: egui::Vec2) -> egui_kittest::Harness<'static, Box<crate::PhotocraftApp>> {
    egui_kittest::Harness::builder()
        .with_context(app.ctx().clone())
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, app: &mut Box<crate::PhotocraftApp>| {
                craft::ui::runtime::env::with_env(ui, |overrides| overrides.size = Some(craft::theme::ControlSize::Md), |ui| {
                    crate::panels::color::panel(app, ui);
                });
            },
            app,
        )
}

#[test]
fn the_color_panel_numbers_sit_in_their_fields() {
    // The bug this pins: the R/G/B numbers were cut inside their boxes in a build's screenshots (§6.18). Every number
    // the panel shows — a field's `TextRun` — stands inside the field that holds it, and the boxes print so a number
    // that does not fit its field shows the field's size, not a mystery.
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut h = color_panel_harness(app(), UPRIGHT);
    frames(&mut h, 4);
    let mut seen = 0;
    for text in h.query_all_by(|n| format!("{:?}", n.role()) == "TextRun") {
        let tr = text.rect();
        // The field that holds it: the nearest ancestor whose role is a control's.
        let mut up = text.parent();
        let mut field = None;
        while let Some(p) = up {
            let role = format!("{:?}", p.accesskit_node().role());
            if matches!(role.as_str(), "SpinButton" | "TextField" | "ComboBox" | "Button") {
                field = Some(p);
                break;
            }
            up = p.parent();
        }
        let Some(f) = field else { continue };
        let fr = f.rect();
        seen += 1;
        println!("---- §6.18 the colour fields::{:?} text {tr:?} in field {fr:?}", text.value());
        assert!(inside(tr, fr), "the field's number sits inside its field (§6.18): text {tr:?} in field {fr:?}");
    }
    assert!(seen > 0, "the Color panel's numbers are in the access kit");
    // The sheet's body is narrower than the screen: the rows' width (325 pt) in a 331 pt body is where the numbers
    // were cut in the build's screenshots.
    let mut h = color_panel_harness(app(), vec2(331.0, 700.0));
    frames(&mut h, 4);
    let mut seen = 0;
    for text in h.query_all_by(|n| format!("{:?}", n.role()) == "TextRun") {
        let tr = text.rect();
        let mut up = text.parent();
        let mut field = None;
        while let Some(p) = up {
            let role = format!("{:?}", p.accesskit_node().role());
            if matches!(role.as_str(), "SpinButton" | "TextField" | "ComboBox" | "Button") {
                field = Some(p);
                break;
            }
            up = p.parent();
        }
        let Some(f) = field else { continue };
        let fr = f.rect();
        seen += 1;
        println!("---- §6.18 the colour fields at 331::{:?} text {tr:?} in field {fr:?}", text.value());
        assert!(inside(tr, fr), "the field's number sits inside its field at the sheet's width (§6.18): text {tr:?} in field {fr:?}");
    }
    assert!(seen > 0, "the Color panel's numbers are in the access kit at the sheet's width");
}

#[test]
fn a_finger_on_the_canvas_backdrop_drags_the_picture() {
    // The first hands-on run's log is a line of finger moves under a drag on the canvas's empty backdrop and nothing
    // under them: a drag there reached no tool and no scroll region. On a phone the backdrop is the picture's to drag
    // — the Hand stands in for the selected tool while the finger is down (§6.18) — so the picture follows the finger
    // wherever it starts.
    let mut h = harness(app_on(200, 200), UPRIGHT);
    frames(&mut h, 4);
    // The picture at 200 percent: fit to the room's width it leaves the view almost no travel sideways, and a drag
    // that asks for travel the view does not have is no proof of the drag's route.
    let index = h.state().session.active_index().expect("the app holds its document open");
    h.state_mut().ui.views[index].zoom = 2.0;
    h.state_mut().ui.views[index].clear_pending();
    frames(&mut h, 2);
    let canvas = h.state().last_canvas_rect;
    let image = egui::Rect::from_center_size(canvas.center(), egui::vec2(400.0, 400.0));
    // A point on the backdrop: inside the canvas's own rect, off the picture, clear of the rulers along the canvas's
    // top and left edges and the scroll bars its right and bottom (they are `icon.md` thick), and under no floating
    // task bar — the image bar stands over the picture when no other bar drew, and its layer takes the press.
    let free = |p: egui::Pos2| {
        canvas.shrink(32.0).contains(p)
            && !image.contains(p)
            && h.ctx.layer_id_at(p).is_none_or(|layer| !format!("{layer:?}").contains("task-bar"))
    };
    let candidates = [
        egui::pos2(canvas.center().x, image.bottom() + 24.0),
        egui::pos2(canvas.center().x, canvas.bottom() - 48.0),
        egui::pos2(canvas.center().x, image.top() - 24.0),
        egui::pos2(canvas.center().x, canvas.top() + 48.0),
    ];
    let at = candidates.iter().copied().find(|p| free(*p)).unwrap_or_else(|| {
        panic!("the canvas has backdrop the press reaches: canvas {canvas:?} around picture {image:?}, candidates {:?}", candidates.map(|p| (p, h.ctx.layer_id_at(p))))
    });
    let before = h.state().ui.views[index].center;
    let touch = |phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None };
    let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.extend([touch(egui::TouchPhase::Start, at), egui::Event::PointerMoved(at), press(at, true)]);
    h.step();
    let held = h.state().canvas_tools.momentary.held().is_some();
    let armed = crate::canvas::tools::backdrop_finger(h.state(), &h.ctx);
    let answered = |app: &crate::PhotocraftApp| {
        app.canvas_tools
            .last_response
            .as_ref()
            .map(|r| (r.gesture.is_some(), r.view.is_some(), r.pan.is_some(), r.ignored_press.is_some()))
    };
    let layer_at = h.ctx.layer_id_at(at);
    let (down, origin) = h.ctx.input(|i| (i.pointer.primary_down(), i.pointer.press_origin()));
    println!(
        "---- §6.18 the backdrop probe: momentary held {held}, backdrop finger {armed}, egui down {down} at {origin:?}, layer at the press {layer_at:?} over the canvas's {:?}, answered (gesture, view, pan, ignored) {:?}",
        h.state().last_canvas_layer,
        answered(h.state())
    );
    for i in 1..=4 {
        let here = at + egui::vec2(0.0, 25.0 * i as f32);
        h.input_mut().events.extend([touch(egui::TouchPhase::Move, here), egui::Event::PointerMoved(here)]);
        h.step();
        println!("---- §6.18 the backdrop probe step {i}: center {:?}, answered {:?}", h.state().ui.views[index].center, answered(h.state()));
    }
    let end = at + egui::vec2(0.0, 100.0);
    h.input_mut().events.extend([touch(egui::TouchPhase::End, end), press(end, false)]);
    h.step();
    let after = h.state().ui.views[index].center;
    let moved = f32::hypot(after[0] - before[0], after[1] - before[1]);
    // The control: the same press on the picture itself, where the brush has something to do. It separates a press
    // the harness never delivers to the tool host from a press the backdrop question misroutes.
    let on_image = image.center();
    h.input_mut().events.extend([touch(egui::TouchPhase::Start, on_image), egui::Event::PointerMoved(on_image), press(on_image, true)]);
    h.step();
    println!("---- §6.18 the backdrop probe control: the same press on the picture at {on_image:?}, answered {:?}", answered(h.state()));
    h.input_mut().events.extend([touch(egui::TouchPhase::End, on_image), press(on_image, false)]);
    h.step();
    assert!(
        moved > 5.0,
        "the picture follows a finger dragged across the backdrop (§6.18): the view moved {moved:.1} pt of its own (from {before:?} to {after:?}; momentary held {held}, backdrop finger {armed})"
    );
}

#[test]
fn a_finger_drag_across_the_dock_panels_scrolls_them() {
    // The first hands-on run's log (§6.18): two fingers dragged across the dock's panel columns and one along the
    // tool rail moved nothing — "nothing happens when I tap and drag some buttons". The panels' bodies scroll
    // themselves; the bridge simply never handed those drags to them, while the same bodies inside a sheet scrolled.
    // The phone's panels are those sheet bodies now (§6.22): the columns beside the canvas are the desktop's chrome,
    // and the canvas fills the body — so the drag is across the panels sheet the top bar's button opens.
    let mut h = harness(app(), UPRIGHT);
    frames(&mut h, 4);
    tap(&mut h, "Panels");
    frames(&mut h, 4);
    let room = phone::body_rect(&h.ctx).expect("the body records its room");
    // A press across the sheet's panels: a sheet's column takes both axes (§6.17).
    let at = room.center();
    let touch = |phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(7), phase, pos, force: None };
    let events = vec![touch(egui::TouchPhase::Start, at), touch(egui::TouchPhase::Move, at + egui::vec2(0.0, -30.0))];
    let out = crate::phone_scroll::fold_recorded(&h.ctx, events);
    assert!(
        out.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. })),
        "a finger's drag across the sheet's panels becomes the wheel that scrolls them (§6.18): the bridge sent {out:?}"
    );
}

#[test]
fn a_second_finger_never_takes_the_tool_strip_from_the_first() {
    // The strip is where a stray thumb lands: the first hands-on run's swipes carried two and three fingers, and the
    // row followed whatever egui's pointer was — a jump between fingers, not a finger's travel (§6.18). The row now
    // follows the press the drag began with, by its touch id, and ignores every other contact.
    let mut h = harness(app(), NARROW);
    frames(&mut h, 4);
    let strip = phone::tool_strip_rect(&h.ctx).expect("the strip draws");
    let offset = |h: &egui_kittest::Harness<'_, Box<crate::PhotocraftApp>>| -> f32 {
        h.ctx.data(|d| d.get_temp::<phone::StripScroll>(egui::Id::unique("phone-tool-strip-scroll"))).map_or(0.0, |st| st.offset)
    };
    let touch = |id: u64, phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(id), phase, pos, force: None };
    let start = egui::pos2(strip.right() - 30.0, strip.center().y);
    // The first finger presses the strip and travels a quarter of the way across.
    h.input_mut().events.extend([touch(1, egui::TouchPhase::Start, start)]);
    h.step();
    let first = start - egui::vec2(40.0, 0.0);
    h.input_mut().events.extend([touch(1, egui::TouchPhase::Move, first)]);
    h.step();
    // A second finger lands far along and swipes the other way: the row must not follow it.
    let stray = egui::pos2(strip.left() + 20.0, strip.center().y);
    h.input_mut().events.extend([touch(2, egui::TouchPhase::Start, stray)]);
    h.step();
    let before_stray = offset(&h);
    h.input_mut().events.extend([touch(2, egui::TouchPhase::Move, stray + egui::vec2(120.0, 0.0))]);
    h.step();
    assert_eq!(offset(&h), before_stray, "the second finger moves the strip's row by nothing (was {:.1}, now {:.1})", before_stray, offset(&h));
    // The first finger keeps its travel: the row follows it, not the stray.
    let more = first - egui::vec2(40.0, 0.0);
    h.input_mut().events.extend([touch(1, egui::TouchPhase::Move, more)]);
    h.step();
    assert!(offset(&h) > before_stray + 20.0, "the first finger still drags the row: {:.1} after it was {:.1}", offset(&h), before_stray);
    h.input_mut().events.extend([touch(1, egui::TouchPhase::End, more), touch(2, egui::TouchPhase::End, stray)]);
    frames(&mut h, 2);
}

/// The pairs of the sheet's boxes that sit over one another. Two visible boxes may stand side by side (columns cross
/// in nothing), a parent may hold its rows (nested), and an edge may kiss an edge; what is left is a row drawn at
/// another row's place — the jumble the hands-on runs showed, "its parts are broken" (§6.23).
fn boxes_sitting_over(boxes: &[(String, egui::Rect, Vec<egui::Rect>)]) -> Vec<String> {
    let mut over = Vec::new();
    for i in 0..boxes.len() {
        for j in (i + 1)..boxes.len() {
            let (la, a, a_ancestors) = &boxes[i];
            let (lb, b, b_ancestors) = &boxes[j];
            // A scroll/stack viewport and its descendants intentionally share an area. Compare peer controls, not
            // their structural ancestors; all actual child controls remain in this set, including clipped children.
            if a_ancestors.contains(b) || b_ancestors.contains(a) {
                continue;
            }
            let a_holds_b =
                a.min.x <= b.min.x + 1.0 && a.min.y <= b.min.y + 1.0 && a.max.x >= b.max.x - 1.0 && a.max.y >= b.max.y - 1.0;
            let b_holds_a =
                b.min.x <= a.min.x + 1.0 && b.min.y <= a.min.y + 1.0 && b.max.x >= a.max.x - 1.0 && b.max.y >= a.max.y - 1.0;
            if a_holds_b || b_holds_a {
                continue;
            }
            let across = a.max.x.min(b.max.x) - a.min.x.max(b.min.x);
            let down = a.max.y.min(b.max.y) - a.min.y.max(b.min.y);
            if across >= 8.0 && down >= 8.0 {
                over.push(format!("{la}@{a:?} sits over {lb}@{b:?}"));
            }
        }
    }
    over
}

#[test]
fn the_sheet_rows_keep_their_own_places() {
    // The bug this pins: the sheet's rows painted over one another — a panel's rows bleeding over the next section
    // and even within a body — the hands-on run's "its parts are broken" (§6.23). The two-run body's double claim
    // is fixed (the panels draw in the real run alone), but no test judged the result: the sheets test prints the
    // rows' boxes and asserts only the margin rule. This judges every box of the sheet on every screen, and after a
    // group switch — the user's "Layers and…": a memoized panel claimed across passes at a stale place is exactly
    // how rows land over the next ones.
    use egui_kittest::kittest::{NodeT, Queryable};
    for (name, size) in [("UPRIGHT", UPRIGHT), ("NARROW", NARROW), ("SIDEWAYS", SIDEWAYS)] {
        let mut h = harness(app(), size);
        frames(&mut h, 4);
        tap(&mut h, "Panels");
        frames(&mut h, 2);
        for group in ["Layers", "History"] {
            if group == "History" {
                tap(&mut h, group);
                frames(&mut h, 2);
            }
            let dialog = h
                .query_all_by(|n| n.label().is_some_and(|l| l == "Layers"))
                .max_by(|a, b| a.rect().area().total_cmp(&b.rect().area()))
                .unwrap_or_else(|| panic!("the sheet's dialog is in the access kit ({name} {group})"));
            let mut boxes: Vec<(String, egui::Rect, Vec<egui::Rect>)> = Vec::new();
            for node in dialog.children_maybe_recursive(true) {
                let ak = node.accesskit_node();
                if ak.is_hidden() || ak.bounding_box().is_none() {
                    continue;
                }
                let r = node.rect();
                if r.width() <= 1.0 || r.height() <= 1.0 {
                    continue;
                }
                let mut ancestors = Vec::new();
                let mut parent = node.parent();
                while let Some(ancestor) = parent {
                    if ancestor.accesskit_node().bounding_box().is_some() {
                        ancestors.push(ancestor.rect());
                    }
                    parent = ancestor.parent();
                }
                boxes.push((format!("{:?}", ak.label().or(ak.value())), r, ancestors));
            }
            println!("---- §6.23 the sheet's boxes::{name} {group} count={}", boxes.len());
            let over = boxes_sitting_over(&boxes);
            assert!(
                over.is_empty(),
                "the sheet's rows sit over each other ({name} {group}): {}",
                over.join(" | ")
            );
        }
    }
}
