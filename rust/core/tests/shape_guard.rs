//! The guard on the posed surface (`shape::guard`): what it keeps of a
//! change is the change's, what it puts back is the input's, and a change
//! that mends no tears may not leave a pose with more stretched or torn
//! skin than the input (past the slack, once for each patch kept).

use weightforge_core::fixtures;
use weightforge_core::metrics::{Ctx, CtxOpts};
use weightforge_core::owner;
use weightforge_core::scene::{Model, Weights};
use weightforge_core::shape::{self, PoseShape};

fn model(fault: &str) -> Model {
    Model::from_glb(fixtures::to_glb(&fixtures::build(fault))).unwrap()
}

/// The largest rise of a pose's stretched skin (torn counted four times),
/// in slacks (0.2 cm^2 off: the rows are rounded).
fn slacks_over(before: &[PoseShape], after: &[PoseShape]) -> f64 {
    before
        .iter()
        .zip(after)
        .map(|(b, a)| (a.weight() - b.weight() - 0.2) / shape::slack(shape::S_STRAINED, b.weight()))
        .fold(f64::MIN, f64::max)
}

/// How many patches (connected areas of changed weights) `w` holds.
fn patches(m: &Model, w: &Weights) -> f64 {
    let changed: Vec<bool> = (0..m.nverts()).map(|v| w[v] != m.weights[v]).collect();
    owner::areas(m, &changed).len() as f64
}

fn torn_cm2(m: &Model, ctx: &Ctx, w: &Weights) -> f64 {
    let k = owner::BODY_M / owner::height(m);
    let (t, a) = (owner::torn(m, ctx, w, false), owner::vertex_areas(m));
    (0..m.nverts()).filter(|&v| t[v]).map(|v| a[v]).sum::<f64>() * k * k * 1e4
}

const WEIGHT_FAULTS: &[&str] = &["noise", "bleed", "no_elbow_falloff", "elbow_collapse", "knee_wide_falloff"];

#[test]
fn a_change_that_mends_nothing_may_not_stretch_a_pose() {
    let m = model("clean");
    let ctx = Ctx::new(&m, &CtxOpts::default());
    let before = shape::by_pose(&m, &ctx, &m.weights);
    assert!(torn_cm2(&m, &ctx, &m.weights) < 1e-9, "the clean mannequin has tears: nothing to learn here");
    let mut put_back = 0;
    for fault in WEIGHT_FAULTS {
        let bad = model(fault);
        assert_eq!(bad.nverts(), m.nverts(), "{fault}");
        let g = shape::guard(&m, &[(&ctx, false)], &m.weights, &bad.weights);
        for (v, wv) in g.weights.iter().enumerate() {
            assert!(*wv == m.weights[v] || *wv == bad.weights[v], "{fault}: vertex {v} is neither the input's nor the change's");
        }
        // The input has no tears, so no patch has anything to trade with.
        assert!(g.traded.is_empty(), "{fault}: {:?}", g.traded);
        // Each patch kept is within the slack in every pose.
        let (kept, worst) = (patches(&m, &g.weights).max(1.0), slacks_over(&before, &shape::by_pose(&m, &ctx, &g.weights)));
        assert!(worst <= kept, "{fault}: a pose is {worst:.1} slacks over with {kept} patches kept");
        // A change further over than all its patches' slack together lost a patch.
        if slacks_over(&before, &shape::by_pose(&m, &ctx, &bad.weights)) > patches(&m, &bad.weights) {
            assert!(!g.back.is_empty(), "{fault}: a pose got worse and nothing was put back");
            assert!(g.back.iter().all(|b| !b.part.is_empty() && b.why.contains(" skin")), "{:?}", g.back);
            put_back += 1;
        }
    }
    assert!(put_back > 0, "no fault made a pose worse: the test shows nothing");
}

/// Torn skin is not for trading: whatever a change mends, what is kept of
/// it adds no more torn skin to a pose than the torn slack for each patch
/// kept. One fault's weights stand in for a repair of another's.
#[test]
fn no_change_is_kept_for_tearing_skin() {
    for from in WEIGHT_FAULTS {
        let bad = model(from);
        let ctx = Ctx::new(&bad, &CtxOpts::default());
        let before = shape::by_pose(&bad, &ctx, &bad.weights);
        for to in WEIGHT_FAULTS.iter().filter(|t| *t != from) {
            let g = shape::guard(&bad, &[(&ctx, false)], &bad.weights, &model(to).weights);
            let kept = patches(&bad, &g.weights).max(1.0);
            let faces = shape::Faces::new(&bad, ctx.th.stretch);
            for (b, a) in before.iter().zip(&shape::by_pose(&bad, &ctx, &g.weights)) {
                let over = (a.torn_cm2 - b.torn_cm2 - 0.2) / shape::torn_slack(&faces, b.torn_cm2);
                assert!(
                    over <= kept,
                    "{from} -> {to}, {}: torn skin {} -> {} cm2 with {kept} patches kept",
                    b.pose,
                    b.torn_cm2,
                    a.torn_cm2
                );
            }
        }
    }
}

