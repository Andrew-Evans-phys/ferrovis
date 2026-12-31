//! What a document's texts mean: the functions to draw, and their ranges. The
//! window and exports both use it.

use crate::block::View;
use crate::document::Document;
use crate::expr::Expr;
use crate::field::Scale;
use crate::slicebox::REACH;
use crate::vectors::{Content, Shown, Source, Vectors};

pub struct Values {
    pub content: Content,
    /// What of the document they and the ranges were made from.
    made_from: Option<MadeFrom>,
    /// Counts the changes of the functions.
    edit: u64,
    /// The range that was measured, if it was.
    range: Option<f64>,
    /// The range of the vector field's strength.
    pub strength: Scale,
    /// What is shown but 0 everywhere, so that you don't wonder.
    pub zero: Option<&'static str>,
}

/// The functions, and what decides which range to measure.
#[derive(PartialEq)]
struct MadeFrom {
    text: [String; 4],
    shown: (bool, Source, Shown),
    auto: bool,
}

impl Values {
    /// Call [`Values::refresh`] before drawing with it.
    pub fn new(doc: &Document) -> Values {
        let parse = |text: &String| Expr::parse(text).expect("a document's functions parse");
        Values {
            content: Content {
                function: parse(&doc.f),
                typed: doc.field.each_ref().map(parse),
            },
            made_from: None,
            edit: 0,
            range: None,
            strength: Scale { max: 1.0 },
            zero: None,
        }
    }

    /// Brings the functions and ranges up to date with the document.
    pub fn refresh(&mut self, d: &mut Document) {
        let v = &{ d.vectors };
        let [x, y, z] = d.field.clone();
        let now = MadeFrom {
            text: [d.f.clone(), x, y, z],
            shown: (v.on, v.source, v.shown),
            auto: d.auto_range,
        };
        if self.made_from.as_ref() == Some(&now) {
            // This may be another document, which doesn't have it yet.
            d.range = self.range.unwrap_or(d.range);
            return;
        }
        if self.made_from.as_ref().is_none_or(|m| m.text != now.text) {
            self.edit += 1;
            let c = &mut self.content;
            let all = std::iter::once(&mut c.function).chain(&mut c.typed);
            for (f, text) in all.zip(&now.text) {
                if let Ok(new) = Expr::parse(text) {
                    *f = new;
                }
            }
        }
        self.range = (d.auto_range).then(|| measure(&self.content, v).max);
        d.range = self.range.unwrap_or(d.range);
        self.strength = strength(&self.content, v);
        self.zero = zero(&self.content, v);
        self.made_from = Some(now);
    }

    /// What to draw, with the pulses on streamlines at `flow`.
    pub fn view(&self, d: &Document, flow: f64) -> View {
        View {
            parts: d.parts.clone(),
            camera: d.camera,
            style: d.style,
            t: d.t,
            scale: Scale { max: d.range },
            edit: self.edit,
            vectors: d.vectors,
            strength: self.strength,
            flow,
            times: moments(&self.content, &d.vectors),
        }
    }
}

/// The color range of what the surface shows.
fn measure(c: &Content, v: &Vectors) -> Scale {
    // With nothing shown, it is f that was, or will be next.
    let on = v.on && v.shown != Shown::Nothing;
    let v = &Vectors { on, ..*v };
    Scale::measure(&|p, t| c.scalar(v, p, t), REACH, moments(c, v))
}

/// The range of the vector field's strength, near the origin: many fields
/// grow or fade a lot farther out.
fn strength(c: &Content, v: &Vectors) -> Scale {
    let shown = Shown::Strength;
    let v = Vectors {
        on: true,
        shown,
        ..*v
    };
    Scale::measure(&|p, t| c.scalar(&v, p, t), 5.0, moments(c, &v))
}

/// Says so if what is shown is 0 (almost) everywhere.
fn zero(c: &Content, v: &Vectors) -> Option<&'static str> {
    let vanishes = |shown| {
        let v = Vectors { shown, ..*v };
        // The scale of nothing but zeros is 1.
        let some = |p, t| if c.scalar(&v, p, t) == 0.0 { 0.0 } else { 2.0 };
        Scale::measure(&some, 5.0, moments(c, &v)).max == 1.0
    };
    match v.shown {
        _ if !v.on => None,
        _ if v.source == Source::Curl && vanishes(Shown::Strength) => {
            Some("The curl is 0 everywhere")
        }
        Shown::Divergence if vanishes(v.shown) => Some("The divergence is 0 everywhere"),
        Shown::Curl if vanishes(v.shown) => Some("The curl is 0 everywhere"),
        _ => None,
    }
}

/// When to measure. A function of time is sampled at a few uneven moments,
/// because at t = 0 alone something like x·sin(t) is zero everywhere.
pub fn moments(c: &Content, v: &Vectors) -> &'static [f64] {
    if c.uses_time(v) {
        &[0.0, 0.7, 1.6, 2.9, 4.4]
    } else {
        &[0.0]
    }
}
