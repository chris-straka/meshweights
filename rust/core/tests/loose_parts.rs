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
    /// The loose parts' vertices, in the order they were added.
    bows: Vec<usize>,
}

/// What hangs at each hip of the clean mannequin, a centimetre off the
/// skin.
#[derive(Clone, Copy, PartialEq)]
enum AtHip {
    /// A ring (a flat loop) bound part to the hips and this much to the
    /// thigh of its side.
    Ring(f64),
    /// A ring bound to the hips, and under it a pot bound to the thigh.
    RingAndPot,
    /// A block lying on the hip: its top bound to the hips, its bottom
    /// mostly to the thigh.
    Block,
}

/// The clean mannequin with that at each hip; the added vertices, the
/// left side's first, a ring's before its pot's.
fn with_at_hips(what: AtHip) -> (Fixture, Vec<Vec3>) {
    let mut f = fixtures::build("clean");
    let mut added = Vec::new();
    for (side, sfx) in [(1.0, "L"), (-1.0, "R")] {
        let j = |n: &str| f.bones.iter().position(|b| b.name == n).unwrap() as u32;
        let (hips, leg) = (j("DEF-spine"), j(&format!("DEF-thigh.{sfx}")));
        // The outermost skin of the hips on this side, above the hip joint.
        let torso = |w: &[(u32, f64)]| w.iter().all(|e| f.bones[e.0 as usize].name.starts_with("DEF-spine"));
        let at = (0..f.body_pos.len())
            .filter(|&v| torso(&f.body_w[v]) && (0.98..1.03).contains(&f.body_pos[v].y) && f.body_pos[v].z.abs() < 0.03)
            .max_by(|&a, &b| (side * f.body_pos[a].x).total_cmp(&(side * f.body_pos[b].x)))
            .expect("skin at the side of the hips");
        let c = Vec3 { x: f.body_pos[at].x + side * 0.01, y: f.body_pos[at].y, z: f.body_pos[at].z };
        let mut add = |f: &mut Fixture, ps: &[Vec3], w: &dyn Fn(Vec3) -> Vec<(u32, f64)>, tris: &[[u32; 3]]| {
            let base = f.body_pos.len() as u32;
            for &p in ps {
                added.push(p);
                f.body_pos.push(p);
                f.body_w.push(w(p));
            }
            f.body_tris.extend(tris.iter().map(|t| [base + t[0], base + t[1], base + t[2]]));
        };
        match what {
            AtHip::Ring(_) | AtHip::RingAndPot => {
                let thigh = if let AtHip::Ring(t) = what { t } else { 0.0 };
                const N: u32 = 8;
                let (mut ps, mut tris) = (Vec::new(), Vec::new());
                for i in 0..N {
                    let a = std::f64::consts::TAU * i as f64 / N as f64;
                    for r in [0.012, 0.02] {
                        ps.push(Vec3 { x: c.x, y: c.y + r * a.cos(), z: c.z + r * a.sin() });
                    }
                    let (a0, a1, b0, b1) = (2 * i, 2 * i + 1, 2 * ((i + 1) % N), 2 * ((i + 1) % N) + 1);
                    tris.extend([[a0, a1, b1], [a0, b1, b0]]);
                }
                add(&mut f, &ps, &|_| vec![(hips, 1.0 - thigh), (leg, thigh)], &tris);
                if what == AtHip::RingAndPot {
                    // Its top half a millimetre under the ring's lowest point.
                    let m = Vec3 { x: c.x, y: c.y - 0.0205 - 0.015, z: c.z };
                    let d = |x: f64, y: f64, z: f64| Vec3 { x: m.x + x, y: m.y + y, z: m.z + z };
                    let ps = [
                        d(0.0, 0.015, 0.0),
                        d(0.002, 0.0, 0.0),
                        d(0.0, 0.0, 0.01),
                        d(-0.002, 0.0, 0.0),
                        d(0.0, 0.0, -0.01),
                        d(0.0, -0.015, 0.0),
                    ];
                    let tris = [[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 1], [5, 2, 1], [5, 3, 2], [5, 4, 3], [5, 1, 4]];
                    add(&mut f, &ps, &|_| vec![(leg, 1.0)], &tris);
                }
            }
            AtHip::Block => {
                let mut ps = Vec::new();
                for x in [-0.006, 0.014] {
                    for y in [0.02, -0.02] {
                        for z in [-0.012, 0.012] {
                            ps.push(Vec3 { x: c.x + side * x, y: c.y + y, z: c.z + z });
                        }
                    }
                }
                let tris = [
                    [0, 1, 3],
                    [0, 3, 2],
                    [4, 6, 7],
                    [4, 7, 5],
                    [0, 4, 5],
                    [0, 5, 1],
                    [2, 3, 7],
                    [2, 7, 6],
                    [0, 2, 6],
                    [0, 6, 4],
                    [1, 5, 7],
                    [1, 7, 3],
                ];
                let top = c.y;
                add(&mut f, &ps, &|p| if p.y > top { vec![(hips, 1.0)] } else { vec![(hips, 0.3), (leg, 0.7)] }, &tris);
            }
        }
    }
    (f, added)
}

