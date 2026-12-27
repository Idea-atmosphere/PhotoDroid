# PhotoDroid local backport

This is `craft-font-manager` from `storytold/craft-libs` revision
`c42183229348285eb1e4e735e84fd5315fc3708e`, the same revision as the rest of
PhotoDroid's craft dependencies. The root `Cargo.toml` patches only this crate
to the local path so the craft facade and PhotoDroid share the fix.

The picker popup now fits its name and sample columns to the room offered by
the overlay. The behavior is backported from upstream commits
`4c5e4766dc80f3eec7929ba54f1ce4cf175d9264` (stable, room-fitted font-menu
columns) and `aba70e0cf4c20c7dae80ab9262b7311c480ff8f5` (narrow-window column
minimums), without the unrelated picker changes in those commits.

When updating the pinned craft revision, compare `src/picker.rs` and
`src/picker/rows.rs` with upstream and retain or rebase this narrow-window fix.
