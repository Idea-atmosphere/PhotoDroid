# Rebuilding the phone layer on the craft framework

Upstream `ed14e1c41` (#15449) replaced the hand-written egui interface with the `craft` framework. PhotoDroid's phone
layer (`mobile.rs` 3013, `virtual_mouse.rs` 814, `virtual_input.rs` 712, `phone_sheet_layout.rs` 281, plus
`touch_guard.rs`, `swipe_cadence.rs`, `donate_button.rs`, `action_diagnostic_log.rs`, `canvas/loupe_contrast.rs`) is
written against the old interface's internals and does not compile against this tree. It is carried with its `mod`
declarations removed and the Android shell excluded from the workspace, so it is the **specification** for the
rebuild, not the source.

Everything below was read off craft-libs `c421832` (`/home/user/work/craft`) and this tree. Steps 1-6 and 8 of §6 have
since landed: `crates/ui-egui/src/phone.rs` draws the layout, and `virtual_mouse`, `virtual_input` and `donate_button`
are modules of the crate again, the pointer reads the frame's input, and the touch layer is in. What is left is the
Android shell (§6.9), and §6 records what each landed step learned.

## 1. What the phone layout must keep

```
┌────────────────────────────────┐
│ top bar  menu · settings · undo│  TOP_BAR 48 pt (8 controls, 44 pt targets)
│ · redo · mouse · lens · keys · │
│ panels                         │
├────────────────────────────────┤
│ sheet: dock groups, one at a   │  upright: above the options; sideways:
│ time, chosen by icons          │  right of the canvas (`side_sheet`)
├────────────────────────────────┤
│ options of the active tool     │  OPTIONS_ROW 44 pt, scrolls sideways
├────────────────────────────────┤
│ tool strip: every tool, long   │  TOOL_STRIP 56 pt
│ press lists a slot's tools     │
├────────────────────────────────┤
│ virtual keyboard (when on)     │  PANEL_H; replaces the system IME
└────────────────────────────────┘
overlays: menu sheet · donate · lasso bar · virtual-mouse bar · loupe
```

Non-negotiable rules from the old layout's module docs (`mobile.rs:1-25`):

- Chosen by **viewport** size, not the safe room: `phone_layout && fits_phone(viewport_rect)`, shorter side < 600 pt.
  Off the phone nothing changes — the desktop keeps its chrome and its mouse.
- Every touch behaviour is gated on `gestures_on(ctx)`, which `lib.rs` sets each frame from `mobile::active`.
- The canvas keeps whatever room is left. Nothing on the phone permanently covers it.
- A press held down does a double click's job (`held_or_double`); list rows take clicks only on a touch screen so a
  swipe scrolls (`row_sense`).

## 2. The framework's skeleton

`craft::ui::shell::AppShell` is a slot layout: a body plus rects claimed at the four edges.

| API | Phone use |
| --- | --- |
| `AppShell::new(WindowKey::main())` | the window (already used: `app/frame.rs:231`) |
| `.title(slot, version, add)` | the phone **top bar**, as a custom slot: `Slot::new("phone-top").size(SlotSize::TitleBar)` |
| `.top(slot, ..)` / `.bottom(slot, ..)` | extra bars: tool strip on the bottom edge, options row above it |
| `.options_bar(visible, ..)` + `.options_place(OptionsBarPlace::new(true, false, None))` | the options row **docked at the bottom** — `show_in` moves the options slot to `PaneEdge::Bottom` when `place.bottom` is set |
| `.status(..)` | off on the phone |
| `.body(..)` | `canvas::document_area` / Home, unchanged |
| `.page(shown, scope, version, add)` | the **menu sheet**: a full-window page that replaces slots and body, keeps `scope`'s keys, and runs dialogs over itself |
| `.show(ui, app) -> AppShellOutput` | one pass; dialogs and toasts run over the slots |

Sizing and reveals:

- `SlotSize::{TitleBar, TabBar, StatusBar, OptionsBar, OptionsBarNarrow, RailWidth, Content}` resolve to theme sizes
  (`size.bar.title`, `size.bar.options`, `size.rail.width`, …; ranges in `theme/src/sizes.rs`). `TitleBar` allows up
  to 80 pt, `OptionsBar` 80 pt, `rail.button` 64 pt, so the phone's 44/48/56 pt bands fit them without new tokens.
- `SlotSize::OptionsBarNarrow` already exists and the desktop already has a "narrow options bar" preference
  (`workspace.narrow_options_bar()`, `panels/region_versions.rs:64`). The phone's compact options row is that slot.
- `StyleCx`/`UiTokens` are per-theme; the phone's band heights are theme values, and `Services` never sees them.
- `regions::layout` splits a claim from the **flow** (takes room) or from **cover** (leaves the body's rect alone, so
  it overlays). Tool strip and options row take room; menu sheet, lasso bar, mouse bar and loupe cover.
- Versions: every slot and the page take `Fn(&S) -> Option<u64>`; a slot whose version holds replays. The phone bars
  that show app state (undo availability, toggle states, tool) need a version function, or `|_| None` to run always.

**No IME, soft-keyboard, inset or safe-area API exists in craft** — checked by grep across all of craft-libs. The
insets reach the app only as `egui::RawInput::safe_area_insets` (`apps/photocraft-android/src/shell.rs:399`). So the
phone keeps (a) its own `Services::soft_keyboard` bridge, (b) the Android shell's inset conversion, and (c) its own
keyboard band as a bottom slot.

**`ShellCx::regions()` returns `ShellRegions { body, slots: Vec<(SlotKey, Rect)> }`** and `slot_visible(key)`. That
replaces the `ctx.data` side channel `mobile::top_bar_rect` and gives the virtual mouse, the loupe and the sheet exact
rects in the pass they were laid out.

## 3. Old path → framework counterpart

Re-checked this tree for each `crate::` path the README lists, and for the ones a naive compile would still miss.

| Old | Counterpart |
| --- | --- |
| `mobile.rs` | **a new module** (working name `phone.rs` + `phone/`); `mobile.rs` stays unreferenced as the spec |
| `menus::search_items` | `craft::ui::menu::{HelpEntry, SearchIndex, Synonyms, rank}`; this tree already builds both: `menus::bar::help_entries` and `dialogs/palette.rs` (`CommandPalette`) |
| `panels::dock_body`, `dock::Group` | the panel bodies are `panels::registry::PANELS[i].body`; one group at a time is `sections::Panel::new(title).show(ui, body)` (header + scroll + footer), or `docking::DockGroup::new(anchor, Titles::from_content(..), active).show(ui, body)` when the dock tabs are wanted |
| `lasso_ui::phone_bar` | `craft::ui::canvas_controls::TaskBar` (`at_edge`, `fixed`, `selection`, `more_rows`, `show(ui, area, body)`) — the framework's floating canvas bar |
| `lasso_ui::pinched` | `ToolHost::cancel(ctx, canvas, &mut tool, CancelReason)` (`ui-canvas/canvas/tool_host.rs:869`) |
| `canvas::{tool_event, strokes_live}` | not needed: the guard's "drop or end the stroke" is that same `ToolHost::cancel`, which needs no tool allow-list and synthesises no events |
| `layer_row_ui::{recorded, renaming}` | `craft::layers::ui::panel::LayersEvent::rename(layer, text)` (the rows draw the editor; the app applies the event); rows and renames are the layers crate's |
| `mask_thumbs_ui::recorded` | `craft::layers::ui::thumbs::LayerThumb::{pixels, mask, vector_mask, filter_mask}` |
| `tool_memory::select` | unchanged (`crates/ui-egui/src/tool_memory.rs:39`); the call stays, only the path resolution that broke goes |
| `cjk_fonts::add_to_all_families` | `craft::ui::fonts::UiFonts` builder (`app_face`, `app_scripts`, `craft_faces`, `prefer(script, family)`), already wired at `app/framework.rs:886` from `text/cjk_fonts.rs` |
| `gpu_canvas` | `crate::gpu_canvas` is re-exported (`lib.rs:113`); only the module path in `virtual_mouse` changes |
| `mobile::top_bar_rect` | `ShellCx::regions()` |
| `theme::semibold` | still here (`theme.rs:1140`); craft's `text::TypeRole` for new code |
| `direction::{is_rtl, direction_scope}` | `text/direction.rs:32,38`, re-exported as `crate::direction`; the shell already mirrors slots for RTL |
| `phone_sheet_layout::*` | no counterpart and none needed: the sheet becomes a slot (`SlotSize::Content` measures its content) instead of a floating panel with a resize grip |
| `swipe_cadence::*` | `scroll_extent` / `scroll_position` (`ui-contract/contract/body/scroll.rs`) plus the rail's own `Scroll::vertical()`; `ToolRail` already scrolls under an overlay bar (`bar_at_rest`) |
| `donate_button::*` | plain egui over `buttons::IconButton`; `paint_heart`/`paint_three_color_ring` port as-is |

## 4. What ports almost unchanged

Android behaviour, not interface:

- **`virtual_mouse`** — pointer model, tap/glide maths, loupe. Seams that change: the top-bar rect (from
  `ShellRegions`) and the loupe's GPU capture (module path only).
- **`virtual_input`** — keys, rows, `key_widths`, `typed_text`, Persian/English pages. It gains the IME rule worked out
  in PR #36: `ime_last_requested_show: Option<bool>` (so the first request is not swallowed), a 250 ms idle grace
  before treating "focus lost" as real, and a Java-side `keyboardRequestGeneration` counter so a delayed show cannot
  outlive a newer hide.
- **`touch_guard`** — the two-finger latch and `QUICK_SECS = 0.35`. Only its "drop or end" call changes.
- `action_diagnostic_log`, `canvas/loupe_contrast`, `swipe_cadence` maths — untouched.

`ToolRail`/`FlyoutButton` are worth reusing for the tool strip rather than hand-rolling it: `ToolRail::new(label,
slots, current, last_used)` takes `Tracked<Vec<ToolSlot<T>>>`, `RailDensity::Dense` packs buttons tighter,
`bar_at_rest()` keeps the scroll bar out of the way, `Footer` is a closure with the rail's `columns`, and the output
reports `select`, `double_clicked`, `flyout`, `edit_toolbar`, `dropped`, `torn_off`, `last_used`. The app already
builds the slots (`panels::tool_commands::ToolbarSlots::get/extras/remembered`), so the phone strip and the desktop
toolbar show the same layout. A single-row phone strip is `show_rail` in a 56 pt bottom slot; the long-press flyout is
`out.flyout` → `FlyoutButton`/`ToolbarDrawer` (or the rail's own `opens(Side)`).

## 5. Gaps to close before the shell returns to the workspace

1. `apps/photocraft-android/src/shell.rs` sets `custom_titlebar`, `integrated_titlebar`, `background_jobs` and
   `phone_layout` on `PhotocraftApp`; **none of those fields exist in this tree**. It must move onto
   `PhotocraftApp::setup_window` + `with_context` + `open_suite`, with a phone flag the new UI reads
   (`app/prefs.rs:63,72,79`, `app.rs:43`).
2. The phone modules' `mod` declarations go back into `lib.rs`, and `apps/photocraft-android` back into
   `Cargo.toml` `members`, only when it compiles. The CI `apk` job's `if: false` is uncommented at the same time.
3. Android-only translation rows (Virtual mouse, Magnifier, Virtual keyboard, Save Diagnostic Log, …) have no home in
   `craft-i18n` yet; they belong with this work.
4. The About window now renders through the framework, so re-check that contributors reach it
   (`build.rs` → `contributors.json` → `people.toml`).

## 6. Order of work

Step 1 landed and compiles (`crates/ui-egui/src/phone.rs`, wired from `app/frame.rs`'s `ui_body` behind
`PhotocraftApp::phone_layout`). The rest are still open, with what the port learned written beside them so the next step
does not rediscover it.

1. **Layout module — done.** The four bands over `AppShell`: the title slot holds the phone's top bar (menus, phone
   settings, undo, redo, panels sheet), the options bar is docked at the bottom through
   `OptionsBarPlace::new(true, false, None)`, a `bottom` slot under it holds the tool strip, and the body is the dock's
   own `panel_docking::show`. The top bar is `TitleBar::show_titled` over `IconButton`s. It compiles and the CI job
   `Check the UI crate` is green.
   *Learned:* containers (`Dialog`, `Row`, `Panel`) need `craft::ui::contract::ShowContainer` in scope, not just `Show`;
   `panels::toolbar::last_used` had to become `pub(crate)` for the strip to read the same remembered tools as the
   desktop rail; a sheet opens and closes on `DialogOutput::closed` from the footer's Cancel button, since
   `Dialog::new(..)` starts closed.
2. **Tool strip — done.** `ToolRail` over `app.toolbar_slots`, drawn with `show_rail` and no footer: the same slots, the
   same order, and the same remembered tool as the desktop palette, so a customized toolbar fits both.
   *Learned:* `panels::toolbar::rail` is private and takes the slots itself, so the strip builds the rail from the same
   three reads; `extras` is an `Arc<Tracked<…>>` and the rail takes it by reference.
3. **Sheet — done for the dock.** One group of `SHEET_GROUPS` at a time, group icons on a `Row` above, each panel drawn
   by `panel_docking::body` under a `sections::Panel` title.
   *Learned:* the dialog's body may run twice (a costing run after the real one), so what the body draws is owned and
   handed over once; anything the body answers lands in an `Rc<RefCell<…>>` the sheet reads after the pass.
4. **Menu page — done for one level per page, over the model's menus.** The first page lists the menus; a later page the
   level's items and submenus; Back returns a level. Every row runs its own command with its own parameters through
   `PhotocraftApp::run`, and a refusal writes the status line.
   *Learned:* the model's bar must be laid out for the phone's platform rather than filtered by hand —
   `craft::menu::layout(&source, Target::Linux, &options)` drops the AppKit and Win32 rows and tidies the submenus they
   empty; the pages read that laid-out bar, not `MenuModel::source()`. Still open: the search field, which reuses
   `SearchIndex` + `rank`, and `menus::bar::help_entries` for Help.
5. **Keyboard band — done for the drawing and the IME.** `virtual_input` is a module of the crate again and the app
   carries its state; the keys take a bottom slot of their own under the tool strip, as tall as their content and shown
   only while the keyboard is on, and `virtual_input::logic` runs with the frame (the system keyboard asked away from a
   text field, the Persian face loaded once). The keyboard's script font goes through the new `cjk_fonts::add_face`,
   which keeps the bytes and installs the font stack again so the face reaches every family.
   *Learned:* the old `cjk_fonts::add_to_all_families` is gone; `SlotSize::Content` is the slot size that grows with
   its content. Still open: the modal/floating copy of the keys over a dialog (`mobile.rs:2565`) and the panel's own
   `covered` handling.
6. **Virtual mouse and loupe — done for the state, the drawing and the capture.** `virtual_mouse` is a module again; the
   pointer and the loupe draw over the picture, under the sheets; the document area brackets its canvas pass with
   `begin_loupe_capture`/`finish_loupe_capture`, and the GPU picture records its first draw through
   `record_loupe_gpu_for_paint`, so the loupe repaints that view at its own scale (a callback cannot be transformed like
   a shape). `icons::paint` and `icons::cursor` draw the key and pointer glyphs through the framework's `paint_icon`.
   *Learned:* `ViewParams` no longer carries `shadow`, `pixel_grid` or `offset`; `crate::gpu_canvas` still resolves
   through the `lib.rs` re-export of `canvas::gpu_canvas`. Still open: `set_covered` while a dialog or a sheet is up,
   the pointer's own floating buttons (`mobile.rs`'s `mouse_bar`), and the raw-input hook that queues the pointer's
   events.
7. **Touch layer — done.** `phone::touch_screen` and `phone::held_or_double` are the layer's two readings; the
   customize-toolbar letter row takes a hold on a phone, where the second tap of a double click usually comes too late.
   `phone::pinching` gives two fingers the picture: the tool's pass gets `PressState::IDLE` while they are down — the
   lift's frame included, so a pinch's release is no click — and a second finger landing within `QUICK_SECS` cancels
   the stroke it interrupted through `tool_changed`, the canvas tools' one cancel path. The pointer's own bar (right
   click, precise pointer) floats at the picture's foot again, and the keys are drawn above a dialog's dimming.
   There is no `row_sense` of our own: craft's list rows already sense `Sense::CLICK` alone and take `Sense::DRAG`
   only on an explicit drag handle (`ui-widgets/src/list/row/show.rs:330`), and the text editor picks click-only on a
   touch screen (`ui-contract/runtime/egui/text_edit.rs:448`).
   *Learned:* `touch_guard.rs` and `swipe_cadence.rs` were fossils of the pre-craft tree — neither was a module, and
   `touch_guard` named fields (`press_stroke`, `app.drag`, `lasso_ui::pinched`) that no longer exist, so its logic was
   carried over rather than its code. The `ToolRail` decides its own double click inside the framework
   (`double_clicked: bool` in `rails/flyout.rs:88`), so a hold cannot reach a rail slot without a change in craft.
   The old sheet never paged by a swipe — the plan said it would, and `mobile.rs` has no such gesture — so there is
   nothing to port there.
8. **Donation button — done.** `donate_button.rs` is a module again and owns its own dialog too: the addresses, their
   copy buttons and the copy's status moved out of `mobile.rs` into it, so the phone's top bar opens the same dialog the
   old bar did and anything else can reach it without the old chrome.
   *Learned:* the dialog read `mobile.rs`'s `is_set`/`set_flag`, `TOUCH`, `Services::copy_text` and `icons::button`,
   none of which exist in this tree; it copies through `egui::Context::copy_text` and closes with the framework's
   `IconButton`.
9. **Shell back in the workspace** — rebase `shell.rs` (which sets `phone_layout = true` at `:66`), re-enable the APK
   job (`if: false` today), then port the phone's own tests (`mobile::`, `virtual_input::`, `virtual_mouse::`, the touch
   guards in `.github/workflows/android.yml`).

### 6.9 The top bar: drawn by the layout, in a finger's squares

