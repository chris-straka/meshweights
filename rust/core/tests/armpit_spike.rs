//! Synthetic coarse-mesh single-vertex armpit-spike and open-mesh armpit-sliver
//! regression tests.

use weightforge_core::fix::{self, FixOpts};
use weightforge_core::fixtures::{self, Fixture};
use weightforge_core::math::v3;
use weightforge_core::metrics::{Ctx, CtxOpts, F_STRETCH, evaluate};
use weightforge_core::owner;
use weightforge_core::render::{self, SheetInfo, SheetOpts};
use weightforge_core::report::{build, finding_mask};
use weightforge_core::scene::{Model, normalize_vw};

fn bone(f: &Fixture, name: &str) -> u32 {
    f.bones.iter().position(|b| b.name == name).unwrap() as u32
}

/// Picks the lateral ribcage vertex under the right armpit and an adjacent
/// pure `DEF-upper_arm.R` vertex on the coarse humanoid mannequin.
fn find_rib_and_arm(f: &Fixture) -> (usize, usize, usize) {
    let ua = bone(f, "DEF-upper_arm.R");
    let sp2 = bone(f, "DEF-spine.002");
    let target = f.bones[ua as usize].head + v3(0.0, -0.18, 0.0);
    let rib_v = (0..f.body_pos.len())
        .filter(|&v| f.body_pos[v].x < -0.10 && f.body_w[v].iter().any(|&(j, w)| j == sp2 && w > 0.8))
        .min_by(|&a, &b| (f.body_pos[a] - target).len().total_cmp(&(f.body_pos[b] - target).len()))
        .unwrap();
    let arm_v = (0..f.body_pos.len())
        .filter(|&v| f.body_w[v].iter().any(|&(j, w)| j == ua && w > 0.95))
        .min_by(|&a, &b| (f.body_pos[a] - f.body_pos[rib_v]).len().total_cmp(&(f.body_pos[b] - f.body_pos[rib_v]).len()))
        .unwrap();
    let arm_v2 = f
        .body_tris
        .iter()
        .find_map(|t| {
            if t.contains(&(arm_v as u32)) {
                t.iter().copied().find(|&u| u as usize != arm_v && f.body_w[u as usize].iter().any(|&(j, w)| j == ua && w > 0.9))
            } else {
                None
            }
        })
        .unwrap() as usize;
    (rib_v, arm_v, arm_v2)
}

#[test]
fn coarse_single_vertex_armpit_spike_is_flagged_and_rendered() {
    let mut f = fixtures::build_at("clean", 0.35);
    f.cape_pos.clear();
    f.cape_tris.clear();
    f.cape_w.clear();
    let ua = bone(&f, "DEF-upper_arm.R");
    let sp2 = bone(&f, "DEF-spine.002");
    let (rib_v, arm_v, arm_v2) = find_rib_and_arm(&f);

    // Connect ribcage vertex to the pure upper-arm vertex across one triangle
    // so `arm_v` (1.0 upper_arm) is an immediate neighbor of `rib_v`.
    f.body_tris.push([rib_v as u32, arm_v as u32, arm_v2 as u32]);
    f.body_w[arm_v] = vec![(ua, 1.0)];
    f.body_w[arm_v2] = vec![(ua, 1.0)];
    // Give `rib_v`'s existing chest neighbors a mild blend so only `rib_v` spikes.
    let chest_nbrs: Vec<usize> = f
        .body_tris
        .iter()
        .filter(|t| t.contains(&(rib_v as u32)))
        .flat_map(|t| t.iter().map(|&u| u as usize))
        .filter(|&u| u != rib_v && u != arm_v && u != arm_v2)
        .collect();
    for u in chest_nbrs {
        f.body_w[u] = normalize_vw(vec![(sp2, 0.92), (ua, 0.08)]);
    }
    // Paint ONLY the single coarse ribcage vertex onto upper_arm.R.
    f.body_w[rib_v] = normalize_vw(vec![(ua, 0.99), (sp2, 0.01)]);

    let m = Model::from_glb(fixtures::to_glb(&f)).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts::default());
    let ev = evaluate(&m, &ctx, &m.weights);
    let rep = build("spike", &m, &ctx, &ev);
    let sec = owner::assess(&m, &ctx, &ev, &rep, &m.weights, false, "poses", Vec::new(), String::new());

    // Precondition check: in arm_up.R, `rib_v` does NOT cross D_STRETCH (3.5x).
    let arm_up_idx = ctx.poses.iter().position(|p| p.name == "arm_up.R").unwrap();
    let stretch_in_arm_up = ev.bad_in_pose[arm_up_idx].iter().any(|&(v, fl)| v as usize == rib_v && fl & F_STRETCH != 0);
    assert!(!stretch_in_arm_up, "coarse chest edge should stay below D_STRETCH in arm_up.R");

    // 1. Report + owner must flag the single-vertex spike even below 3 vertices / 3.5x.
    assert!(!rep.pass, "expected report fail on single-vertex spike: {:#?}", rep.findings);
    assert!(rep.findings.iter().any(|f| f.code == "D_SPIKE" && f.severity == "fail"), "missing D_SPIKE: {:#?}", rep.findings);
    let fail_sec = sec.findings.iter().filter(|f| f.severity == "fail" && f.kind != "limb_through").count();
    assert!(fail_sec > 0, "expected owner failing findings > 0: {:#?}", sec.findings);

    // 2. Per-pose evaluation and render mask must highlight `rib_v` in arm_up.R.
    let mask = finding_mask(&ctx, &ev, &rep);
    assert_ne!(mask[rib_v], 0, "finding_mask must include spiked vertex");
    assert!(
        ev.bad_in_pose[arm_up_idx].iter().any(|&(v, fl)| v as usize == rib_v && fl & mask[rib_v] != 0),
        "arm_up.R must record the masked spike vertex: {:?}",
        ev.bad_in_pose[arm_up_idx]
    );

    // 3. Rendered sheet must show non-zero red highlight in ARM_UP.R (not `ARM_UP.R (0)`).
    let info = SheetInfo {
        title: "spike",
        mask: &mask,
        score: rep.score,
        tears: sec.tears_pct,
        pass: rep.pass,
        fails: rep.findings.iter().filter(|f| f.severity == "fail").count(),
    };
    let img = render::sheet(&m, &ctx, &ev, &m.weights, &info, &SheetOpts::default());
    let red_pixels = img.rgb.chunks(3).filter(|p| p[0] > 200 && p[1] < 80 && p[2] < 80).count();
    assert!(red_pixels > 0, "rendered contact sheet must paint the spike red");

    // 4. Fixing the spiked mesh removes the spike cleanly.
    let fixed = fix::fix("spike", &m, &ctx, &FixOpts::default());
    assert!(
        !fixed.report_after.findings.iter().any(|f| f.code == "D_SPIKE"),
        "fix must remove D_SPIKE: {:#?}",
        fixed.report_after.findings
    );
}

