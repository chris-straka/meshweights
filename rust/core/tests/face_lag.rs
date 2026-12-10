//! A face partly bound to the neck lags behind the head when it turns
//! (generated rigs: a chin with a quarter to half its weight on the neck).
//! The check must find it, in words, and the fix must give the face back
//! to the head without leaving any pose's skin worse.

use weightforge_core::fix::{FixOpts, fix};
use weightforge_core::fixtures;
use weightforge_core::metrics::{Ctx, CtxOpts};
use weightforge_core::owner::{self, Finding};
use weightforge_core::scene::{Model, normalize_vw};
use weightforge_core::shape;

fn model(f: &fixtures::Fixture) -> Model {
    Model::from_glb(fixtures::to_glb(f)).unwrap()
}

/// The mannequin with the front of its lower head half on the neck bone.
fn chin_on_neck() -> Model {
    let mut f = fixtures::build("clean");
    let neck = f.bones.iter().position(|b| b.name == "DEF-neck").unwrap() as u32;
    let head = f.bones.iter().position(|b| b.name == "DEF-head").unwrap() as u32;
    let mut n = 0;
    for (v, p) in f.body_pos.iter().enumerate() {
        if (1.56..1.68).contains(&p.y) && p.z > 0.02 {
            f.body_w[v] = normalize_vw(vec![(head, 0.5), (neck, 0.5)]);
            n += 1;
        }
    }
    assert!(n > 20, "only {n} face vertices on the mannequin");
    model(&f)
}

fn lagging(m: &Model, ctx: &Ctx, w: &weightforge_core::scene::Weights) -> Vec<Finding> {
    owner::section(m, ctx, w, false).findings.into_iter().filter(|f| f.kind == "face_lags").collect()
}

#[test]
fn a_clean_face_does_not_lag() {
    let m = model(&fixtures::build("clean"));
    let ctx = Ctx::new(&m, &CtxOpts::default());
    let f = lagging(&m, &ctx, &m.weights);
    assert!(f.is_empty(), "{f:?}");
}

#[test]
fn a_chin_half_on_the_neck_is_found_and_named() {
    let m = chin_on_neck();
    let ctx = Ctx::new(&m, &CtxOpts::default());
    let f = lagging(&m, &ctx, &m.weights);
    assert!(!f.is_empty(), "no face_lags finding");
    let worst = &f[0];
    assert_eq!(worst.severity, "fail");
    assert!(worst.worst.starts_with("head_"), "worst in {}", worst.worst);
    assert!(worst.part == "chin and jaw" || worst.part == "face", "{}", worst.part);
    assert!(worst.detail.contains("held back by the neck"), "{}", worst.detail);
    let sec = owner::section(&m, &ctx, &m.weights, false);
    let line = owner::verdict(&[sec]);
    assert!(line.starts_with("bad: ") && line.contains("lags behind the head") && line.contains("head_"), "{line}");
}

#[test]
fn fix_gives_the_face_back_to_the_head_and_no_pose_is_worse() {
    let m = chin_on_neck();
    let ctx = Ctx::new(&m, &CtxOpts::default());
    let area = |f: &[Finding]| f.iter().map(|x| x.area_cm2).sum::<f64>();
    let before = area(&lagging(&m, &ctx, &m.weights));
    let res = fix("chin", &m, &ctx, &FixOpts::default());
    let after = area(&lagging(&m, &ctx, &res.weights));
    assert!(after < 0.2 * before, "lagging face {before} -> {after} cm2");
    // The head poses show no more stretched skin than the lag mended is worth.
    let (sb, sa) = (shape::by_pose(&m, &ctx, &m.weights), shape::by_pose(&m, &ctx, &res.weights));
    for (b, a) in sb.iter().zip(&sa).filter(|(b, _)| b.pose.starts_with("head_")) {
        assert!(a.weight() - b.weight() <= 5.0 + 0.5 * (before - after), "{}: {} -> {}", b.pose, b.weight(), a.weight());
    }
    assert!(res.fix.improved_parts.iter().any(|l| l.contains("lags behind the head")), "{:?}", res.fix.improved_parts);
    assert!(!res.fix.only_worse);
    // Turned off, the face is left as it is.
    let off = fix("chin", &m, &ctx, &FixOpts { hold_face: false, ..FixOpts::default() });
    assert!((area(&lagging(&m, &ctx, &off.weights)) - before).abs() < 1e-6);
}
