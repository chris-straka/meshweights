//! A robe to the floor is bound to the trunk, and the leg bones under it
//! carry no weight (the game's robed characters come that way: the legs
//! walk unseen and the robe hangs). The check must not read the robe as
//! skin of the legs it hangs beside, and the fix must leave the legs out:
//! on a robed character it bound the hem to the feet, the rig then read as
//! a body with legs, and the output tore in leg poses nothing had judged
//! (torn skin 1,100 -> 15,200 cm2 on the poses, 2026-12-11).

use weightforge_core::fix::{FixOpts, fix};
use weightforge_core::fixtures::{self, Fixture};
use weightforge_core::metrics::{Ctx, CtxOpts, dead_joints, evaluate};
use weightforge_core::report::build;
use weightforge_core::scene::Model;

const LEG: [&str; 6] = ["DEF-thigh.L", "DEF-shin.L", "DEF-foot.L", "DEF-thigh.R", "DEF-shin.R", "DEF-foot.R"];

/// The mannequin with everything the legs carried given to the hips.
fn robed() -> Fixture {
    let mut f = fixtures::build("clean");
    let hips = f.bones.iter().position(|b| b.name == "DEF-spine").unwrap() as u32;
    let leg: Vec<u32> = LEG.iter().map(|n| f.bones.iter().position(|b| b.name == *n).unwrap() as u32).collect();
    for vw in f.body_w.iter_mut() {
        let moved: f64 = vw.iter().filter(|e| leg.contains(&e.0)).map(|e| e.1).sum();
        if moved > 0.0 {
            vw.retain(|e| !leg.contains(&e.0));
            match vw.iter_mut().find(|e| e.0 == hips) {
                Some(e) => e.1 += moved,
                None => vw.push((hips, moved)),
            }
        }
    }
    f
}

fn model(f: &Fixture) -> Model {
    Model::from_glb(fixtures::to_glb(f)).unwrap()
}

#[test]
fn a_robe_on_the_hips_is_not_skin_of_the_legs_under_it() {
    let m = model(&robed());
    assert!(m.skel.anatomy.notes.iter().any(|n| n.contains("upper body only")), "{:?}", m.skel.anatomy.notes);
    let dead = dead_joints(&m, &m.weights);
    for n in LEG {
        assert!(dead[m.skel.joint_by_name(n).unwrap()], "{n} carries no weight and has none below it");
    }
    let ctx = Ctx::new(&m, &CtxOpts::default());
    // No region is a leg bone's: the robe is the hips' down to its hem.
    for r in &ctx.regions {
        assert!(!LEG.contains(&r.name.as_str()), "region {} is a bone the rig leaves out", r.name);
    }
    let rep = build("robe", &m, &ctx, &evaluate(&m, &ctx, &m.weights));
    let bleed: Vec<_> = rep.findings.iter().filter(|f| f.code == "D_BLEED").map(|f| (&f.region, f.verts)).collect();
    assert!(bleed.is_empty(), "a robe hanging from the hips reads as bleed: {bleed:?}");
}

#[test]
fn the_fix_leaves_the_legs_under_a_robe_without_weight() {
    let m = model(&robed());
    let ctx = Ctx::new(&m, &CtxOpts::default());
    let r = fix("robe", &m, &ctx, &FixOpts::default());
    let leg: Vec<usize> = LEG.iter().map(|n| m.skel.joint_by_name(n).unwrap()).collect();
    let on_legs = r.weights.iter().filter(|vw| vw.iter().any(|e| e.1 > 0.0 && leg.contains(&(e.0 as usize)))).count();
    assert_eq!(on_legs, 0, "{on_legs} vertices were bound to the legs under the robe");
    // The result is the same body: the roles read off its weights are the input's.
    let an = weightforge_core::anatomy::analyze(&m.skel, &m.rest, &r.weights);
    assert_eq!(an.roles, m.skel.anatomy.roles);
}

/// A hand's skin on the thigh is still bleed (the trunk rule is for the
/// trunk a limb hangs from, not for another limb).
#[test]
fn a_hand_on_the_thigh_is_still_bleed() {
    let m = model(&fixtures::build("bleed"));
    let ctx = Ctx::new(&m, &CtxOpts::default());
    let rep = build("bleed", &m, &ctx, &evaluate(&m, &ctx, &m.weights));
    assert!(rep.findings.iter().any(|f| f.code == "D_BLEED" && f.severity == "fail"));
}

/// No fix takes the last skin off a bone: a bone left empty drops out of
/// the body the check reads off the weights (a hooded robe lost its head
/// and neck, and the head poses with them).
#[test]
fn every_bone_that_carried_skin_still_does() {
    let mut rigs: Vec<(String, Model)> = fixtures::FAULTS.iter().map(|f| (f.to_string(), model(&fixtures::build(f)))).collect();
    rigs.push(("robed".into(), model(&robed())));
    // A head held by a handful of vertices, the rest of it on the chest.
    let mut f = fixtures::build("noise");
    let head = f.bones.iter().position(|b| b.name == "DEF-head").unwrap() as u32;
    let chest = f.bones.iter().position(|b| b.name == "DEF-spine.003").unwrap() as u32;
    let mut kept = 0;
    for vw in f.body_w.iter_mut() {
        if vw.iter().any(|e| e.0 == head) {
            kept += 1;
            if kept > 12 {
                *vw = vec![(chest, 1.0)];
            }
        }
    }
    rigs.push(("small head".into(), model(&f)));
    for (name, m) in &rigs {
        let ctx = Ctx::new(m, &CtxOpts::default());
        let r = fix(name, m, &ctx, &FixOpts::default());
        for j in 0..m.njoints() {
            let on = |w: &weightforge_core::scene::Weights| w.iter().any(|vw| vw.iter().any(|e| e.0 as usize == j && e.1 > 0.0));
            assert!(!on(&m.weights) || on(&r.weights), "{name}: {} lost all its skin", m.skel.names[j]);
        }
    }
}
