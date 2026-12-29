//! Everything that makes up a scene: what is saved, undone and, through the
//! settings in `command.rs`, set by name.

use crate::camera::Camera;
use crate::scene::Part;
use crate::slicebox::Preset;
use crate::style::Style;
use crate::vectors::{self, Shown, Vectors};

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// The function, always one that can be parsed.
    pub f: String,
    /// The components of the vector field, likewise.
    pub field: [String; 3],
    /// Never empty in the app.
    pub parts: Vec<Part>,
    /// The shape that has the handles, as its place in `parts`.
    pub selected: usize,
    /// Whether its handles are drawn, and can be dragged.
    pub handles: bool,
    pub style: Style,
    pub vectors: Vectors,
    pub camera: Camera,
    pub t: f64,
    pub playing: bool,
    /// The value at the end of the palette.
    pub range: f64,
    /// Measure the range when what is shown changes, or leave it alone.
    pub auto_range: bool,
}

impl Default for Document {
    fn default() -> Self {
        Document {
            f: crate::field::EXAMPLES[0].1.into(),
            field: vectors::EXAMPLES[0].1.map(String::from),
            parts: vec![Part::new(Preset::Block.slice_box())],
            selected: 0,
            handles: true,
            style: Style::RIVER,
            vectors: Vectors::default(),
            camera: Camera::default(),
            t: 0.0,
            playing: false,
            range: 1.0,
            auto_range: true,
        }
    }
}

impl Document {
    /// Whether the surface shows f. It does without a vector field.
    pub fn shows_function(&self) -> bool {
        !self.vectors.on || self.vectors.shown == Shown::Function
    }

    /// Switches f and the vector field. Without either there would be nothing
    /// to see, so then the one that was off comes on.
    pub fn show_only(&mut self, function: bool, field: bool) {
        let v = &mut self.vectors;
        if function && matches!(v.shown, Shown::Strength | Shown::Divergence | Shown::Curl) {
            // Another quantity has another range.
            self.auto_range = true;
        }
        let was_field = v.on;
        v.on = field || (!function && !was_field);
        if function || !v.on {
            v.shown = Shown::Function;
        } else if v.shown == Shown::Function {
            v.shown = Shown::Nothing;
        }
    }

    /// Takes over what undo leaves alone: where you look from, the clock and
    /// the selection.
    fn keep_view(&mut self, of: &Document) {
        self.camera = of.camera;
        self.t = of.t;
        self.playing = of.playing;
        self.selected = of.selected.min(self.parts.len().saturating_sub(1));
    }
}

/// The steps back and forward.
pub struct History {
    past: Vec<Document>,
    now: Document,
    future: Vec<Document>,
}

impl History {
    const MOST: usize = 200;

    pub fn new(now: Document) -> Self {
        History {
            past: Vec::new(),
            now,
            future: Vec::new(),
        }
    }

    /// Makes a step of what has changed since the last one, if anything has.
    /// Call it when a change is complete, such as at the end of a drag.
    /// Gives what it was before, if so.
    pub fn settle(&mut self, doc: &Document) -> Option<&Document> {
        let mut last = self.now.clone();
        last.keep_view(doc);
        let changed = last != *doc;
        if changed {
            self.past
                .push(std::mem::replace(&mut self.now, doc.clone()));
            if self.past.len() > Self::MOST {
                self.past.remove(0);
            }
            self.future.clear();
        }
        self.past.last().filter(|_| changed)
    }

    pub fn undo(&mut self, doc: &mut Document) -> bool {
        self.settle(doc);
        let Some(before) = self.past.pop() else {
            return false;
        };
        self.future.push(std::mem::replace(&mut self.now, before));
        self.show(doc);
        true
    }

    pub fn redo(&mut self, doc: &mut Document) -> bool {
        self.settle(doc);
        let Some(after) = self.future.pop() else {
            return false;
        };
        self.past.push(std::mem::replace(&mut self.now, after));
        self.show(doc);
        true
    }

    fn show(&self, doc: &mut Document) {
        let mut new = self.now.clone();
        new.keep_view(doc);
        *doc = new;
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward() {
        let mut doc = Document::default();
        let mut h = History::new(doc.clone());
        assert!(!h.undo(&mut doc));
        for text in ["x", "y"] {
            doc.f = text.into();
            h.settle(&doc);
            h.settle(&doc);
        }
        // Looking around is not a step.
        doc.camera.yaw = 2.0;
        doc.t = 3.0;
        h.settle(&doc);
        assert!(h.undo(&mut doc));
        assert_eq!((doc.f.as_str(), doc.camera.yaw, doc.t), ("x", 2.0, 3.0));
        assert!(h.undo(&mut doc) && !h.undo(&mut doc));
        assert_eq!(doc.f, Document::default().f);
        assert!(h.redo(&mut doc) && h.redo(&mut doc) && !h.redo(&mut doc));
        assert_eq!(doc.f, "y");
        // A new change ends the way forward, also before it has settled.
        h.undo(&mut doc);
        doc.f = "z".into();
        assert!(!h.redo(&mut doc));
        assert!(h.undo(&mut doc));
        assert_eq!(doc.f, "x");
    }

    #[test]
    fn the_selection_stays_in_the_list() {
        let mut doc = Document::default();
        let mut h = History::new(doc.clone());
        doc.parts.push(doc.parts[0]);
        doc.selected = 1;
        h.undo(&mut doc);
        assert_eq!((doc.parts.len(), doc.selected), (1, 0));
    }
}
