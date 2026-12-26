//! What the Layers panel's events do: each `LayersEvent` becomes the `(command, params)` PhotoCraft's
//! own commands take, run through one tail (a type session commits before a select, the target
//! switches, `Value::Null` params run as the menu item does).

use craft::behavior::{EditEvent, Mixed, SelectionChange};
use craft::keymap::Mods;
use craft::layers::ui::panel::{
    ActivateOn, LayerColumn, LayerDrop, LayerMove, LayerPosition, LayerSelect, LayerToggle, LayersEvent, LayersFooterAction, LayersFooterButton,
};
use craft::layers::ui::rows::LayerPropertyEdit;
use craft::layers::ui::tree::{LayerPart, LayerRowKey, LockKind, SubRowGroup};
use photocraft_doc::{Layer, LayerContent, LayerId};
use serde_json::{Value, json};

use super::layers_tree::{self, PhotoLayers};
use crate::PhotocraftApp;
use crate::mask_thumbs_ui::MaskKind;

type Action = (String, Value);

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod frame_drop_filled_tests;

fn egui_mods(m: Mods) -> egui::Modifiers {
    egui::Modifiers { alt: m.alt, ctrl: m.ctrl, shift: m.shift, mac_cmd: false, command: m.cmd || m.ctrl }
}

fn mask_kind(part: LayerPart) -> Option<MaskKind> {
    match part {
        LayerPart::LayerMask => Some(MaskKind::Pixel),
        LayerPart::VectorMask => Some(MaskKind::Vector),
        _ => None,
    }
}

fn targets_param(ids: &[LayerId]) -> Value {
    match ids {
        [one] => json!({"layer": one.0}),
        many => json!({"layers": many.iter().map(|id| id.0).collect::<Vec<_>>()}),
    }
}

/// The `layer.moveTo` params of a layer move.
pub(crate) fn move_params(mv: &LayerMove<LayerId>) -> Value {
    let position = match mv.position {
        LayerPosition::Before => "above",
        LayerPosition::After => "below",
        _ => "into",
    };
    let mut p = match mv.layers.as_slice() {
        [one] => json!({"layer": one.0}),
        many => json!({"layers": many.iter().map(|id| id.0).collect::<Vec<_>>()}),
    };
    p["target"] = json!(mv.target.0);
    p["position"] = json!(position);
    if mv.copy {
        p["copy"] = json!(true);
    }
    p
}

/// The value an edit lands on: a `Set` or a gesture's `Commit`.
fn landed<T>(edit: EditEvent<T>) -> Option<T> {
    match edit {
        EditEvent::Set { after, .. } | EditEvent::Commit { after, .. } => Some(after),
        _ => None,
    }
}

/// Applies the panel's events of this pass.
pub(crate) fn apply_layers_events(app: &mut PhotocraftApp, ctx: &egui::Context, events: Vec<LayersEvent<LayerId>>) {
    let mut actions: Vec<Action> = Vec::new();
    for event in events {
        // Every event the Layers panel sends, as it arrives. On the phone this is the record of what a tap, a
        // second tap and a long press were taken to *mean* — the one thing a report of "double tapping a layer does
        // nothing" cannot be answered without. Kinds, row ids and counts only: a rename's new text is the
        // person's own words and is never written (`diag`'s rule).
        let said = event_words(&event);
        crate::diag_line(move || said);
        map_event(app, ctx, event, &mut actions);
    }
    run_actions(app, ctx, actions);
}

/// One event as a line of the log: what kind it is, which row, and nothing the person wrote.
fn event_words(event: &LayersEvent<LayerId>) -> String {
    match event {
        LayersEvent::Select(s) => format!(
            "layers: select {} on rows {}, thumbnail {}, sub-row {}",
            selection_words(&s.change),
            row_of(&s.change),
            s.part.map_or_else(|| "none".to_owned(), |p| part_words(p).to_owned()),
            s.row.as_ref().map_or_else(|| "none".to_owned(), |r| format!("{r:?}")),
        ),
        LayersEvent::Activate { row, on, .. } => format!("layers: activated {row:?} on {}", activate_on_words(on)),
        LayersEvent::ThumbClick { layer, part, .. } => format!("layers: thumbnail clicked on layer {} ({})", layer.0, part_words(*part)),
        LayersEvent::Rename { layer, text, .. } => format!("layers: rename committed on layer {} ({} characters)", layer.0, text.chars().count()),
        LayersEvent::Toggle(_) => "layers: an eye or lock cell".to_owned(),
        LayersEvent::ShowOnly(row) => format!("layers: show only {row:?}"),
        LayersEvent::UndoShowOnly(row) => format!("layers: undo show only {row:?}"),
        LayersEvent::LabelColor { rows, color, .. } => format!("layers: label colour changed on {} rows (set: {})", rows.len(), color.is_some()),
        LayersEvent::Open(_) => "layers: a group opened or closed".to_owned(),
        LayersEvent::FxOpen { layer, open, all, .. } => format!("layers: effects of layer {} asked to {} (all: {all})", layer.0, if *open { "open" } else { "close" }),
        LayersEvent::MaskLink { layer, part, linked, .. } => format!("layers: {} of layer {} mask link -> {linked}", part_words(*part), layer.0),
        LayersEvent::Properties(_) => "layers: a property edited in the panel".to_owned(),
        LayersEvent::Filter(_) => "layers: a Smart Filter edited".to_owned(),
        LayersEvent::Drop(_) => "layers: layers dropped into the tree".to_owned(),
        LayersEvent::Footer(_) => "layers: a footer button".to_owned(),
        LayersEvent::FooterDrop { rows, .. } => format!("layers: dropped on the footer, {} rows", rows.len()),
        LayersEvent::ClipLine { upper, release, .. } => format!("layers: clip line on layer {} (release: {release})", upper.0),
        // The command's own id — "layer.layerStyle.blendingOptions" — which is the app's word, never the person's.
        LayersEvent::Menu { command, .. } => format!("layers: a row menu command, {command}"),
        LayersEvent::CellClick { row, .. } => format!("layers: a cell clicked on {row:?}"),
        LayersEvent::Delete(rows) => format!("layers: delete asked for {} rows", rows.len()),
        LayersEvent::HostDrop { target, copy, .. } => format!("layers: a drop from outside onto layer {} (copy: {copy})", target.0),
        _ => "layers: another event".to_owned(),
    }
}

