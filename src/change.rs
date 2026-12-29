//! Differences between two states of a scene: bringing together what you and a
//! script changed at the same time, and telling a change as commands.

use crate::command::{Action, REPEATED, SETTINGS, SHAPE, find};
use crate::document::Document;
use crate::files::show;
use crate::scene::Part;
use crate::slicebox::Preset;
use crate::style::Style;

/// Settings that `merge` takes care of itself: setting one of these by name
/// changes others.
const TOGETHER: [&str; 3] = ["scene.range", "scene.auto_range", "scene.selected"];

/// Makes the changes from `base` to `mine` in `shared`, and leaves alone what
/// others have changed there in the meantime.
pub fn merge(shared: &mut Document, base: &Document, mine: &Document) {
    if mine == base {
        return;
    }
    if shared == base {
        *shared = mine.clone();
        return;
    }
    for s in SETTINGS {
        let new = (s.get)(mine);
        let skip = REPEATED.contains(&s.name) || TOGETHER.contains(&s.name);
        if !skip && new != (s.get)(base) {
            // It was fine in `mine`.
            let _ = s.put(shared, &new);
        }
    }
    if mine.range != base.range {
        shared.range = mine.range;
    }
    if mine.auto_range != base.auto_range {
        shared.auto_range = mine.auto_range;
    }

    let chosen = |d: &Document| d.parts.get(d.selected).map(|p| p.id);
    let select = if chosen(mine) == chosen(base) {
        chosen(shared)
    } else {
        chosen(mine)
    };
    let of = |d: &Document, id: u32| d.parts.iter().find(|p| p.id == id).copied();
    let changed = |theirs: Part| match (of(base, theirs.id), of(mine, theirs.id)) {
        (Some(old), Some(new)) => {
            let mut out = theirs;
            for s in SHAPE.iter().filter(|s| !REPEATED.contains(&s.name)) {
                if (s.get)(&new) != (s.get)(&old) {
                    let _ = s.put(&mut out, &(s.get)(&new));
                }
            }
            out
        }
        _ => theirs,
    };
    let ids = |d: &Document| d.parts.iter().map(|p| p.id).collect::<Vec<_>>();
    let parts: Vec<Part> = if ids(base) == ids(mine) {
        shared.parts.iter().copied().map(changed).collect()
    } else {
        // My list, without what others have removed, then what they added.
        let mine_left = mine.parts.iter().filter_map(|p| match of(shared, p.id) {
            Some(theirs) => Some(changed(theirs)),
            None => of(base, p.id).is_none().then_some(*p),
        });
        let added = shared.parts.iter().copied();
        let added = added.filter(|p| of(base, p.id).is_none() && of(mine, p.id).is_none());
        mine_left.chain(added).collect()
    };
    if !parts.is_empty() {
        shared.parts = parts;
    }
    let place = |id| shared.parts.iter().position(|p| p.id == id);
    let last = shared.parts.len().saturating_sub(1);
    shared.selected = select.and_then(place).unwrap_or(shared.selected.min(last));
}

/// Commands that lead from `before` to `after`, without the camera, the clock
/// and the selection.
pub fn describe(before: &Document, after: &Document) -> Vec<String> {
    let mut out = Vec::new();
    let mut now = before.clone();

    // Shapes: first remove, then add, then put in order.
    for i in (0..now.parts.len()).rev() {
        let gone = after.parts.iter().all(|p| p.id != now.parts[i].id);
        if gone {
            out.push(format!("s{}.remove();", i + 1));
            now.parts.remove(i);
        }
    }
    if now.parts.is_empty() {
        // Not even for a moment: a scene has at least one shape.
        out.clear();
        out.push("clear();".into());
    }
    for part in &after.parts {
        if now.parts.iter().any(|p| p.id == part.id) {
            continue;
        }
        // The preset that leaves the least to set.
        let steps = |preset: Preset| {
            let mut trial = now.clone();
            let _ = Action::Add(preset).apply(&mut trial);
            let n = trial.parts.len();
            let sets = trial.parts.last_mut().map(|p| set_shape(n, p, part));
            (preset, sets.unwrap_or_default())
        };
        let all = Preset::ALL.map(steps);
        if let Some((preset, sets)) = all.into_iter().min_by_key(|(_, sets)| sets.len()) {
            out.push(format!("add(\"{}\");", preset.name()));
            out.extend(sets);
        }
        now.parts.push(*part);
    }
    for i in 0..after.parts.len() {
        let place = now.parts.iter().position(|p| p.id == after.parts[i].id);
        for k in (i + 1..=place.unwrap_or(i)).rev() {
            out.push(format!("s{}.move_up();", k + 1));
            now.parts.swap(k, k - 1);
        }
        out.extend(set_shape(i + 1, &mut now.parts[i], &after.parts[i]));
    }

    if now.style != after.style
        && let Some((name, style)) = Style::PRESETS.iter().find(|(_, s)| *s == after.style)
    {
        out.push(format!("look.preset = \"{name}\";"));
        now.style = *style;
    }
    // The switch says more than the color of the surface, if it is all there is
    // to it.
    if now.shows_function() != after.shows_function() {
        let mut trial = now.clone();
        let on = after.shows_function();
        trial.show_only(on, now.vectors.on);
        if trial.vectors.shown == after.vectors.shown {
            out.push(format!("scene.function = {on};"));
            now = trial;
        }
    }
    let quiet = ["scene.time", "scene.playing", "scene.selected"];
    for s in SETTINGS {
        let new = (s.get)(after);
        let measured = s.name == "scene.range" && after.auto_range;
        if REPEATED.contains(&s.name)
            || quiet.contains(&s.name)
            || s.name.starts_with("camera.")
            || measured
            || new == (s.get)(&now)
        {
            continue;
        }
        let _ = s.put(&mut now, &new);
        out.push(format!("{} = {};", s.name, show(&new)));
    }
    out
}

