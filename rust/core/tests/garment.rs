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
use weightforge_core::garment::{ArmWrap, Wrap};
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

const ARM_RING: usize = 20;
const ARM_ROWS: usize = 10;

fn bn(bones: &[fixtures::Bone], n: &str) -> (Vec3, Vec3) {
    let b = bones.iter().find(|b| b.name == n).unwrap();
    (b.head, b.tail)
}

/// A wide sleeve: a tube round one arm from just below the shoulder joint
/// to near the wrist, `scale` times the clean arm's own radius. `bind(t)`
/// gives weights from t (0 at the shoulder, 1 at the wrist).
fn sleeved(side: &'static str, scale: f64, bind: &dyn Fn(f64) -> Vec<(&'static str, f64)>) -> (Fixture, Vec<Vec3>) {
    let mut f = fixtures::build("clean");
    let j = |n: &str| f.bones.iter().position(|b| b.name == n).unwrap() as u32;
    let (a, _) = bn(&f.bones, &format!("DEF-upper_arm.{side}"));
    let (wr, _) = bn(&f.bones, &format!("DEF-hand.{side}"));
    let d = (wr - a).normalized();
    let up = Vec3 { x: 0.0, y: 0.0, z: 1.0 };
    let e1 = (up - d * up.dot(d)).normalized();
    let e2 = d.cross(e1).normalized();
    let base = f.body_pos.len() as u32;
    let mut sv = Vec::new();
    let arm_r = |t: f64| 0.055 - 0.02 * t;
    for r in 0..ARM_ROWS {
        let t = 0.1 + 0.75 * r as f64 / (ARM_ROWS - 1) as f64;
        let rad = arm_r(t) * scale;
        for c in 0..ARM_RING {
            let ang = c as f64 / ARM_RING as f64 * std::f64::consts::TAU;
            let p = a + d * ((wr - a).len() * t) + e1 * (rad * ang.cos()) + e2 * (rad * ang.sin());
            sv.push(p);
            f.body_pos.push(p);
            let w: Vec<(u32, f64)> = bind(t).into_iter().filter(|x| x.1 > 0.0).map(|(n, x)| (j(n), x)).collect();
            f.body_w.push(w);
        }
    }
    for r in 0..ARM_ROWS - 1 {
        for c in 0..ARM_RING {
            let a0 = base + (r * ARM_RING + c) as u32;
            let b0 = base + (r * ARM_RING + (c + 1) % ARM_RING) as u32;
            let (c0, d0) = (a0 + ARM_RING as u32, b0 + ARM_RING as u32);
            f.body_tris.push([a0, d0, c0]);
            f.body_tris.push([a0, b0, d0]);
        }
    }
    (f, sv)
}

