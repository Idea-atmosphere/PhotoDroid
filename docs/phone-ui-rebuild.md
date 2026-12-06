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
