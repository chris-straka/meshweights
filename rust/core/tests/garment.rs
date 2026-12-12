//! Cloth round the legs is told by its shape and judged by what it does.
//!
//! A leg's own skin is a tube round that leg; a skirt is one tube round
//! both. The skirt must blend both thighs and the hips, so the blend is
//! not a wrong bone, and hanging from the hips is not "not following":
//! today's clothed characters scored 4 to 30% torn on skirts and coats
//! that hung well at the game camera (2026-12-11). What a skirt can do
//! wrong still counts: the leg coming out through it, and the cloth
//! itself tearing.

use weightforge_core::fixtures::{self, Fixture};
use weightforge_core::garment::Wrap;
use weightforge_core::math::Vec3;
use weightforge_core::metrics::{Ctx, CtxOpts};
use weightforge_core::owner::section;
use weightforge_core::scene::Model;

const RING: usize = 24;
const ROWS: usize = 10;

/// The clean mannequin in a knee-length skirt: a tube round both legs from
/// the hips down, in the body's own mesh. `bind` gives each skirt vertex
/// its weights from how far down it is (0 at the belt, 1 at the hem) and
/// how far to the left (-1 right .. 1 left).
fn skirted(bind: &dyn Fn(f64, f64) -> Vec<(&'static str, f64)>) -> (Fixture, Vec<Vec3>) {
    let mut f = fixtures::build("clean");
    let j = |n: &str| f.bones.iter().position(|b| b.name == n).unwrap() as u32;
    let base = f.body_pos.len() as u32;
    let mut skirt = Vec::new();
    for r in 0..ROWS {
        let t = r as f64 / (ROWS - 1) as f64;
        let (rx, rz) = (0.21 + 0.09 * t, 0.15 + 0.07 * t);
        for c in 0..RING {
            let a = c as f64 / RING as f64 * std::f64::consts::TAU;
            let p = Vec3 { x: rx * a.cos(), y: 0.93 - 0.40 * t, z: rz * a.sin() };
            skirt.push(p);
            f.body_pos.push(p);
            let w: Vec<(u32, f64)> = bind(t, a.cos()).into_iter().filter(|x| x.1 > 0.0).map(|(n, x)| (j(n), x)).collect();
            f.body_w.push(w);
        }
    }
    for r in 0..ROWS - 1 {
        for c in 0..RING {
            let a = base + (r * RING + c) as u32;
            let b = base + (r * RING + (c + 1) % RING) as u32;
            let (d, e) = (a + RING as u32, b + RING as u32);
            f.body_tris.push([a, e, d]);
            f.body_tris.push([a, b, e]);
        }
    }
    (f, skirt)
}

/// A skirt as a rigger binds it: on the hips at the belt, more and more on
/// the thigh of its side toward the hem, the two thighs blended across
/// the middle.
fn blended(t: f64, left: f64) -> Vec<(&'static str, f64)> {
    let legs = 0.8 * t;
    let l = (0.5 + 0.5 * left).clamp(0.0, 1.0);
    vec![("DEF-spine", 1.0 - legs), ("DEF-thigh.L", legs * l), ("DEF-thigh.R", legs * (1.0 - l))]
}

struct Rig {
    model: Model,
    ctx: Ctx,
    skirt: Vec<usize>,
}

fn rig(f: &Fixture, skirt: &[Vec3]) -> Rig {
    let model = Model::from_glb(fixtures::to_glb(f)).unwrap();
    let ctx = Ctx::new(&model, &CtxOpts { clips: false, ..Default::default() });
    let skirt = skirt.iter().map(|p| (0..model.nverts()).find(|&v| (model.rest[v] - *p).len() < 1e-5).expect("skirt vertex")).collect();
    Rig { model, ctx, skirt }
}

/// Failing findings of the given kinds that touch the skirt: (kind, part, vertices in the skirt).
fn in_skirt(r: &Rig, kinds: &[&str]) -> Vec<(String, String, usize)> {
    section(&r.model, &r.ctx, &r.model.weights, false)
        .findings
        .iter()
        .filter(|f| f.severity == "fail" && kinds.contains(&f.kind.as_str()))
        .map(|f| (f.kind.clone(), f.part.clone(), f.vertices.iter().filter(|&&v| r.skirt.contains(&(v as usize))).count()))
        .filter(|x| x.2 > 0)
        .collect()
}

#[test]
fn a_skirt_is_cloth_and_a_leg_is_not() {
    let (f, skirt) = skirted(&blended);
    let r = rig(&f, &skirt);
    // Below the belt rows, the skirt goes round both legs.
    let below: Vec<usize> = r.skirt[2 * RING..].to_vec();
    let both = below.iter().filter(|&&v| r.ctx.garment.wrap[v] == Wrap::Both).count();
    assert!(both * 10 >= below.len() * 9, "{both} of {} skirt vertices read as round both legs", below.len());
    assert!(below.iter().all(|&v| r.ctx.cloth(&r.model, v) || r.ctx.garment.wrap[v] == Wrap::Own));
    // Nothing of the body under it is cloth, and nothing at all on the
    // plain mannequin: its trunk is no wider than its two thighs.
    let body = (0..r.model.nverts()).filter(|v| !r.skirt.contains(v) && r.ctx.cloth(&r.model, *v)).count();
    assert_eq!(body, 0, "{body} vertices of the body under the skirt read as cloth");
    for fault in fixtures::FAULTS {
        let m = Model::from_glb(fixtures::to_glb(&fixtures::build(fault))).unwrap();
        let ctx = Ctx::new(&m, &CtxOpts { clips: false, ..Default::default() });
        let n = (0..m.nverts()).filter(|&v| ctx.cloth(&m, v)).count();
        assert_eq!(n, 0, "{fault}: {n} vertices of the plain mannequin read as cloth");
    }
}

#[test]
fn a_skirt_blending_both_thighs_is_not_on_the_wrong_bone() {
    let (f, skirt) = skirted(&blended);
    let r = rig(&f, &skirt);
    let found = in_skirt(&r, &["wrong_bone", "not_following", "volume"]);
    assert!(found.is_empty(), "a skirt blended between the thighs and the hips reads as {found:?}");
}

#[test]
fn the_same_blend_on_a_trouser_leg_is_still_the_wrong_bone() {
    // The left thigh's skin, half on the right thigh.
    let mut f = fixtures::build("clean");
    let j = |n: &str| f.bones.iter().position(|b| b.name == n).unwrap() as u32;
    let (tl, tr) = (j("DEF-thigh.L"), j("DEF-thigh.R"));
    let mut moved = 0;
    for (p, vw) in f.body_pos.iter().zip(f.body_w.iter_mut()) {
        if p.x > 0.02 && p.y < 0.80 && p.y > 0.60 && vw.iter().any(|e| e.0 == tl && e.1 > 0.9) {
            *vw = vec![(tl, 0.5), (tr, 0.5)];
            moved += 1;
        }
    }
    assert!(moved > 50, "the fixture moved {moved} vertices");
    let m = Model::from_glb(fixtures::to_glb(&f)).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts { clips: false, ..Default::default() });
    let sec = section(&m, &ctx, &m.weights, false);
    let wrong: usize = sec.findings.iter().filter(|f| f.kind == "wrong_bone" && f.severity == "fail").map(|f| f.verts).sum();
    assert!(wrong * 2 >= moved, "only {wrong} of {moved} thigh vertices on the other thigh read as on the wrong bone");
}