/// A selection change as the words for the log.
fn selection_words(change: &SelectionChange<LayerId>) -> String {
    match change {
        SelectionChange::Set(rows) => format!("set {} rows", rows.len()),
        SelectionChange::Toggle(id) => format!("toggle layer {}", id.0),
        SelectionChange::Clear => "clear".to_owned(),
        SelectionChange::Cells(_) => "a cell range".to_owned(),
        SelectionChange::CellSet(_) => "cells".to_owned(),
        _ => "another change".to_owned(),
    }
}

/// The layers a selection change names, for the log: ids, never names.
fn row_of(change: &SelectionChange<LayerId>) -> String {
    match change {
        SelectionChange::Set(rows) => format!("{:?}", rows.iter().map(|id| id.0).collect::<Vec<_>>()),
        SelectionChange::Toggle(id) => format!("layer {}", id.0),
        SelectionChange::Clear => "none".to_owned(),
        _ => "cells".to_owned(),
    }
}

/// Where on a row a double click landed.
fn activate_on_words(on: &ActivateOn) -> String {
    match on {
        ActivateOn::Row => "the row itself (its name or body, or Enter)".to_owned(),
        ActivateOn::Options => "a Smart Filter's Options button".to_owned(),
        ActivateOn::Thumbnail(part) => format!("the {} thumbnail", part_words(*part)),
        _ => "somewhere else on the row".to_owned(),
    }
}

/// Which thumbnail of a row.
fn part_words(part: LayerPart) -> &'static str {
    match part {
        LayerPart::Pixels => "pixels",
        LayerPart::LayerMask => "layer mask",
        LayerPart::VectorMask => "vector mask",
        LayerPart::FilterMask => "filter mask",
        LayerPart::FrameShape => "frame shape",
        LayerPart::FrameContent => "frame content",
        _ => "another",
    }
}

/// The panel's lock indicator reports only an unlock: the Background becomes a normal layer, any other layer loses
/// every lock.
fn unlock_action(doc: &photocraft_doc::Document, id: LayerId) -> Action {
    if doc.is_background(id) {
        ("layer.new.layerFromBackground".into(), json!({}))
    } else {
        ("layer.setProps".into(), json!({"layer": id.0, "locks": {"transparency": false, "pixels": false, "position": false, "artboard": false, "all": false}}))
    }
}

/// The commands a click or sweep down a column of the panel makes.
fn toggle_actions(doc: &photocraft_doc::Document, toggle: LayerToggle<LayerId>, actions: &mut Vec<Action>) {
    let layer = |id: &LayerId| doc.layer(*id);
    let filter_index = |id: &LayerId, row: usize| layers_tree::filter_index(doc, id, row);
    // One sweep down the eye column is one gesture, so its steps share a key and are one undo step.
    let coalesce = crate::history_keys::coalesce("layer-eye-sweep", &toggle.edit);
    let value = match toggle.edit {
        EditEvent::Set { after, .. } | EditEvent::Update { value: after, .. } | EditEvent::Commit { after, .. } => Some(after),
        EditEvent::Cancel { before: Some(Mixed::Same(v)), .. } => Some(v),
        _ => None,
    };
    let Some(on) = value else { return };
    for row in &toggle.rows {
        match (toggle.column, row) {
            (LayerColumn::Visibility, LayerRowKey::Layer(id)) => {
                if layer(id).is_some_and(|l| l.visible != on) {
                    let mut p = json!({"layer": id.0, "visible": on});
                    if let Some(key) = &coalesce {
                        p["coalesce"] = json!(key);
                    }
                    actions.push(("layer.setProps".into(), p));
                }
            }
            (LayerColumn::Visibility, LayerRowKey::Effects(id, index)) => {
                let mut p = json!({"layer": id.0, "visible": on});
                if let Some(i) = index {
                    p["index"] = json!(i);
                }
                actions.push(("layer.setEffectsVisible".into(), p));
            }
            (LayerColumn::Visibility, LayerRowKey::Filters(id, row)) => {
                let Some(LayerContent::Smart(sm)) = layer(id).map(|l| &l.content) else { continue };
                match row.and_then(|r| filter_index(id, r)) {
                    None if row.is_none() && sm.filters_enabled != on => actions.push(("layer.smartFilter.disableSmartFilters".into(), json!({"layer": id.0}))),
                    Some(i) if sm.smart_filters.get(i).is_some_and(|f| f.visible != on) => {
                        actions.push(("layer.smartFilter.setVisible".into(), json!({"layer": id.0, "index": i})))
                    }
                    _ => {}
                }
            }
            (LayerColumn::Lock, LayerRowKey::Layer(id)) if layer(id).is_some() => actions.push(unlock_action(doc, *id)),
            _ => {}
        }
    }
}

/// The commands a click on a layer's thumbnail makes.
fn thumb_click_actions(doc: &photocraft_doc::Document, id: LayerId, part: LayerPart, mods: Mods, actions: &mut Vec<Action>) {
    let Some(l) = doc.layer(id) else { return };
    let m = egui_mods(mods);
    if mods.cmd || mods.ctrl {
        // An artboard has no pixels of its own to load: Ctrl+click on its tile toggles it in the selected layers, as a
        // Ctrl+click on its name does (#20363). With Shift or Alt it keeps loading nothing (not measured).
        if part == LayerPart::Pixels && l.artboard().is_some() {
            if !mods.shift && !mods.alt {
                actions.push(("layer.select".into(), json!({"layer": id.0, "mode": "toggle"})));
            }
            return;
        }
        let params = match part {
            LayerPart::LayerMask | LayerPart::VectorMask => mask_kind(part).map(|k| crate::mask_thumbs_ui::load_params(l, k, mods)),
            LayerPart::FrameShape if l.frame.is_some() => Some(crate::mask_thumbs_ui::load_params(l, MaskKind::Vector, mods)),
            // A group's folder icon has no pixels of its own to load (#16785); its masks load above.
            LayerPart::Pixels | LayerPart::FrameShape if !doc.is_background(id) && !l.is_group() => {
                Some(json!({"channel": "transparency", "layer": id.0, "operation": craft::behavior::geometry::SelectionOperation::from_mods(mods).name()}))
            }
            _ => None,
        };
        if let Some(p) = params {
            actions.push(("select.loadSelection".into(), p));
        }
        return;
    }
    if part == LayerPart::FilterMask {
        actions.extend(crate::smart_ui::filter_mask_click(l, m));
        return;
    }
    if let Some(cmd) = mask_kind(part).and_then(|k| crate::mask_thumbs_ui::click_command(l, k, m)) {
        actions.push(cmd);
    } else if part == LayerPart::Pixels && m.alt && !m.shift {
        // Alt-click the layer thumbnail: fit the layer on screen, as Photoshop does.
        actions.push(("layer.select".into(), json!({"layer": id.0, "mode": "replace"})));
        actions.push(("view.fitLayersOnScreen".into(), Value::Null));
    }
}