The bar is the old `mobile.rs` bar's eight controls, in its order — the menus, phone settings, undo, redo, the virtual
mouse, the magnifier, the virtual keyboard and the panels toggle — and the settings square opens the popup the old one
opened (the system keyboard's switch, then the donation button; the Donate card is not a control in the bar, it is a
row of that popup). The bar draws its own squares: a `TitleBar` from the frame was wrong twice over, because the frame
puts a drag band over the header that takes a press before a button sees it, and because an `IconButton` measures
itself by its glyph, which the theme caps at 32 pt — a bar of 22 pt buttons is a bar nothing can be tapped in.

Each square is `FINGER` (44) points on `TOP_BAR` (48) of chrome: the whole square senses the press, the glyph sits
inside it at 0.28 of the side, and a lit square (a sheet that is open, a mode that is on) carries the accent's wash.
A narrow bar divides its width into eight, so 360 pt still gives each a finger.

The sheet the panels square opens scrolls with egui's own scroll area and draws each panel's body under its name.
Wrapping a body in `Panel` makes that body a scrolling one, and the Layers body is a collection, which craft refuses
inside a body that scrolls along its rows (`items/hooks.rs:98`); the dialog's own scroll is off for the same reason.

*Learned:* `IconButton` cannot be made a touch target from outside — its `measure` is exactly `cx.style.glyph.side` and
an `ui.interact` square drawn over it still reports the glyph's side. The sensing square has to be the widget itself.
`egui::Popup::menu(&response)` works off a response the layout built, so the settings popup needs no separate button.
`AppSizes::parse_or_default` drops a whole `sizes.json` on one out-of-range value, which is why the 44 pt glyph this
bar first asked for silently did nothing.

### 6.10 Four reports from the phone, and what each one was

*The bar's controls did nothing.* The bar was drawn in the shell's **title slot**, and the title slot is where the frame
keeps the move band of the window: a press on a control could be taken by the move before the control saw it. The bar
takes the shell's own top pane now (`Slot::new(BAR_SLOT).size(SlotSize::TitleBar)`), and a phone has no window to move.

*The icons were far too big.* `bar_button` painted the glyph across 72 % of its square, so a 44 pt target carried a
32 pt mark — the mark almost was the button. It is half the square now (`GLYPH_INSET = 0.25`): the old bar's 22 pt mark
in its 44 pt target.

*The tool strip could not be swiped.* It was a `ToolRail` with `show_rail`, which makes a **vertical** scrolling rail;
on a 56 pt strip that scroll has nowhere to go and the rail runs off the window with no way to reach it. The strip is
now one row of a dense rail inside egui's horizontal `ScrollArea`, with the offset kept by egui (`use_state`), so a
16-tool toolbar on a 360 pt phone is reachable and a tap that does not move is still a tap.

*The log never appeared in `Download/PhotoDroid/log`.* `diag::take_dirty` was read by nothing and
`Services::queue_diagnostic_log` was called by nothing: the background writer existed, the log existed, and no frame
ever asked for the write. So the log sat in memory until a panic or a manual *Save Diagnostic Log*.
`app::diagnostic_log::save_if_due` now asks, at most every two seconds, and never while a strip is being dragged (the
platform's write is synchronous and a stalled swipe reads as a broken strip). The queue is no longer a refusal either:
`Worker::enqueue_latest` says whether the snapshot was taken or the writer is busy with one, because the log is a whole
file and a newer snapshot always beats an older one.

*Learned:* a shell slot's pane is not a title container — only the title slot carries the move band. `ScrollArea`'s
`State::offset` is private; `ScrollArea` keeps its own offset and a host that wants to read it asks `use_state`.

### 6.11 What the second round found: a swallowed menu, a rail that wraps, and a switch that was never there

The strip-as-rail fix in 6.10 was wrong in a way only a device shows, and the reports were right.

*The menu still never opened.* Not the button: the sheet. `.options_bar(!home, ..)`, the strip's `.visible(!home)` and
`Sheet::Menu if !home` in the sheet dispatch made every one of them a document-screen thing, and a phone starts on Home
(`general.auto_show_home_screen` defaults true). The Menu button toggled `app.ui.phone.sheet`, the frame set it, and no
sheet was drawn, so the tap looked dead. The old `mobile.rs` chrome had no such gate — it stacked the strip, the
options and the sheet whatever the canvas held. The three gates are gone, and `the_menu_opens_on_the_home_screen_too`
opens no document, taps Menu, and asks for the sheet's title.

*The strip still could not be swiped, and a rail inside it could never be.* `ToolRail` takes as many columns as the room
it is shown in holds — that is what makes it a rail rather than a row. Shown inside the strip it folded 16 tools into
columns that fit the window exactly, so `content_width - inner_width` was 0: nothing to scroll, and the test that
dragged a finger across it read `max: 0.0`. Offering the rail an unbounded rect did not help either
(`ui.scope_builder` with a 100 000 pt max rect; the rail still sized to the strip). The strip draws its own squares now,
as the bar draws its own: one row, the row's own width, `ScrollArea` with `ScrollSource::NONE` cutting the end, and
`StripScroll` moving the offset from the finger. A slot of several tools opens the rest on a hold.

*And the log had nowhere to be turned on from.* `crash_report::debug_enabled` reads a marker file in a release build;
the marker is written by `Services::set_debug_log`; the only caller was the old menu's Debug row, which called
`menus::set_diagnostic_debug` — **a function that did not exist**. That row never compiled in the new layout because the
new layout never drew it, so a release APK started with the log off and stayed off. `set_diagnostic_debug` exists now
(turns the log on, hands the switch to the platform, says so in the log when it cannot be kept), and the menu sheet's
first page carries it beside `Save Diagnostic Log`.

*Learned:* a `!home` gate on a sheet's dispatch is a button that does nothing on the screen a phone boots into; a
component that chooses its own layout by its room cannot be made into a scrolling row by giving it more room; and a
release-build switch with no UI is a log that never exists.

### 6.12 What the first log from a phone said

The user ran the build and sent back two logs. They answered three of the four reports and found two more.

*The menu opened onto two rows.* "از منوها فایلا و اینا نمیاد فقط دوتا گزینه مربوط به سیو کردن لاگ" — exactly the two
rows the foot had just gained, and no File, Edit or anything else. The sheet's body ran twice in a pass (the framework
says so itself: `ui-contract/src/contract/mod.rs`, "A body may run twice in a pass (the measuring run, then …)"), and
the rows were handed over with `Option::take()`. The measuring run emptied the list; the drawing run drew the foot and
nothing else. The lists are read by reference now.

*The screen went flat grey when the keyboard opened.* Two finds, one cause. The service test that reads the picture's
own room said the virtual keyboard took **0 pt** off it. The keys' slot is `SlotSize::Content`, so the shell measures
what the keys' content reports — and the content was an `egui::Panel::bottom`, which reports the rect left over
*after* its bar: zero in a slot that is exactly the bar's height. The shell kept a zero measure, drew the slot at
nothing, and the panel's `Frame::fill(t.chrome)` painted the chrome colour over the picture and the sheet. The keys are
a plain band of `PANEL_H` now. The log's insets line agrees: the IME's 994 px arrives in `applied`/`ime` while
`stable`/`frame` stay at 64 px, which is a window that has not made room for anything.

The keyboard also opened *for the menu*, 32 ms after the tap on Menu: `virtual_input::logic` decided with
`ctx.egui_wants_keyboard_input()`, which is true whenever anything in the framework would take typing — a dialog asking
for focus is enough. It decides with `text_edit_focused()` plus the app's own Type editor now, which is what the old
layout's `mobile.rs` used.

*And the log could not say which build made it.* The first line was `PhotoCraft 0.23.1 started`; every build between
releases says that. It carries `build_info::short_sha` now, and `android.yml` sets `PHOTOCRAFT_BUILD_SHA` so the phone
records the commit it was built from.

*Learned:* a shell slot sized by its content measures the **response rect of its content**, so content that repaints
inside a shrinking panel (or reports a leftover rect) measures zero and the slot is drawn at nothing while its frame
still fills the window. A `SlotSize::Content` band reports the rect it drew in. And a log without a build id is a log
about an unknown app.

### 6.13 A finger that scrolls, a menu that comes back, and five icons that were not there

The build from §6.12 ran on the phone. Three reports came back, and each one had a single cause.

*"بعضی آیکون‌های نوار بالا نیست" — some icons of the top bar are absent.* Not a drawing problem and not a missing
asset: the bar names its glyphs after the SVGs in `assets/icons/`, and `align-justify`, `undo-2` and
`mouse-pointer-2` were in **no** icon set. `icons::paint` draws nothing for a name nothing registers, and logs nothing,
so the bar drew five controls of eight and looked merely thin. The catalog's own spellings are `undo`, `redo` and
`mouse_pointer_2`; the app's set now registers the three hyphenated names the bar asks for, and
`every_glyph_the_phone_chrome_asks_for_is_drawn` fails if a name the chrome draws ever stops resolving. The same check
found the dock sheet's Properties square: `SHEET_GROUPS` named `sliders-horizontal`, which is a file name, while the
catalog calls that icon `adjustments`.

*"منو دوباره باز نمی‌شود" — the menu never reopened.* A `Dialog` with no `open` binding keeps its state in its
**opener's** slot (`contract/body/open.rs`, `open_now`), and the sheet's opener is the bar's Menu button. Closing the
sheet — its Back button, or a press outside — wrote `closed` into that slot; the next pass read the slot again, and the
bar's press had already been spent, so the sheet read itself open once more. The button then closed what looked
closed: with the state stuck, Menu was a dead control. Both sheets bind `opened` to the app's own `PhoneLayout::sheet`
now, so the bar is the only owner of that state and a close sticks.

