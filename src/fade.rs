//! Lets arrows and streamlines come and go gradually. `vectors.rs` lays them
//! out anew after every change; here each is matched with the one it was
//! before, so that only what is really new grows in, and what is gone shrinks
//! away.

use std::collections::HashMap;

use crate::vectors::{Id, Stroke};

/// How fast things come and go, in seconds: two thirds of the way is done after
/// this, and nearly all of it after three times as long.
const TIME: f32 = 0.045;

/// More than this many at once are not let go gradually, to stay fast.
const MOST_LEAVING: usize = 3000;

/// Moves `value` toward `target`, fastest at first, so that a change shows at
/// once.
pub fn approach(value: &mut f32, target: f32, seconds: f32) {
    *value = target + (*value - target) * (-seconds / TIME).exp();
    if (*value - target).abs() < 0.01 {
        *value = target;
    }
}

pub struct Member {
    pub stroke: Stroke,
    /// From 0, not there, to 1.
    pub presence: f32,
    leaving: bool,
    /// Which field it belongs to.
    field: u64,
}

#[derive(Default)]
pub struct Crowd {
    pub members: Vec<Member>,
}

impl Crowd {
    /// Replaces the strokes. What is gone leaves gradually if `linger`, which
    /// is for changes of the field: behind a moving shape it would be a trail.
    /// Those of the same `field` turn into their
    /// successors at once; a different field takes over gradually.
    pub fn replace(&mut self, strokes: Vec<Stroke>, field: u64, linger: bool) {
        let mut old: HashMap<Id, Member> = HashMap::new();
        let mut rest = Vec::new();
        for m in self.members.drain(..) {
            // There can be two with one id, if the first was still leaving.
            match old.get(&m.stroke.id) {
                Some(o) if o.field > m.field || (o.field == m.field && !o.leaving) => rest.push(m),
                _ => rest.extend(old.insert(m.stroke.id, m)),
            }
        }
        for stroke in strokes {
            let mut presence = 0.0;
            if let Some(m) = old.remove(&stroke.id) {
                if m.field == field || m.stroke == stroke {
                    presence = m.presence;
                } else {
                    rest.push(m);
                }
            }
            self.members.push(Member {
                leaving: !stroke.stays,
                stroke,
                presence,
                field,
            });
        }
        rest.extend(old.into_values());
        rest.retain(|m| linger && m.presence > 0.0);
        if rest.len() > MOST_LEAVING {
            rest.sort_by(|a, b| b.presence.total_cmp(&a.presence));
            rest.truncate(MOST_LEAVING);
        }
        rest.iter_mut().for_each(|m| m.leaving = true);
        self.members.extend(rest);
    }

    /// Which strokes there are, and whether they stay.
    pub fn ids(&self) -> HashMap<Id, bool> {
        (self.members.iter())
            .map(|m| (m.stroke.id, !m.leaving))
            .collect()
    }

    /// Lets time pass. Returns whether anything changed.
    pub fn advance(&mut self, seconds: f32) -> bool {
        let mut changed = false;
        for m in &mut self.members {
            let target = if m.leaving { 0.0 } else { 1.0 };
            changed |= m.presence != target;
            approach(&mut m.presence, target, seconds);
        }
        self.members.retain(|m| !m.leaving || m.presence > 0.0);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors::{Drawn, Place};

    fn stroke(name: i32, x: f64) -> Stroke {
        Stroke {
            id: Id {
                name: [name, 0, 0],
                drawn: Drawn::Arrows,
                place: Place::Inside,
            },
            stays: true,
            seed: 0,
            start: [x, 0.0, 0.0],
            points: vec![[x, 0.0, 0.0]; 2],
            strength: vec![1.0; 2],
            alpha: vec![1.0; 2],
            clock: vec![0.0; 2],
            heads: Vec::new(),
        }
    }

    fn state(c: &Crowd) -> Vec<(i32, f64, f32)> {
        let mut s: Vec<_> = (c.members.iter())
            .map(|m| (m.stroke.id.name[0], m.stroke.start[0], m.presence))
            .collect();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap());
        s
    }

    /// Half of the way.
    const HALF: f32 = TIME * std::f32::consts::LN_2;

    fn assert_state(c: &Crowd, want: &[(i32, f64, f32)]) {
        let got = state(c);
        let near = |(a, b): (&(i32, f64, f32), &(i32, f64, f32))| {
            a.0 == b.0 && a.1 == b.1 && (a.2 - b.2).abs() < 1e-3
        };
        let same = got.len() == want.len() && got.iter().zip(want).all(near);
        assert!(same, "{got:?}, not {want:?}");
    }

    #[test]
    fn come_move_and_go() {
        let mut c = Crowd::default();
        c.replace(vec![stroke(1, 1.0), stroke(2, 2.0)], 0, true);
        assert_state(&c, &[(1, 1.0, 0.0), (2, 2.0, 0.0)]);
        assert!(c.advance(HALF));
        // The first moves on without a jump, the second leaves, one comes.
        c.replace(vec![stroke(1, 1.5), stroke(3, 3.0)], 0, true);
        assert_state(&c, &[(1, 1.5, 0.5), (2, 2.0, 0.5), (3, 3.0, 0.0)]);
        c.advance(HALF);
        assert_state(&c, &[(1, 1.5, 0.75), (2, 2.0, 0.25), (3, 3.0, 0.5)]);
        // The second changes its mind.
        c.replace(
            vec![stroke(1, 1.5), stroke(2, 2.0), stroke(3, 3.0)],
            0,
            true,
        );
        c.advance(9.0 * HALF);
        assert_state(&c, &[(1, 1.5, 1.0), (2, 2.0, 1.0), (3, 3.0, 1.0)]);
        assert!(!c.advance(HALF), "at rest");
    }

    #[test]
    fn another_field_takes_over_gradually() {
        let mut c = Crowd::default();
        c.replace(vec![stroke(1, 1.0), stroke(2, 2.0)], 0, true);
        c.advance(9.0 * HALF);
        // Only the second is different.
        c.replace(vec![stroke(1, 1.0), stroke(2, 7.0)], 1, true);
        assert_state(&c, &[(1, 1.0, 1.0), (2, 2.0, 1.0), (2, 7.0, 0.0)]);
        c.advance(2.0 * HALF);
        // Laid out again on the way: nothing starts over.
        c.replace(vec![stroke(1, 1.0), stroke(2, 7.5)], 1, true);
        assert_state(&c, &[(1, 1.0, 1.0), (2, 2.0, 0.25), (2, 7.5, 0.75)]);
        c.replace(Vec::new(), 1, true);
        c.advance(9.0 * HALF);
        assert!(c.members.is_empty());
    }

    #[test]
    fn nothing_trails_behind_a_moving_shape() {
        let mut c = Crowd::default();
        c.replace(vec![stroke(1, 1.0), stroke(2, 2.0)], 0, true);
        c.advance(9.0 * HALF);
        c.replace(vec![stroke(1, 1.1)], 0, false);
        assert_state(&c, &[(1, 1.1, 1.0)]);
    }
}
