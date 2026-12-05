# Rebuilding the phone layer on the craft framework

Upstream `ed14e1c41` (#15449) replaced the hand-written egui interface with the `craft` framework. PhotoDroid's phone
layer (`mobile.rs` 3013, `virtual_mouse.rs` 814, `virtual_input.rs` 712, `phone_sheet_layout.rs` 281, plus
`touch_guard.rs`, `swipe_cadence.rs`, `donate_button.rs`, `action_diagnostic_log.rs`, `canvas/loupe_contrast.rs`) is
written against the old interface's internals and does not compile against this tree. It is carried with its `mod`
declarations removed and the Android shell excluded from the workspace, so it is the **specification** for the
rebuild, not the source.

Everything below was read off craft-libs `c421832` (`/home/user/work/craft`) and this tree. It is a plan, not a port.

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

1. **Layout module** — the four bands over `AppShell`, calling the desktop's own `panels::title_bar` / `options_bar`
   bodies where they fit, plus a phone top bar of `IconButton`s. Compile-only goal: the phone layout with no sheet,
   no keyboard, gestures off.
2. **Sheet** — `sections::Panel` over `registry::PANELS`, one group at a time, group icons on top; `side_sheet` rule
   from the content rect.
3. **Menu page** — `AppShell::page` listing `HelpEntry`s from `menus::bar::help_entries`, one level per page, back
   button; the search field reuses `SearchIndex` + `rank`.
4. **Keyboard band** — `virtual_input` on the new seams, PR #36's IME semantics baked in; `Services::soft_keyboard`
   unchanged.
5. **Touch layer** — `gestures_on`, `held_or_double`, and no `row_sense` of our own: craft's list rows already sense
   `Sense::CLICK` alone and take `Sense::DRAG` only on an explicit drag handle (`ui-widgets/src/list/row/show.rs:330`),
   and the text editor picks click-only on a touch screen (`ui-contract/runtime/egui/text_edit.rs:448`). What is left is
   `held_or_double` for long-press double clicks and `ToolHost::cancel` for pinches.
6. **Virtual mouse and loupe** — rects from `ShellRegions`.
7. **Shell back in the workspace** — rebase `shell.rs`, re-enable the APK job, then the phone's own tests
   (`mobile::`, `virtual_input::`, `virtual_mouse::`, the touch guards in `.github/workflows/android.yml`).