fn add_frame_content_selection(frame: Option<&Layer>, selection: &[LayerId], actions: &mut Vec<Action>) {
    if let Some(frame) = frame.filter(|layer| layer.frame.is_some())
        && let Some(child) = frame.children().and_then(|children| children.first())
    {
        let mut selected = selection.to_vec();
        selected.extend([frame.id, child.id].into_iter().filter(|candidate| !selection.contains(candidate)));
        if selected.len() != selection.len() {
            selection_actions(SelectionChange::Set(selected), selection, actions);
        }
    }
}

fn map_event(app: &mut PhotocraftApp, ctx: &egui::Context, event: LayersEvent<LayerId>, actions: &mut Vec<Action>) {
    let Some(st) = app.session.active() else { return };
    let doc = st.doc.clone();
    let active = st.active_layer;
    let selection = st.selected_layers();
    let picked = crate::smart_ui::selected(&app.smart_filter_picks, &doc, active);
    let (targets, picked) = {
        let tree = PhotoLayers::new(app, st, &app.ui.layer_filter, false, picked);
        (tree.targets(), tree.selected_filter())
    };
    let layer = |id: &LayerId| doc.layer(*id);
    let filter_index = |id: &LayerId, row: usize| layers_tree::filter_index(&doc, id, row);
    match event {
        LayersEvent::Select(select) => {
            match &select.row {
                Some(LayerRowKey::Filters(id, row)) => {
                    let index = row.and_then(|r| filter_index(id, r));
                    crate::smart_ui::pick(&mut app.smart_filter_picks, doc.id, (id.0, index));
                }
                _ => crate::smart_ui::deselect(&mut app.smart_filter_picks, doc.id),
            }
            let single = match &select.change {
                SelectionChange::Set(ids) if ids.len() == 1 => ids.first().copied(),
                _ => None,
            };
            // On the phone the zone of the last tap decides what the next double tap does: a tap on a layer's picture
            // (`part` is the thumbnail it hit) keeps that row from renaming in place, so the second tap opens the text
            // or the smart object instead; a tap on the name leaves it renamable. The panel's own hit test says which
            // it was, so nothing here measures the row (§6.35). The decision is written to the log every time: a row
            // that would not edit on a double tap is answered by these lines, not by a guess.
            if crate::phone::active(app, ctx) {
                app.phone_thumb_tap = select.part.and(single);
                let zone = match (select.part, single) {
                    (Some(part), _) => part_words(part).to_owned(),
                    (None, Some(_)) => "the name band (no thumbnail)".to_owned(),
                    (None, None) => "nothing in particular (multi-row or a clear)".to_owned(),
                };
                let said = match app.phone_thumb_tap {
                    Some(id) => format!("ui: a tap on layer {} landed on {zone} — the row will not rename in place; the next double tap edits it", id.0),
                    None => format!("ui: a tap on {zone} — the row (re)opens renaming on a second tap"),
                };
                crate::diag_line(move || said);
            }
            if select.part == Some(LayerPart::FrameContent)
                && select.mods == Mods::default()
                && let Some(frame) = single.and_then(|id| layer(&id))
                && frame.frame.is_some()
                && frame.children().is_some_and(|children| !children.is_empty())
            {
                // The frame tool selects the child here. A queued row selection would target the frame again.
                target_on_click(app, frame, active == Some(frame.id), select.part, actions);
                return;
            }
            selection_actions(select.change, selection, actions);
            let Some(id) = single else { return };
            let Some(l) = layer(&id) else { return };
            target_on_click(app, l, active == Some(id), select.part, actions);
        }
        LayersEvent::Toggle(toggle) => toggle_actions(&doc, toggle, actions),
        LayersEvent::ShowOnly(row) | LayersEvent::UndoShowOnly(row) => {
            actions.push(("layer.showOnly".into(), json!({"layer": row.layer().0})));
        }
        LayersEvent::LabelColor { rows, color, .. } => {
            let color = layers_tree::doc_label(color).id();
            if rows.len() > 1 || (rows.len() == 1 && selection.len() > 1 && rows.iter().all(|r| selection.contains(r))) {
                actions.push(("layer.setLabelColor".into(), json!({"color": color})));
            } else if let Some(id) = rows.first() {
                actions.push(("layer.setLabelColor".into(), json!({"layer": id.0, "color": color})));
            }
        }
        LayersEvent::Open(change) => {
            actions.push(("layer.setExpanded".into(), json!({"layer": change.key.0, "expanded": change.open, "all": change.all})));
        }
        LayersEvent::FxOpen { layer, open, all, .. } => {
            actions.push(("layer.setEffectsExpanded".into(), json!({"layer": layer.0, "expanded": open, "all": all})));
        }
        LayersEvent::ThumbClick { layer: id, part: LayerPart::FrameContent, mods, .. } if (mods.cmd || mods.ctrl) && !mods.shift && !mods.alt => {
            add_frame_content_selection(layer(&id), selection, actions);
        }
        LayersEvent::Rename { layer, text, .. } => {
            actions.push(("layer.renameLayer".into(), json!({"layer": layer.0, "name": text})));
        }
        LayersEvent::Activate { row, on, .. } => activate(app, ctx, &doc, row, on, actions),
        // A vector mask has no mask view: Alt and Alt+Shift on its thumbnail click it plainly (#19600). With several
        // rows selected it keeps doing nothing.
        LayersEvent::ThumbClick { layer: id, part: LayerPart::VectorMask, mods, .. } if mods.alt && !(mods.cmd || mods.ctrl) => {
            if selection.len() <= 1 {
                map_event(app, ctx, LayersEvent::Select(LayerSelect::new(SelectionChange::Set(vec![id]), Some(LayerPart::VectorMask))), actions);
            }
        }
        LayersEvent::ThumbClick { layer: id, part, mods, .. } => thumb_click_actions(&doc, id, part, mods, actions),
        LayersEvent::MaskLink { layer: id, part, linked, .. } => {
            let prefix = if part == LayerPart::VectorMask { "layer.vectorMask" } else { "layer.layerMask" };
            actions.push((format!("{prefix}.linked"), json!({"layer": id.0, "linked": linked})));
        }
        LayersEvent::Properties(edit) => properties(app, &targets, edit, actions),
        LayersEvent::Drop(edit) => {
            let Some(drop) = landed(edit) else { return };
            app.reorder_preview = None;
            match drop {
                LayerDrop::Layers(mv) => {
                    if mv.position == LayerPosition::Into
                        && let Some(frame) = layer(&mv.target).filter(|l| l.frame.is_some())
                        && let [content] = mv.layers.as_slice()
                    {
                        // A pixel layer dropped onto a frame that has content leaves both as they were
                        // (#17321). The kinds not measured there (a smart object) replace it, as before.
                        let filled = frame.children().is_some_and(|c| !c.is_empty());
                        let pixels = layer(content).is_some_and(|l| matches!(l.content, LayerContent::Raster(_)));
                        if !(filled && pixels) {
                            let p = json!({"layer": mv.target.0, "content": content.0, "copy": mv.copy, "replace": filled});
                            actions.push(("layer.frame.setContent".into(), p));
                        }
                    } else {
                        actions.push(("layer.moveTo".into(), move_params(&mv)));
                    }
                }
                LayerDrop::SubRows(mv) if mv.group == SubRowGroup::SmartFilters => {
                    let (Some(from), Some(to)) = (filter_index(&mv.layer, mv.from), filter_index(&mv.layer, mv.to)) else { return };
                    crate::smart_ui::pick(&mut app.smart_filter_picks, doc.id, (mv.layer.0, Some(to)));
                    actions.push(("layer.smartFilter.move".into(), json!({"layer": mv.layer.0, "index": from, "to": to})));
                    if active != Some(mv.layer) {
                        actions.push(("layer.select".into(), json!({"layer": mv.layer.0})));
                    }
                }
                LayerDrop::Transfer(t) => {
                    for row in &t.rows {
                        match row {
                            LayerRowKey::Effects(from, effect) => {
                                let mut p = json!({"from": from.0, "to": t.to.0, "copy": t.copy});
                                if let Some(i) = effect {
                                    p["effect"] = json!(i);
                                }
                                actions.push(("layer.layerStyle.transferEffects".into(), p));
                            }
                            LayerRowKey::Filters(from, r) => {
                                let index = r.and_then(|r| filter_index(from, r));
                                actions.push(crate::smart_ui::drop_action(from.0, index, t.to, t.copy));
                            }
                            _ => {}
                        }
                    }
                }
                LayerDrop::Mask(mv) if mv.part == LayerPart::VectorMask => {
                    use crate::dialogs::replace_vector_mask_prompt as replace;
                    use photocraft_engine::vector_cmds::vector_mask_drop_target;

                    if let Some(target) = vector_mask_drop_target(&doc, mv.layer, mv.to) {
                        actions.extend(replace::action_or_prompt(app, mv.layer, mv.to, mv.copy, target));
                    }
                }
                LayerDrop::Mask(mv) if mv.part == LayerPart::LayerMask => {
                    use crate::dialogs::replace_layer_mask_prompt as replace;
                    let target = doc.layer(mv.to);
                    if target.is_some_and(replace::asks_before_replacing) {
                        // Asks "Replace Layer Mask?" first, unless "Don't show again" was ticked (#16787).
                        actions.extend(replace::ask(app, mv.layer, mv.to, mv.copy));
                    } else if target.is_some_and(|l| l.mask.is_none()) {
                        actions.push(replace::move_action(mv.layer, mv.to, mv.copy, false));
                    }
                }
                _ => {}
            }
        }
        LayersEvent::Footer(action) => footer(app, picked, action, actions),
        LayersEvent::FooterDrop { button, rows, .. } => {
            let layers: Vec<LayerId> = rows.iter().filter_map(|r| if let LayerRowKey::Layer(id) = r { Some(*id) } else { None }).collect();
            let layer_params = || if layers.len() == 1 && !selection.contains(&layers[0]) { json!({"layer": layers[0].0}) } else { json!({}) };
            match button {
                LayersFooterButton::Delete => {
                    if !layers.is_empty() {
                        actions.push(("layer.delete".into(), layer_params()));
                    }
                    for row in &rows {
                        match row {
                            LayerRowKey::Effects(id, effect) => {
                                let mut p = json!({"layer": id.0});
                                if let Some(i) = effect {
                                    p["effect"] = json!(i);
                                }
                                actions.push(("layer.layerStyle.clear".into(), p));
                            }
                            LayerRowKey::Filters(id, r) => actions.push(crate::smart_ui::trash_action((id.0, r.and_then(|r| filter_index(id, r))))),
                            LayerRowKey::Mask(id, part) => {
                                if let Some(kind) = mask_kind(*part) {
                                    actions.push(crate::mask_trash_prompt::drop_action(id.0, kind));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                LayersFooterButton::NewLayer if !layers.is_empty() => actions.push(("layer.duplicate".into(), layer_params())),
                LayersFooterButton::NewGroup if !layers.is_empty() => actions.push(("layer.groupLayers".into(), layer_params())),
                _ => {}
            }
        }
        LayersEvent::ClipLine { upper, release, .. } => {
            let line = crate::clip_line_ui::ClipLine { upper, release };
            actions.extend(line.commands(&doc, &format!("clip-line:{}", ctx.cumulative_pass_nr())));
        }
        LayersEvent::Menu { target, command, .. } => menu_pick(app, ctx, &target.row, &command, actions),
        _ => {}
    }
}

/// A click that selected `l` alone: the thumbnail it landed on becomes the target, as the old
/// thumbnail clicks did; a frame's click picks the frame tool target.
fn target_on_click(app: &mut PhotocraftApp, l: &Layer, was_active: bool, part: Option<LayerPart>, actions: &mut Vec<Action>) {
    if l.frame.is_some() {
        let target = match part {
            Some(LayerPart::FrameShape) => crate::frame_tool::Target::Frame,
            Some(LayerPart::FrameContent) => crate::frame_tool::Target::Content,
            Some(_) => crate::frame_tool::Target::Both,
            None if l.children().is_some_and(|c| !c.is_empty()) => crate::frame_tool::Target::Both,
            None => crate::frame_tool::Target::Frame,
        };
        crate::frame_tool::select(app, l.id, target);
        return;
    }
    match part {
        // A second click on the targeted vector mask un-targets it: the pixels take the target and
        // Paths drops the mask's path (#16783). The layer mask stays targeted instead.
        Some(LayerPart::VectorMask) if was_active && app.ui.vector_mask_target => {
            if app.ui.selected_path.as_deref() == Some("layer") {
                app.ui.selected_path = None;
            }
            actions.push(("ui.vectorMaskTarget".into(), json!(false)));
        }
        Some(LayerPart::VectorMask) => {
            app.ui.selected_path = Some("layer".into());
            actions.push(("ui.vectorMaskTarget".into(), json!(true)));
        }
        Some(LayerPart::LayerMask) => {
            // The mask thumbnail also switches Properties to the mask (#3369).
            app.ui.properties_layer = None;
            actions.push(("ui.maskTarget".into(), json!(true)));
        }
        Some(LayerPart::FilterMask) => actions.push(("ui.filterMaskTarget".into(), json!(l.id.0))),
        Some(_) => {
            // Clicking the layer thumbnail leaves mask view (#196).
            if let Some(v) = app.session.active().and_then(photocraft_engine::mask_view_cmds::current).filter(|v| v.layer == l.id) {
                let mask = if v.filter { "filter" } else { "layer" };
                actions.push((photocraft_engine::mask_view_cmds::ID.into(), json!({"layer": l.id.0, "mode": "off", "mask": mask})));
            }
            actions.push(("ui.maskTarget".into(), json!(false)));
        }
        // Selecting an adjustment or fill row targets its mask; another row starts on its pixels.
        None if matches!(l.content, LayerContent::Adjustment(_) | LayerContent::Fill(_)) && l.mask.is_some() => {
            actions.push(("ui.maskTarget".into(), json!(true)))
        }
        None if !was_active => actions.push(("ui.maskTarget".into(), json!(false))),
        None => {}
    }
}

/// Withdraws a rename the Layers rows started. The list's own id is the panel's scope's (`"layers-rows"` with the
/// document it shows), so the app can ask it to drop a rename without knowing where the field is. The withdrawal is
/// written to the log: it is how a double tap that meant "open the layer" and not "rename it" is told apart in one.
fn cancel_row_rename(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let list = ctx.data(|d| d.get_temp::<egui::Id>(super::layers::list_id()));
    if let Some(list) = list {
        let said = format!("ui: a rename is withdrawn for layer {} (a double tap asked for the layer itself)", app.layers_rename.map_or_else(|| "an open row's".to_owned(), |id| id.0.to_string()));
        crate::diag_line(move || said);
        craft::ui::contract::cancel_rename::<LayerRowKey<LayerId>>(ctx, list);
    } else {
        crate::diag_line(|| "ui: a rename withdrawal found no rows list to speak to".to_string());
    }
    app.layers_rename = None;
}

/// A double click or Enter that isn't a rename.
fn activate(
    app: &mut PhotocraftApp,
    ctx: &egui::Context,
    doc: &photocraft_doc::Document,
    row: LayerRowKey<LayerId>,
    on: ActivateOn,
    actions: &mut Vec<Action>,
) {
    let active = app.session.active().and_then(|st| st.active_layer);
    match row {
        LayerRowKey::Layer(id) => {
            let Some(l) = doc.layer(id) else { return };
            if doc.is_background(id) {
                // A plain double-click asks with the New Layer dialog, as the menu entry does (null params); ⌥ converts
                // at once with the defaults (#14819). The event carries no modifiers, so they are read here.
                let at_once = ctx.input(|i| i.modifiers.alt);
                actions.push(("layer.new.layerFromBackground".into(), if at_once { json!({}) } else { Value::Null }));
                return;
            }
            let phone = crate::phone::active(app, ctx);
            // Whether this row's rename field is open right now, as the app knows it: `app.layers_rename` holds the row
            // whose rename the *app* asked for (the row menu's Rename, the rename shortcut), and only the one it asked
            // for. The panel-opened rename (a second tap on the name) never reaches the app, which is fine: the panel
            // takes that double click over the row and no `Activate` is reported for it. A focused text field is no
            // sign of a rename at all — the canvas text editor, the options bar and every other field hold the focus on
            // their own, and treating any of them as a rename swallowed every second tap aimed at editing the layer
            // ("double tapping a layer does nothing"). The test is the state, not the geometry, so it cannot disagree
            // with what is on the screen (`phone_layout_tests`: "a double tap on a layer's name opens its rename
            // field").
            let renaming = app.layers_rename == Some(id);
            if phone {
                let said = format!(
                    "ui: a second tap on layer {} ({}) on {} — rename open for this layer: {renaming} (tap kept for the rename: {renaming})",
                    id.0,
                    l.content.kind_name(),
                    activate_on_words(&on)
                );
                crate::diag_line(move || said);
            }
            let command = match on {
                ActivateOn::Thumbnail(LayerPart::LayerMask | LayerPart::VectorMask) => {
                    let kind = if on == ActivateOn::Thumbnail(LayerPart::VectorMask) { MaskKind::Vector } else { MaskKind::Pixel };
                    // A plain double click's first click has already targeted the vector mask, or un-targeted the
                    // targeted one, which this leaves as it is (#16783).
                    if kind == MaskKind::Pixel || !ctx.input(|i| i.modifiers.is_none()) {
                        actions.push((if kind == MaskKind::Vector { "ui.vectorMaskTarget" } else { "ui.maskTarget" }.into(), json!(true)));
                    }
                    match crate::mask_thumbs_ui::double_click_command(app, kind) {
                        Some((cmd, val)) => actions.push((cmd.into(), val)),
                        None => actions.push(("ui.properties".into(), json!(true))),
                    }
                    return;
                }
                ActivateOn::Thumbnail(LayerPart::FrameContent) => {
                    if let Some(child) = l.children().and_then(|c| c.first()).filter(|c| matches!(c.content, LayerContent::Smart(_))) {
                        actions.push(("layer.smartObjects.editContents".into(), json!({"layer": child.id.0})));
                    }
                    return;
                }
                ActivateOn::Thumbnail(LayerPart::Pixels) if l.frame.is_none() => match &l.content {
                    LayerContent::Adjustment(_) | LayerContent::Fill(_) | LayerContent::Shape(_) => "layer.layerContentOptions",
                    LayerContent::Smart(_) => "layer.smartObjects.editContents",
                    LayerContent::Text(_) => "type.editText",
                    _ => "layer.layerStyle.blendingOptions",
                },
                // Anywhere else on the row — the name's band, which is most of its width, or the empty part of
                // it. On the desktop that is Layer Style, unchanged. **On the phone it opens the layer for editing**,
                // for a Text layer and a smart object: a finger cannot aim at the picture alone, and until this was
                // changed a second tap on the name's band did nothing at all — which is what "double tapping a layer
                // does not go to editing, I have to tap again and again" was. The one second tap left to the name
                // is the one that opened the rename field, and the field itself is the test of that (above). Layer
                // Style for those two stays in the row's menu and in the drawer's footer.
                _ if phone && matches!(l.content, LayerContent::Text(_) | LayerContent::Smart(_)) => {
                    let kind = l.content.kind_name();
                    if renaming {
                        let said = format!(
                            "ui: a second tap on layer {} ({kind}) on {} is left alone on the phone: the rename field is open, so it is a rename",
                            id.0,
                            activate_on_words(&on)
                        );
                        crate::diag_line(move || said);
                        return;
                    }
                    let said = format!(
                        "ui: a second tap on layer {} ({kind}) on {} opens it for editing (phone layout in use, no rename field open)",
                        id.0,
                        activate_on_words(&on)
                    );
                    crate::diag_line(move || said);
                    match &l.content {
                        LayerContent::Smart(_) => "layer.smartObjects.editContents",
                        _ => "type.editText",
                    }
                }
                _ => "layer.layerStyle.blendingOptions",
            };
            if !(phone && matches!(command, "type.editText" | "layer.smartObjects.editContents")) {
                // What the fallthrough will run, and why: the kind is what decides it. A second tap that opens Layer
                // Style for a layer the user believed was a smart object is indistinguishable from a dead button
                // without this line.
                let kind = l.content.kind_name();
                let framed = if l.frame.is_some() { ", in a frame" } else { "" };
                let said = format!(
                    "ui: a double tap on layer {} ({kind}{framed}) on {} runs {command}",
                    id.0,
                    activate_on_words(&on)
                );
                crate::diag_line(move || said);
            }
            // A double tap on the layer itself — its picture — edits it, once, with no rename field in the way: the
            // row was kept from renaming by the first tap on it (`phone_thumb_tap`), and any rename that started
            // anyway is withdrawn here. The layer is selected first, so the command has its target, and the drawer
            // closes, as both open on the picture it covers (§6.33, §6.35).
            if phone && matches!(command, "type.editText" | "layer.smartObjects.editContents") {
                app.phone_thumb_tap = None;
                cancel_row_rename(app, ctx);
                app.ui.phone.sheet = crate::phone::Sheet::Closed;
                if active != Some(id) && app.run("layer.select", json!({"layer": id.0})).is_err() {
                    return;
                }
                let params = if command == "type.editText" { json!({}) } else { json!({"layer": id.0}) };
                let kind = l.content.kind_name();
                crate::diag_line(move || format!("ui: a double tap on a {kind} layer's picture runs {command}"));
                if let Err(e) = crate::menus::invoke(app, ctx, command, params) {
                    app.ui.status = e;
                    app.ui.status_error = true;
                }
                return;
            }
            if crate::menus::is_enabled(app, command) {
                // Null params: run like the menu item, dialog included.
                actions.push((command.into(), Value::Null));
            }
        }
        LayerRowKey::Effects(id, index) => {
            let kind = index
                .and_then(|i| doc.layer(id)?.effects.items.get(i).map(|e| e.label()))
                .and_then(|label| crate::layer_style::KINDS.iter().find(|k| k.1 == label).map(|k| k.0));
            // **On the phone a second tap on an `fx` sub-row does not open Layer Style.** The sub-row sits inside
            // the layer's own row, so as far as a finger is concerned it *is* the layer: a second tap there on a
            // Text layer or a smart object opens that layer for editing. This is the "double tapping a smart object
            // opens Layer Style instead of letting me edit the text" that was reported. The desktop is unchanged,
            // and Layer Style for those two stays in the row's menu and the drawer's footer.
            // The same app-side test as the row's: a second tap on the sub-row while *this layer's* rename is open is
            // the rename's business, not an edit. A focused text field anywhere else (the canvas editor, a search box)
            // no longer keeps the tap from opening the layer.
            let fx_renaming = app.layers_rename == Some(id);
            let fx_opens = match doc.layer(id).map(|l| &l.content) {
                Some(LayerContent::Text(_)) => Some("type.editText"),
                Some(LayerContent::Smart(_)) => Some("layer.smartObjects.editContents"),
                _ => None,
            };
            if crate::phone::active(app, ctx) && fx_opens.is_some() {
                // The phone never falls through to Layer Style for a Text layer or a smart object: the sub-row is the
                // layer's own row as far as a finger is concerned. A second tap while this layer's rename is open is
                // the rename's business and is swallowed, with a line saying so.
                if fx_renaming {
                    let said = format!(
                        "ui: a second tap on an fx sub-row (index {index:?}) of layer {} on the phone is swallowed: this layer's rename is open",
                        id.0
                    );
                    crate::diag_line(move || said);
                    return;
                }
                let command = fx_opens.unwrap_or("type.editText");
                let kind_name = doc.layer(id).map_or("a layer", |l| l.content.kind_name());
                let said = format!(
                    "ui: a second tap on an fx sub-row (index {index:?}) of layer {} ({kind_name}) on the phone runs {command} — the layer opens, not Layer Style",
                    id.0
                );
                crate::diag_line(move || said);
                app.phone_thumb_tap = None;
                cancel_row_rename(app, ctx);
                app.ui.phone.sheet = crate::phone::Sheet::Closed;
                if active != Some(id) && app.run("layer.select", json!({"layer": id.0})).is_err() {
                    return;
                }
                let params = if command == "type.editText" { json!({}) } else { json!({"layer": id.0}) };
                if let Err(e) = crate::menus::invoke(app, ctx, command, params) {
                    app.ui.status = e;
                    app.ui.status_error = true;
                }
                return;
            }
            let said = format!("ui: a double click on an fx sub-row (index {index:?}) of layer {} opens Layer Style", id.0);
            crate::diag_line(move || said);
            if active != Some(id) && app.run("layer.select", json!({"layer": id.0})).is_err() {
                return;
            }
            crate::layer_style::open_for_layer(app, id, kind);
        }
        LayerRowKey::Filters(id, Some(row)) => {
            let Some(LayerContent::Smart(sm)) = doc.layer(id).map(|l| &l.content) else { return };
            let Some(index) = sm.smart_filters.len().checked_sub(1).and_then(|last| last.checked_sub(row)) else { return };
            if active != Some(id) && app.run("layer.select", json!({"layer": id.0})).is_err() {
                return;
            }
            if on == ActivateOn::Options {
                if let Err(e) = crate::smart_filter_dialog::open(app, id, index) {
                    crate::notices::error(app, e);
                }
            } else {
                crate::smart_ui::open_editor(app, ctx, id.0, sm, index);
            }
        }
        _ => {}
    }
}

fn properties(app: &mut PhotocraftApp, targets: &[LayerId], edit: LayerPropertyEdit, actions: &mut Vec<Action>) {
    if targets.is_empty() {
        return;
    }
    let p = targets_param(targets);
    let is_opacity = matches!(edit, LayerPropertyEdit::Opacity(_));
    match edit {
        LayerPropertyEdit::Blend(e) => match e {
            EditEvent::Update { value, .. } => crate::blend_preview::hover(app, targets, layers_tree::blend_of(&value)),
            EditEvent::Set { after, .. } | EditEvent::Commit { after, .. } => {
                crate::blend_preview::hover(app, targets, None);
                if let Some(m) = layers_tree::blend_of(&after) {
                    let mut p = p;
                    p["blend"] = json!(m.label());
                    actions.push(("layer.setProps".into(), p));
                }
            }
            EditEvent::Cancel { .. } => crate::blend_preview::hover(app, targets, None),
            _ => {}
        },
        LayerPropertyEdit::Opacity(e) | LayerPropertyEdit::Fill(e) => {
            let key = if is_opacity { "opacity" } else { "fill" };
            // A scrub or slider drag is one undo step: its gesture coalesces its steps.
            let coalesce = crate::history_keys::coalesce(&format!("layer-{key}-slider"), &e);
            let value = match e {
                EditEvent::Update { value, .. } => Some(value),
                EditEvent::Commit { after, .. } | EditEvent::Set { after, .. } => Some(after),
                EditEvent::Cancel { before: Some(Mixed::Same(v)), .. } => Some(v),
                _ => None,
            };
            if let Some(value) = value {
                actions.push(super::options_bar::pct_action(&p, key, value as f32, coalesce));
            }
        }
        LayerPropertyEdit::Lock { kind, on, .. } => {
            let key = match kind {
                LockKind::Transparency => "transparency",
                LockKind::Pixels => "pixels",
                LockKind::Position => "position",
                LockKind::Artboard => "artboard",
                _ => "all",
            };
            let mut p = p;
            p["locks"] = json!({ key: on });
            actions.push(("layer.setProps".into(), p));
            // Locking an artboard from the panel makes the Artboard tool current, as in the reference application
            // (#18158). A lock set by a command or an action step keeps the tool.
            let board = app.session.active().is_some_and(|st| targets.iter().any(|id| st.doc.layer(*id).is_some_and(|l| l.artboard().is_some())));
            if on && board {
                crate::tool_memory::select(app, crate::state::Tool::Artboard);
            }
        }
        _ => {}
    }
}

/// A pick in the footer.
fn footer(app: &mut PhotocraftApp, picked: Option<crate::smart_ui::FilterDrag>, action: LayersFooterAction, actions: &mut Vec<Action>) {
    let Some(st) = app.session.active() else { return };
    let doc = st.doc.clone();
    let active = st.active_layer.and_then(|id| doc.layer(id));
    match action {
        LayersFooterAction::Link => actions.push(("layer.linkLayers".into(), json!({}))),
        LayersFooterAction::NewLayer { ask, below, .. } => {
            let params = if ask {
                json!({(photocraft_engine::new_layer::FOOTER_ORIGIN): true})
            } else if below {
                json!({"position": "below"})
            } else {
                json!({})
            };
            actions.push(("layer.new.layer".into(), params));
        }
        LayersFooterAction::NewGroup { from_selection, ask, below, .. } => {
            let groups = from_selection && active.is_some();
            if ask {
                // Null params go through the menu path, which opens the dialog. Like Photoshop,
                // ⌥-click asks for New Group from Layers also with one non-Background layer
                // active, and OK puts that layer in the group (#14717). An artboard can't go into
                // a group, so a lone artboard keeps New Group.
                let one = active.is_some_and(|l| !doc.is_background(l.id) && l.artboard().is_none());
                let cmd = if groups || one { crate::new_group_ui::FROM_LAYERS } else { crate::new_group_ui::NEW_GROUP };
                actions.push((cmd.into(), Value::Null));
            } else if below {
                actions.push(("layer.new.group".into(), json!({"position": "below"})));
            } else {
                actions.push((if groups { "layer.groupLayers" } else { "layer.new.group" }.into(), json!({})));
            }
        }
        LayersFooterAction::Delete { confirm, .. } => {
            // A selected Smart Filter row is what Delete removes, as in Photoshop (#4751).
            if let Some(picked) = picked {
                actions.push(crate::smart_ui::trash_action(picked));
                crate::smart_ui::deselect(&mut app.smart_filter_picks, doc.id);
                return;
            }
            let delete = if app.ui.vector_mask_target && active.is_some_and(|l| l.vector_mask.is_some()) {
                "layer.vectorMask.delete"
            } else if app.ui.mask_target && active.is_some_and(|l| l.mask.is_some()) {
                "layer.layerMask.delete"
            } else {
                "layer.delete"
            };
            let params = if confirm && delete == "layer.delete" { json!({"__trash": true}) } else { json!({}) };
            actions.push((delete.into(), params));
        }
        LayersFooterAction::AddMask { invert, .. } => {
            let Some(cmd) = crate::layer_menu_ui::mask_button_command(active, doc.selection.is_some(), invert) else { return };
            // A path selected in the Paths panel becomes the vector mask, as in Photoshop (#4728).
            match crate::vector_ui::selected_document_path(app).filter(|_| cmd.starts_with("layer.vectorMask.")) {
                Some(name) => actions.push(("layer.vectorMask.currentPath".into(), json!({"name": name, "hide": invert}))),
                None => actions.push((cmd.into(), json!({}))),
            }
        }
        LayersFooterAction::Adjustment(id) => actions.push((id, json!({}))),
        LayersFooterAction::Style(kind) => {
            crate::layer_style::open(app, (!kind.is_empty()).then_some(kind.as_str()));
        }
        _ => {}
    }
}

/// A pick in a row menu.
fn menu_pick(app: &mut PhotocraftApp, ctx: &egui::Context, row: &Option<LayerRowKey<LayerId>>, command: &str, actions: &mut Vec<Action>) {
    let layer = row.as_ref().map(|r| *r.layer());
    if command == layers_tree::RENAME {
        if let Some(id) = layer {
            crate::diag_line(move || format!("ui: the row menu asks for the rename field of layer {}", id.0));
            app.layers_rename = Some(id);
        } else {
            crate::diag_line(|| "ui: the row menu asked to rename, with no row to rename".to_string());
        }
        return;
    }
    if let Some(size) = command.strip_prefix(layers_tree::THUMB_SIZE) {
        if let Some(size) = crate::layers_panel_ui::size_of_key(size) {
            app.ui.layers_settings.options.thumbnail_size = size;
            crate::layers_panel_ui::persist_options(app);
        }
        return;
    }
    if let Some(to_layer) = command.strip_prefix(layers_tree::CLIP_THUMBS) {
        let to_layer = to_layer == "true";
        if app.session.prefs().interface.clip_thumbnails_to_layer_bounds != to_layer {
            actions.push(("prefs.set".into(), json!({"path": "interface.clipThumbnailsToLayerBounds", "value": to_layer})));
        }
        return;
    }
    let Some(id) = layer else { return };
    // A vector mask thumbnail's entry acts on the clicked layer; the toggle says its direction so the
    // history step is named Enable or Disable Vector Mask (#16781).
    if let Some(command) = command.strip_prefix(layers_tree::VECTOR_MASK) {
        let mut params = json!({"layer": id.0});
        if command == "layer.vectorMask.enabled" {
            let Some(enabled) = app.session.active().and_then(|st| st.doc.layer(id)).and_then(|l| l.vector_mask.as_ref()).map(|m| m.enabled) else { return };
            params["enabled"] = json!(!enabled);
        }
        actions.push((command.to_string(), params));
        return;
    }
    if let Some(kind) = command.strip_prefix(layers_tree::REPLACE_ADJUSTMENT) {
        actions.push(("layer.replaceAdjustment".into(), json!({"layer": id.0, "kind": kind})));
    } else if command == layers_tree::SELECT_PIXELS {
        actions.push(("select.loadSelection".into(), layers_tree::select_pixels(id)));
    } else if let Some(operation) = command.strip_prefix(layers_tree::LOAD_PIXELS) {
        actions.push(("select.loadSelection".into(), json!({"channel": "transparency", "layer": id.0, "operation": operation})));
    } else if let Some(operation) = command.strip_prefix(layers_tree::LOAD_MASK) {
        actions.push(("select.loadSelection".into(), json!({"channel": "mask", "layer": id.0, "operation": operation})));
    } else if command == layers_tree::MASK_REFINE {
        actions.push(("ui.maskTarget".into(), json!(true)));
        actions.push(("select.selectAndMask".into(), Value::Null));
    } else if command == layers_tree::MASK_OPTIONS {
        actions.push(("ui.maskTarget".into(), json!(true)));
        actions.push(("channel.options".into(), Value::Null));
    } else if command == layers_tree::MASK_ENHANCE {
        actions.push(("ui.maskTarget".into(), json!(true)));
        actions.push(("select.selectAndMask".into(), Value::Null));
    } else {
        let _ = ctx;
        actions.push((command.to_string(), Value::Null));
    }
}

/// The commands that make `change` the layer selection, `selected` being the layers selected now.
pub(crate) fn selection_actions(change: SelectionChange<LayerId>, selected: &[LayerId], actions: &mut Vec<Action>) {
    match change {
        SelectionChange::Set(ids) if ids.is_empty() => actions.push(("select.deselectLayers".into(), json!({}))),
        SelectionChange::Set(ids) if ids.len() == 1 => {
            if let Some(id) = ids.first() {
                actions.push(("layer.select".into(), json!({"layer": id.0, "mode": "replace"})));
            }
        }
        SelectionChange::Set(ids) => actions.push(("layer.select".into(), json!({"layers": ids.iter().map(|id| id.0).collect::<Vec<_>>()}))),
        SelectionChange::Toggle(id) => actions.push(("layer.select".into(), json!({"layer": id.0, "mode": "toggle"}))),
        SelectionChange::Clear if !selected.is_empty() => {
            actions.push(("select.deselectLayers".into(), json!({})));
        }
        _ => {}
    }
}

/// The layer ids a `layer.select` payload names: the single `layer`, or every id of the `layers`
/// list a multi-row selection carries.
fn select_param_ids(p: &Value) -> Vec<u64> {
    match p.get("layer").and_then(Value::as_u64) {
        Some(id) => vec![id],
        None => p.get("layers").and_then(Value::as_array).map(|ids| ids.iter().filter_map(Value::as_u64).collect()).unwrap_or_default(),
    }
}

/// Runs the actions in order: a type session commits before a select, the mask targets switch,
/// `Value::Null` params (and the fill layers that open a dialog) run as the menu item does.
pub(crate) fn run_actions(app: &mut PhotocraftApp, ctx: &egui::Context, actions: Vec<Action>) {
    for (id, p) in actions {
        // A row click commits even when it selects the layer already being edited (#5584); a
        // multi-row selection that leaves the edited layer out is a layer switch (#6483).
        if id == "layer.select" && app.ui.text_edit.is_some() {
            crate::type_tool::commit_before_selecting(app, &select_param_ids(&p));
        }
        if id == "ui.maskTarget" {
            app.end_filter_mask_view();
            app.ui.mask_target = p.as_bool().unwrap_or(false);
            app.ui.vector_mask_target = false;
            app.ui.filter_mask_target = None;
            if app.ui.mask_target {
                app.target_mask_over_colour_rows();
            }
            app.sync_mask_targets();
            continue;
        }
        if id == "ui.vectorMaskTarget" {
            app.end_filter_mask_view();
            app.ui.vector_mask_target = p.as_bool().unwrap_or(false);
            app.ui.mask_target = false;
            app.ui.filter_mask_target = None;
            app.sync_mask_targets();
            continue;
        }
        if id == "ui.filterMaskTarget" {
            app.select_filter_mask_target(p.as_u64());
            continue;
        }
        // Double-clicking a mask thumbnail opens its settings: show Properties.
        if id == "ui.properties" {
            if let Err(e) = crate::panel_docking::show_panel(app, "properties", Some(true)) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            continue;
        }
        // A command the runtime carries out (Fit Layer(s) on Screen after an Alt-click) fires there; the canvas runs it.
        if crate::shortcut_dispatch::fire_bridged(ctx, &id).is_some() {
            continue;
        }
        if p.is_null()
            || (id == crate::new_layer_ui::COMMAND && crate::new_layer_ui::from_footer_request(&p))
            || id == "layer.newFillLayer.solidColor"
            || id == photocraft_engine::pattern_fill_cmds::CREATE
        {
            let params = if p.is_null() { json!({}) } else { p };
            if let Err(e) = crate::menus::invoke(app, ctx, &id, params) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            continue;
        }
        if id == "prefs.set" {
            if let Err(e) = app.run(&id, p) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            continue;
        }
        let _ = app.run(&id, p);
    }
}

#[cfg(test)]
#[path = "layers_vector_mask_click_tests.rs"]
mod layers_vector_mask_click_tests;

#[cfg(test)]
#[path = "vector_mask_alt_click_tests.rs"]
mod vector_mask_alt_click_tests;

#[cfg(test)]
#[path = "layers_mask_menu_tests.rs"]
mod layers_mask_menu_tests;

#[cfg(test)]
#[path = "../layers_frame_content_click_tests.rs"]
mod layers_frame_content_click_tests;

#[cfg(test)]
#[path = "layers_lock_board_tool_tests.rs"]
mod layers_lock_board_tool_tests;