/// A shoulder cape: an open sheet hanging from just above the left
/// shoulder over the front, top and back of the left arm down to elbow
/// height, half-cylinder radius 0.145 round the arm axis. `bind(t, u)`:
/// t 0 at the shoulder, 1 at the hem; u 0..1 across the front..back arc.
fn caped(bind: &dyn Fn(f64, f64) -> Vec<(&'static str, f64)>) -> (Fixture, Vec<Vec3>) {
    let mut f = fixtures::build("clean");
    let j = |n: &str| f.bones.iter().position(|b| b.name == n).unwrap() as u32;
    let (sh, _) = bn(&f.bones, "DEF-upper_arm.L");
    let cxy = Vec3 { x: sh.x, y: 1.42, z: 0.0 };
    let (nx, ny) = (ARM_RING, ARM_ROWS + 2);
    let base = f.body_pos.len() as u32;
    let mut cv = Vec::new();
    for iy in 0..=ny {
        let t = iy as f64 / ny as f64;
        for ix in 0..=nx {
            let u = ix as f64 / nx as f64;
            let ang = std::f64::consts::PI * (0.05 + 0.9 * u);
            let rad = 0.145;
            let p = Vec3 { x: cxy.x + rad * ang.cos(), y: 1.46 - 0.42 * t, z: rad * ang.sin() };
            cv.push(p);
            f.body_pos.push(p);
            let w: Vec<(u32, f64)> = bind(t, u).into_iter().filter(|x| x.1 > 0.0).map(|(n, x)| (j(n), x)).collect();
            f.body_w.push(w);
        }
    }
    for iy in 0..ny {
        for ix in 0..nx {
            let a = base + (iy * (nx + 1) + ix) as u32;
            let (b2, c2, d2) = (a + 1, a + (nx + 1) as u32, a + (nx + 1) as u32 + 1);
            f.body_tris.push([a, c2, d2]);
            f.body_tris.push([a, d2, b2]);
        }
    }
    (f, cv)
}

fn arm_findings(model: &Model, ctx: &Ctx, ids: &[Vec3], kinds: &[&str]) -> Vec<(String, String, usize)> {
    let vs: Vec<usize> = ids.iter().map(|p| (0..model.nverts()).find(|&v| (model.rest[v] - *p).len() < 1e-5).unwrap()).collect();
    section(model, ctx, &model.weights, false)
        .findings
        .iter()
        .filter(|f| f.severity == "fail" && kinds.contains(&f.kind.as_str()))
        .map(|f| (f.kind.clone(), f.part.clone(), f.vertices.iter().filter(|&&v| vs.contains(&(v as usize))).count()))
        .filter(|x| x.2 > 0)
        .collect()
}

/// Add a short tube round one arm from t0 to t1 (fraction of the shoulder to
/// wrist), `scale` times the clean arm's own radius there.
fn add_ring(
    f: &mut Fixture,
    side: &'static str,
    t0: f64,
    t1: f64,
    scale: f64,
    bind: &dyn Fn(f64) -> Vec<(&'static str, f64)>,
) -> Vec<Vec3> {
    let j = |n: &str| f.bones.iter().position(|b| b.name == n).unwrap() as u32;
    let (a, _) = bn(&f.bones, &format!("DEF-upper_arm.{side}"));
    let (wr, _) = bn(&f.bones, &format!("DEF-hand.{side}"));
    let d = (wr - a).normalized();
    let up = Vec3 { x: 0.0, y: 0.0, z: 1.0 };
    let e1 = (up - d * up.dot(d)).normalized();
    let e2 = d.cross(e1).normalized();
    let base = f.body_pos.len() as u32;
    let rows = 4;
    let mut pts = Vec::new();
    for r in 0..rows {
        let t = t0 + (t1 - t0) * r as f64 / (rows - 1) as f64;
        let rad = (0.055 - 0.02 * t) * scale;
        for c in 0..ARM_RING {
            let ang = c as f64 / ARM_RING as f64 * std::f64::consts::TAU;
            let p = a + d * ((wr - a).len() * t) + e1 * (rad * ang.cos()) + e2 * (rad * ang.sin());
            pts.push(p);
            f.body_pos.push(p);
            let w: Vec<(u32, f64)> = bind(t).into_iter().filter(|x| x.1 > 0.0).map(|(n, x)| (j(n), x)).collect();
            f.body_w.push(w);
        }
    }
    for r in 0..rows - 1 {
        for c in 0..ARM_RING {
            let a0 = base + (r * ARM_RING + c) as u32;
            let b0 = base + (r * ARM_RING + (c + 1) % ARM_RING) as u32;
            let (c0, d0) = (a0 + ARM_RING as u32, b0 + ARM_RING as u32);
            f.body_tris.push([a0, d0, c0]);
            f.body_tris.push([a0, b0, d0]);
        }
    }
    pts
}

fn ctx_of(f: &Fixture) -> (Model, Ctx) {
    let m = Model::from_glb(fixtures::to_glb(f)).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts { clips: false, ..Default::default() });
    (m, ctx)
}

#[test]
fn the_wrist_tube_protects_skin_against_a_stray_loop_and_a_flared_cuff() {
    let wrist = |f: &Fixture| ctx_of(f).1.garment.arm_wrist_radius(0).expect("wrist tube");
    let base = wrist(&fixtures::build("clean"));
    let skin = 0.055 - 0.02 * 0.92;
    assert!((base - skin).abs() < 0.004, "bare wrist tube {base:.4} is not the arm's own skin {skin:.4}");
    // A stray tiny loop round the wrist must not shrink the wrist tube.
    let mut f = fixtures::build("clean");
    add_ring(&mut f, "L", 0.88, 1.0, 0.3, &|_| vec![("DEF-forearm.L", 1.0)]);
    let w = wrist(&f);
    assert!(w > 0.9 * base, "a stray loop shrank the wrist tube from {base:.4} to {w:.4}");
    let (m, ctx) = ctx_of(&f);
    let n = (0..m.nverts()).filter(|&v| ctx.arm_cloth(&m, v).is_some()).count();
    assert_eq!(n, 0, "{n} bare arm vertices with a stray loop read as arm cloth");
    // A flared cuff widens the arm's own tube (so a snug sleeve is not a
    // wide sleeve) and is not itself cloth.
    let mut f = fixtures::build("clean");
    add_ring(&mut f, "L", 0.86, 1.0, 1.5, &|_| vec![("DEF-forearm.L", 1.0)]);
    let w = wrist(&f);
    assert!(w > 1.3 * base, "a flared cuff did not widen the wrist tube: {base:.4} -> {w:.4}");
    let (m, ctx) = ctx_of(&f);
    let n = (0..m.nverts()).filter(|&v| ctx.arm_cloth(&m, v).is_some()).count();
    assert_eq!(n, 0, "{n} bare arm vertices with a snug cuff read as arm cloth");
}

#[test]
fn a_correct_shoulder_cape_passes() {
    // The cape hangs from the chest at the collar and follows the upper
    // arm below it.
    let (f, cv) = caped(&|t, _| {
        let w = ((t - 0.08) / 0.22).clamp(0.0, 1.0);
        vec![("DEF-spine.003", 1.0 - w), ("DEF-upper_arm.L", w)]
    });
    let r = rig(&f, &cv);
    let found = arm_findings(&r.model, &r.ctx, &cv, &["wrong_bone", "not_following", "volume", "stretch", "bleed", "spike", "noise"]);
    assert!(found.is_empty(), "a correctly weighted shoulder cape reads as {found:?}");
}

#[test]
fn an_arm_coming_through_its_cape_is_not_following() {
    // The cape hangs from the chest and only partly follows the upper arm:
    // a raised arm comes through its top.
    let (f, cv) = caped(&|t, _| {
        let w = (t * 1.6).clamp(0.0, 1.0);
        vec![("DEF-spine.003", 1.0 - w), ("DEF-upper_arm.L", w)]
    });
    let r = rig(&f, &cv);
    let found = arm_findings(&r.model, &r.ctx, &cv, &["not_following"]);
    let through: usize = found.iter().filter(|x| x.1.starts_with("cloth over the")).map(|x| x.2).sum();
    assert!(through >= 3, "a cape the arm comes through reads as {found:?}");
}

#[test]
fn a_sleeve_split_at_the_elbow_still_tears() {
    // A hard split across the elbow: the seam rips when the elbow bends.
    let (f, sv) = sleeved("L", 2.5, &|t| {
        if t < 0.47 { vec![("DEF-upper_arm.L", 1.0)] } else { vec![("DEF-forearm.L", 1.0)] }
    });
    let r = rig(&f, &sv);
    let found = arm_findings(&r.model, &r.ctx, &sv, &["stretch"]);
    assert!(found.iter().map(|x| x.2).sum::<usize>() >= 4, "a sleeve split at the elbow reads as {found:?}");
}

#[test]
fn a_wide_sleeve_is_cloth_and_a_tight_arm_is_not() {
    // A bare mannequin arm is its own skin.
    let m = Model::from_glb(fixtures::to_glb(&fixtures::build("clean"))).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts { clips: false, ..Default::default() });
    let n = (0..m.nverts()).filter(|&v| ctx.arm_cloth(&m, v).is_some()).count();
    assert_eq!(n, 0, "{n} bare arm vertices read as arm cloth");
    assert!(ctx.garment.arm_wrist_radius(0).is_some());
    // A wide sleeve round the left arm is cloth round that arm.
    let (f, sv) = sleeved("L", 2.5, &|t| {
        let s = ((t - 0.47) / 0.14).clamp(0.0, 1.0);
        let w = s * s * (3.0 - 2.0 * s);
        vec![("DEF-upper_arm.L", 1.0 - w), ("DEF-forearm.L", w)]
    });
    let m = Model::from_glb(fixtures::to_glb(&f)).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts { clips: false, ..Default::default() });
    let ids: Vec<usize> = sv.iter().map(|p| (0..m.nverts()).find(|&v| (m.rest[v] - *p).len() < 1e-5).unwrap()).collect();
    let cloth = ids.iter().filter(|&&v| ctx.arm_cloth(&m, v) == Some(0)).count();
    assert!(cloth * 10 >= ids.len() * 9, "{cloth} of {} sleeve vertices read as left-arm cloth", ids.len());
    let wrapped = ids.iter().filter(|&&v| ctx.garment.arm_wrap[v] == ArmWrap::Sleeve).count();
    assert!(wrapped * 10 >= ids.len() * 9, "{wrapped} of {} sleeve vertices read as Sleeve", ids.len());
    let wrong_side = ids.iter().filter(|&&v| ctx.arm_cloth(&m, v) == Some(1)).count();
    assert_eq!(wrong_side, 0, "{wrong_side} left sleeve vertices read as right-arm cloth");
}

