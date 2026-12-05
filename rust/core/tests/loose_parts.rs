//! Small loose parts of the body's mesh (a lace's bow on a boot, a buckle
//! modelled apart). The distance flood through the body cannot reach a
//! shell thinner than a cell that hangs outside it, so such a part used to
//! get the hips for its home bone, and `fix` moved it there: posed, the
//! bows floated off the boots (a generated character, 2026-12-05).

use weightforge_core::fix::{FixOpts, fix};
use weightforge_core::fixtures::{self, Fixture};
use weightforge_core::math::Vec3;
use weightforge_core::metrics::{Ctx, CtxOpts, evaluate};
use weightforge_core::owner;
use weightforge_core::report::build;
use weightforge_core::scene::{Model, Weights};
use weightforge_core::skin::lbs_vertex;

/// The clean mannequin with a bow on the front of each shin: two small
/// flat loops a few millimetres off the skin, bound to `bone` (a role
/// such as `shin`; the side is added).
fn with_bows(bone: &str) -> (Fixture, Vec<Vec3>) {
    let mut f = fixtures::build("clean");
    let mut bows = Vec::new();
    for (side, sfx) in [(1.0, "L"), (-1.0, "R")] {
        let name = if bone == "DEF-spine" { bone.to_string() } else { format!("DEF-{bone}.{sfx}") };
        let j = f.bones.iter().position(|b| b.name == name).unwrap() as u32;
        let base = f.body_pos.len() as u32;
        // In front of the shin, about a third of the way down it.
        let c = Vec3 { x: side * 0.1, y: 0.36, z: 0.068 };
        let ps = [(-0.02, 0.0), (-0.012, 0.008), (-0.012, -0.008), (0.0, 0.0), (0.012, 0.008), (0.012, -0.008), (0.02, 0.0)];
        for (dx, dy) in ps {
            let p = Vec3 { x: c.x + dx, y: c.y + dy, z: c.z };
            bows.push(p);
            f.body_pos.push(p);
            f.body_w.push(vec![(j, 1.0)]);
        }
        for t in [[0, 2, 1], [1, 2, 3], [3, 5, 4], [4, 5, 6]] {
            f.body_tris.push([base + t[0], base + t[1], base + t[2]]);
        }
    }
    (f, bows)
}

struct Rig {
    model: Model,
    ctx: Ctx,
    bows: Vec<usize>,
}

fn rig(bone: &str) -> Rig {
    let (f, bows) = with_bows(bone);
    let model = Model::from_glb(fixtures::to_glb(&f)).unwrap();
    let ctx = Ctx::new(&model, &CtxOpts { clips: false, ..Default::default() });
    let bows =
        bows.iter().map(|p| (0..model.nverts()).find(|&v| (model.rest[v] - *p).len() < 1e-5).expect("bow vertex in the model")).collect();
    Rig { model, ctx, bows }
}

/// How far the bows end up from the skin they sat on, at most over the
/// poses, as a multiple of that gap at rest.
fn gap_growth(r: &Rig, w: &Weights) -> f64 {
    let skin: Vec<usize> = (0..r.model.nverts()).filter(|v| !r.bows.contains(v)).collect();
    let mut worst: f64 = 0.0;
    for &v in &r.bows {
        let h = *skin
            .iter()
            .min_by(|&&a, &&b| (r.model.rest[a] - r.model.rest[v]).len2().total_cmp(&(r.model.rest[b] - r.model.rest[v]).len2()))
            .unwrap();
        let rest = (r.model.rest[h] - r.model.rest[v]).len();
        for m in &r.ctx.mats {
            let d = (lbs_vertex(m, &w[v], r.model.rest[v]) - lbs_vertex(m, &w[h], r.model.rest[h])).len();
            worst = worst.max(d / rest);
        }
    }
    worst
}

fn adrift(r: &Rig, w: &Weights) -> usize {
    let ev = evaluate(&r.model, &r.ctx, w);
    let rep = build("t", &r.model, &r.ctx, &ev);
    let sec = owner::assess(&r.model, &r.ctx, &ev, &rep, w, false, "", Vec::new(), String::new());
    sec.findings.iter().filter(|f| f.kind == "adrift" && f.severity == "fail").count()
}

#[test]
fn a_bow_is_at_home_on_the_shin_it_sits_on() {
    let r = rig("shin");
    let (vbone, _, foreign) = owner::own_bones(&r.model, &r.ctx, &r.model.weights);
    for &v in &r.bows {
        let home = &r.model.skel.names[vbone[v]];
        assert!(home.starts_with("DEF-shin."), "a bow's home bone is {home}");
        assert!(foreign[v].is_none(), "a bow bound to its shin reads as on a wrong bone");
    }
}

#[test]
fn fix_leaves_bows_on_the_boots() {
    let r = rig("shin");
    let res = fix("bows", &r.model, &r.ctx, &FixOpts { all_regions: true, ..Default::default() });
    let grown = gap_growth(&r, &res.weights);
    assert!(grown < 2.0, "after the fix the bows end up {grown:.1} times as far from the shins as they sat");
    assert_eq!(adrift(&r, &res.weights), 0, "the check sees the fixed bows come away");
}

#[test]
fn the_check_sees_bows_that_float_off() {
    // Bound to the hips, the bows stay behind when a leg moves.
    let bad = rig("DEF-spine");
    assert!(gap_growth(&bad, &bad.model.weights) > 5.0, "the fixture's bows do not float off");
    assert_eq!(adrift(&bad, &bad.model.weights), 2, "the check missed bows left behind by the legs");
    let torn = owner::torn(&bad.model, &bad.ctx, &bad.model.weights, false);
    assert!(bad.bows.iter().all(|&v| torn[v]), "floating bows do not count as torn skin");
    // Bound to the shins they sit on, nothing is found.
    let good = rig("shin");
    assert_eq!(adrift(&good, &good.model.weights), 0, "the check flags bows that stay on their shins");
}