fn rig(bone: &str) -> Rig {
    rig_of(with_bows(bone))
}

fn rig_of((f, bows): (Fixture, Vec<Vec3>)) -> Rig {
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
    found(r, w, "adrift")
}

/// How many failing findings of this kind the check reports.
fn found(r: &Rig, w: &Weights, kind: &str) -> usize {
    let ev = evaluate(&r.model, &r.ctx, w);
    let rep = build("t", &r.model, &r.ctx, &ev);
    let sec = owner::assess(&r.model, &r.ctx, &ev, &rep, w, false, "", Vec::new(), String::new());
    sec.findings.iter().filter(|f| f.kind == kind && f.severity == "fail").count()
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

#[test]
fn fix_brings_rings_home_to_the_hips() {
    // Bound half to the thigh, a ring leaves the hip it hangs on when the
    // leg lifts.
    let r = rig_of(with_at_hips(AtHip::Ring(0.5)));
    assert_eq!(adrift(&r, &r.model.weights), 2, "the check missed rings pulled off the hips by the thighs");
    let res = fix("rings", &r.model, &r.ctx, &FixOpts::default());
    assert_eq!(adrift(&r, &res.weights), 0, "after the fix a ring still comes away from the hip");
    // Each moves as one: a ring does not bend.
    for ring in r.bows.chunks(16) {
        assert!(ring.iter().all(|&v| res.weights[v] == res.weights[ring[0]]), "a ring's vertices do not move as one");
    }
    // The ring went to the hip, not the hip to the ring: the skin under
    // it does not start moving with the leg.
    for l in owner::loose_parts(&r.model, owner::height(&r.model)) {
        for &(_, b, _) in &l.contact {
            let leg =
                |w: &Weights| w[b as usize].iter().filter(|e| r.model.skel.names[e.0 as usize].contains("thigh")).map(|e| e.1).sum::<f64>();
            assert!(
                leg(&res.weights) < leg(&r.model.weights) + 0.05,
                "the skin under a ring took the thigh: {:.2} of its weight",
                leg(&res.weights)
            );
        }
    }
    assert_eq!(res.fix.loose_parts_homed, 2);
    // Rings that hang right are left as they are.
    let good = rig_of(with_at_hips(AtHip::Ring(0.0)));
    assert_eq!(adrift(&good, &good.model.weights), 0, "the check flags rings bound to the hips they hang on");
    let res = fix("rings", &good.model, &good.ctx, &FixOpts::default());
    assert!(good.bows.iter().all(|&v| res.weights[v] == good.model.weights[v]), "the fix changed rings that hung right");
}

#[test]
fn a_pot_comes_home_with_its_ring() {
    // The ring hangs right, on the hips; the pot under it is bound to the
    // thigh it lies against, and leaves its ring when the leg lifts.
    let r = rig_of(with_at_hips(AtHip::RingAndPot));
    let loose = owner::loose_parts(&r.model, owner::height(&r.model));
    assert_eq!(loose.len(), 4, "two rings and two pots");
    assert_eq!(loose.iter().filter(|l| l.host.is_some()).count(), 2, "each pot hangs from its ring, not from the thigh beside it");
    assert_eq!(adrift(&r, &r.model.weights), 2, "the check missed pots leaving their rings");
    let res = fix("pots", &r.model, &r.ctx, &FixOpts::default());
    assert_eq!(adrift(&r, &res.weights), 0, "after the fix a pot still leaves its ring");
    // Ring and pot move together: 16 vertices of ring, then 6 of pot.
    for part in r.bows.chunks(22) {
        assert!(part.iter().all(|&v| res.weights[v] == res.weights[part[0]]), "a pot does not move with its ring");
        assert!(part[..16].iter().all(|&v| res.weights[v] == r.model.weights[v]), "the fix changed a ring that hung right");
    }
}

#[test]
fn a_loose_part_that_bends_moves_as_one() {
    // Its top on the hips and its bottom on the thigh: it stays where it
    // sits, but folds when the leg lifts.
    let r = rig_of(with_at_hips(AtHip::Block));
    assert_eq!(adrift(&r, &r.model.weights), 0, "a block held at its top is not adrift");
    assert_eq!(found(&r, &r.model.weights, "stiff_bends"), 2, "the check missed blocks folding at the hips");
    let res = fix("blocks", &r.model, &r.ctx, &FixOpts::default());
    assert_eq!(found(&r, &res.weights, "stiff_bends"), 0, "after the fix a block still folds");
    assert_eq!(adrift(&r, &res.weights), 0, "after the fix a block comes away from the hip");
    for part in r.bows.chunks(8) {
        assert!(part.iter().all(|&v| res.weights[v] == res.weights[part[0]]), "a block's vertices do not move as one");
    }
}