/// Turns `part`, which is shape number `n`, into `to`.
fn set_shape(n: usize, part: &mut Part, to: &Part) -> Vec<String> {
    let mut out = Vec::new();
    let round = to.shape.solid.round_axes();
    for s in SHAPE {
        let new = (s.get)(to);
        // One radius instead of two or three sizes.
        let name = match s.name {
            "size_x" if round > 0 => "radius",
            "radius" | "height" => continue,
            name => name,
        };
        if new == (s.get)(part) {
            continue;
        }
        let Some(s) = find(SHAPE, name) else { continue };
        let new = (s.get)(to);
        let _ = s.put(part, &new);
        out.push(format!("s{n}.{name} = {};", show(&new)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::{all, unusual};
    use crate::scene::Op;

    #[test]
    fn two_can_work_at_once() {
        let base = {
            let mut d = Document::default();
            Action::Add(Preset::Sphere).apply(&mut d).unwrap();
            d
        };
        let (mut mine, mut shared) = (base.clone(), base.clone());
        // I change a color and shape 1, and add one. They change the glow and
        // shape 1, and remove shape 2.
        mine.style.palette = 3;
        mine.parts[0].smooth = 2.0;
        Action::Add(Preset::Flat).apply(&mut mine).unwrap();
        shared.style.glow = 0.0;
        shared.parts[0].shape.center[0] = 5.0;
        shared.range = 9.0;
        Action::Remove(1).apply(&mut shared).unwrap();
        merge(&mut shared, &base, &mine);
        assert_eq!((shared.style.palette, shared.style.glow), (3, 0.0));
        assert_eq!((shared.range, shared.auto_range), (9.0, true));
        let p = &shared.parts;
        assert_eq!((p.len(), p[0].smooth, p[0].shape.center[0]), (2, 2.0, 5.0));
        assert!(p[1].shape.is_sheet() && shared.selected == 1);
    }

    #[test]
    fn never_without_a_shape() {
        let mut base = Document::default();
        Action::Add(Preset::Sphere).apply(&mut base).unwrap();
        let (mut mine, mut shared) = (base.clone(), base.clone());
        Action::Remove(0).apply(&mut mine).unwrap();
        Action::Remove(1).apply(&mut shared).unwrap();
        merge(&mut shared, &base, &mine);
        assert_eq!((shared.parts.len(), shared.selected), (1, 0));
    }

    #[test]
    fn small_changes_are_short() {
        let a = Document::default();
        let said = |f: fn(&mut Document)| {
            let mut b = a.clone();
            f(&mut b);
            describe(&a, &b)
        };
        assert_eq!(
            said(|d| d.style = Style::SOLID),
            ["look.preset = \"Solid\";"]
        );
        assert_eq!(said(|d| d.style.glow = 0.1), ["look.glow = 0.1;"]);
        assert_eq!(said(|d| d.f = "2x".into()), ["scene.f = \"2x\";"]);
        let add = |d: &mut Document| Action::Add(Preset::Sphere).apply(d).unwrap();
        assert_eq!(said(add), ["add(\"Sphere\");"]);
        assert_eq!(said(|d| d.parts[0].shape.center[1] = 2.0), ["s1.y = 2;"]);
        // Switches as in the panel.
        assert_eq!(
            said(|d| d.show_only(false, false)),
            ["scene.function = false;"]
        );
        assert_eq!(said(|d| d.show_only(true, true)), ["vectors.on = true;"]);
        assert!(said(|d| (d.t, d.camera.yaw) = (3.0, 2.0)).is_empty());
    }

    #[test]
    fn the_commands_do_what_happened() {
        let mut a = unusual();
        for p in &mut a.parts {
            p.id = Part::new_id();
        }
        let mut b = Document::default();
        for preset in [Preset::Upright, Preset::Cylinder] {
            Action::Add(preset).apply(&mut b).unwrap();
        }
        let mut c = a.clone();
        c.parts.swap(0, 2);
        c.parts.remove(1);
        Action::Copy(1).apply(&mut c).unwrap();
        c.parts[1].op = Op::Union;
        c.vectors = b.vectors;
        for (from, to) in [(&a, &b), (&b, &a), (&a, &c), (&c, &a), (&c, &b)] {
            let text = describe(from, to).join("\n");
            let mut got = crate::script::run_once(&text, from.clone(), 0)
                .unwrap_or_else(|e| panic!("{}\n{text}", e.text));
            // What it leaves alone.
            got.camera = to.camera;
            (got.t, got.playing, got.selected) = (to.t, to.playing, to.selected);
            got.range = to.range;
            assert_eq!(all(&got), all(to), "{text}");
        }
    }
}
