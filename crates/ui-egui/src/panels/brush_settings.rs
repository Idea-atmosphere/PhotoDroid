//! The Brush Settings tab on the framework's `BrushSettingsPanel`: the section list, the shown
//! section's controls (`brush_sections`) and the stroke strip.

use craft::behavior::IconId;
use craft::draw::ui::brush_settings::{BrushPanelAction, BrushSection, BrushSettingsPanel, BrushSettingsWords, BrushStrokeStrip, StripImage};
use craft::ui::buttons::IconButton;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _, ShowContainer as _, clicked};
use craft::ui::display::Divider;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::pickers::Select;
use craft::ui::runtime::env::{Env, Label};
use craft::ui::primitives::Revision;
use photocraft_engine::BrushSettings;

use super::brush_panel::{CHECKBOX_ONLY_START, SECTIONS, section_flag, section_lock};
use super::brush_sections::SectionOut;
use super::brush_settings_events::{apply_action, apply_section_events};
use super::{brush_preview, brush_sections};
use crate::PhotocraftApp;
use crate::theme::Tokens;

/// The panel's height inside the floating window.
const HEIGHT: f32 = 586.0;

/// The section rows for `brush`: switches from [`CHECKBOX_ONLY_START`], an enable box and a lock
/// on every section but Brush Tip Shape.
fn sections(brush: &mut BrushSettings) -> Vec<BrushSection<usize>> {
    (0..SECTIONS.len())
        .map(|i| {
            let name = tl!(SECTIONS[i].0);
            let on = section_flag(brush, i).map(|flag| *flag);
            let row = match (i >= CHECKBOX_ONLY_START, on) {
                (true, on) => BrushSection::switch(i, name, on.unwrap_or(false)),
                (false, Some(on)) => BrushSection::pane(i, name).enabled(on),
                (false, None) => BrushSection::pane(i, name),
            };
            match section_lock(brush, i) {
                Some(lock) => row.locked(*lock),
                None => row,
            }
        })
        .collect()
}

pub(super) fn brush_settings(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let text = Tokens::get(&ctx).text;
    let before = (*app.session.tools.brush).clone();
    let mut brush = before.clone();
    // Older UI state and control clients could select any of the 13 entries. Switch rows have
    // no pane, so those selections recover to Brush Tip Shape.
    if app.ui.brush_section >= CHECKBOX_ONLY_START {
        app.ui.brush_section = 0;
    }
    let rows = sections(&mut brush);
    let can_update =
        app.session.tools.current_preset.as_deref().is_some_and(|name| app.session.tools.presets.iter().any(|p| p.name.eq_ignore_ascii_case(name)));
    let tool = app.ui.tool;
    // The section is bound through a copy so the pane closure can borrow the whole app.
    let mut section = app.ui.brush_section;
    // A frame can run the pane twice and egui gives a frame's input events to the first pass only: the reports of
    // every pass add up. The framework panel greys out the pane of a section that is off.
    let mut reported = SectionOut::default();
    if crate::phone::active(app, &ctx) {
        let strip = BrushStrokeStrip::new(
            tl!("Stroke preview"),
            Revision::of(&(brush_preview::preview_sig(&before), text)),
            StripImage::new(|size| brush_preview::stroke_image(&before, size, text)),
        );
        let action = stacked(app, ui, &mut brush, &mut section, strip, can_update, &mut reported);
        app.ui.brush_section = section;
        if let Some(action) = action {
            apply_action(app, &mut brush, action);
        }
        finish(app, &before, &brush, reported);
        return;
    }
    // The stack's body can run twice in a pass, so each run builds its own panel.
    let out = Stack::new().fill_width().room_height(HEIGHT).show(ui, |ui, _| {
        let strip = BrushStrokeStrip::new(
            tl!("Stroke preview"),
            Revision::of(&(brush_preview::preview_sig(&before), text)),
            StripImage::new(|size| brush_preview::stroke_image(&before, size, text)),
        );
        let panel = BrushSettingsPanel::new(tl!("Brush Settings"), &rows, Bind::bound(&mut section)).link_row().strip(strip);
        let panel = if can_update { panel.can_update() } else { panel };
        panel.show(ui, |ui, _, section| {
            reported.merge(brush_sections::section_body(app, ui, &mut brush, *section, tool));
        })
    });
    app.ui.brush_section = section;
    if let Some(out) = out.inner {
        if apply_section_events(&mut brush, &mut app.ui.brush_section, out.sections) {
            let _ = crate::menus::invoke(app, &ctx, "window.panel.brushes", serde_json::json!({}));
        }
        if let Some(action) = out.action {
            apply_action(app, &mut brush, action);
        }
    }
    finish(app, &before, &brush, reported);
}