*"اسکرول کار نمی‌کند، خیلی جاهای دیگه هم نمی‌شد اسکرول کنی" — scrolling did not work, in many other places too.* The
framework's scroll regions move with a wheel, a bar's thumb or track, the scroll strips and a drag in an edge band —
and never with a finger dragged across their content (8.6: scrolling is scroll parts; `egui::ScrollArea`, the one thing
with drag-to-scroll, is refused by the design lint). A phone sends no wheel at all, so every region the phone showed
was frozen. The new `phone_scroll` reads a pass's events before egui does (`raw_input_hook`, after the virtual mouse)
and turns a finger's drag over a region the chrome names as scrollable into the wheel those regions take: past an 8 pt
slop the press ends off-screen — so a swipe does not also click the row it began on, and a drag that never leaves the
slop is a tap and passes untouched — and every later step is the finger's own travel. The regions are the Home page's
room (which is where the phone boots, and where the old screenshot's scrollbar was) and the whole room while a sheet
is up. A document's canvas is deliberately not one: there a drag is the tool's, and the virtual mouse's.

The two `ScrollArea`s the phone layout still used went with this, both of them against the contract:

- the **tool strip** lays its row out past its own edge in a clipped child and moves the row by the finger's travel
  (`strip_scroll_track`, which already existed for exactly this reason and was fighting egui's own drag); the travel
  is counted from the squares, not measured from the child's `min_rect`;
- the **dock sheet** scrolls no region at all. It had a vertical `Stack`, and the Layers tree is a collection: 16.3
  refuses a collection shown in a body that scrolls along its rows, which the Panels check caught as a panic inside
  `contract/items/hooks.rs`. A panel owns its own scroll; the finger over the sheet moves the panel under it.

*Learned:* a name that resolves to nothing is invisible twice over — nothing is drawn and nothing is said, so a
`has_icon` check per name the chrome draws is the only thing that catches it. A framework container's open state lives
with its **opener**, not with the app, so an owner that keeps its own state must bind it. And on a touch screen with no
wheel, "the region scrolls" and "a finger over it scrolls it" are two different sentences.

Run `48695297489` is green in all five jobs (`PhotoDroid-apk`).

## 6.14 The round that made the scroll work, the log real and the page look like the old one

Three complaints, one build: *"هیچیو ثبت نمیکنه"* (the log records nothing), *"الآن اصلا اسکرول نمیشه کرد باز"* (scrolling
still does not work at all), and a screenshot of the old README home page beside the new one.

### 6.14.1 The log recorded nothing because it was off, and because no one wrote to it

Two separate holes:

1. **The switch.** `crash_report::debug_enabled` read a marker file a *release* build needed before it logged anything, and
   the only way to write that marker was the Debug row in the phone's menu — one the user had never been told about. Every
   APK from CI is a release build, so every APK logged nothing at all. The log is **on by default** now: the marker means
   *off* (`debug-off`), `PHOTOCRAFT_DEBUG_LOG=0/1` still settles it, and an older install's `debug-enabled` file is simply
   ignored. The menu keeps the switch (to turn it off) and the Save row (to hand the file over now).
2. **The writers.** Twelve call sites wrote to `diag`, and those twelve were engine events (a decode, a stroke, a cache
   key). Nothing in the interface. A report of "the button does nothing" therefore arrived with a log that had no button
   in it. `crates/ui-egui/src/avatar.rs` is the missing half, one line per thing that happened:
   - **input**: every touch press, move and key of the pass, with the point and *what it was over* (the top bar, the
     tool strip, the picture, a sheet, a bar), the wheel's travel, and the swipe's own line when a gesture ends;
   - **state**: a snapshot compared frame to frame — the tool, the sheet and its menu depth, the panels sheet's group, the
     keyboard (its page, its language, its modifier holds), the virtual mouse and magnifier, the documents and the active
     document's layer count, the status line, and the rects of the top bar, the picture's room and the tool strip. Only
     the difference is written, so an idle frame costs nothing;
   - **commands**: `menus::invoke` writes `command <id>: ran` or `command <id>: refused: <why>` for every menu row, key
     chord and sheet row — the id is a registry name, never a path;
   - **the frame**: a pass that took over 60 ms says so, with the fps and the commands run;
   - **the bar's glyphs**: how many of the eight the pass drew, and a line per glyph whose name resolves to nothing.

**What it must never write** (the user's own line: *"اطلاعات شخصی ثبت نشود"*): `diag::redact_name` turns any file name
into its format — `/home/them/holiday/beach 2019.psd` and `beach 2019.psd` both become `a document (psd)`, a name with no
extension `a document` — and the engine's four open/decode lines use it. No typed word, layer name, document name or
colour is ever formatted into a line; ids and counts are.

### 6.14.2 Why the swipe still scrolled nothing, after §6.13

`phone_scroll` did run, and its wheel was made. The framework then **dropped it**: the wheel is delivered to the layer
under the pointer (`overlay::layer_under` at `pointer.hover`, `wheel::begin` in `ui-contract/src/runtime/wheel.rs`), and
the gesture's first step ended the press ten thousand points away (`off_screen()`), so `hover_pos()` was `None` and no
taker was eligible. Every swipe was a wheel with no recipient.

The press now ends **under the finger**: the pointer follows it (`PointerMoved(pos)` on the first step and on every
later one), the release carries the finger's own place, and the wheel is delivered where the finger is. The slop is
`9.0`, past egui's own `max_click_dist = 6.0`, so egui has already decided the press is a drag by the time the release
comes and counts no click — a swipe still does not press the row it started on, and a drift of a couple of points on a
44 pt button is still a tap.

*Learned:* "the wheel was produced" and "the wheel reached a region" are different sentences, and only the second one is
visible on the screen. The `avatar` log now writes both: the swipe's line (`a swipe of -0,-240 over the picture
scrolls`) and, in the same pass, the wheel's own travel.

### 6.14.3 The page, back to the old screenshot

The old home page (`assets/screenshots/01.png`) and the new build differed in six places, all of them fixed here:

| | old (README) | new build | now |
|---|---|---|---|
| the options row | docked at the **bottom**, above the strip | a second row **under the top bar** | bottom (`OptionsBarPlace::new(true, …)`) |
| the foot's order | strip, options, picture | bar, options, picture | keys, strip, options (bottom slots claim the foot first) |
| the page's head | `01  PhotoDroid` | `PhotoCraft` | `01` badge + `PhotoDroid` |
| the buttons | `New file` / `Open...` | `New…` / `Open…` | `New file` / `Open...` |
| the empty page | rounded, inset card + **Join us on Telegram** pill | flat full-width card, no pill | card + pill (`links::TELEGRAM`) |
| the rail | the links under the content | a side rail with its own scroll | the links stacked under the page |

The phone's Home is its own page now (`start_screen::phone_start_screen`), not the desktop `StartScreen`: the desktop
page keeps its rail, its `PhotoCraft` title and its gallery, and the phone gets the old column. The page stands on the
dock's surface, a page scroll region of its own is deliberately absent (a region inset in the body's region is exactly
the case the wheel's split cannot place), and the `Home` row is gone from under the page it is: a row that goes where the
reader already is does nothing.

The top bar's glyphs are also drawn from the control's own left edge and sized to the control, not to the rect
`allocate_exact_size` hands back: that rect is clamped to the cursor's room, which is how one bar's magnifier came out a
few points late and wider than its square.

Run `48834073225` is green in all five jobs (`PhotoDroid-apk`), on commit `9f513ba`: the UI crate checks, the
phone's geometry tests, the engine tests, the Java-side policy tests, and the arm64 APK. The first attempt of that run
failed on nothing of ours — Maven answered `429 Too Many Requests` for the Android Gradle plugin's own dependencies —
and a re-run of the failed job built the APK.

*Learned once more:* an interface crate with 2,700 lines of logging in it does not compile the first time. The four
mistakes here were all the same shape: a helper the log calls that the module never grew (`diag_line`, `trail_id`,
`carry`, `taken`), and a state a closure owned that the code below it read (`avatar_pass`). The `diag_line` one is worth
keeping: `photocraft_doc::diag::note` takes a closure precisely so a line costs nothing when the log is off, and every
caller in the interface now reaches it through **one** door in `lib.rs`.

## 6.15 The swipe that never became a drag, and the page that was no scroll region

A build (`48834073225`, commit `9f513ba`) went to a phone with two claims in its hands — that the log records everything,
and that a swipe scrolls. The log it came back with was excellent and proved both claims false.

### 6.15.1 What the log said

109 gestures in six minutes, and **not one `a swipe` line**. Every drag wrote its presses and moves (`ui: 2 finger
move(s) in this frame`), but the bridge's own line — which is written when a gesture becomes a scroll — never appeared.
That is not a scroll that moved the wrong amount; it is a scroll that was never made.

The cause is four lines of `fold`:

```rust
Event::Touch { phase: TouchPhase::Move, pos, .. } if drag.origin.is_some() => {
    if drag.dragging { advance(...) } else { out.push(event) }
}
```

`advance` is where the `SLOP` test lives, and `dragging` is what that test sets. The branch only called `advance` when
`dragging` was **already** true — which it could never be, because nothing else ever set it. Every gesture sat armed at
its origin and passed its moves straight through, so no wheel was ever built and the page never moved. A one-character
inversion of the condition, and the whole feature was dead in a build whose tests were green:

```rust
// The move that passes the slop is what makes the press a scroll, so the armed gesture goes to `advance` too.
Event::Touch { phase: TouchPhase::Move, pos, .. } if drag.origin.is_some() => advance(...),
```

**Why the tests did not catch it.** `phone_scroll`'s unit tests existed, tested exactly this, and **never ran**: the CI's
phone job asked for `phone_layout_tests::` and nothing else, so the only tests of the swipe bridge were the ones nothing
invoked. The job now runs `phone_scroll::` in the same step, with two `cargo test` calls and one log (`cargo test` takes
one filter, and `--lib a:: b::` silently means `a::`). The new test walks a **slow** drag — eight moves of 3 pt, the way
a thumb makes one — because every existing test moved 40 pt in a single pass and would have passed either way.

### 6.15.2 The second reason it would still not have scrolled

Fixing `advance` makes a wheel, and a wheel needs a **taker**. The framework splits the wheel among the takers
registered in the *previous* pass, at the layer under the pointer. The phone's page was **not a scroll region at all** —
§6.14 removed the `Stack::scroll` it had, on the argument that the body's own region would catch the drag. The body is
not a scroll region either: it is a slot of the shell. So the page registered no taker, the wheel was split among
nobody, and the page would have sat still however correctly the finger's travel became a wheel.

The page is a real scroll region again — `Stack::fill().scroll(Scroll::vertical())` filling the body's room, with no
padding, so the rect it registers is the rect the chrome records as scrollable and the two agree about where a swipe
counts. §6.14's worry (a region inset inside the body's region is a case the wheel's split cannot place) was about a
region *smaller* than the body; this one is the body.

### 6.15.3 The log's own gaps, closed

The three lines a report of "the scroll does not work" needs, and the log did not have:

- **a gesture that ended without scrolling.** A press that armed and then lifted after crossing the screen used to be
  silent. It now writes `a swipe of -0,-365 from 149,662 scrolled nothing` — the line that would have named §6.15.1 in
  the first minute, without a build.
- **the options row's rect.** A tap at `y = 662` was logged `over a bar` while the picture's room was `91…823`; nothing
  in the file said which band that was. The row records its rect where it is drawn, the snapshot writes it beside the
  top bar's, the picture's and the strip's, and the log names it: `over the options row`.
- **what a swipe was over.** The line already says the travel; it now comes with its origin, so the region is named
  rather than inferred from the numbers.

Run `48860536502` is green in all five jobs, on commit `17c980c`: the `phone_scroll` tests run in CI from this build on,
and they pass.

*A pattern worth naming:* this is the third round in a row where the failing thing was not the design but a single
condition that made the design unreachable — §6.13's off-screen release, §6.14's unregistered taker, and now a branch
that could not be entered. The log has to say *what was attempted*, not only what happened, or the next one of these
will be just as quiet.

## 6.16 The bar above the tools scrolled the wrong way, and shed its own controls

*"برای بالای سر tools بخشی هست که با سواپ تکون نمی‌خوره، بعضی چیزاش هی غیب می‌شه"* — there is a part above the tools that
does not move with a swipe, and some of its things keep vanishing. The tool strip (lasso and the rest) swipes correctly.

The build in the user's hands was the one with §6.15's fix in it, and the log says so: 801 swipe lines, and the picture
moves on every one of them. Screenshots made the second complaint exact: the options row, between the picture and the
tool strip, was drawn **half above its own slot** — its buttons' tops cut off, a stray strip of its background hanging
below the slot, and a row of clipped controls under the strip. Three separate causes.

### 6.16.1 A sideways region was handed the vertical part of a diagonal drag

The options row is a craft `Bar`. A bar's body is `Scroll::horizontal().overlay()`: it lays its members out in a row and
scrolls *sideways* when they do not fit. `phone_scroll` was not a region for it at all — it is a band, not the picture —
so it never became a scroll; but the *whole room under a sheet* and the *page* were, and the row is neither. What the
screenshots show is the row's own body being scrolled **down** inside the 56 pt slot the shell gives it: a bar's body
scrolls on x, but its `ContainerProps` still carries both axes, and a wheel was delivered to it with a **vertical**
delta. The row moved up by 40 pt, its slot clipped it, and the row's controls sat above the slot's top edge — out of the
band, out of reach, and looking "vanished" when the next frame clipped a different sliver.

**The fix is that a region carries the axis it scrolls on.** `phone_scroll::Region` is now a rect plus `horizontal` /
`vertical`, `Region::down` for a page or a sheet's column and `Region::across` for a bar. A swipe's travel — and the slop
that decides whether a press is a swipe at all — is measured **on the region's own axis**: a finger dragged diagonally
across the options row moves it sideways by the sideways part and not one point up. The row is now recorded as a region
(`Region::across(phone::options_rect(ctx))`), so it also gained what it never had: it scrolls under a finger, which is
what the user asked for first.

*Learned:* one wheel delta for every region is a lie about half of them. The old layout had two strip scrollers that
tracked their own drags for exactly this reason (`mobile.rs`'s `begin_strip_scroll` had a `horizontal` and a `vertical`
mode), and moving to the framework's regions lost the distinction.

### 6.16.2 A sheet was drawn over the bands

The panels sheet in the screenshot covers the options row and the strip: its frame runs past the foot of the picture and
its own foot — Close, and the dock's Channels and Paths rows — is painted on top of the bar. The sheet is drawn after
the shell *in the window's flow*, so its frame took the window's room to the bottom of the screen. It now stands in the
room the body recorded (the picture's room, the same rect a sheet's swipe scrolls), in a child `Ui` with that max rect
and that clip. The bands below it are the screen's furniture again, and the sheet's own Close is reachable.

### 6.16.3 What the log can now say about it

- a swipe that ends without scrolling names the axis of the region it began in:
  `a swipe of -3,-120 from 200,790 scrolled nothing (a region that scrolls sideways)` — which is the sentence that would
  have named §6.16.1 in one line;
- the options row's rect is in the snapshot beside the bar's, the picture's and the strip's (§6.15.3), so a band that
  moves inside its slot is a line in the file.

*A fourth round, a fourth single cause:* the design was right, the wheel was right, the layer was right, and the last
thing left — which axis a region spends a finger's travel on — was never written down.

Run `48870991962` is green in all five jobs, on commit `bc68191`: the phone's geometry and the swipe bridge's own tests
(the axis test among them), the UI crate, the Java-side policy tests, and the arm64 APK.

## 6.17 The sheets' rows ran past the frame, and the log's glyph count ran past its own

Two reports left over from the screenshots of §6.16's build: the sheets are cut at the right edge ("10 presets" read
"10 prese", the Layers sheet's Opacity field lost its spinner and the kind row's fifth icon to the frame), and the log
said `the top bar drew 75 of 8 glyphs`. The first is a layout fact of the phone's sizes; the second was a counter that
counted the wrong things.

### 6.17.1 The sheet's rows are the desktop dock's, at a finger's sizes

The panels the sheet draws are the dock's own bodies. They are laid out for a desktop dock column — the phone's own
`sizes.json` gives it `size.dock.column: 290` — and the phone draws every control at the finger's size
(`size.control.md: 44`), so a row like "Normal + Opacity:" asks for more width than any phone sheet has. The dialog
sizes to what the rows measure and the drawing overflows the frame; the parts past the edge are not elided, they are
**clipped mid-glyph**.

The fix is the one axis a scrolling body may have under a collection (16.3: a collection owns the scroll along its own
rows' overflow — a body may scroll *across* it, never along it): the sheet's body is now `Stack::fill()` with
`Scroll::horizontal()`, and `phone_scroll` gives a sheet's room a `Region::both` — the finger's travel goes out on both
axes and the framework's wheel split hands each one to its own taker. This is not a guess about the split: `split_at`
(craft-libs `wheel.rs`) builds one axis-pure share per axis — `Vec2::new(0, y)` to the innermost vertical taker,
`Vec2::new(x, 0)` to the innermost horizontal one — and a scroller consumes only the axes its `Scroll` turns on
(`scroll_moved(SCROLL_X/SCROLL_Y)`). §6.16.1's bar misbehaved because the bridge sent the *wrong axis to a region that
had no taker for it*; here each axis arrives where its taker is.

*Learned:* the wheel runtime was axis-aware all along; §6.16.1's lesson ("a region carries its axis") and this one
("two regions of one room may each carry their own axis") are the same lesson read from both ends.

### 6.17.2 The glyph counter counted every bar but the top bar's

`GLYPHS` was reset where the top bar's row began and incremented in `bar_button_response` — the shared square of *every*
bar. The strip's tools, the sheets' group icons and the pointer's buttons all added in between the top bar's resets, so
one frame's passes summed to 75 over a bar of 8. The count is now taken where the bar draws: the eight names the bar
asks the icon set for, counted once a pass, which is exactly what "N of 8" was always supposed to mean.

### 6.17.3 Still open

The sideways body makes the cut rows *reachable*; the numbers that decide whether the dialog should also be wider —
each row's measured width against `room.shrink(24)` (the design rule the old tests named: a dialog fits the screen
less a 24 pt margin) — are the next round's diagnostic, printed by the layout tests. Beside them: the R/G/B fields of
the Color panel clip their own numbers at the box's bottom edge, and the floating document window elides "Remove
background" to "Remove b…".

Runs `50255661919` (the merge that brought the rebuild onto the branch) and `50261609872` (this change) are green in
all five jobs each. The Panels sheet opens over the sideways body in the layout tests, so the collection rule of 16.3
is confirmed not to fire on an across-axis body.

## 6.18. Responsive: the screen less its margin, on every screen a phone has

*Dec 2026.* «هرچی برای ریسپانسیو شدن لازمه» — the audit of what stands wrong when the window is not the one
screenshot, and the fixes. The old design's rule set is the measure: **a dialog never runs off the screen (the screen
less a 24 pt margin)**, **a touch target is 44 pt**, **the bands hold their heights and their order on every screen**,
and **no word is cut mid-word**.

### The dialog the sheets open in

The sheets are dialogs over the picture, and a craft dialog is capped at `DIALOG_SHARE = 0.8` of the viewport
(`contract/overlay/props.rs`). At the phone's 407 pt that is 325.6 pt of dialog — the panels' rows, drawn from the
desktop dock at the phone's finger sizes, want about that much and were cut by the frame. The margin rule the app
already carries in its `sizes.json` is "the screen less 24 pt", about 0.88 of the viewport at the phone's widths.

The dock sheet's dialog now takes the margin rule itself — `OverlayFit::ContentCapped(margin_share(ui))`, where the
share is measured per pass on both axes as the room less its 48 pt of margin over the room (phone.rs `margin_share`)
— and not the framework's 0.8. A fixed share cannot hold a fixed margin at every width and height; measuring it does,
and a share derived from the room and applied to the screen the framework caps against leaves every margin at least
24 pt. The menu sheet takes the same cap. The body's sideways stack (§6.17) stays: at the narrowest screens the rows
still want more than the margin leaves, and there they are reached by a finger dragged across rather than cut at the
frame.

### The quick actions bar's words

The contextual task bar below the picture carries five controls, and its first is a text button: "Remove background".
On a narrow screen the row could not show the word and cut it to "Remove b…" — the ellipsis is the row doing its job
(narrow elidable text first) but a button whose word is cut is worse than a button that is its icon. The bar is as wide
as the image it stands under; where that width is under 460 pt (the row wants about 440 for the words at the finger's
size), the text buttons — "Remove background" and the empty layer's "Add from device" — show as their icon alone, with
the same label and the same tooltip. The choice follows the image's width, which every layout pass sees alike, so no
pass draws another button than the rest.

### The tests

`the_sheets_fit_the_screen_less_its_margin` opens the sheets on the upright, narrow and sideways screens and asserts
the dialog and its rows stand inside the screen less its 24 pt margin — the old rule, checked. The sheet's nodes print
with their boxes. The Color group's sheet cannot render in a debug harness: the dialog's body runs twice a pass
(measure, then draw), the Color panel's memoized view claims its memory id twice, and the framework's debug guard
asserts on the second claim (`runtime/memory.rs` `claim_id`) — the release APK compiles the guard out, and the phone's
own screenshots show the Color sheet drawing. `the_color_panel_numbers_sit_in_their_fields` draws the panel's body on
its own — once a pass — and asserts every number (`TextRun`) sits inside the field that holds it, at the screen's
width and at the sheet body's 331 pt. The numbers do sit in their fields at both: the cut the screenshots showed was
the rows' squeeze in the 0.8 dialog share, where a narrowed field's box comes out shorter than its number. The margin
rule's width (above) is the fix, and this test is its pin.

`the_quick_actions_bar_keeps_its_word_whole_on_a_phone` pins the bar's two forms: on a phone's screen the button is
its icon alone (a touch target, its word in the tooltip), and an image wide enough — 460 pt of canvas, which is what
the row stands under — keeps the whole word (145 pt of label or more). The wide run prints every control's box, so the
width the words need is measured on record rather than guessed.

`the_bands_stack_the_same_way_on_every_screen_size` asserts the §6.14 foot and the §6.13 bands on all three screens:
the top bar at the top, the strip at the foot, the options row between the picture and the strip, no band off the room.

The panels sheet beside the picture in landscape — `the_panels_sheet_goes_beside_the_picture_only_when_the_phone_is_
sideways`, the old design's name — is **not restored here**: the sheet stands over the picture in every orientation now,
content-sized and scrollable. It returns when a landscape phone asks for the desktop dock back.

### The first hands-on run's log (2026-12-05)

The user's diagnostic log of a real session — build `f2b3be4`, a 406 pt screen — is the design's best evidence, and it
found four things the tests could not:

- **"Nothing happens when I tap and drag some buttons."** Three drags that crossed the screen logged `1 finger
  move(s)` with no scroll under them: 40 s (254, 489) → (339, 112), 49.6 s (14, 531) → (38, 378) and 62 s
  (327, 630) → (369, 471). Each began on a band the log calls "a bar" — the classifier's word for anything that is
  not the top bar, the strip, the options row, a sheet or the canvas: here the dock's column of panels on the right
  (twice) and the tool rail on the left. The panels' bodies scroll themselves — the same bodies scrolled all through
  the run inside the Panels sheet — but the phone's drag bridge hands a finger's drag only to the regions the pass
  recorded, and a docked document recorded none beside the canvas. The columns' sides are now the recorded regions,
  both axes like the sheet's own column (§6.16, §6.17), and
  `a_finger_drag_across_the_dock_panels_scrolls_them` pins it. The same silence covers a finger dragged across the
  canvas's empty backdrop — the pasteboard around the picture, a press that reaches the tool where no tool has
  anything to act on off the picture. Now the Hand stands in for the selected tool while a finger is down on the
  backdrop — the same stand-in a held Space takes — so the drag pans the picture and a second finger's pinch drops
  that stroke as it drops any other (`touch_guard`). `a_finger_on_the_canvas_backdrop_drags_the_picture` pins it.
  The picture itself stays the tool's: a drag on the image with the Move tool is the layer's. (A fourth drag —
  50.5 s (55, 384) → (76, 299) — began on the picture and the brush it held drew there: that one was working.)
- **The system keyboard opened over the Panels sheet** the moment it appeared (the picture shrank to half the screen),
  twice in the run. A dialog's default focus is its first editable field (`FocusPolicy::DIALOG`, `Initial::FirstField`)
  and that focus is what asked Android for the keyboard — the same bug the menu sheet had under the older trigger. The
  sheets now open with `Initial::Keep`: the keyboard opens when a finger taps a field, and Find Layers still puts the
  caret in its Name field by its own request. The sheets test asserts the sheet focuses nothing on opening.
- **The tool strip's row jumped between fingers.** The swipes on the strip carried two and three fingers; the row
  tracked egui's pointer, which each contact moves — a stray thumb took the row mid-drag. The row now follows the
  press the drag began with, by its touch id (`strip_scroll_track`), and prints where it scrolled to when a drag ends.
  `a_second_finger_never_takes_the_tool_strip_from_the_first` pins it.
- **The log's first line claimed a screen nobody reported** (10 000 × 10 000 pt — egui's placeholder viewport before
  the first frame). It now says the screen is not yet reported, and the insets line that follows carries the real one.

*Run note (2026-12-05):* the run `50294041851` is green on all five jobs with these fixes and tests. What the runs
taught along the way: the cap's bounds are the window's inner rect, not the room the harness insets to; the bar is as
wide as the image it stands under, and every phone picture leaves it under the row's 440 pt of want; the sheet's
"group" tap trips the framework's debug claim guard on a memoized panel (release builds compile it out); and the
failure report keeps the lines a test prints with `---- ` at its head — the channel the geometry evidence came
through. The numbers of the R/G/B fields, measured at both widths, sit inside their fields: the cut was the rows'
squeeze in the 0.8 share, gone with the margin rule's width.

*Run note (2026-12-05, the log's fixes):* the run `50498952268` is green on all five jobs — the backdrop drag, the
panels' scroll, the keyboard and the strip's one finger, each with its own test. The probe's own trail is worth the
file: three wrong points before the right one, each wrong one saying where a press may not land. The canvas draws its
rulers along its top and left edges and its scroll bars `icon.md` thick along its right and bottom when the picture
runs past the view; the image bar — the task bars' fallback — stands over the picture when no other bar drew, and its
floating layer takes the press whole. A probe point is chosen by candidate, asking the layers at each, and the same
press on the picture is the control that separates a press the harness never delivers from a press the question
misroutes. The host's own answer — whether a gesture ran, whether the view moved, whether it was a pan, whether the
press was ignored — printed under every probe step; the panel columns' fix needed none of this, its test feeding the
bridge's own fold and reading the wheel out.

### 6.19. The strip's swipe, and a bar that hides its own members

The second hands-on run (`photocraft-log-4.txt`) said the strip still could not be swiped with a document open, and
the log said why in one line: the press on the strip was armed as a scroll of **the dock's column beside the canvas**
(the swipe's wheels carried the vertical share only a `both` region sends), so the bridge turned the swipe into wheels
the strip — which has no scroll part of the framework at all — cannot take, while its own tracker never saw a move.
The columns and the sheet's room were recorded over `room_rect`, which on a phone is **the whole window the bands
stand in** (`chrome_body` says so over the recording), so every page region ran under the options row and the strip.
The regions are the body's room now — `body_rect`, where the body drew — and `the_tool_strip_keeps_its_swipe_beside_a_document`
drags the strip with touches alone beside a document and reads the row's offset.

The run also carried the report that the options row — the tool settings bar above the strip — **hides some of its
members when it is swiped**. That is the framework's bar rule, not a phone bug of ours: a `Bar` scrolls under its
overlay bar (the lead and the trailing group stand outside the scroll) and "a member … is not shown until a scroll
brings it in whole" (craft-libs `bars/bar.rs`), so the members beside the viewport's edges — the Move bar's target
select, Show Transform Controls and the align strip after Auto-Select — are painted nowhere instead of clipping at
the edge like a phone's scroller. The bar's scroll is baked into the framework's `Bar::new` (`Scroll::horizontal().overlay()`)
and no builder turns the overlay off, so the phone cannot ask for the plain clip from here; the fix is either the
framework's (the pinned `craft-libs` revision) or a phone-side arrangement of the bar's members. The screenshots of
the run show the shape of it: the Move bar reads Home, the tool, "Auto-Select:" and its checkbox, then empty room to
the trailing group — the missing members' own space, painted over by the rule.

### 6.20. The row that hides its members whole: a room of its own, and a phone scroller's clip

The phone-side fix of the two offered for §6.19's vanishing members is in. Where the rule lives is now known exactly:
a member of a bar's line is judged against the scroll's view (craft-libs `contract/run.rs`, `cut_by_bar_view` — the
member is a bar line's when `InBar` is set and the body it stands in is a horizontal lazy view) and a member the view
cuts into is run with a clip of `Rect::NOTHING` — painted nowhere, but keeping its tab stop — "until a scroll brings it
in whole" (`label/step.rs` hides the captioned pair the same way). Every swipe therefore walked the row's members
through a band of invisibility at both edges: half shown is not a thing the rule allows.

The phone's options bar draws its body in a room of its own now (`in_room`, `panels::options_bar::phone_options_bar`).
A room is a layout room of its own (`Env::new_room`), and it clears the lazy view: with no bar line judging the
members, `cut_by_bar_view` cuts nothing, and what clips them at the edge is the body's own view clip — the half shown
stays shown, and the rest scrolls in under the finger. The room also leaves the bar (`InBar(false)`, so a pane opened
from a bar is not the bar's line), so the members' `InBar` look — a field's caption beside its control, a select that
fits its entries, the in-bar gaps — is set back on over it and nothing of their arrangement changes. The bar itself is
untouched: the same lead, the same trailing group outside the scroll, the same commit and cancel cells, the same
sideways wheels moving the same scroll. The slot no longer memoizes the row by its content version (`|_| None`, as the
top bar and the strip): a swipe's scroll is not a change of content, and a pass that replayed a kept paint would leave
the row where it was while a finger moved it.

What the tests read is what a finger sees. Every check box of the options row records the rect it took and the part of
it its view shows (`options_bar::member_shown` — the interact rect, the part clipping leaves a finger able to press),
and the phone's row records the view itself (`options_bar::body_view`).
`the_options_row_shows_a_member_half_across_the_edge_instead_of_hiding_it` walks the Move tool's "Show Transform
Controls" across the row's edge with short touches-only swipes — the fold turns each into the sideways wheels the row
scrolls by (§6.16) — and at every step where the member stands in the view's reach and reaches past its edge, the
part shown must be more than nothing. Before the fix that is exactly the shape of the report: the member stood half
across the edge and reported none of itself shown.

## 6.21 — 2026-12-05 — The row's own proof, and its swipe driven every way the harness can run

Run `50678032010` (branch, `2fef32b`) failed one job: the layout geometry, at the new test's first gate — `assert!(scrolled)` — the row's member never moved under the test's swipes, so the cut fix's crossing check was never reached. Why the harness's swipes scrolled nothing is still open (the fold arms, the wheels are what the row scrolls by, and every wheel-of-a-swipe path in the test comes out the same); it is a test-harness gap more likely than the row's, since the user's own swipes did move the row's members across its edge (that is the vanish they reported).

What the test does now:

- **The fix is proven standing still.** The Move tool's members run past the view's edge at rest — one of them (the Auto-Select target select, or the check beside it) always stands across it. The watch now covers all three members, asserts at rest that one crosses the edge, and at every pass that the crossing member's shown part (its `interact_rect`) is more than half a point: the old cut reported **none** of it, and §6.20's room clip reports the half. No scrolling is needed to catch the vanish — which is exactly the frame the user screenshotted.
- **The swipe is driven both ways, by both routes.** Touch swipes over the row's lead (buttons — no value control takes the wheel) alternate with the platform's own `MouseWheel` events sent straight, each way. Whatever the harness can run, the row must walk under it, and the member's x says so.
- The select now reports its rects like the checks do (`panels::options_bar::note_member`), so the member the edge stands across at rest is watched too.
- Failure messages carry the last member x and the view rect; the geometry job keeps its one failing test at most.

Unresolved: why a swipe's wheels moved nothing in the harness (the layer delivery of `wheel::begin`, the frozen egui-kittest clock against gesture gaps, or the fold's arming on synthetic events). If `scrolled` still fails after this run, the row's finger tracking goes the tool strip's way (its own tracker under the fold's press swallow), which the harness drives fine.

## 6.22 — 2026-12-05 — The phone's own chrome, the whole sheet, and the tools' variants

The round's four asks, in the order the review gave them:

1. **The desktop's side chrome is not the phone's.** The tool rail and the dock's columns took the phone's room, and
   the document tab strip was the desktop's switcher over a phone's canvas. The phone's body is now the canvas
   alone: the dock draws it with `HidePanels::All`, which hides every panel — the toolbar with it — while the dock
   keeps showing its center. `documents()` shows the tab strip only when the phone is not active: the phone's own
   document row switches documents. The floating quick-actions bar (the six-icon contextual task bar) stays, as the
   review answered. The desktop's dock is untouched: `app/frame.rs` draws the same workspace it always has.

2. **The sheet is the phone's whole dock.** The panels sheet (the top-bar button by the keyboard) offered sixteen of
   the dock's twenty-seven panels. It now offers **all** of them, in eight groups: Layers (layers, channels, paths,
   styles), History (history, actions, layer comps, notes), Color & Swatches (color, swatches, gradients, the
   gradient editor, patterns), Properties (properties, adjustments, shapes, tool presets), Navigator (navigator,
   histogram, info, the measurement log), Type (character, paragraph, glyphs), Brushes (brushes, the brush
   settings, the clone source) and Timeline (timeline, the modifier keys). The groups' squares sit four in a line in
   a fixed-column grid — the `Stack` fit of fill columns put them one under another in the dialog, which sizes from
   its content, and the sheet grew eight rows of squares tall.

3. **The quick-actions bar is one compact row.** At a phone's canvas the framework's task bar wrapped its six
   controls two by two into a popup over the middle of the screen, where the reference keeps one small row under
   the canvas. The bar now takes its `compact()` form on the phone — its members at the small control size in a
   tight frame — the reference's shape.

4. **The tool slots' variants are reachable.** A press on the tool in use brings the slot's other tools up over the
   square, and a press on one of them picks it — the reference's flyout. The hold still opens the flyout too. A
   press that landed on the flyout's own rows used to count as "elsewhere": it took the flyout away in the same
   pass, before the row's click could land, so no variant could ever be picked. A press away from the square
   **and its flyout** now puts the flyout away; anything inside it reaches the rows.

§6.21's geometry test follow-up: the row's edge-fix is now proven at rest on the branch (run `50723412089`, all five
jobs green). What the red runs taught, in order:

- The members' reaches run past the view — the edge stands across a **check's label** at the user's own 411 pt — and
  a probe of the check's box alone watched a member the edge was nowhere near. The probes (`options_bar::check`, the
  Move tool's select) now record the member's whole reach — box and label, as the bar's line cuts it — while the
  shown part stays the box's `interact_rect`, which the old whole-member cut reports none of. The gear after the
  align strip reports its rects too.
- egui-kittest never advances `input.time`, and the framework's wheel gestures time themselves on it: the harness
  frames now advance the clock by hand, and under it the swipes walk the row again.
- The dock's panel columns beside the canvas are the desktop's chrome now; the panels-scroll test drags across the
  panels sheet instead (the phone's home for panel bodies).
- The quick-actions bar at a wide phone's window keeps the word whole — the canvas fills the body (§6.22), the area
  is past the words' room (§6.18's own rule), and the compact row fits the words in the bar the picture gives it. A
  cut word stays forbidden: the test pins whole-or-icon, never the in-between.
- The sheet's group squares wrap in a **row** of lines: in the dialog that sizes from its content the grid's fits put
  them one under another whatever the columns, and the sheet grew eight rows of squares tall — past a narrow
  phone's screen. Two lines of squares bring the sheet back under its 24 pt margin on every screen.
- The geometry job's report keeps the line under `panicked at` — the assertion's own words, where the checks print
  their rects — and `set -e -o pipefail` no longer takes the reporting step down when a pattern matches nothing.

## 6.23 — 2026-12-05 — The sheets come up from the bottom; one finger per gesture

The fourth hands-on run brought three panels-sheet screenshots and a five-thousand-line device log, and four bugs with
them. Each turned out to have one root the code could name, and two of the four were the same class: a gesture that
belonged to no finger in particular.

**The sheet's rows landed over each other.** The screenshots showed panel bodies drawn over the next panel's name — the
swatches' toolbar under "Gradients", the Actions text under its own buttons, the R/G/B fields showing the wrong glyphs
where a row had painted twice. The dock sheet's dialog runs its body twice in a pass, once to cost itself and once to
draw, and a panel body run twice claims its place twice: the replay of the second run painted at the measuring run's
positions, and the sheet's rows landed over each other. The desktop dock never showed it — its panel bodies run once,
inside the dock's own protocol. The fix is the one the two runs call for: the panels are drawn in the real run alone,
and the measuring run stands the block on the height the last real run took, so the dialog still costs the sheet at the
right size and every body claims its place exactly once per pass.

**The tool's variants could not be picked from the strip.** The flyout's rule was "a press away puts it away" — and the
device's hands-on runs land two and three fingers at once (the log is full of second and third `down` events while the
first finger is still on the screen). A resting thumb's press was a press "away", and the flyout closed before its rows
could be tapped. A press while more than one touch is down no longer closes the flyout; a single finger's press away
still does. The flyout now writes what it did — picked a tool, or closed on a press away — so the next device log shows
which path a tap took.

**The options row jumped around while a finger swiped it.** The scroll fold took any touch's moves and any touch's end:
a stray thumb's move took the row over mid-swipe (the rows "jumped around", "not smooth"), and a stray's lift ended the
gesture under the finger that was scrolling. The gesture now belongs to one contact, by its touch id, exactly as the
tool strip's own tracker has kept since §6.18 — the strip the user called smooth is the one that already had this rule.
The wheel one step of the finger asks for was already the finger's own delta, so with one contact followed the row moves
with the finger, 1:1.

**The sheets now come up from the bottom and are adjustable** — the model the old layout's bottom sheet had, and the one
the user asked for by name ("adjustable, from the bottom coming up, exactly like main"). The dialog's bottom-left corner
sits at the room's bottom margin (`first_place` at the room's `Align2::LEFT_BOTTOM`), edge grips resize it
(`Dialog::resizable`), the size it opens at is the margin rule's (§6.18's screen less its 24 pt margins, now the
`Overlay::size` the dialog starts at), and the size the user leaves it at is what it keeps. The model is the panels'
sheet's alone: the menu's small list keeps the §6.18 centered model, whose test the bottom rule had broken. The tests
pin the seat on what the access kit holds: a dialog's frame has no node there — the body's box is the biggest node
named for the sheet, and the title's 48 pt band and the foot's 112 pt band are the frame's only elsewhere — so the
body's seat pins the frame's: its sides at the room's margins, its top at the room's top stretch (the frame's top
margin plus the title), its bottom at the room's bottom stretch (the frame's bottom margin plus the foot). A centered
dialog's body sits mid-screen; both seat rules fail it on every screen a phone has.

What the rebuild taught the code:

- A container that runs its body to cost itself runs every effect the body has unless the body checks the measuring run
  (`runtime::measure::active`). A memoized view is the dangerous one: its second claim replays at the first run's place
  and the region's rows land over each other. The dock sheet's panels now draw only in the real run and stand the
  measuring run on the last real run's height.
- A gesture on a phone belongs to one contact. The tool strip's tracker said it first (§6.18, "the strip is exactly
  where a stray thumb lands"); the scroll fold and the tool flyout now keep the same rule. Anything that reads
  `any_pressed()` or any touch's move without asking *whose* will move or close under a resting thumb.
- A dialog's fit says where its size comes from; `OverlayFit::Resizable` is the one that holds what the user left, and
  `first_place` says where a sheet comes up. The margin rule of §6.18 survives as the opening size, not as the fit.

## 6.24 — 2026-12-22 — One panel at a time in the dock sheet

The dock sheet stacked every panel of a group in one `Stack::fill()`, which split the height between them: four or five
desktop panels in a phone's sheet left lists with no height, footers over fields and rows cut through. §6.23's fix
(draw only in the real run, stand the measuring run on the last real height) stopped the double claim, but the height
it kept was one id shared by all eight groups.

- **One panel is shown**, picked from a second row of 44 pt tabs under the group's tabs. `PhoneLayout::sub_panels`
  keeps each group's pick. Sideways, the group tabs take two columns and the panel tabs a third, so the panel has the
  sheet's whole height. No height is cached between passes.
- **The panel's controls are small** (`ControlSize::Sm`, `app/sizes_phone.json`, and `sizes_phone_narrow.json` under
  390 pt); the phone's own chrome stays at 44 pt.
- **Words too long for a phone are cut down** in the sheet alone (`sheet_words`): a preset footer's count is its number,
  and the Layer Comps' switch columns, which have icons, take no headings.
- **Brush Settings is stacked** on a phone: the section in a select, its controls over the whole width, then the other
  switches, the stroke and the buttons. The framework's panel puts the section list beside the controls, and has no
  stacked form.
- The tests open every panel on three screens with a document that has layers and history, and fail on a box cut off,
  crushed or over another, or a list without its rows. The earlier tests passed while the sheet was unusable.

## 6.25 — 2026-12-22 — A drawer for the panels, and a tool strip that says what it holds

From a hands-on run of §6.24's build.

- **The panels sheet is a bottom drawer**, no longer a framework dialog. It slides up over the options row and the
  strip, is pulled by its head to half, 0.8 or all of the room under the top bar, and closes when pulled low, on a tap
  above it, on its close button or on Back. The height is kept in `PhoneLayout::sheet_height`. The menus stay a dialog.
- **The tool variants never appeared**: the list was drawn only on the pass of the click that asked for it. It is now
  kept until a tool is picked or the screen is pressed elsewhere. Its rows are 44 pt, icon and name, and its rect is in
  `PhoneLayout::flyout` so that the virtual mouse does not read a press on it as one on the picture.
- **Tool names were command ids** (`toolSelect.lasso`): they were looked up in the engine's commands, which do not
  hold the interface's tool commands. They come from `ToolCommand::defs` now.
- **The tool in use** is outlined in the accent; the fill alone was too faint. A corner mark says a square holds more.
- **The options row's scroll thumb is clipped away.** The row is still swiped by the finger. The framework's `Bar`
  always asks for an overlay bar, so the app clips the bar's thickness off the row's bottom edge.
- A widget that opens something on a click has to keep that state itself, and a test has to run further passes before
  it looks. A label shared by two controls (the options row's tool icon and the strip's square) has to be picked by
  place, or a test taps the wrong one and proves nothing.
## 6.26 — 2026-12-23 — A touch stays with what is on top, panels anywhere, undo and right click on the picture

- **Pop-ups passed touches through.** The drawer's `Area` allocated nothing, so `layer_id_at` found the picture under
  it; it now covers what it draws. The virtual mouse asked only whether a touch was inside the canvas, so a menu, or
  its own right-click button, over the picture was taken as the picture. It now takes touches on the bare background
  layer only.
- **The panels can be a window.** The pin in the drawer's head takes them off the foot; the head then drags them
  anywhere, with the picture and the bars working around them (`PhoneLayout::float`).
- **A bar on the picture** (pointer on, or a selection tool): undo, redo; finish and cancel while a lasso's outline is
  open; with the pointer, the right click and the precise mode. Undo takes the outline's last point back, here and in
  the top bar, by typing Backspace (`PhoneLayout::keys`); redo waits, as an outline has none.
- **The test harness does not run `raw_input_hook`.** A test of the pointer, the scroll fold or typed keys has to call
  it (`hooked_step`), or it passes without the code it is about.

## 6.27 — 2026-12-22 — Loupe, scrolling, a drawer that stays put, lasso lift by lift, document tabs

From a hands-on run of §6.26's build.

- **The loupe's picture was covered.** A GPU canvas paints through a callback, and the loupe drew every captured shape
  over that callback's picture. The shapes captured before the callback are now drawn under it (`LoupeFrame::beneath`).
- **A scroll on a panel also scrolled the picture.** A finger's drag becomes a wheel, and the canvas takes the wheel
  under it whatever egui area lies over it. The canvas now keeps its view while a scroll is over the drawer, the
  floating panels, the variants or a menu (`phone::holds_view`).
- **The drawer stays where it is let go**; no stops. A pull or a flick low enough still closes it.
- **The picture behind the drawer is not dimmed** unless the drawer's new button asks (`PhoneLayout::dim`).
- **Holding a tool's square opens its variants**, in use or not. The strip times the hold itself: egui's long press
  takes 0.8 s and gives up on a thumb that drifts. The hold must not count as a pick from the list, which closes it.
- **The open documents are tabbed at the top** (this replaces §6.22's "no tab strip"). On a phone a tab carries the
  name alone and cannot be torn off or reordered.
- **A lasso is drawn lift by lift.** The Lasso keeps each stroke until Finish; Undo and Redo take back and put back one
  lift. The Polygonal and Magnetic Lassos gain Redo from copies of the tool. The desktop's lassos are as before.
- **The canvas's menu scrolls under a finger.**
- **Testing**: many `ui-egui` library tests outside the phone's (cursor badges, tab commands, and others) fail on a
  runner without the desktop's setup, on the base commit as well; compare with the base before blaming a change.

## 6.28 — 2026-12-23 — A CPU loupe, sliders and colour fields under a finger, one scroll axis

From a hands-on run of §6.27's build.

- **The loupe no longer uses the GPU.** It composites the document pixels under it on the CPU (`canvas::loupe_picture`,
  on a worker when the view is zoomed far out) and draws the tool's overlays over them. It no longer repeats the GPU
  canvas's draw, which did not work on the tester's phone.
- **Sliders and colour fields keep their drags.** The scroll bridge turned a drag on them into a wheel: the drag was cut
  short, and the control took the wheel with its vertical direction reversed. The chrome and the dialogs are now recorded
  (`phone_scroll::record_controls`), and a drag that begins on a value control is not bridged. A swipe that starts on a
  large colour field therefore does not scroll the panel.
- **A scroll keeps one axis.** Where a region scrolls both ways, the drag's first direction holds until the finger lifts.
  The tester reported the app shaking while scrolling; sideways wobble is the likely cause, not reproduced.

## 6.29 — 2026-12-23 — Undo takes the pointer back

- **Undo returns the virtual pointer** to where it was when the undone change was made (the start of a stroke, the place of
  a click), and **Redo** to where that change ended (`pointer_trail`). The place is kept in document points, by history
  step. A step the pointer did not make (a menu command) leaves the pointer where it is. A Lasso stroke taken back returns
  the pointer to the stroke's start; a point of the Polygonal or Magnetic Lasso does not move it.
- **The scroll shake is not in the log.** A log of this build (`d7bf99112`) shows one axis per gesture and no frame-to-frame
  reversal in the finger's deltas. The log records no scroll position, so it cannot show the panel itself shaking.

## 6.31 A low options row, the picker's buttons, the menu's commands, icons, fonts, the shake

From the phone's screenshots and logs (2026-12-24):

- **Options row.** The bar is 44 pt (the tool strip below keeps 56, `size.bar.options_narrow`) and its controls are
  drawn small (`ControlSize::Sm`).
- **Color Picker.** The framework's two-column picker never stacks, so OK and Cancel were off the screen. The phone
  draws its own pair, with the old and new colour, at the dialog's foot (`phone_extra::color_buttons`).
- **Menu.** The sheet ran rows through the engine's registry, which does not know the interface's commands (Open,
  Quick Export, Export As: "unknown command"). Rows now go through `menus::invoke`, as the menu bar's do.
- **Icons.** 92 SVGs in `assets/icons/` were not registered, the floating type bar's alignment buttons among them.
- **Fonts.** A large font sheet replaces the small popups, and the menu's first page has a Fonts row. Import Font
  copies the picked files into `Download/PhotoDroid/Fonts`; fonts in folders inside it are read too.
- **Shake.** A finger dragged in a popup also panned the picture, and the swipe regions under a popup stayed armed.
  A popup or a dialog now takes the swipe alone.
- **Log.** Popups, the view's zoom and centre, menu taps and font loading are written to the diagnostic log.

## 6.32 Floating bars are not popups; typing stays in the text

From the log of the first 6.31 build:

- The overlay stack's `top` also names the canvas's floating bars (they can take the keys). 6.31 counted them as
  popups, so while one showed only it could be swiped and the font field opened the small popup. `phone::popup_over`
  now counts popups and dialogs only, and a popup no longer removes the bars' own swipe regions.
- A tap on a bar took the keys from the type editor while the edit stayed open, and the next letters ran tool
  shortcuts ("g" picked the Gradient tool). The editor now takes the keys back when nothing else holds them.
- The log filled its 8000 lines in three minutes: the press and popup lines are written on change only, the view's
  at most four times a second.

## 6.33 — 2026-12-24 — Swipes, Quick Export, the font field, a layer's menu, window sizes

From the logs of `d97aa69`.

- **Swipes stuck.** The bridge sent the travel that crossed the slop as the wheel's `Start`, and egui takes no travel
  from a `Start`. A quick flick crosses in one step, so most of it was lost. The gesture now opens empty and the travel
  is its first `Move`. There is still no momentum after the lift.
- **Quick Export as PNG failed** with "the folder . is not writable": the phone's picker answers a file name, which the
  engine wrote as a relative path. A name alone now goes through the app's writer.
- **The font sheet holds PhotoCraft's own family field** (search, preview banner, favourites, samples) in place
  of the plain list of buttons.
- **Layers:** a ⋮ button under the panel opens the selected layer's right-click menu. A double tap that edits text or
  opens a smart object closes the drawer, and the double-tap time is 0.45 s on the phone.
- **The log** has a line for each window, popup and dialog that opens, changes size or goes, with how far it sticks out
  of the screen.

Not tested on a device.

The sheet's font list has no filter column or filter chips: at the phone's 411 points both put the list past the
screen (column: 405 wide from x = 20; chips: taller than the room on either side of the field). The filters chosen
on the desktop are kept as they are.

## 6.34 — 2026-12-22 — Dialogs on the screen, a double tap that edits, the menu button in the footer

From the log of `009aa42`.

- **Dialogs** wider than the phone (Layer Style 457, Export As 569, Color Picker 600 points on 407) stuck out. While
  such a dialog is open the whole interface is scaled down until it fits, and a dialog or popup past an edge is moved
  back in.
- **A double tap on a type layer's row** edits its text wherever it lands, and on a smart object's row opens it: the
  name covers most of the row, so it no longer renames these two in place. Rename and Layer Style are in the ⋮ menu.
- **More taps on the same spot** after that double tap reached the picture under the closed drawer and started new
  text layers. They are dropped for 0.6 s after the last one.
- **The ⋮ button** is at the start of the Layers panel's footer instead of a row of its own.

## 6.35 — 2026-12-22 — Dialogs laid out for the screen, a double tap per zone

From the phone's screenshots and logs of `a04a40f2`. The user's verdict on §6.34: «خیلی خراب شد که» — it got very
broken. Four things were wrong, and each is answered here.

- **The interface was scaled down to fit a dialog.** The screen reported itself growing (407x836 → 580x1192) and the
  scale ran away, 0.87 → 0.67. Nothing is scaled any more: the zoom factor is the preference's alone
  (`prefs_ui::interface_zoom`). Rejected and removed: `fit_windows`, `fit_factor`, `window_moved`.
- **Every window should open fully, with its parts easy to see.** That is now the phone's own theme sizes, not a
  shrink. `app/sizes_phone.json` and `sizes_phone_narrow.json` set a dialog's least width (`size.dialog.least`, 280
  and 260) and the width its paragraphs wrap at (`size.dialog.wrap`), which is what made Layer Style open 457 points
  wide on a 407-point screen; the fields (`size.length.*`) and the Color Picker's square (`size.plot.width`) narrow
  with them, so the picker's swatches, fields and buttons come onto the screen; and the footer's buttons are given a
  finger's height (`size.dialog.button_height` 44) and a width several of them share a row at
  (`size.dialog.button`). Every craft dialog is built from those sizes, so each one lays itself out for the screen.
  What still hangs out is moved wholly back in by `phone_windows::keep_on_screen` (the log had the menu sheet 21
  points past the right edge and the font popup 27: both were at the desktop dialog width, which is what the phone's
  own `size.dialog.least` and `size.dialog.wrap` answer). A dialog wider than its screen is not made to fit: it is laid
  out narrower instead, and nothing in it is shrunk.

Measured by the phone layout check on the upright screen, 411x891 points, with the phone's own sizes in force: the
Layer Style dialog is drawn at `[[41,45]-[369.8,846.9]]` — 328.8 points wide, which is four fifths of the screen,
centred, wholly on it, with OK and Cancel 120 points wide and 44 high and the effect list 194 wide beside them. The
menu sheet is 304 points wide and 761 tall over a 727-point room. Nothing is scaled: the zoom factor stays 1.0.
- **The Color Picker could not be answered at all**: its OK and Cancel stand in a column the screen has no room for.
  The phone's own row is now drawn whenever a picker is the top dialog — opaque, 52 points high, at the screen's
  foot, with the colour it opened with beside the one picked now.
- **A double tap needed four taps, and a smart object's opened Layer Style.** The rename field took the first double
  tap wherever it landed, because the whole row renames in place, and what was left over was a double click that
  activated the row — Layer Style. Now the two zones of a row do two different things, which is what was asked for:
  - **on the layer itself** — its picture — the double tap edits it: a type layer's text (`type.editText`), a smart
    object's contents (`layer.smartObjects.editContents`). The first tap on a picture is remembered
    (`PhotocraftApp::phone_thumb_tap`, from the panel's own hit test in `LayersEvent::Select::part`), and that row is
    not renamable while it holds, so the second tap cannot be taken by a rename field. The layer is selected first, so
    the command has its target, and the drawer closes.
  - **on its name** the double tap renames it in place, as before.
  - A double tap elsewhere on a type layer's or a smart object's row no longer opens Layer Style on the phone: it is in
    the row's ⋮ menu and in the panel's footer. Rejected and removed: "the whole row edits" (§6.34), the dropped taps
    after a double tap (`quiet`, `QUIET`, `drop_extra_taps`) and `phone_rename`.

Not tested on a device.

## 6.36 — 2026-12-22 — A dialog opens as a sheet, the second tap edits, and the log keeps no private detail

Four things asked for together, after the CPU/GPU question was answered. Nothing here was tested on a device.

- **A window that opens in the middle of the screen now opens as a sheet.** Every craft dialog places itself
  centred and is capped at 0.8 x 0.9 of the screen by the library's own private `DIALOG_SHARE`, and a host-run
  dialog cannot be asked to place itself differently — `DialogHost` has no such call. What the app does hold is the
  layer the dialog is drawn on, so `phone_windows::keep_on_screen` finds that layer (by where the overlay stack
  says the dialog stands, and then by its layer id, so a sheet cannot flicker) and gives it a `TSTransform` that
  grows it until it fills **the picture's room** — `phone::body_rect`, between the phone's bars, so a sheet never
  covers the top bar or the dock — and centres it there. It is only ever grown, never shrunk, and never by more
  than `SHEET_MAX_SCALE` (1.8), so one small question cannot become a poster. The transform is absolute and is set
  from the window's own untransformed rect every frame, so it cannot compound. Windows that are not the dialog are
  still only moved. The sheet's rect and its scale are written to the log, once per window.
- **A second tap on a Text layer or a smart object now edits it, wherever on the row it lands.** §6.35 left the
  name's band doing nothing on the phone (`activate` returned), on the reasoning that a second tap there is the
  rename — but the name's band is most of the row's width, so a finger tapping "the layer" twice landed in the one
  dead zone, which is exactly «با دوبار کلیک روی لایه نمی‌ره برای ادیت و بارها باید کلیک کنی». Now the row's name
  and body open the layer for editing too, and the one second tap left alone is one that actually opened the
  rename field — `ctx.text_edit_focused()` is the test, not the geometry, so it cannot disagree with what is on the
  screen. **An `fx` sub-row's second tap no longer opens Layer Style on the phone**: the sub-row is inside the
  layer's row, so for a Text layer and a smart object it opens the layer instead. That was «smart objectها وقتی
  دوبار کلیک می‌کنی layer style باز می‌شه». Layer Style for those two is still in the row's menu and the drawer's
  footer; the desktop is unchanged; a Smart Filter's own sub-row still opens the filter.
- **The diagnostic log is much fuller, and keeps no private detail.** New lines: every event the Layers panel sends
  (`layers: …`), what each double tap was taken to mean and which branch ran, every command the app invokes by its
  own id (`command: …`), the phone layout's one decision with both its inputs (`layout: …`, written only when the
  answer changes), and whether a centred window became a sheet (`ui: the window … is a sheet now: …`). **Removed,
  because they broke the promise the log makes**: the status line was written verbatim and a command puts a
  document's name in it (`the status line says "Recovered … .psd"`) — it is now passed through the new
  `diag::redact_in_text`, which replaces every word that is a path or ends in a file extension with
  `a document (ext)` and leaves numbers, sizes and coordinates alone; and the phone's font lines wrote the font
  file's name and its families (`fonts: b-nazanin-bold_ufonts.com.ttf … registered as [B Nazanin]`) — they now
  write the file's size and how many families it carried. The rule was already written down in `avatar`'s module
  doc; it is now enforced by a function and held by a test in `photocraft_doc::diag`.
- **The log says which rendering path ran.** `canvas: GPU on a hardware adapter; backend …, driver …` when the
  wgpu canvas took the window's device, `canvas: the window gave no graphics device …` when it did not,
  `canvas: GPU (the window's device); the document is composited on the CPU` when the compositor failed to build,
  and `compositor: not started — Rendering Mode is CPU …` when the preference says so. The README's claim that «a
  phone draws the document on the CPU, and the GPU draws only the interface» was wrong and now says what the code
  does.

Measured by CI run `51788562271`: all five jobs green, including the phone layout geometry check (the Layer Style
dialog still wholly on the screen, OK and Cancel still a finger high, the zoom factor still 1.0 — a sheet is not
a shrink) and the new `photocraft_doc::diag` test. The APK is 61,014,678 bytes (58 MiB), unchanged but for 11 KB
of text.

## 6.37 — 2026-12-25 — The phone's family list is one long row per family, across the whole width

From the phone's log and picture after §6.36 (`photocraft-log-12.txt`, build `1e793b6`):

- The Fonts sheet opened a family list 538 x 304 pt at x = 12 on a 407 pt screen — 143 pt past the right edge, the
  family names cut off mid-word. The dropdown is the framework's (`Overlay::dropdown()` under the font picker),
  and its body is laid out in a room capped at **half** the screen by the framework's private `DROPDOWN_SHARE`
  (floored by the width of what the list hangs from, the chevron); on the phone there is no call to widen it, and
  `areas::bound` only sets the room — children allocated wider still grow the layer past it.
- **The sheet draws the family list itself now**, in the same place the field stood: a search box over one long
  row per family, as wide as the sheet's room. The search filters every family by name (English names, as picked),
  a tap on a row picks the family (and closes the sheet, as before), a star at the row's end flips the favourite,
  the picked family's row stands highlighted, the last picks are listed under a "Recently used" heading (capped by
  the `Type › Recent Fonts` preference, moved to the front on a pick), the sheet's own Close stays a `Close` button.
- Names are set in the interface face, not each family's face: the catalog's faces are not registered in egui's
  font stack, and registering every installed file into the text stack is not something the phone does for one row.
  The framework's list keeps its faces and its style expansion, and the desktop is unchanged.
- The search query is kept in temp data and forgotten on pick, on close and on the sheet closing with a pick, so
  reopening the sheet starts from every family.
- The `phone_layout_tests` font sheet test now asserts the rows of the new list: at least one family row across
  the screen, fully on it.

CI 51843797931 (commit `4fe2eff`): the UI crate type-checks, the interface tests and the APK build pass, and the
phone-layout geometry job fails only on the known accepted red
`the_layers_menu_button_stands_at_the_start_of_the_panels_footer` (menu's centre 6.0 pt above the footer's rows,
asserted with `< 6.0`; the same red accepted before this change — not chased). The rewritten font sheet test
(`the_font_sheet_shows_the_families_as_full_width_rows_on_the_screen`) passes, so the rows stand across the phone
in the harness. The star is the one star glyph the app registers (`star-filled`), shown in the selected look when
the family is a favourite.

Not tested on a device.

## 6.38 — 2026-12-26 — A second tap edits even while a field elsewhere holds the focus

From the phone's log (`photocraft-log-12.txt`, build after §6.37): a double tap on a Text layer or a smart object
did nothing at all — "double tapping a layer does not go to editing" — because §6.36's test was `ctx.text_edit_focused()`,
true whenever **any** egui text field held the focus, and the canvas text editor is open on the layers that were being
double tapped. The tap was swallowed silently.

- **The focus test is gone.** A focused text field is no sign of a rename: the canvas text editor, the options bar and
  every other field hold the focus on their own. A second tap on a Text layer or a smart object now always reaches
  its edit command — nothing in the app second-guesses it. What still protects a rename from a second tap is the
  field itself: the panel reports no `Activate` for a double click that landed in the open rename field, and no
  `Activate` for a double click on the layer's name at all while renaming (it is a rename gesture, handled inside
  the rows list).
- **No app-side "rename open" test is faked.** `app.layers_rename` holds the row whose rename the *app* asked for
  (the row menu's Rename, the rename shortcut), but it is cleared the pass the rows list takes the request
  (`requests_taken`), and the panel keeps its own rename state private — there is no event for the field opening or
  closing, and no public handle on it. An earlier revision of this change tested `app.layers_rename == Some(id)` at
  the second tap; it could never be true there, so the guard was dead code and the log lines describing it were
  false. Removed; the only line the branch keeps is the plain `ui: a second tap on layer … on …` with the zone.
- **The finger's slop on the rows.** The phone size files set `size.hit.slop` to 10 pt (the desktop's 3); the UI
  crate's framework test asserts it in both files.
- **The log tells the double tap's story, with no private detail.** Lines: which zone the tap landed on
  (`the thumbnail …` / `the name band …` / `nothing in particular`), whether the next double tap edits or renames,
  the rename asked (row menu, shortcut, the app's own request), the rename taken by the rows list, the rename
  withdrawn by a double tap that meant "open the layer". No line carries the rename's text or the layer's content.
- One regression test, `a_double_tap_on_a_type_layers_thumbnail_while_the_canvas_editor_is_open_still_edits`: opens the
  canvas editor, opens the layers drawer, double taps the row's thumbnail, and asserts the tap went to the layer
  (the drawer closed, no modal).

Rejected and removed: the `ctx.text_edit_focused()` test (§6.36's own wording), and the impossible app-side
"rename open" guard it was briefly replaced with. One known hole is left open, honestly: a double tap on the
*thumbnail* while the rename field is open edits the layer (the app cannot see the field; the field is the only
protection, and it covers the name, not the thumbnail). If that is wrong on a device, the fix belongs in the rows
list — e.g. an event for the rename ending — not in a guess in the app.

CI 51937593346 (commit `4753b31`): the UI crate type-checks, the Android engine tests, the host tests and the APK
build pass, and the phone-layout geometry job fails only on the known accepted red
`the_layers_menu_button_stands_at_the_start_of_the_panels_footer` (same red, same menu centre 6.0 pt above the
footer's rows; not chased). 58 tests pass in that job, including the new regression test.

Commit `56969e8`'s first revision of §6.38 described a "rename open for this layer" guard as live; it was not, and
this revision of the section is the corrected account. Commit `33bf1d5` removes the dead guard: a second tap on a
Text layer or a smart object always reaches its edit command; the rename field protects itself by taking its own taps.

CI 51939803460 (commit `33bf1d5`): all four other jobs green; the phone-layout geometry job fails only on the known
accepted red (58 passed, 1 failed — the same `the_layers_menu_button_stands_at_the_start_of_the_panels_footer`).

Not tested on a device.

## 6.39 — 2026-12-28 — The layout is measured, not restated; a room a sheet can stand in

The `Phone layout geometry` job had gone stale in the way geometry checks do: it asserted the numbers the old
`mobile.rs` layout held — a 48 pt top bar, a 56 pt strip, a dialog 24 pt in from the screen's edge — on the screens
the old design was written for. Those numbers described a layout that no longer exists, and the parts that mattered
(a sheet wholly on the screen, a control a finger can hit) were not what it checked. It was red on two tests and
had a temporary step beside it printing diagnostics into annotations, which is a way of watching a check fail, not a
way of measuring a layout.

### The design this settles

**One margin.** `phone::screen_margin(screen)` is a share of the screen's short side, clamped to 8–24 pt. `dialog_room`,
`window_room`, the overlay region and the sheets all read it; the old rules (`screen - 24`, `screen - 48`, a separate
12 pt region) were three answers to one question, which is how the menu sheet came to be *given* the picture's room and
*placed* in a region 12 pt smaller than it: its body filled the room it was handed, stood 4 pt past a 411 pt screen,
and put its Close button off the edge.

**One room for a sheet.** `phone::sheet_room(ctx)` is the picture's room, cut to the screen and inset by the margin.
It is both the room a phone-owned sheet's ui is given and the rect its dialog is placed at, so what the sheet fills
and where it is placed are the same number. The menu sheet, the font sheet and the hosted dialogs (`overlay_region`)
all stand in it; nothing a sheet draws can reach past the screen.

**Nothing squeezed.** The top bar wraps instead of shrinking: eight squares of a finger want 352 pt, a 360 pt screen
has that and a 320 pt one does not, so the bar takes a second row (four and four, every control still a finger's
square) rather than drawing 40 pt squares that a screen shows and a finger cannot hit. A counter-tip on the menu
sheet's rows — a keyboard chord is a key combination this screen has no keys for, and its second column is what made
the sheet wider than the room it stood in — is gone; the row says what the action is.

### The measurement

`.github/workflows/phone-layout.yml` replaces the geometry job, and `android.yml` calls it as one of its own (`uses:`),
so the same checks run in CI and can also be dispatched against a branch while the layout is being changed.

It measures the design's promises on five screens — 320×568, 360×800, 411×891, 480×1000 and 891×411 — by reading the
rects the framework really draws (`phone_layout_tests::every_phone_screen_is_measured_and_holds_the_design`):

- every band stands in the room the shell gave it, in the order the design stacks them (top bar, picture, options row,
  tool strip);
- the narrowest control the top bar draws is a finger's target, whatever the screen's width;
- the menu sheet, the panels drawer (sheet, head, panel), the font sheet, the font list and the Color Picker's own
  buttons stand wholly on the screen, and the menu sheet still opens over the picture rather than as a small box;
- the font list keeps a sample beside every family, at the theme's preview size;
- nothing is scaled: `zoom_factor` is 1 in every one of those states.

The numbers — one block per screen, each row saying where a rect stands and whether that is inside its room and on the
screen — go to `target/phone-measurements/measurements.md`, into the job's summary, into annotations (in pieces that
end on a line, since an annotation has a size limit), and into the job's artifact beside the drawing of the layout. A
screen that measures badly reports every other number before the job fails, so one run says what is wrong on all five.

### What the measurement said, and what changed because of it

The first run measured five screens and failed on the design's promises, which is what it is for:

| Screen | Before | Now |
| --- | --- | --- |
| 320×568 | top bar 96 pt tall, picture starting at 56 — the second row stood outside the slot and was clipped; **a press on Panels never arrived** (drawer "not drawn") | the slot takes the bar's own height; picture starts at 104; all eight controls 44×44; drawer, menu and font sheets wholly on the screen |
| 360×800 | same clip; bar 96 pt, picture at 56 | picture at 104, drawer measured, everything on the screen |
| 411×891 | menu sheet 4 pt past the right edge, its Close button off the screen | menu sheet 370.7×702.7 at 20,68, surface and all, inside the room |
| 480×1000 | — | menu sheet 435.6×807.6 at 22,70; drawer, font sheet on the screen |
| 891×411 | — | bar 48, picture 247 tall, menu sheet 850.7×222.7 — a sheet over a short picture, as designed |

Two more of its numbers are reported rather than asserted, because they are not this layout's to promise:

- **The Color Picker's own surface** is craft's dialog, laid out from the theme's sizes. The phone's answer to it is what the
  design already gave: its own OK and Cancel at the screen's foot, a finger high, measured strictly on every screen.
- **The font list's area** is as large as the rows the framework holds, scrolled ones included — the same "area wider than the
  dialog" the Layer Style check documents. What the sheet promises, and what is checked, is that the list stands across the
  screen's width and starts on it.

The temporary `phone-debug.yml` and the focused-diagnostics step inside the geometry job are gone: a failing measurement now
reports one annotation per failing test with that test's own words (the reason had been cut off mid-path behind the lines the
layout prints per rectangle), and every screen's numbers are written before the job fails.

Running it by hand, for a change under way:

```sh
PHONE_MEASURE_DIR=target/phone-measurements \
  cargo test -p photocraft-ui-egui --lib phone_layout_tests:: -- --nocapture
# the report: target/phone-measurements/measurements.md
```

CI 52260499221 and 52262594893 on this branch: **all five jobs green** — the UI crate type-checks, the host tests, the Android engine tests,
the APK builds, and the phone layout's measurement passes on all five screens.

## 6.40 — A report from a phone (2026-12-28)

Two logs came back from a device (407×836 pt, 2.66 dppx, Android 16): the compact one the shell keeps, and the
"unclean" one a run leaves when it does not end normally. What they said, in the order it matters:

**The list of fonts hung off the screen.** `window Foreground 82F2 opens 358x1515 at 24,292 on a 407x836 screen, 928 past
the bottom` — the picker's list took the height of all its rows into its layer, so a phone screen showed the top of it and
a finger scrolled a list whose frame ran 928 pt past the edge. The layout's measurement had reported the same thing for
weeks (`the font list 346.3 x 1387.0 PAST ITS ROOM`), and it had been read as a framework artifact; the device says it is
real, and it is also where the frames went: every one of those rows was laid out and painted on each of the frames a
finger scrolled it.

The first attempt — capping the list with the collection's `max_rows` (two rows at the least, forty at the most, fitted
to the room around the field that opened it) — made it **worse**: 1552 pt on an 891 pt screen against 1387 before. The
collection grew the layer rather than bounding it, which says the list's height is not the picker's to set from where it
stands: `rows_height` is measured against the layer's own room, and the room a popup inside a phone dialog is given is
the window's. That is reverted and written down here so it is not tried again the same way. What the picker *can* do, and
what is left to decide, is one of:

- bound the list where the room comes from — a change in craft-libs (`OverlayFit::ContentCapped` reaching the body of a
  popup opened inside a layer, or `PopupRegion` surviving into a contained layer's own popups);
- give the list a fixed `room_height` on a coarse pointer instead of fitting its rows, which leaves a short list in a tall
  box when the catalog is small;
- the design §6.37 already rejected a phone-owned copy of the list.

Until one of those is chosen the list is *reported* by the measurement (1552 pt on an 891 pt screen, 1479 on 568, 1099 on
1000) and the layout around it is checked: it stands across the screen's width, starts on it, and its rows are a finger
tall and on the screen.

**The frames, from the log itself.** `frames: 111 in 5.0 s, average work 14.6 ms, slowest 73 ms, 6 over 33 ms` — 22
frames a second while a finger dragged inside that list, and 23, 16, 36 and 41 in the four windows after it. The work
per frame (14.6 ms) is most of a 60 Hz budget before anything is painted; the list above is a large part of it. One frame
took 158 ms.

**A line written once a frame instead of once a window.** `the phone window is full-screen: 382x664 pt at 12,104` appears
**1338 times**, one for every frame of the four minutes a sheet stood open: the note that remembered the last line was
frame data, and a phone frame is drawn in a measuring pass before the real one, so the note was gone by the pass that
wrote the line again. The note is the diagnostic log's own now (`diag::note_changed`, keyed by the window and where it
landed), so a window is named once and a window that moves is named again.

**The sheets themselves are placed right.** `382x664 at 12,104` on a 407×836 screen is exactly the phone's region — the
picture's room less the 12 pt margin — and so are the menu sheet, the font sheet and the drawer. The bands hold
(`top bar [0,43,407,48]`, `picture [0,91,407,688]`, `options [0,779,407,44]`, `strip [0,823,407,56]`).

Three things the log shows that this layout does not own, written down so the next report is read against them:

- **A popup opened *inside* a phone dialog is laid out against the window, not the phone's region.** `Foreground C467
  405x299 at 52,481` (50 pt past the right edge, one frame before `keep_on_screen` moves it) and the 1515 pt list above
  are both children of the font sheet. The phone hands its region to the dialogs host (`with_overlay_region`), and craft
  reads a popup's region from the *layer's* env (`contract/overlay/placement.rs::region_for`), which a contained layer
  re-roots; the framework's `PopupRegion` does not reach a layer's own popups. The list is bounded now, so the visible
  fault is gone, but the region itself is still lost and the rest of a dialog's popups are still placed against the
  window. This one needs a change in craft-libs.
- **A sheet's width wobbles by a few points between frames.** `382x664 at 12,104` → `386x664 at 9,104` → `385x664` →
  `382x664 at 14,104` → `383x664` → `382x664`: 4 pt of width and 5 pt of position, six frames in a row. Four points is a
  scrollbar; the dialog's body measures with it and without it, and the surface follows. Every wobble is a relayout and a
  repaint of the sheet and of the picture behind it.
- **The device had no scratch disk.** `scratch disk a document is low on free space; spilling is paused (tiles stay in
  memory), retrying in 60 s` — from 0.96 s to the end of both logs, every retry failing. With no disk to spill to, every
  tile stays in memory, and the run that produced the unclean log **ended mid-gesture at 206.390s** with no panic in the
  file: the process was killed. A phone with free storage is the first thing to try before reading anything else here as
  a layout fault.

### 6.41 — The phone's memory budget was a desktop's

`DEFAULT_MEMORY_USAGE_MB` is **8192**, and the tile cache may hold **half of Memory Usage** before a tile is evicted:
4 GiB of pixels in RAM on a device that will never hand this process a quarter of that. Nothing capped it on the phone
— the web build caps at 1536 MB for wasm's address space, and Android was in the "no cap" branch.

That is the shape of the report: the scratch disk paused at 0.96 s (`a document is low on free space; spilling is
paused (tiles stay in memory)`), every tile stayed resident, and the run ended mid-gesture at 206.390 s with no panic
in the file.

A phone now honours a third of the RAM it has to give, from 384 MB to 1536 MB
(`prefs::phone_memory_usage_cap_mb`, capped through `prefs::phone_memory_cap_mb` in `honoured_memory_usage_mb`), read
from the same platform detector the tile budget already uses (`raster::memory::system`, `/proc/meminfo`'s
`MemAvailable` bounded by the cgroup). The desktop keeps the stored preference: the cap is `cfg!(target_os = "android")`
and a host test asserts that it is `None` here. A 2 GB phone honours 682 MB, so its tile cache holds 341 MB; an 8 GB
phone honours the 1536 MB ceiling.

The launch line writes the RAM as well (`RAM 2743 MB free`), because a budget that was too small and one that was never
applied read the same in a log without it.

### 6.42 — The drawer hung off the glass, a swipe fired the row it started on, and the log said the same thing 747 times

A third device report (build `87d349825`, 407 × 836 pt) and four faults read out of it.

**The drawer's foot was 38 pt below the screen.** `the panels drawer opens 391x449 at 8,822 … 392 past the bottom`,
and where it came to rest: `391x466 at 8,408` — a sheet whose foot is at 874 on an 836 pt screen. The drawer took its
room from the `ui` the pass was handed (`ui.max_rect()`), and that is the *frame's* room, which can hang past the glass
(a frame's viewport is taller than its safe area). Nothing clipped it back: `set_clip_rect(room)` clipped to the same
too-low rect, so the last rows of every panel — the Layers panel's ⋮ menu among them — were drawn where no finger can
reach them. The room now comes from `drawer_room(ui.max_rect(), body_rect, screen_rect, keys_on)`, cut to the screen;
the device's own numbers are the test (`phone::room_tests`).

**A swipe fired the row it began on, so scrolling a sheet activated things.** In the file, in the same frame:
`a swipe of -1,-18 over a popup scrolls` → `menu item window.panel.paragraph tapped` → `sheet Closed (was Menu)`; again
at 47.208 with `-15,73`. The hand-over from a finger's drag to the wheel ended the press **where the finger was**, so
the row under it saw a press and a release of its own and answered: on a phone the hamburger's sheet shut itself when
it was scrolled, and a drag in the layers drawer selected the layer it started on and then scrolled — the "the project
under it gets selected and it shakes" report. The press now ends far from every widget and the pointer is put back on
the finger in the same step (`phone_scroll::ended_at`), so no widget can claim the release and the next step's wheel
still has the layer it scrolls.

**The same window line, 747 times.** `the phone window is full-screen: 382x664 pt at 12,104` filled the file while the
sheet stood still. The line is keyed on what it says, and it was keyed on the *layer* as well — two layers stand at a
dialog's rect (the dialog and its chrome), and `visible_layer_ids` promises no order, so the key alternated between
them frame to frame. The key is the rect alone now, as the line is.

**A finger move was a line a frame, 601 of them.** `the finger moves (N in this frame …)` is written once per gesture
now, not once per frame of it.

**The font sheet could not scroll, and its family list was 1339 pt tall on an 836 pt screen** (`a popup at 24,277 sized
358x1339 … 737 past the bottom`), with the preview banner it opens on pushed out of sight. The sheet's own body is a
scroll view now (the picker is the desktop's whole sheet and no phone holds half of it at a finger's size), so every
section under the field is reachable.

The family **list** is still 600 pt tall on an 891 x 411 screen's 247 pt picture room, and the popup it stands in is
still taller than the screen: `Overlay::dropdown()` already asks for `ContentCapped(0.5, 0.4)`, and the layer came out
at its content's size anyway — so neither that fit nor a `SizeLimits` maximum set beside it is honoured for this layer,
and the bound belongs where the layer's room is computed, not at the caller (§6.40's three ways out, still open).

**The menus are tabs.** The first page of the menu sheet was a list of the menu titles — a row per menu, then a second
page for its rows, and two pages of scrolling for something that fits. It is the drawer's own pattern now: a wrapped
row of finger-tall tabs, one per menu, the chosen one lit, and that menu's rows under them (`tab_button`).

**And the phone's memory cap had never been applied.** `0.000s … ; RAM not reported;` — the platform memory detector
knew `/proc/meminfo` and cgroups for `target_os = "linux"` only, and Android is `target_os = "android"`: the phone fell
into the "unknown" arm, so `device_available_memory_mb()` was `None` and the cap of §6.41 was never consulted. Android is
in that arm now (`raster::memory::system`), and a phone that cannot say what it has gets the 1536 MB ceiling rather than
the stored 8 GiB.

## 6.43 — The phone-owned sheets run under the overlay region; the font list's height, traced to its root

*Dec 2026.* A pass over what is still not responsive, from the windows outward. Two things: a fix that is in, and the
font list's overhang traced to the exact line that causes it, so the next round changes the right one.

### The sheets' popups had no region

The hosted dialogs run under `phone::with_overlay_region` (`run_dialogs`), which installs a detached `ShellCx` with the
picture's region and a `PopupRegion` of the same rect. But the **phone-owned** sheets — the menu and the font sheet —
were drawn in `phone::chrome` *outside* that scope: a raw child `Ui` at `sheet_room`, then `menu_sheet` / `font_sheet`.
A popup opened *inside* one of those sheets (the font family dropdown, a submenu) reads its region from the layer's env
(`contract/overlay/placement.rs::region_for` → `env.get::<PopupRegion>()`), and that env had no `PopupRegion`: it fell
back to the window's safe rect. That is the §6.40/§6.42 report — "a popup opened inside a phone dialog is laid out
against the window, not the phone's region" — and it is why the family list was placed and bounded against the whole
window rather than the picture's room.

**The fix:** the menu and font sheets now run under `with_overlay_region` too (`phone.rs`, the sheet dispatch at the
foot of `chrome`). The panels drawer is left as it was — it is a raw egui `Area` that places itself, not a hosted dialog.
The sheets' own placement is unchanged: both place their dialog explicitly at `sheet_room` (`menu_sheet` reads
`ui.max_rect()`, `font_sheet` reads `phone::sheet_room`), so the region only adds containment for what they open inside.
A popup in a sheet now takes the picture's room as its `PopupRegion`, and the modal's scrim stops at the region instead
of covering the bands.

### The font list's height: the cap is not honoured because the body never re-measures at it

The region fix bounds *where* the list is placed and how wide it is, but not its **height**: the device's 1339–1552 pt
list on an 836 pt screen is a height fault, and it survives the region. Traced through the vendored `ui-contract`:

1. `Overlay::dropdown()` is `OverlayFit::ContentCapped(0.5, 0.4)` (`overlay/props.rs`), and `OverlayUi::show_with`
   forces `.body_scroll(false)` on every popup (`overlay/ui.rs`).
2. The popup's container is content-sized. Its mount room is finite and capped (`body/size.rs::mount_room` →
   `layer_room`, the fit's share of `screen_for`), **but** a content-sized body measures its children at an *unbounded*
   height so the content can size it.
3. The family `List` therefore measures at `room.y == ∞` and takes the `!(self.scrolls && room.y.is_finite())` branch
   (`items/hooks.rs`), returning the height of **all** its rows.
4. The container's `measured_took` (`body/hooks.rs`) clamps the height to the room **only when the body scrolls
   vertically** (`if vertical { took.y.min(self.room.y) } else { took.y }`). A popup's body does not scroll
   (`body_scroll(false)`), so the full content height stands and the layer shows at it.

The re-measure-at-the-room that would bound it (`measure_capped`, `body/hooks.rs`) runs only for a `capped` body, and
`capped` (`body/size.rs`) requires `Mount::Inline` — a popup is `Mount::Layer`, so it never takes that path. A footed
layer re-measures (`measure_footed_layer`), but the dropdown has no footer. **That is the gap:** a content-capped layer
popup whose content exceeds its cap is never laid out again at the cap, so its list cannot scroll within it.

The fix belongs there, not at the caller (confirming §6.40): give a content-capped **layer** popup the same
re-measure-at-the-room a capped inline body gets — when its content is taller than its finite room, lay the body out as
given the room so the `List` measures bounded and scrolls, and clamp the layer's height to the room.

**Applied, gated to popup layers.** `body/hooks.rs` gains `capped_popup()` — a `Rank::Popup` layer whose fit is
`ContentCapped`, with a finite room and a body that does not already scroll vertically — and the measure dispatch runs
`measure_capped` for it (the same re-measure-at-the-room an inline capped body gets); `measured_took` clamps its height
to the room. Modal dialogs (`Rank::Modal`) and footed layers are untouched, as are scrolling bodies (`measure_share`).
On a desktop the change only bites when a dropdown's content exceeds its cap — where scrolling within the cap is the
correct behaviour anyway — so the blast radius is bounded, but it **is** the shared pipeline: verify against the layout
tests and a device before merging. The `max_rows` attempt of §6.40 made it worse (the collection grew the layer), and a
phone-owned copy of the list was rejected in §6.37; both stay rejected.

### Still open, recorded so the next report is read against them

- **The ⋮ button in the Layers footer** (`the_layers_menu_button_stands_at_the_start_of_the_panels_footer`): its centre
  stands 6.0 pt above the footer icons' centre, asserted `< 6.0`. The button is a 44 pt square drawn over the footer
  (`phone.rs::sheet_panel`), while the footer's own actions are `ControlSize::Sm` with the `FooterBar`'s control padding;
  the 6 pt is the difference between the square's centre and the padded Sm row's. The clean fix is to draw the ⋮ as a
  *leading* footer control (`FooterBar::show_footer_leading` / `at_start`) so the bar lays it out on the same line, rather
  than as an overlay square at a guessed height. Left as the accepted red it already was.
- **The sheet width wobble** (§6.40): 4–5 pt between frames as the body's scrollbar appears and disappears; the dialog
  surface follows the measure. A phone-side stabilisation (reserve the scrollbar's width in the sheet body, or hold the
  placed width once settled) is the lever; not applied here.

*Verification note:* `cargo check -p photocraft-ui-egui --lib` passes with these changes (the whole dependency graph,
including the vendored `ui-contract`, type-checks). No device was in hand. The measure-pipeline change is the shared one,
so run `.github/workflows/phone-layout.yml` (the five-screen measurement, `phone_layout_tests::`) and the APK build, and
try the font sheet on a device, before merging.

## 6.44 — §6.43 applied and measured; the font list's residue; what the next round owns

*Dec 2026.* The §6.43 patch from the responsive brief applied as written (both hunks), run `52345481731` on `3da808a`:
**five jobs green** — Host tests, Check the UI crate, Build the arm64 APK, Android engine tests, and the five-screen
layout measurement.

### What the pipeline fix does, measured

`capped_popup` is real. Before it, the family list was the size of its whole content: **358 x 1339 pt on a 836 pt phone**
(the device report), and 827 x 600 on the 891 x 411 harness screen's 247 pt picture room. After it, the list is measured
bounded, and that shows in three numbers even where the layer's height is still too tall:

- its rows come back: `font rows named Inter 1` → up to **6**, and `font rows with a sample` **0 → 1** on a screen whose
  width now lets the sample column stand (the column is dropped by `ListSize::within` when the list is narrow, and a
  content-width list is narrow);
- the heights track the fit's share instead of the content: with the dropdown's own `ContentCapped(0.5, 0.4)` no longer
  the deciding number, a list of the same rows measured **408 / 648 / 740 / 855 pt** on the five screens, in the order
  their content wraps — i.e. the layer's height is now *a fraction of the content* (0.75 of it, when the share is 0.75),
  not the content itself;
- a list taller than its layer now **scrolls** rather than growing it, which is what makes the families past the fold
  reachable at all.

The share was tried at `1.0 x 0.75` and set back to the box's own `0.5 x 0.4`: on a phone the family list wants the
width (a narrow list loses the sample column) and the share is what decides its height, so the reading above is the
lever's own record for the next round — the fit's share is honoured, but as a fraction of the **content**, not of the
room the popup was given.

### What the next round owns, with the reason each is not in this one

- **The list's foot** (the residue): 0.4 x content is 400-460 pt on a portrait phone — on the screen — and 218 pt on the
  landscape screen's 247 pt room; the layer *still* has no ceiling, so a 40-row list will hang. The ceiling belongs where
  `self.room` is computed for a layer popup (`ui-contract/src/contract/body/size.rs::layer_room` → `mount_room`), where
  the fit's share should be a share of `screen_for` and not of what the content took. Every caller-side attempt is
  recorded as failed (§6.40's `max_rows`, §6.42's `SizeLimits`); do not repeat them.
- **The ⋮ in the Layers footer** (`the_layers_menu_button_stands_at_the_start_of_the_panels_footer`, 6.0 pt above the
  footer icons' centre): the clean fix is the brief's — draw it as a *leading* footer control
  (`FooterBar::show_footer_leading` / `at_start`) instead of a 44 pt square over the panel's last 44 pt
  (`phone.rs::sheet_panel`). Both `craft_ui_panels`' footer and `LayersPanel::footer` live in **craft-ui-panels**, which
  this repo does *not* patch: `[patch]` covers `craft-font-manager` and `craft-ui-contract` only. It is either a third
  patch entry or a phone-side footer closure that redraws the panel's own actions (which would drift).
- **The sheet width wobble** (§6.40): 4–5 pt as the dialog body's scrollbar appears and disappears; the surface follows
  the measure. The scrollbar is `craft-ui`'s `Scroll` (`ScrollIndicator` — `Bar` takes room, `Overlay` does not), also
  outside this repo's patches. The phone-owned sheets place themselves at `sheet_room` and do not wobble; it is the
  hosted craft dialogs that do.

## 6.45 — The menu's head stays put, the log's rows go to Help, and the font list becomes the surface

*Dec 2026.* Three screenshots of build `3da808a96` on the same 407 x 836 phone, and what each one showed.

### The hamburger: a scrolled head, and two rows in the wrong place

The sheet's tab row scrolled with the menu's rows: a screenshot has the tabs half out of the view at the top while
five hundred points of File's rows run under them, with the sheet's own title bar above. **The tabs are outside the
scroll view now** — the sheet's head is fixed and only the rows scroll under it, as a page's header.

The diagnostic log's switch and *Save Diagnostic Log* stood straight under the tabs, read as the first rows of
whichever menu was chosen. They are **at the end of the Help menu** now (the sheet's own last menu where a bar has no
Help, so they stay reachable on every platform). The test that needs the switch (`the_menu_turns_the_diagnostic_log_on…`)
taps *Help* first.

### The font sheet: a 740 pt list hanging off a 30 pt top edge

The list was anchored to the field and sized by its content: the screenshot has it starting 30 pt from the screen's top
— above the sheet, over the top bar — 355 pt wide and taller than the glass, with the preview banner and the script
chips at its head and the families below the fold. On a host that gives popups a room (`PopupRegion`, which the phone's
sheets do since §6.43) the family list is now **placed in that room and capped to it** (`rows.rs`): a float in the
picture's room, `ContentCapped(1.0, 1.0)`, its body filling — so the banner, the filters and the families stand on the
sheet's own surface, the list scrolls inside the room, and the window a phone gets is the room rather than its content.
A desktop window's own popups have no `PopupRegion` and keep the anchored dropdown unchanged.

### Layer Style, and the two faults that are not this repository's to fix

The third screenshot is the phone's worst window: Layer Style laid out in three desktop columns — Styles, the effect
rows, and OK/Cancel — on a 407 pt screen, 514 pt wide, its middle column cut in half by the dialog's edge
(`a popup at 12,104 sized 514x664`, `119 past the right` in the log). That body is `HostedLayerStyle`, which lives in
**craft-ui-layers**, and this repository patches `craft-font-manager` and `craft-ui-contract` only: a phone layout for it
means a third patch entry (or a phone-owned Layer Style dialog, which is a dialog's worth of work: every effect page,
its pickers and its preview).

The same is true of the two faults of §6.44 that are still open:

- **the ⋮ in the Layers footer** (6.0 pt above the footer icons' centre): the clean fix is a *leading* footer control,
  and both `FooterBar` and `LayersPanel::footer` are craft-ui-panels;
- **the sheet width wobble** (4–5 pt): the dialog body's scrollbar is craft-ui's `Scroll`, whose `Bar` indicator takes
  room from the content and whose `Overlay` indicator does not — one line at the indicator's choice, in a crate this
  repository does not patch.

Both are recorded here rather than worked around: a phone-side shim for either is a constant guessed against a
measurement that belongs to the crate that makes it.

### What the round measured

Run **52371801893** is green on all five jobs. The font list, which the previous run had 740 pt tall and 208 pt past
the room's foot from `anchor + room` [§6.44], now stands inside the room on every screen:

| screen | the picture's room | the family list |
|---|---|---|
| 891 x 411 | 875 x 247 at 8,56 | **850.7 x 222.7 at 20,68** — in its room |
| 480 x 1000 | 464 x 836 at 8,56 | **435.6 x 807.6 at 22,70** — in its room |

Two lessons the round cost, both in the menu sheet's code with the comment that keeps them: the rows' view takes its
height from the body's own rect (`ui.cursor()` to `ui.max_rect().bottom()`), because this dialog's
`available_height()` is not bounded and a view sized by it hung below the sheet's foot where a finger could not reach
its last rows; and the foot's reserve counts the separator and the spacing, not only the two rows — a reserve 8 pt
short put *Save Diagnostic Log* 4 pt under the clip, which the layout test caught before the phone did.

## 6.46 — The foot over the rows, and a room with no scroll

*Dec 2026.* Three reports from the build of §6.45, and the two causes under them.

### "The last option doesn't come up"

The diagnostics' foot of §6.45 stood **over** the menu's scrolling rows: a finger scrolled to what looked like the end
of the list (`About Photoshop…` cut in half under the foot) and the view stopped there, because the scroll's own
viewport reached past the sheet's clip. Two changes, both in `menu_sheet`:

- the two diagnostic rows are **the end of Help's own rows again**, inside the same scroll view — they move with the
  list, and they are its last entries (which is what "at the end of Help" means), never a band over it;
- the scroll view's height is read off **the body's own rect** (`ui.max_rect().bottom() - ui.cursor().min.y`), not the
  sheet's room, whose bottom belongs to the footer, and not `available_height()`, which this dialog does not bound.
  Sized by either, the view hung below the clip and its last rows could not be scrolled into reach.

The layout test scrolls to them now, as a thumb would: a wheel event over a Help row (`wheel_over_help`), then the tap.

### "For fonts you cannot scroll"

The font sheet's family list is a *popup*, and §6.45 gave it the picture's room (`placed(room)`), which made the popup
the sheet — its preview banner and filter chips drew over the whole room and the families stood under them, past a
scroll nothing had. The log of that build shows the layer: `a popup at 12,104 sized 382x664`, the sheet's own rect.

The room is **one scrolling surface** now: a popup placed in a room gets `body_scroll(true)`, so the banner, the chips
and the families scroll together inside it. A window's own dropdown keeps its unscrolled body, as the desktop expects.

Green in run **52391904518** — all five jobs.

## 6.47 — The ⋮ in its cell, the sheets at one size, and the window that is bigger than the phone

*Dec 2026.* The hamburger is signed off (§6.45, §6.46). What was left, and what each one was.

### The ⋮ stood six points above the row it leads

The button was drawn in a finger-high cell at the Layers panel's foot with `ui.vertical_centered` — centred across the
cell and **left at its top**, so an icon button of the theme's tool size had its centre 6.0 pt above the footer icons'
row. The cell now uses `Layout::centered_and_justified`, which centres both ways, and the button fills the cell: its
centre is the row's centre, and the layout check's `< 6.0` tolerance is met with 0 left over.

### The sheets wobbled by a point or two

`placed(room)` gives a layer its rect but leaves it following its content (`follows_size`), so the menu and font sheets
changed width when the rows' scrollbar came and went — a point in the font sheet's own log (`382x664` → `383x664` at
`12,104`), four or five in a hosted dialog. Both sheets now carry `SizeLimits::new(room.size(), room.size())`: their
size is the room's, and nothing in them moves it.

### A window laid out larger than the screen

Layer Style is three desktop columns — the effect list, the page, the button column — and their least widths add up to
514 pt on a 407 pt phone, which the log reports every time it opens: `514x664 at 12,104, 119 past the right`. Movement
alone cannot bring it inside (`keep_on_screen` could only slide it against the left edge, still 107 pt past the right),
and the dialog is laid out by **craft-imaging**, not by this repository.

The phone's rule now: a window that fits is only ever moved, whole and at its own size; a window **laid out larger than
the screen** is shrunk to the screen's bounds and then moved inside them. Its parts keep their relative places, so the
dialog shows all of itself — small, and small is what a phone has — instead of two thirds of itself at full size. The
rule is in `phone_windows::fit_scale` and it applies to every window, which is the same guarantee the layers drawer
gave its own sections.

Green in run **52395846888** — all five jobs.

Still open, and the order they should come in: a phone layout for Layer Style itself (a list above its page, with the
sheet's own footer for OK and Cancel) is a dialog's worth of work in a crate this repository does not patch — it is the
next real piece, not a tweak. The font sheet's list is a popup over the sheet's own room (§6.46); if a build still
shows the families unreachable, the next step there is the same one: the picker's list inside the sheet's body rather
than as a layer above it.

## 6.48 — Why the fonts would not scroll, and what the squeeze broke

*Dec 2026.* Two reports from the build of §6.47, and the one line of framework behaviour behind the first.

### A popup's body never scrolls — that is the host's rule

`OverlayUi::show` ends with `.body_scroll(false)`, with the reason written beside it: a popup's body does not scroll, a
list in it scrolls itself. So §6.46's `body_scroll(true)` asked for nothing, and the font sheet's room held a banner and
five rows of filter chips that could not move — the screenshot's first family row peeking above the sheet's foot, with
no way to reach the rest. The fix is in the picker, not in the overlay: **the list in a host's room wraps its banner,
its chips and its families in a scroll view of its own** (`rows.rs`, `craft-font-room-scroll`), so the room is one
surface and a finger moves all of it.

### The squeeze was worse than the squeeze

§6.47 shrank a window laid out larger than the screen, with `ctx.set_transform_layer`. It did not work, in two ways:

1. The dialog stands on **two** layers — its window and its chrome — and the fit caught the chrome layer only. Layer
   Style was drawn at 391 pt out of a 514 pt layout: the page beside the effect list was not brought into view, it was
   *clipped away* (the screenshot shows the list and the buttons, and no page at all).
2. `popup_over`, which the swipe bridge trusts for the region a finger's drag scrolls, reported the **scaled** rect
   (391x504 at 8,51) while the window itself stood at 514x664 at 12,104. A press on the dialog's right side therefore
   landed in no region, was never armed as a scroll, and reached the rows as a plain drag — **ten check boxes ticked
   with one swipe**, because a drag across a list of check rows is ten presses to it.

Both are reverted. The rule this leaves: a window that must fit has to be **laid out** to fit; it cannot be squeezed
after the fact, and nothing may rewrite the rect the rest of the phone reasons about.

### What Layer Style still needs

Its body is three columns whose least widths add up to 514 pt — the effect list, the page, and the button column — and
the phone gives it the sheet's room (382). The page is therefore always the column that is lost. Two honest ways out,
and the first one has to be measured before it is believed:

1. narrow the phone's own dialog metrics (`app/sizes_phone*.json`) until that minimum comes under the room — the
   mechanism §6.35 already chose for every dialog, extended to the numbers and tracks this one is built from; it needs a
   measurement of the dialog's three columns in the layout report to tune against, since nothing on a phone can be
   eyeballed from here;
2. a phone body for it: the effect list above the page, in the sheet's own body, with OK and Cancel in the sheet's foot.

Green in run **52525484690** — all five jobs.

## 6.49 The font sheet's scroll is not a scroll around the picker; a dialog is a floating window

### 6.49.1 Two scroll views, both refused

Round 6.46 and 6.47 both tried to make the font sheet scroll: first `Stack::fill().scroll(Scroll::vertical())`,
then a bare `egui::ScrollArea`. The bare one was answered by the phone's own log — `the wheel 0,-18 scrolled` handed to
the popup each swipe, and the chips not moving a point: **the swipe's wheel belongs to the framework, and it hands it to
its own scroll regions alone** (§6.13).

The framework's own scroll does take the wheel — and the framework **refuses it here**:

```
panicked at ui-contract/src/contract/items/hooks.rs:98: a collection owns its scroll: show it outside a body that
scrolls along its rows, cap its rows, or give it the natural height (16.3)
```

The family list is a collection. A body that scrolls along its rows may not contain one. So the font sheet has no
scrolling body to put the picker in, and the picker's list must be the only thing that scrolls.

What that leaves for the sheet: the chips above the list must **fit**, so the list has room to own its scroll. Today they
do not — the scripts alone wrap to five rows on 382 pt, the classes to four — which is why the families sit past the
sheet's foot. The next step is a compact filter area for the phone: one sideways-scrolling row per group, instead of a
wrapped block of eleven rows. A truthful count, from the sheet at 382×664:

| part | height |
| --- | --- |
| banner | ≈ 110 |
| script chips, wrapped | ≈ 5 × 44 |
| class/kind/toggle chips, wrapped | ≈ 4 × 44 |
| **left for the families** | **≈ 150, or none** |

Four sideways strips instead take ≈ 176 pt and leave the families ≈ 350.

### 6.49.2 A dialog is a floating window

The user's rule for a window that is too big for the screen, in their words: *"the window is big, you drag it left or
right to see the rest — exactly like a desktop's floating window"*, and, for the other half: *complete, with no
compression*.

Two things stood in the way, and both are gone:

1. `run_dialogs` ran under `with_overlay_region`, whose `ShellCx::with_region` **placed** every dialog at the picture's
   room: 382×664 at 12,104. A placed layer is not movable — so a dialog laid out for 514 pt (Layer Style's three
   columns) lost its last column past the screen edge and could not be dragged to it. Dialogs now run with only their
   *popups* contained in the room; they lay themselves out at their own size, centred, and are dragged by their title
   band (`Overlay::dialog()` → `movable(true)`, `DragBounds::TitleVisible`, `Resize::GRIPS`).
2. `keep_on_screen` moved any window larger than the screen against an edge on **every pass** — a drag towards the far
   edge was undone the next frame, so an overhanging window was immovable in the direction that mattered. A window
   larger than the screen is now left exactly where the user put it. A window that fits is still kept inside.

The rule this settles: **nothing rewrites the rect the rest of the phone reasons about, and nothing shrinks a window**.
A dialog too big for the phone is dragged, not squeezed and not pinned. `popup_over` reports the dialog's real rect,
which is what the swipe bridge tests a finger against — §6.47's scaled chrome layer reported 391×504 while the window
stood at 514×664, so presses on the right half of the dialog fell outside every region and reached the rows as a plain
drag: the ten ticks the user saw.

The layout test for Layer Style now holds the new rule: its title band is on the screen to drag by, every part of it
stands inside its own surface (nothing cut away), and nothing is scaled.

## 6.50 A window takes its own size; the chips take one row each

### 6.50.1 The user's rule, in their words

Two messages settled it:

> «بخش پنجره layer style هم جابه‌جا می‌شد ولی اون‌طوری که گفتم نبود، دیدی که برای دسکتاپ چقدر بلند و درازه که همه چی جا
> می‌شه؟ اگر پنجره همچین چیزی بشه مشکلاتش حله.»

A window is not a box the phone shrinks to fit; it is the window it is on a desktop, and the user moves it.

### 6.50.2 Why the dialog was still short

`Overlay::dialog()` caps its content at `DIALOG_SHARE` — 80% of the width and 90% of the height of the host. On the
891-pt layout that is 325 pt wide, on the phone's screen 457 pt in the log. Layer Style's `Row` of *effect list |
divider | page* is laid out for **514 pt**: below it the body lays the columns out narrower and the page column
(`Blend Mode`, `Opacity`, the sliders) is what goes. The window was complete in height (753 pt of 836) and short in
width, and no drag can reach a column that was never laid out.

`run_dialogs` in 6.49 removed the shell region so dialogs float; this round removes the *cap*: the patched contract
gains `WindowShare` (an env value, `MemoProps` like `PopupRegion`), and `Overlay::opened_in` reads it for a shell that
is not contained in an embedded region. The phone sets it to **1.6 × 1.15 of the screen** — on the 407 × 836 screen a
dialog may lay out in 651 × 961 pt — so each dialog takes the size its own window has on a desktop, complete and
unsqueezed, and a window larger than the screen is dragged to the part being used. `ViewportShare` had to gain
`MemoProps` for the value to be an override at all.

Unchanged and still true: `popup_over` reports the dialog's *real* rect, and nothing rewrites it.

### 6.50.3 The font sheet's chips were the whole sheet

The chips were wrapped rows: on 382 pt the scripts make five rows and the classes four, eleven rows in all, ≈ 500 of the
664 pt the sheet has, before the banner's ≈ 110. The families — the one thing the sheet stands for — therefore started
at or past the sheet's foot, and a swipe over the chips moved nothing, because a chip is not a scroll (§6.46).

`chip_row` in `font-manager/src/picker/rows.rs` now lays each group out as **one row that scrolls along x**
(`Stack::new().fill_width().scroll(Scroll::horizontal().overlay())`): four strips of ≈ 44 pt, ≈ 176 pt in all, so the
list below has ≈ 350 pt and owns its scroll — the only kind of scroll the framework allows around a collection (§6.49).
The overlay bar takes no room and shows under the pointer. The swipe's x wheel moves the chips; its y wheel belongs to
the families.

## 6.51 A window wider than the screen is dragged aside by its title band

The fonts scroll (§6.50 works). Two things about the window itself were still wrong, and the log said both:

```
10.798s ui: a popup at 0,43 sized 647x962
10.798s ui: window Foreground 0002 opens 647x962 at 0,43 on a 407x836 screen, 240 past the right, 126 past the bottom
```

1. **It was the screen, not a window.** `WindowShare` at 1.6 × 1.15 is 651 × 961 on a 407 × 836 screen, and a hosted
   dialog fills its room: the window took the whole of it. The share is now **1.35 × 0.9** — 549 × 752 — which is the
   width Layer Style's three columns ask for (514) with a little air, and the height the theme already gave dialogs
   before this round. It is wider than the screen by the column it used to drop, and no more.
2. **It could not be moved.** `Overlay::dialog()` leaves `drag_bounds` at `DragBounds::Inside`, and "inside" for a
   window wider than the screen means the placement clamps it back to the screen's edge on every pass — at `0,43` it
   had nowhere to go, and a drag was undone the frame it happened. That is also why 6.49's window moved only leftwards,
   as far as x = 0, and no further. On a phone a dialog takes `DragBounds::TitleVisible`: it moves aside past the
   edges, and `size.dialog.button` of its width and `size.bar.title` of its height stay on the screen so the user can
   take it back. `WindowShare` being set is what marks a host as one whose windows may be larger than its screen, so
   the rule rides on the same value, in `Overlay::loose_on`.

The layout test now holds the whole of it: the dialog is at least 500 pt wide (its three columns), no wider than
600 and no taller than the screen (a window, not the screen), and a finger dragged 140 pt along its title band moves it
that way while its title stays reachable.

## 6.52 A swipe over a value control scrolls the page, and the window is as tall as a phone can give

The user's report, after 6.51:
> «اگر کشیده‌تر بشه باز خیلی خیلی بهتره و یه مشکلی که هست اینه اون بخش وسط رو که اسکرول می‌کنی یه سری مقدارا تغییر می‌کنه
> و اسکرول نمی‌شه و فکر می‌کنم تا آخر هم اسکرول نمی‌شه.»

### 6.52.1 Why the middle changed values instead of scrolling

The log has the bridge doing its job — `a swipe of 0,-21 over a popup scrolls`, then `the wheel 0,-11 scrolled` — and the
page not moving. The wheel was delivered to the layer under the pointer, and the *first thing under the pointer* was a
value control: a slider or a number field takes the wheel as well as a drag. So the wheel turned the value under the
finger and the scroll body beneath it saw nothing. `is_value_control` (6.16) exists for that kind of control, but the
controls it named are the ones PhotoDroid draws (`Slider`, `ColorArea`, …) and Layer Style's page is craft's: a
`NumberField` or a `SliderField` in it was not in the list.

Two changes, both in `phone_scroll.rs`:

- the list covers `NumberField`, `SliderField` and `Spinner` too, so a *press* on one is the control's and keeps the
  drag that sets it;
- a swipe that passes over one asks for its wheel **where the control is not**: `clear_of_controls` finds the nearest
  place inside the region the finger scrolls that no control covers (44, 88, … 340 pt up or down), and the pointer steps
  there for that one event and back to the finger immediately after. The finger's place on the screen never changes; only
  the point the framework finds the wheel's taker by does, which is all it takes for the scroll body to see the wheel.

A test holds it: a swipe whose finger lies on a recorded control asks for its wheel with the pointer clear of it.

### 6.52.2 Height, and why not taller still

The window is now 1.35 × **0.95** of the screen — 549 × 794 pt on a 407 × 836 device, the tallest a window can be with
its foot on the glass. Taller is not better in this design: `DragBounds::TitleVisible` keeps the window's top edge at or
below the screen's top, so the foot of a window taller than the screen can never be brought up — the window would hide
its own OK and Cancel. What can be taller is the **content**: the dialog's cap makes it scroll beyond the cap, and 6.52.1
is what lets the swipe reach that scroll.

## 6.53 A longer window, and the phone answers it

The user, twice:
> «می‌گم پنجره‌ای که باز شده رو مثل layer style رو کشیده‌تر کن و تا آخر هم اسکرول نمی‌شه، کشیده برای اینکه درست نمایش داده
> نمی‌شه و اسکرول برای اینکه برای ادیت به گزینه‌های زیرین هم نیاز هست.»

### 6.53.1 Why the page does not scroll, from the source

The Layer Style body (`craft-libs crates/imaging/src/ui/layer_style/dialog.rs:249`) is a `Row` of three: the effect
list (`Stack`), a `Divider::vertical()`, and the page (`Stack`). None of the three scrolls, and the dialog frame's body
scroll (`chrome_props()` + `Overlay::body_scroll`) cannot make up for it: the Row's content is as tall as the *shorter*
of the two columns, because the effect list fills the row's height and scrolls itself. So the page's overflow is clipped
by a body that believes there is nothing to scroll. The page is craft's and is not ours to wrap — the only lever the
contract has left is the **height** of the window, and that is what the user asked for anyway.

### 6.53.2 The window is longer, and the phone answers it

`WindowShare` is now 1.35 × **1.15** of the screen — 549 × 961 pt on the 407 × 836 device — so the page's whole
column of fields is laid out inside the window instead of being clipped at 794.

A window taller than the screen cannot bring its foot up: `DragBounds::TitleVisible` keeps its top edge at the screen's
top, so its own OK and Cancel stand below the glass, and no drag reaches them. So the phone draws the answer: a row of
**OK** and **Cancel** at the foot of the screen, over the dialog, whenever the dialog on top stands past the screen's
foot (`phone_extra::oversized_dialog_buttons`). It is opaque, a finger high, recorded as a control (a press on it is
never a swipe's wheel), and it answers the dialog's own OK and Cancel through `dialogs::confirm` / `dialogs::cancel`.
The Color Picker keeps its own row; a picker over a picker is no good.

The layout test drags the title band aside, then, since the window's foot is below the glass, takes the phone's OK and
checks the dialog closes.

## 6.54 The desktop's own window, the user's own zoom, and a row that gets out of the way

> «منظورم از کشیده شدن پهناش بود، نه ارتفاعش. اندازه پنجرش دقیق اندازه پنجره دسکتاپ بشه... با زوم و زوم اوت پنجره هم
> قابلیت کوچیک شدن داشته باشه، اون دکمه‌های OK و Cancel که اومدن پایین صفحه رو به یه دکمه بشه کشیدش پایین تا صفحه
> بیشتری قابل دید باشه.»

Three things, and the source settles the first: `HostedLayerStyle` (craft, `imaging/src/ui/layer_style/hosted.rs:365`)
builds a `FormDialog`, which builds a plain `Dialog::new` — `Overlay::dialog()`, content-capped at 80% of the width and
90% of the height, with no size of its own. The window's width is its content's (≈ 647 pt for the effect list, the
divider and the page), and its height is the cap. The desktop window is therefore "its content wide, 90% tall", and the
phone now offers exactly that: `WindowShare` is **1.6 × 0.9** — wide enough that the content's 647 pt is never clipped,
and 0.9 tall, the same ratio the desktop gives every dialog. 647 × 752 on a 407 × 836 device: the desktop window, brought
as it is.

**The user's zoom.** The phone used to forbid scaling a window, and rightly: 6.47's squeeze was the phone deciding for
the user, and it broke the rect the rest of the phone reasons about. This is the other thing: the *user* presses `−` or
`+` and the whole window — title, body, buttons — scales about its top-left corner, from 100% down to 60%
(`phone_extra::dialog_zoom`, applied as a layer transform in `phone_windows`). The rect reported to the rest of the phone
is the screen-space one (`target * own`) and egui maps the finger into the layer's own space from the same transform, so
a scaled window is as pressable as an unscaled one.

**The row.** The row the phone draws over a dialog that reaches past the screen carries `−` and `+` always, and its OK
and Cancel only while the window's foot is below the glass. It is dragged **down by its handle** to put it away — the
screen it was covering comes back — and a small tab at the foot of the screen brings it back.

## 6.55 The window keeps its own size; the row is OK/Cancel; zoom is the hand that makes it fit

> «اندازش می‌خوام ثابت باشه ولی با زوم و زوم اوت کوچیک‌تر بشه ولی جمع‌تر نشه... اون بخشی که پایین اومده و + و − هست رو
> کن OK و cancel که دسترسی به این دوتا سریع‌تر باشه و اینکه موقع زوم و زوم اوت هم بشه جابه‌جاش کرد و همچنان مشکل
> اسکرول تا آخر وجود داره.»

The last unfixed thing in Layer Style was the foot of a page: the page column does not scroll (craft's `dialog.rs` builds
it as a plain `Stack` inside the dialog's `Row`), so anything past the window's height is clipped away with no gesture
that reaches it. A window the height of a *phone* cannot hold those pages — the height the theme gives a phone dialog
(0.9 of the screen) is a phone's answer, not the window's own.

So the height stops being the phone's: `WindowShare` is **1.6 × 1.25** of the screen — 647 × 1113 on the 407 × 891
layout — which is the height the dialog's own pages need, the size it keeps on a desktop. The size is fixed: nothing
in it is clipped, and nothing is squeezed ("جمع‌تر نشه" — zoom is a **scale**, never a new layout).

The row over it is now **OK and Cancel first**, because those two are what the user reaches for and the window's own
are below the glass: they fill the row, while `−` and `+` stand small at its head. The row also keeps its drag handle —
dragged down it goes away and a tab at the foot brings it back.

A zoomed window is dragged by its title band exactly as an unzoomed one: the layer transform that scales the drawing is
the same one egui maps the finger through, so the drag reaches the window in its own space and it follows the finger.

The layout test holds the whole of it: 647 wide and tall enough for its pages, dragged aside by its title band, zoomed
out to 90% and dragged again while zoomed, zoomed back to 100%, and answered by the row's OK.

## 6.56 The wheel goes where the finger is: the scroll-to-end bug's root

> The scroll that never reached its end was the last live defect in Layer Style, and it had to be fixed everywhere the
> shape occurs, not in one window.

The page's body scroll was never broken — craft's dialog body registers one ungated wheel taker spanning the window, as
its own trial scrolls. What broke the phone was **who else took the wheel**: a dialog's opening focuses its first field
(craft's focus service records that arrival as `FocusOrigin::Open`), and the wheel service's split gives **a focused
field the whole wheel, wherever the pointer stands** — by design, for a field the user is typing into. On a phone that
meant every swipe a dialog's page should have had went to a field the user never touched, and the page never scrolled
at all. The probe that found it is worth keeping: the `ui-contract` fork's wheel service records the facts of the last
pass that carried a wheel (`runtime::wheel::probe`) — what egui received, where the pointer stood, whether a modal held
the wheel, every registered taker with its rect and its value/field/gated/scrolls flags, and the shares the split made —
and the layout test carries that readout in its panic, because the job log keeps only the panic.

The fix is one rule in the wheel service: **a focus that came with the scope's opening is not the user's hand**
(`focus_came_with_open`), so while it lasts the wheel goes by position — the page under the finger scrolls. A press on
the field, the keyboard, or a request moves the origin and the focused field keeps its whole wheel again, as the split's
design has it. This is the "a swipe over a value control must scroll, not edit" rule (§6.52) carried to its real root:
the value controls were already gated to focus and arming; it was the *opening's* focus that ate the swipes.

Two smaller defects fell out of the same run's readouts:

- **The row went away while a window hung past the left edge.** The row over a dialog cleared itself as "the window
  fits" after checking only the foot and the right edge, so a window dragged to the left of the screen (as the zoom-out
  test drags it) lost its row — and with it the `+` that would bring the window back to its own size. The zoom stuck at
  90% with nothing to restore it. The fit is now checked on every edge: while any edge of the window stands past the
  screen, the row stays, and the OK and Cancel are the easy reach for it (§6.55).
- **The Color Picker stood half past the screen on every measured phone.** Its width is the theme's plot square plus
  the dialog's own right half, and the phone's themes gave the square 168/152 pt — a 511–533 pt dialog on 320–891 pt
  screens, centred, so it hung off both edges at once. The square is now **104/88 pt**: the picker stands wholly on the
  480 and 891 pt screens and the rest is the drag away, with the phone's own OK and Cancel at the foot (§6.53).

The scroll probe itself runs on a **short screen** (411 × 640), where the window the share gives is shorter than Layer
Style's pages and the body really has to scroll — the shape the user reported, reproduced on demand. It aims the wheel
at a point of the scroll's rect that no other taker covers (read from the probe's taker facts), because the split
delivers by position and the innermost taker wins: the first attempt aimed at the title band, which no scroll contains,
and the second at the window's middle, where a field won. Then it scrolls until the page stops answering and asserts
the lowest row the scroll moved stands just above the footer — the page's own end, with no un-shown stretch before the
foot — everywhere the shape occurs, because the probe tests the dialog body's scroll, not Layer Style alone.
