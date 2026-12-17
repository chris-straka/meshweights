//! Skin beside a limb is not skin round it.
//!
//! On a body standing with its arms down, the flank under the armpit is
//! nearer the upper arm's bone than any other, so it lies in the arm's
//! region. The chest holds it, as it should, and it read as arm skin "not
//! following the upper arm" on nearly every character of today's cast (76
//! findings on 33 of 38 rigs, 2026-12-11; the close-ups show a flank that
//! sits well). Skin with other skin between it and the limb's bone is not
//! judged as round the limb; the arm's own skin still is.

use weightforge_core::fixtures::{self, Fixture};
use weightforge_core::math::Vec3;
use weightforge_core::metrics::{Ctx, CtxOpts};
use weightforge_core::owner::section;
use weightforge_core::scene::{Model, Weights};

const ARM: &str = "DEF-upper_arm.L";
const CHEST: &str = "DEF-spine.002";

/// The left upper arm's bone (head, tail) and its skin's middling distance from it.
fn arm(f: &Fixture) -> (Vec3, Vec3, f64) {
    let b = f.bones.iter().position(|b| b.name == ARM).unwrap();
    let (hd, tl) = (f.bones[b].head, f.bones[b].tail);
    let mut d: Vec<f64> = f
        .body_pos
        .iter()
        .zip(&f.body_w)
        .filter(|(_, w)| w.iter().any(|e| e.0 as usize == b && e.1 > 0.9))
        .map(|(p, _)| weightforge_core::math::segment_distance(*p, hd, tl).1)
        .collect();
    d.sort_by(|a, b| a.total_cmp(b));
    (hd, tl, d[d.len() / 2])
}

/// The clean mannequin's own flank beside its left upper arm (trunk skin
/// in the arm's region, level with the middle of the arm), held by the
/// trunk with a share on the arm, as generated rigs bind it.
fn with_flank() -> (Model, Ctx, Weights, Vec<usize>) {
    let m = Model::from_glb(fixtures::to_glb(&fixtures::build("clean"))).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts { clips: false, ..Default::default() });
    let b = m.skel.joint_by_name(ARM).unwrap();
    let (hd, tl) = (m.skel.head[b], m.skel.tail[b]);
    let len = (tl - hd).len();
    let mut w = m.weights.clone();
    let mut flank = Vec::new();
    for (v, wv) in w.iter_mut().enumerate() {
        let r = ctx.vregion[v] as usize;
        let t = (m.rest[v] - hd).dot((tl - hd) * (1.0 / len)) / len;
        let on_arm: f64 = m.weights[v].iter().filter(|e| e.0 as usize == b).map(|e| e.1).sum();
        if ctx.region_bone[r] == Some(b)
            && (0.3..=0.8).contains(&t)
            && on_arm < 0.05
            && m.skel.seg_dist(b, m.rest[v]) <= 2.0 * ctx.region_radius[r]
        {
            let mut vw: Vec<(u32, f64)> = m.weights[v].iter().map(|e| (e.0, e.1 * 0.7)).collect();
            vw.push((b as u32, 0.3));
            *wv = vw;
            flank.push(v);
        }
    }
    (m, ctx, w, flank)
}

fn not_following(m: &Model, ctx: &Ctx, w: &Weights, among: &[usize]) -> Vec<(String, usize)> {
    section(m, ctx, w, false)
        .findings
        .iter()
        .filter(|f| f.severity == "fail" && f.kind == "not_following")
        .map(|f| (f.part.clone(), f.vertices.iter().filter(|&&v| among.contains(&(v as usize))).count()))
        .filter(|x| x.1 > 0)
        .collect()
}

#[test]
fn a_flank_beside_the_arm_is_not_arm_skin_held_back() {
    let (m, ctx, w, flank) = with_flank();
    assert!(flank.len() >= 8, "the fixture: {} flank vertices in the arm's region", flank.len());
    let behind = flank.iter().filter(|&&v| ctx.behind[v]).count();
    assert!(behind * 4 >= flank.len() * 3, "only {behind} of {} flank vertices have the arm's skin between them and its bone", flank.len());
    let found: usize = not_following(&m, &ctx, &w, &flank).iter().map(|x| x.1).sum();
    assert!(found <= flank.len() - behind, "{found} of {} flank vertices read as arm skin not following the arm", flank.len());
    // And the mannequin's own limb skin, mid-limb, is not behind other skin.
    for role in ["upper_arm.L", "upper_arm.R", "forearm.L", "forearm.R", "thigh.L", "thigh.R", "shin.L", "shin.R"] {
        let b = m.skel.anatomy.roles[role][0];
        let (hd, tl) = (m.skel.head[b], m.skel.tail[b]);
        let len = (tl - hd).len();
        let own: Vec<usize> = (0..m.nverts())
            .filter(|&v| m.weights[v].iter().any(|e| e.0 as usize == b && e.1 > 0.9))
            .filter(|&v| (0.3..=0.8).contains(&((m.rest[v] - hd).dot((tl - hd) * (1.0 / len)) / len)))
            .collect();
        // (The mannequin's limbs are shells pushed into its trunk: a few
        // vertices of an arm lie inside the trunk's shell.)
        let n = own.iter().filter(|&&v| ctx.behind[v]).count();
        assert!(
            own.len() >= 20 && n * 20 <= own.len(),
            "{role}: {n} of {} vertices of the limb's own skin read as behind other skin",
            own.len()
        );
    }
}

#[test]
fn the_arms_own_skin_held_by_the_chest_is_still_not_following() {
    // The arm's own skin on its trunk side, mid-limb, held by the chest.
    let mut f = fixtures::build("clean");
    let j = |n: &str| f.bones.iter().position(|b| b.name == n).unwrap() as u32;
    let (hd, tl, _) = arm(&f);
    let len = (tl - hd).len();
    let arm_j = j(ARM);
    let chest = j(CHEST);
    let mut held = Vec::new();
    for (p, vw) in f.body_pos.iter().zip(f.body_w.iter_mut()) {
        let t = (*p - hd).dot((tl - hd) * (1.0 / len)) / len;
        if !(0.15..0.95).contains(&t) || !vw.iter().any(|e| e.0 == arm_j && e.1 > 0.9) {
            continue;
        }
        // Most on the side toward the trunk and mid-limb, fading out
        // smoothly (a hard edge would read as stretch).
        let off = *p - (hd + (tl - hd) * t);
        let inner = ((-off.x / off.len().max(1e-9) + 0.2) / 1.2).clamp(0.0, 1.0);
        let mid = (std::f64::consts::PI * (t - 0.15) / 0.8).sin().powi(2);
        let share = 1.0 - 0.7 * inner * mid;
        if share < 0.999 {
            *vw = vec![(chest, 1.0 - share), (arm_j, share)];
            if share < 0.6 {
                held.push(*p);
            }
        }
    }
    assert!(held.len() >= 12, "the fixture holds {} vertices", held.len());
    let m = Model::from_glb(fixtures::to_glb(&f)).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts { clips: false, ..Default::default() });
    let held: Vec<usize> = held.iter().map(|p| (0..m.nverts()).find(|&v| (m.rest[v] - *p).len() < 1e-5).unwrap()).collect();
    let found: usize = not_following(&m, &ctx, &m.weights, &held).iter().map(|x| x.1).sum();
    assert!(found * 2 >= held.len(), "only {found} of {} arm vertices held by the chest read as not following", held.len());
}
