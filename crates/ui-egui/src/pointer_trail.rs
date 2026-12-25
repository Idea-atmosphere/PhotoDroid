//! Where the phone's pointer was for each history step a press of it made, so that the phone's Undo takes the pointer
//! back to where that change began, and Redo to where it ended (§6.29). The points are the document's, so that a pan or a
//! zoom in between does not move them off the picture's spot.

use std::collections::{BTreeMap, HashMap};

use craft::behavior::kurbo::Point;
use photocraft_doc::DocId;

/// The steps kept for one document: more than any history holds by default.
const KEPT: usize = 200;

#[derive(Debug, Default)]
struct Steps {
    /// The newest history row seen: a row id above it is a new step, one at or below it an undo or a redo.
    newest: u64,
    /// By history row id: where the pointer was before the step, and after it.
    at: BTreeMap<u64, (Point, Point)>,
}

#[derive(Debug, Default)]
pub(crate) struct Trail {
    /// Where the pointer's button last went down, until a step is made of it.
    pressed: Option<Point>,
    documents: HashMap<DocId, Steps>,
}

impl Trail {
    pub(crate) fn press(&mut self, at: Point) {
        self.pressed = Some(at);
    }

    /// The press made no step that can still come (a sheet or a dialog took over, or the pointer went off).
    pub(crate) fn drop_press(&mut self) {
        self.pressed = None;
    }

    /// The document `doc` is at history row `row`, with the pointer at `pointer`: called every frame. A new row after a
    /// press is that press's step.
    pub(crate) fn observe(&mut self, doc: DocId, row: u64, pointer: Point) {
        let Some(steps) = self.documents.get_mut(&doc) else {
            // What the document already holds when first seen was not made here.
            self.documents.insert(doc, Steps { newest: row, at: BTreeMap::new() });
            return;
        };
        if row <= steps.newest {
            return;
        }
        steps.newest = row;
        if let Some(before) = self.pressed.take() {
            steps.at.insert(row, (before, pointer));
            while steps.at.len() > KEPT {
                steps.at.pop_first();
            }
        }
    }

    /// Where the pointer was before and after the step that made history row `row` of `doc`.
    pub(crate) fn step(&self, doc: DocId, row: u64) -> Option<(Point, Point)> {
        self.documents.get(&doc)?.at.get(&row).copied()
    }
}