#[test]
fn fix_open_mesh_armpit_sliver_does_not_create_spike_or_tank_spine() {
    let mut f = fixtures::build_at("clean", 0.35);
    f.cape_pos.clear();
    f.cape_tris.clear();
    f.cape_w.clear();
    let ua = bone(&f, "DEF-upper_arm.R");
    let sh = bone(&f, "DEF-shoulder.R");
    let sp2 = bone(&f, "DEF-spine.002");
    let sp1 = bone(&f, "DEF-spine.001");
    let (rib_v, arm_v, arm_v2) = find_rib_and_arm(&f);

    // Open the back of the torso so voxel solid becomes untrusted (D_OPEN_MESH)
    // while keeping the lower limbs closed.
    f.body_tris.retain(|t| {
        !t.iter().any(|&i| f.body_pos[i as usize].z < -0.02 && f.body_pos[i as usize].y > 0.85 && f.body_pos[i as usize].y < 1.38)
    });

    // Give `rib_v` torso-heavy blended weights (only 24% upper_arm), even though
    // `arm_v` is nearby in the armpit.
    f.body_w[rib_v] = normalize_vw(vec![(sp2, 0.48), (ua, 0.24), (sh, 0.22), (sp1, 0.06)]);

    // Insert an armpit sliver: two vertices 6 mm apart across the crease with
    // differing `upper_arm` vs `spine` blend so `arms_overhead` stretches > 3.5x.
    let base = (f.body_pos[rib_v] + f.body_pos[arm_v]) * 0.5;
    let s_a = f.body_pos.len() as u32;
    let s_b = s_a + 1;
    f.body_pos.push(base + v3(-0.003, 0.0, 0.01));
    f.body_pos.push(base + v3(0.003, 0.0, 0.01));
    f.body_w.push(normalize_vw(vec![(ua, 0.63), (sh, 0.21), (sp2, 0.16)]));
    f.body_w.push(normalize_vw(vec![(ua, 0.52), (sh, 0.24), (sp2, 0.24)]));
    f.body_tris.push([rib_v as u32, s_a, s_b]);
    f.body_tris.push([s_a, arm_v as u32, arm_v2 as u32]);
    f.body_tris.push([s_b, s_a, arm_v2 as u32]);

    let m = Model::from_glb(fixtures::to_glb(&f)).unwrap();
    let ctx = Ctx::new(&m, &CtxOpts::default());
    let ev = evaluate(&m, &ctx, &m.weights);
    let rep = build("open_sliver", &m, &ctx, &ev);

    assert!(!ctx.geo.solid.trusted, "test setup must be an untrusted open mesh");
    assert!(rep.findings.iter().any(|f| f.code == "D_OPEN_MESH"), "expected D_OPEN_MESH");
    assert!(
        rep.findings.iter().any(|f| f.code == "D_STRETCH" && f.severity == "fail"),
        "expected failing sliver stretch before fix: {:#?}",
        rep.findings
    );
    assert!(!rep.findings.iter().any(|f| f.code == "D_SPIKE"), "unexpected spike before fix");

    let spine_before: Vec<(String, f64)> =
        rep.regions.iter().filter(|r| r.name.contains("spine")).map(|r| (r.name.clone(), r.score)).collect();

    let fixed = fix::fix("open_sliver", &m, &ctx, &FixOpts::default());
    let frep = &fixed.report_after;

    assert!(!frep.findings.iter().any(|f| f.code == "D_SPIKE"), "fix created a spike: {:#?}", frep.findings);
    assert!(
        !frep.findings.iter().any(|f| f.code == "D_STRETCH" && f.severity == "fail" && f.region == "DEF-upper_arm.R"),
        "fix failed to clear upper_arm armpit sliver: {:#?}",
        frep.findings
    );
    for (name, before) in spine_before {
        let after = frep.regions.iter().find(|r| r.name == name).unwrap().score;
        assert!(after >= (before - 8.0).min(85.0) && after >= 80.0, "spine region {name} score tanked: {before:.1} -> {after:.1}");
    }
}