/// Makes a tip picked from the grid the current preset, then sends the frame's brush edits.
fn finish(app: &mut PhotocraftApp, before: &BrushSettings, brush: &BrushSettings, mut reported: SectionOut) {
    if let Some(name) = reported.picked.take() {
        super::brush_panel::run_or_status(app, "brush.presets.setCurrent", serde_json::json!({ "name": name }));
    }
    super::brush_panel::commit_keyed(app, before, brush, reported.key);
}

/// The panel on a phone, whose sheet has no room for the section list beside the controls: the section in a select
/// with its switch and lock, then that section's controls over the whole width, the other switches, the stroke and
/// the buttons.
fn stacked<'a>(
    app: &mut PhotocraftApp,
    ui: &mut egui::Ui,
    brush: &mut BrushSettings,
    section: &mut usize,
    strip: BrushStrokeStrip<'a>,
    can_update: bool,
    reported: &mut SectionOut,
) -> Option<BrushPanelAction> {
    let tool = app.ui.tool;
    let mut action = None;
    egui::ScrollArea::vertical().id_salt("photocraft-phone-brush-settings").auto_shrink([false, false]).show(ui, |ui| {
        let entries: Vec<Entry<usize>> = (0..CHECKBOX_ONLY_START).map(|i| Entry::new(i, tl!(SECTIONS[i].0).to_string())).collect();
        Select::new(tl!("Brush Settings"), Bind::bound(&mut *section), &entries).show(ui);
        let shown = *section;
        Row::new().wrap(true).show(ui, |ui, _| {
            if let Some(on) = section_flag(brush, shown) {
                Checkbox::new(Bind::bound(on)).label(tl!("Enabled").to_string()).show(ui);
            }
            if let Some(lock) = section_lock(brush, shown) {
                Checkbox::new(Bind::bound(lock)).label(tl!("Lock").to_string()).show(ui);
            }
        });
        let on = section_flag(brush, shown).is_none_or(|flag| *flag);
        Stack::new().id_salt(shown).fill_width().enabled(on).show(ui, |ui, _| {
            reported.merge(brush_sections::section_body(app, ui, brush, shown, tool));
        });
        Divider::horizontal().show(ui);
        Row::new().wrap(true).show(ui, |ui, _| {
            for (i, (name, _)) in SECTIONS.iter().enumerate().skip(CHECKBOX_ONLY_START) {
                if let Some(on) = section_flag(brush, i) {
                    Checkbox::new(Bind::bound(on)).label(tl!(*name).to_string()).show(ui);
                }
            }
        });
        strip.show(ui);
        let words = Env::of(ui).words::<BrushSettingsWords>();
        Row::new().wrap(true).show(ui, |ui, _| {
            let mut button = |ui: &mut egui::Ui, name: &Label, icon: &'static str, enabled: bool, which: BrushPanelAction| {
                if clicked(&IconButton::new(IconId::new(icon)).label(name.clone()).tooltip(name.clone()).enabled(enabled).show(ui)) {
                    action = Some(which);
                }
            };
            button(ui, &words.new_preset, "square_plus", true, BrushPanelAction::NewPreset);
            button(ui, &words.reset, "undo_2", true, BrushPanelAction::Reset);
            button(ui, &words.update, "check", can_update, BrushPanelAction::UpdatePreset);
        });
    });
    action
}
