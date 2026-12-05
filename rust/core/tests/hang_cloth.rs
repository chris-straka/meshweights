//! Hanging cloth on a body bound by distance: a strip that hangs from the
//! belt follows whatever limb is beside it. The `hang_cloth` candidate
//! hangs it from the torso, and lets a limb carry it only where that limb
//! swings through it.

use weightforge_core::fix::{FixOpts, fix, hang_cloth};
use weightforge_core::fixtures::{self, Fixture};
use weightforge_core::math::{Vec3, segment_distance};
use weightforge_core::metrics::{Ctx, CtxOpts};
use weightforge_core::owner::torn;
use weightforge_core::scene::{Model, Weights};
use weightforge_core::skin::lbs_vertex;

const ROWS: usize = 10;
const COLS: usize = 3;

/// The clean mannequin with a strip of cloth in its body mesh: tied to the
/// belt (top row on the hips bone) and hanging down beside the right
/// thigh, `z` in front of (+) or behind (-) the leg. Every row below the
/// top carries `hanging`, bone names and weights.
fn with_strip(z: f64, hanging: &[(&str, f64)]) -> (Fixture, Vec<Vec3>) {
    let mut f = fixtures::build("clean");
    let j = |n: &str| f.bones.iter().position(|b| b.name == n).unwrap() as u32;
    let hips = j("DEF-spine");
    let hang: Vec<(u32, f64)> = hanging.iter().map(|&(n, x)| (j(n), x)).collect();
    let base = f.body_pos.len() as u32;
    let mut strip = Vec::new();
    for r in 0..ROWS {
        for c in 0..COLS {
            // From the belt out to the hang line, then straight down.
            let t = r as f64 / (ROWS - 1) as f64;
            let out = (r as f64 / 2.0).min(1.0);
            let p = Vec3 { x: -0.13 + 0.03 * c as f64, y: 0.95 - 0.40 * t, z: z.signum() * (0.11 + (z.abs() - 0.11) * out) };
            strip.push(p);
            f.body_pos.push(p);
            f.body_w.push(if r == 0 { vec![(hips, 1.0)] } else { hang.clone() });
        }
    }
    for r in 0..ROWS - 1 {
        for c in 0..COLS - 1 {
            let a = base + (r * COLS + c) as u32;
            let (b, d, e) = (a + 1, a + COLS as u32, a + COLS as u32 + 1);
            f.body_tris.push([a, d, e]);
            f.body_tris.push([a, e, b]);
        }
    }
    (f, strip)
}

struct Rig {
    model: Model,
    ctx: Ctx,
    /// The strip's vertices in the model, and its hanging lower half.
    all: Vec<usize>,
    lower: Vec<usize>,
}

fn rig(f: &Fixture, strip: &[Vec3]) -> Rig {
    let model = Model::from_glb(fixtures::to_glb(f)).unwrap();
    let ctx = Ctx::new(&model, &CtxOpts { clips: false, ..Default::default() });
    let all: Vec<usize> = strip
        .iter()
        .map(|p| (0..model.nverts()).find(|&v| (model.rest[v] - *p).len() < 1e-5).expect("strip vertex in the model"))
        .collect();
    let lower = all[all.len() / 2..].to_vec();
    Rig { model, ctx, all, lower }
}

/// Strip vertices the check calls torn (its headline findings) under the
/// given weights.
fn torn_in_strip(r: &Rig, w: &Weights) -> usize {
    let torn = torn(&r.model, &r.ctx, w, false);
    r.all.iter().filter(|&&v| torn[v]).count()
}

/// Where the vertices are in a pose under the given weights.
fn posed(r: &Rig, w: &Weights, pose: &str, vs: &[usize]) -> Vec<Vec3> {
    let p = r.ctx.poses.iter().position(|p| p.name == pose).unwrap_or_else(|| panic!("no pose {pose}"));
    vs.iter().map(|&v| lbs_vertex(&r.ctx.mats[p], &w[v], r.model.rest[v])).collect()
}

/// How far the vertices move from rest in a pose, at most.
fn travel(r: &Rig, w: &Weights, pose: &str) -> f64 {
    posed(r, w, pose, &r.lower).iter().zip(&r.lower).map(|(p, &v)| (*p - r.model.rest[v]).len()).fold(0.0, f64::max)
}