#[test]
fn a_correct_wide_sleeve_passes_and_one_bound_to_the_wrong_arm_fails() {
    let bind = |side: &'static str| {
        move |t: f64| {
            let s = ((t - 0.47) / 0.14).clamp(0.0, 1.0);
            let w = s * s * (3.0 - 2.0 * s);
            vec![
                (if side == "L" { "DEF-upper_arm.L" } else { "DEF-upper_arm.R" }, 1.0 - w),
                (if side == "L" { "DEF-forearm.L" } else { "DEF-forearm.R" }, w),
            ]
        }
    };
    let (f, sv) = sleeved("L", 2.5, &bind("L"));
    let r = rig(&f, &sv);
    let found = arm_findings(&r.model, &r.ctx, &sv, &["wrong_bone", "not_following", "volume", "stretch", "bleed", "spike", "noise"]);
    assert!(found.is_empty(), "a correctly weighted wide sleeve reads as {found:?}");
    // The same sleeve bound to the other arm is still failing: left cloth
    // never follows the right arm.
    let (f, sv) = sleeved("L", 2.5, &bind("R"));
    let r = rig(&f, &sv);
    let ids: Vec<usize> = sv.iter().map(|p| (0..r.model.nverts()).find(|&v| (r.model.rest[v] - *p).len() < 1e-5).unwrap()).collect();
    let cloth = ids.iter().filter(|&&v| r.ctx.arm_cloth(&r.model, v) == Some(0)).count();
    assert!(cloth * 10 >= ids.len() * 9, "{cloth} of {} left sleeve vertices read as left-arm cloth", ids.len());
    let found = arm_findings(&r.model, &r.ctx, &sv, &["wrong_bone", "not_following", "volume", "stretch", "bleed", "spike", "noise"]);
    assert!(found.iter().any(|x| x.0 == "wrong_bone" || x.0 == "bleed"), "a left sleeve bound to the right arm reads as {found:?}");
}