#[test]
fn a_repair_that_stretches_no_pose_is_kept_whole() {
    let clean = model("clean");
    for fault in WEIGHT_FAULTS {
        let bad = model(fault);
        let ctx = Ctx::new(&bad, &CtxOpts::default());
        let before = shape::by_pose(&bad, &ctx, &bad.weights);
        if shape::worse(&before, &shape::by_pose(&bad, &ctx, &clean.weights)).is_some() {
            continue;
        }
        let g = shape::guard(&bad, &[(&ctx, false)], &bad.weights, &clean.weights);
        assert!(g.back.is_empty(), "{fault}: {:?}", g.back);
        assert!(g.weights == clean.weights, "{fault}: a harmless repair was changed");
    }
}

/// A patch that tears at one end gives back that end, not the repair at
/// the other: a repair reaching from an arm to the chest went back whole
/// for 112 cm^2 torn at one end of it (2026-12-11).
#[test]
fn a_patch_that_tears_at_one_end_keeps_the_rest() {
    // The input: the left elbow with no falloff. The change: the clean
    // arm (the repair) and, in the same patch, a ring of the upper arm
    // bound to the hand (the tear).
    let bad = model("no_elbow_falloff");
    let clean = model("clean");
    let ctx = Ctx::new(&bad, &CtxOpts::default());
    let j = |n: &str| bad.skel.joint_by_name(n).unwrap();
    let (ua, fa, hand) = (j("DEF-upper_arm.L"), j("DEF-forearm.L"), j("DEF-hand.L"));
    let (head, tail) = (bad.skel.head[ua], bad.skel.tail[ua]);
    let len = (tail - head).len();
    let mut w = bad.weights.clone();
    let (mut tear, mut mend) = (Vec::new(), Vec::new());
    for (v, wv) in w.iter_mut().enumerate() {
        if !bad.weights[v].iter().any(|e| e.0 as usize == ua || e.0 as usize == fa) {
            continue;
        }
        let t = (bad.rest[v] - head).dot((tail - head) / len) / len;
        let pure = bad.weights[v].iter().any(|e| e.0 as usize == ua && e.1 > 0.9);
        if (0.35..0.50).contains(&t) && pure {
            *wv = vec![(hand as u32, 1.0)];
            tear.push(v);
        } else if clean.weights[v] != bad.weights[v] {
            *wv = clean.weights[v].clone();
            mend.push(v);
        } else if t >= 0.50 {
            // Skin between the two, changed by a hair: one patch.
            let mut vw = bad.weights[v].clone();
            let top = (0..vw.len()).max_by(|&a, &b| vw[a].1.total_cmp(&vw[b].1)).unwrap();
            let to = if vw[top].0 as usize == ua { fa as u32 } else { ua as u32 };
            vw[top].1 -= 0.001;
            match vw.iter_mut().find(|e| e.0 == to) {
                Some(e) => e.1 += 0.001,
                None => vw.push((to, 0.001)),
            }
            *wv = vw;
        }
    }
    // The patch the tear lies in, and the repair inside the same patch.
    let changed: Vec<bool> = (0..bad.nverts()).map(|v| w[v] != bad.weights[v]).collect();
    let all = owner::areas(&bad, &changed);
    let patch = all.iter().find(|p| p.contains(&(tear[0] as u32))).expect("the tear's patch");
    let inside = tear.iter().filter(|v| patch.contains(&(**v as u32))).count();
    assert_eq!(
        inside,
        tear.len(),
        "the fixture's tear is in more than one patch ({} patches, sizes {:?})",
        all.len(),
        all.iter().map(|p| p.len()).collect::<Vec<_>>()
    );
    mend.retain(|v| patch.contains(&(*v as u32)));
    assert!(tear.len() >= 8 && mend.len() >= 8, "the fixture: {} torn, {} mended in one patch", tear.len(), mend.len());
    let g = shape::guard(&bad, &[(&ctx, false)], &bad.weights, &w);
    let back = tear.iter().filter(|&&v| g.weights[v] == bad.weights[v]).count();
    assert_eq!(back, tear.len(), "{back} of {} torn vertices got the input back", tear.len());
    let kept = mend.iter().filter(|&&v| g.weights[v] == clean.weights[v]).count();
    assert!(kept * 5 >= mend.len() * 4, "only {kept} of {} repaired vertices were kept", mend.len());
    assert!(!g.back.is_empty() && g.back.iter().all(|b| b.why.contains("torn skin")), "{:?}", g.back);
}