#[test]
fn a_leg_coming_through_its_skirt_is_not_following() {
    // The skirt on the hips alone: a raised thigh comes out through it.
    let (f, skirt) = skirted(&|_, _| vec![("DEF-spine", 1.0)]);
    let r = rig(&f, &skirt);
    let found = in_skirt(&r, &["not_following"]);
    let through: usize = found.iter().filter(|x| x.1.starts_with("cloth over the")).map(|x| x.2).sum();
    assert!(through >= 8, "a skirt the thigh comes through reads as {found:?}");
    // The blended skirt goes with the thigh: nothing comes through.
    let (f, skirt) = skirted(&blended);
    let r = rig(&f, &skirt);
    let found = in_skirt(&r, &["not_following"]);
    assert!(found.is_empty(), "the blended skirt reads as {found:?}");
}

#[test]
fn a_skirt_split_down_the_middle_still_tears() {
    // Each half wholly on its own thigh: the seam rips when the legs part.
    let (f, skirt) = skirted(&|t, left| {
        if t < 0.15 {
            vec![("DEF-spine", 1.0)]
        } else if left > 0.0 {
            vec![("DEF-thigh.L", 1.0)]
        } else {
            vec![("DEF-thigh.R", 1.0)]
        }
    });
    let r = rig(&f, &skirt);
    let found = in_skirt(&r, &["stretch"]);
    assert!(found.iter().map(|x| x.2).sum::<usize>() >= 4, "a skirt split between the thighs reads as {found:?}");
}