#[test]
fn a_shoulder_cape_is_cloth_beside_the_arm() {
    // A cape hanging from the chest over the shoulder and arm.
    let (f, cv) = caped(&|t, _| vec![("DEF-spine.003", 1.0 - t), ("DEF-spine.001", t)]);
    let m = Model::from_glb(fixtures::to_glb(&f)).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts { clips: false, ..Default::default() });
    let ids: Vec<usize> = cv.iter().map(|p| (0..m.nverts()).find(|&v| (m.rest[v] - *p).len() < 1e-5).unwrap()).collect();
    let cloth = ids.iter().filter(|&&v| ctx.arm_cloth(&m, v) == Some(0)).count();
    let beside = ids.iter().filter(|&&v| ctx.garment.arm_wrap[v] == ArmWrap::Beside).count();
    assert!(cloth * 10 >= ids.len() * 8, "{cloth} of {} cape vertices read as left-arm cloth", ids.len());
    assert!(beside * 10 >= ids.len() * 8, "{beside} of {} cape vertices read as Beside", ids.len());
    // Bare body is not cloth.
    let body = (0..m.nverts()).filter(|v| !ids.contains(v) && ctx.arm_cloth(&m, *v).is_some()).count();
    assert_eq!(body, 0, "{body} body vertices under the cape read as arm cloth");
}