#[test]
fn cloth_behind_the_leg_stops_riding_the_arm() {
    // As a distance binder leaves a cape's hem: on the arm that hangs
    // beside it.
    let (f, strip) = with_strip(-0.2, &[("DEF-upper_arm.R", 1.0)]);
    let r = rig(&f, &strip);
    let before = travel(&r, &r.model.weights, "arm_forward.R");
    let w = hang_cloth(&r.model, &r.ctx, None).expect("the strip hangs");
    let after = travel(&r, &w, "arm_forward.R");
    // Raising the arm swung the cloth by the leg; now it stays where it hangs.
    let limb = r.model.skel.bone_len(r.model.skel.joint_by_name("DEF-upper_arm.R").unwrap());
    assert!(before > 0.5 * limb, "the fixture's cloth rode the arm: moved {before:.3} m");
    assert!(after < 0.05 * before, "cloth still moves with the arm: {after:.3} m of {before:.3} m");
    // And most of the strip is whole again. The thigh swings back through
    // where it hangs, so the thigh carries it; a short run under the belt
    // still stretches when that leg lifts far forward. (Before the check
    // gave a small loose shell the home of what it sits on, it took this
    // strip for the hips' and saw nothing in it, hung from the chest.)
    let (torn_before, torn_after) = (torn_in_strip(&r, &r.model.weights), torn_in_strip(&r, &w));
    assert!(torn_before > 0, "the check saw nothing wrong with the fixture's cloth");
    assert!(4 * torn_after < torn_before, "the rebound cloth tears: {torn_after} torn of {torn_before} before");
}

#[test]
fn cloth_in_front_of_the_thigh_is_lifted_by_it() {
    // As a distance binder leaves a sash: half on the waist, half on the
    // thigh behind it.
    let (f, strip) = with_strip(0.17, &[("DEF-spine", 0.5), ("DEF-thigh.R", 0.5)]);
    let r = rig(&f, &strip);
    let thigh = r.model.skel.joint_by_name("DEF-thigh.R").unwrap();
    let p = r.ctx.poses.iter().position(|p| p.name == "hip_forward.R").unwrap();
    let (a, b) = r.ctx.segs[p][thigh];
    // Nearest the cloth comes to the raised thigh's bone, as a share of
    // its distance at rest: under 1, the leg has gone into it.
    let clearance = |w: &Weights| {
        posed(&r, w, "hip_forward.R", &r.lower)
            .iter()
            .zip(&r.lower)
            .map(|(q, &v)| segment_distance(*q, a, b).1 / r.model.skel.seg_dist(thigh, r.model.rest[v]))
            .fold(f64::INFINITY, f64::min)
    };
    let before = clearance(&r.model.weights);
    let w = hang_cloth(&r.model, &r.ctx, None).expect("the strip hangs");
    let after = clearance(&w);
    assert!(before < 0.7, "the fixture's thigh passes into the cloth: clearance {before:.2}");
    assert!(after > 0.9, "the thigh still passes into the cloth: clearance {after:.2}");
    // Lifted, not torn off its knot: the check finds no more in the strip
    // than before.
    assert!(torn_in_strip(&r, &w) <= torn_in_strip(&r, &r.model.weights), "the lifted cloth tears more than it did");
}

#[test]
fn fix_takes_the_candidate_for_cloth_on_the_wrong_bone() {
    let (f, strip) = with_strip(0.17, &[("DEF-upper_arm.R", 1.0)]);
    let r = rig(&f, &strip);
    let res = fix("strip", &r.model, &r.ctx, &FixOpts::default());
    let (before, after) = (res.fix.tears_before["poses"], res.fix.tears_after["poses"]);
    assert!(before > 0.0, "the check saw nothing wrong with the fixture's cloth");
    assert!(after < 0.25 * before, "fix left the cloth torn: {before:.2}% -> {after:.2}%");
    assert_eq!(torn_in_strip(&r, &res.weights), 0, "the fixed cloth still tears");
}

#[test]
fn a_body_without_hanging_cloth_is_left_alone() {
    // Hands and feet stand off their bones too, but hang from a limb.
    let m = Model::from_glb(fixtures::to_glb(&fixtures::build("clean"))).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts { clips: false, ..Default::default() });
    if let Some(w) = hang_cloth(&m, &ctx, None) {
        let moved = (0..m.nverts())
            .filter(|&v| {
                let mut d = 0.0;
                for &(j, x) in &w[v] {
                    d += (x - m.weights[v].iter().find(|e| e.0 == j).map_or(0.0, |e| e.1)).abs();
                }
                d > 1e-6
            })
            .count();
        assert_eq!(moved, 0, "{moved} vertices of a clean body were rebound");
    }
}
