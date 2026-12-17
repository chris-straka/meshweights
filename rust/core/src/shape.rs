//! What the posed skin itself does, pose by pose: the area of faces
//! stretched past 2x and torn past the stretch limit (3.5x), which are
//! judged, and the area crushed to under a quarter, which is only told.
//!
//! The headline's tears (`owner.rs`) are mostly rules about which bone a
//! piece of skin follows. A repair can satisfy those rules and still leave
//! the surface worse: on five generated characters (2026-12-09) `fix`
//! took tears from about 4% to about 2% while a web of stretched skin
//! grew under a raised arm and a thigh came through its tunic, and
//! close-up renders of the same poses before and after showed it. These
//! numbers are read off the posed surface alone, so they move when the
//! picture moves. `check` reports them per pose; `fix` puts back every
//! change that adds more stretched skin to a pose than it is worth
//! ([`guard`]).
//!
//! What the same renders showed of each number: a large rise in stretched
//! area was a web anyone sees (168 -> 424 cm^2 under a raised arm); a
//! rise of 60 to 110 cm^2 came with smoother shading and a notch gone,
//! so it reads as a trade, not as damage. More crushed area did not show at all in the two cases looked
//! at (29 -> 84 cm^2 behind a bent knee, 120 -> 168 cm^2 in a crouch: the
//! faces lie inside the fold), though less of it came with a dent gone
//! (148 -> 63 cm^2 on a tunic's skirt): it is reported, never judged.
//!
//! Areas are rest-pose areas in cm^2 on a 1.75 m body.

use crate::math::Vec3;
use crate::metrics::Ctx;
use crate::owner::{BODY_M, height};
use crate::scene::{Model, Weights};
use rayon::prelude::*;
use serde::Serialize;

/// A face is stretched when an edge is this many times its rest length.
pub const STRAINED: f64 = 2.0;
/// A face is crushed when its area is under this share of its rest area.
pub const CRUSHED: f64 = 0.25;

pub const S_STRAINED: u8 = 1;
pub const S_TORN: u8 = 2;
pub const S_CRUSHED: u8 = 4;
/// What a repair is judged by.
const JUDGED: [(u8, &str); 2] = [(S_TORN, "torn"), (S_STRAINED, "stretched")];

/// The posed skin of one pose.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PoseShape {
    pub pose: String,
    /// Faces with an edge past 2x its rest length (the torn ones too).
    pub stretched_cm2: f64,
    /// Faces with an edge past the stretch limit (3.5x).
    pub torn_cm2: f64,
    /// Faces under a quarter of their rest area.
    pub crushed_cm2: f64,
    /// The body part holding most of it.
    pub part: String,
}

impl PoseShape {
    /// One number to rank poses by: torn skin counts four times, crushed
    /// skin not at all.
    pub fn weight(&self) -> f64 {
        self.stretched_cm2 + 3.0 * self.torn_cm2
    }
    fn of(&self, bit: u8) -> f64 {
        match bit {
            S_TORN => self.torn_cm2,
            S_STRAINED => self.stretched_cm2,
            _ => self.crushed_cm2,
        }
    }
}

/// Rest lengths and areas of every face.
pub struct Faces {
    /// cm^2 on a 1.75 m body.
    pub cm2: Vec<f64>,
    edge: Vec<[f64; 3]>,
    area: Vec<f64>,
    torn: f64,
}

/// The flagged faces of one pose: (face, flags).
pub type Flags = Vec<(u32, u8)>;

impl Faces {
    /// Two middling faces of this mesh, in cm^2.
    pub fn two(&self) -> f64 {
        let mut a = self.cm2.clone();
        a.sort_by(f64::total_cmp);
        2.0 * a.get(a.len() / 2).copied().unwrap_or(0.0)
    }

    /// `torn`: the stretch limit (`metrics::Thresholds::stretch`).
    pub fn new(model: &Model, torn: f64) -> Faces {
        let k = BODY_M / height(model);
        let mut edge = Vec::with_capacity(model.tris.len());
        let mut area = Vec::with_capacity(model.tris.len());
        for t in &model.tris {
            let (a, b, c) = (model.rest[t[0] as usize], model.rest[t[1] as usize], model.rest[t[2] as usize]);
            edge.push([(b - a).len(), (c - b).len(), (a - c).len()]);
            area.push(0.5 * (b - a).cross(c - a).len());
        }
        let cm2 = area.iter().map(|a| a * k * k * 1e4).collect();
        Faces { cm2, edge, area, torn }
    }

    /// The faces stretched, torn or crushed at these positions.
    pub fn flags(&self, model: &Model, posed: &[Vec3]) -> Flags {
        let mut out = Vec::new();
        for (i, t) in model.tris.iter().enumerate() {
            let e0 = self.edge[i];
            if self.area[i] <= 1e-14 || e0.iter().any(|&x| x <= 1e-9) {
                continue;
            }
            let (a, b, c) = (posed[t[0] as usize], posed[t[1] as usize], posed[t[2] as usize]);
            let e = [(b - a).len(), (c - b).len(), (a - c).len()];
            let r = (e[0] / e0[0]).max(e[1] / e0[1]).max(e[2] / e0[2]);
            let ar = 0.5 * (b - a).cross(c - a).len() / self.area[i];
            let mut f = 0u8;
            if r > STRAINED {
                f |= S_STRAINED;
            }
            if r > self.torn {
                f |= S_TORN;
            }
            if ar < CRUSHED {
                f |= S_CRUSHED;
            }
            if f != 0 {
                out.push((i as u32, f));
            }
        }
        out
    }

    fn total(&self, flags: &Flags, bit: u8) -> f64 {
        flags.iter().filter(|x| x.1 & bit != 0).map(|x| self.cm2[x.0 as usize]).sum()
    }
}

/// The flagged faces of every pose of a group under weights `w`.
pub fn measure(model: &Model, ctx: &Ctx, faces: &Faces, w: &Weights) -> Vec<Flags> {
    (0..ctx.poses.len()).into_par_iter().map(|p| faces.flags(model, &crate::skin::lbs(model, &ctx.mats[p], w))).collect()
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0 + 0.0
}

/// One row per pose (every pose, in the group's order).
pub fn rows(model: &Model, ctx: &Ctx, faces: &Faces, per: &[Flags]) -> Vec<PoseShape> {
    per.iter()
        .enumerate()
        .map(|(p, fl)| {
            let mut by = vec![0.0f64; ctx.regions.len()];
            for &(f, _) in fl {
                by[ctx.vregion[model.tris[f as usize][0] as usize] as usize] += faces.cm2[f as usize];
            }
            let part = by
                .iter()
                .enumerate()
                .filter(|x| *x.1 > 0.0)
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(r, _)| ctx.regions[r].label.clone())
                .unwrap_or_default();
            PoseShape {
                pose: ctx.poses[p].name.clone(),
                stretched_cm2: round1(faces.total(fl, S_STRAINED)),
                torn_cm2: round1(faces.total(fl, S_TORN)),
                crushed_cm2: round1(faces.total(fl, S_CRUSHED)),
                part,
            }
        })
        .collect()
}

/// The posed skin of every pose of a group under weights `w`.
pub fn by_pose(model: &Model, ctx: &Ctx, w: &Weights) -> Vec<PoseShape> {
    let faces = Faces::new(model, ctx.th.stretch);
    rows(model, ctx, &faces, &measure(model, ctx, &faces, w))
}

/// How much more of a kind a pose may show before it counts as worse:
/// torn skin 10% or 2 cm^2, stretched skin 15% or 5 cm^2 (one or two
/// faces of a low-poly body flip in and out at the line).
pub fn slack(bit: u8, before: f64) -> f64 {
    if bit == S_TORN { (0.1 * before).max(2.0) } else { (0.15 * before).max(5.0) }
}

/// The torn skin a patch may add to a pose that holds `before` of it: the
/// slack, and never less than two faces of the mesh (a body of 2,000
/// vertices has faces of 5 to 10 cm^2: one flipping over the line is not
/// a tear made).
pub fn torn_slack(faces: &Faces, before: f64) -> f64 {
    slack(S_TORN, before).max(faces.two())
}

/// Whether `after` is worse than `before` in some pose, and the first such
/// pose in words.
pub fn worse(before: &[PoseShape], after: &[PoseShape]) -> Option<String> {
    for (b, a) in before.iter().zip(after) {
        for (bit, word) in JUDGED {
            if a.of(bit) > b.of(bit) + slack(bit, b.of(bit)) {
                return Some(format!("{}: {word} skin {:.0} -> {:.0} cm\u{b2}", b.pose, b.of(bit), a.of(bit)));
            }
        }
    }
    None
}

/// A change put back by [`guard`], or kept as a trade.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PutBack {
    /// The body part, in words.
    pub part: String,
    /// The pose that got worse with the change, and by how much.
    pub why: String,
    #[serde(skip)]
    pub verts: usize,
}

/// What a guarded repair comes to.
pub struct Guarded {
    pub weights: Weights,
    /// Patches given the input's weights back.
    pub back: Vec<PutBack>,
    /// Patches kept though some pose shows more stretched skin with them,
    /// because they take more than twice that much skin out of the tears
    /// and tear none (`why`: the pose that pays most).
    pub traded: Vec<PutBack>,
}

/// How a face counts toward a pose's damage: stretched 1, torn 4.
fn weight_of(flags: u8) -> f64 {
    (flags & S_STRAINED != 0) as u8 as f64 + 3.0 * (flags & S_TORN != 0) as u8 as f64
}

/// A repair judged by the posed surface, patch by patch (a patch: a
/// connected area of changed weights). In every pose of the poses and of
/// the game's clips, the stretched skin a patch adds (torn skin counted
/// four times; skin it un-stretches taken off) may be no more than the
/// slack (`slack`) plus half the skin it takes out of the tears (the
/// failing findings, on it and its rim). Torn skin is not for trading: a
/// patch that adds more of it to a pose than `torn_slack` goes back
/// whatever it mends (a patch kept for mending a shin's tears had opened
/// a hole at the hip in a crouch). A patch over either gives back the
/// skin that pays for it (the faces that stretch or tear more, and two
/// rings round them) and is judged again; a patch still over after four
/// rounds, or one that mostly pays, gets the input's weights back whole.
/// Skin put back is exactly the input there, so the rounds end, and what
/// is kept has passed the same test as before.
///
/// Half: on the characters this was set on (2026-12-09) a repair that
/// took 130 cm^2 of an upper arm out of the tears for a 256 cm^2 web under
/// the raised arm looked worse, and one that took some 190 cm^2 of a thigh
/// out for 113 cm^2 more stretched skin in a crouch looked a little
/// better: a trade is taken only when it is clearly in favour.
pub fn guard(model: &Model, groups: &[(&Ctx, bool)], input: &Weights, output: &Weights) -> Guarded {
    let none = |w: &Weights| Guarded { weights: w.clone(), back: Vec::new(), traded: Vec::new() };
    let Some(&(rctx, _)) = groups.first() else { return none(output) };
    let nv = model.nverts();
    if !(0..nv).any(|v| input[v] != output[v]) {
        return none(output);
    }
    let k = BODY_M / height(model);
    let vcm2: Vec<f64> = crate::owner::vertex_areas(model).iter().map(|a| a * k * k * 1e4).collect();
    let faces = Faces::new(model, rctx.th.stretch);
    let before: Vec<Vec<Flags>> = groups.iter().map(|&(c, _)| measure(model, c, &faces, input)).collect();
    let torn_in: Vec<Vec<bool>> = groups.iter().map(|&(c, m)| crate::owner::torn(model, c, input, m)).collect();
    let mut cur = output.clone();
    let torn_of = |fl: u8| (fl & S_TORN != 0) as u8 as f64;
    let mut dense = vec![0u8; model.tris.len()];
    // Why each vertex put back was put back (an index into `reasons`).
    let mut reasons: Vec<String> = Vec::new();
    let mut put_back: Vec<Option<usize>> = vec![None; nv];
    let mut traded: Vec<PutBack> = Vec::new();
    let name = |vs: &[u32]| {
        let mut votes = vec![0usize; rctx.regions.len()];
        for &v in vs {
            votes[rctx.vregion[v as usize] as usize] += 1;
        }
        let r = (0..votes.len()).max_by_key(|&r| votes[r]).unwrap_or(0);
        rctx.regions.get(r).map(|x| x.label.clone()).unwrap_or_default()
    };
    // A patch over its allowance first loses only the skin that pays for
    // it (the faces that stretch or tear more, and the rings round them):
    // a repair of 600 vertices from an arm to the chest went back whole
    // for 112 cm^2 torn at one end of it (2026-12-11). What is left is
    // judged again like any patch; after `TRIMS` rounds, or when the skin
    // that pays is most of the patch, the whole patch goes back.
    const TRIMS: usize = 4;
    const RINGS: usize = 2;
    for round in 0.. {
        let changed: Vec<bool> = (0..nv).map(|v| input[v] != cur[v]).collect();
        let patches = crate::owner::areas(model, &changed);
        if patches.is_empty() {
            break;
        }
        let mut patch_of = vec![usize::MAX; nv];
        for (i, vs) in patches.iter().enumerate() {
            for &v in vs {
                patch_of[v as usize] = i;
            }
        }
        // A patch and its rim: the skin whose tears its change can mend.
        let reach: Vec<Vec<u32>> = patches
            .iter()
            .map(|vs| {
                let mut r: Vec<u32> = vs.iter().copied().chain(vs.iter().flat_map(|&v| model.adj[v as usize].iter().copied())).collect();
                r.sort_unstable();
                r.dedup();
                r
            })
            .collect();
        // (patch, over by, reason) for every patch over its allowance, and
        // the faces that pay for it.
        let mut over: Vec<(usize, f64, String)> = Vec::new();
        let mut paying: Vec<Vec<u32>> = vec![Vec::new(); patches.len()];
        let mut trade: Vec<Option<(f64, String)>> = vec![None; patches.len()];
        for (g, &(c, m)) in groups.iter().enumerate() {
            let now = measure(model, c, &faces, &cur);
            let torn_now = crate::owner::torn(model, c, &cur, m);
            let gain: Vec<f64> = reach
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|&v| vcm2[v as usize] * (torn_in[g][v as usize] as u8 as f64 - torn_now[v as usize] as u8 as f64))
                        .sum::<f64>()
                })
                .collect();
            for (p, (was_p, now_p)) in before[g].iter().zip(&now).enumerate() {
                if was_p == now_p {
                    continue;
                }
                for &(f, fl) in was_p {
                    dense[f as usize] = fl;
                }
                let mut cost = vec![0.0f64; patches.len()];
                let mut ripped = vec![0.0f64; patches.len()];
                // Faces of this pose that got worse: (patch, face, torn more).
                let mut worse_faces: Vec<(usize, u32, bool)> = Vec::new();
                let patch_at = |f: u32| model.tris[f as usize].iter().map(|&v| patch_of[v as usize]).find(|&pi| pi != usize::MAX);
                for &(f, fl) in now_p {
                    if let Some(pi) = patch_at(f) {
                        let more = weight_of(fl) - weight_of(dense[f as usize]);
                        let more_torn = torn_of(fl) - torn_of(dense[f as usize]);
                        cost[pi] += faces.cm2[f as usize] * more;
                        ripped[pi] += faces.cm2[f as usize] * more_torn;
                        if more > 0.0 {
                            worse_faces.push((pi, f, more_torn > 0.0));
                        }
                    }
                    dense[f as usize] = 0;
                }
                // Faces flagged before and not now (those still set).
                for &(f, _) in was_p {
                    if dense[f as usize] != 0 {
                        if let Some(pi) = patch_at(f) {
                            cost[pi] -= faces.cm2[f as usize] * weight_of(dense[f as usize]);
                            ripped[pi] -= faces.cm2[f as usize] * torn_of(dense[f as usize]);
                        }
                        dense[f as usize] = 0;
                    }
                }
                let was_all: f64 = was_p.iter().map(|x| faces.cm2[x.0 as usize] * weight_of(x.1)).sum();
                let free = slack(S_STRAINED, was_all);
                let was_torn: f64 = was_p.iter().map(|x| faces.cm2[x.0 as usize] * torn_of(x.1)).sum();
                let free_torn = torn_slack(&faces, was_torn);
                for (pi, &cst) in cost.iter().enumerate() {
                    let name = &c.poses[p].name;
                    if ripped[pi] > free_torn {
                        // Ahead of every stretched-skin reason for the patch.
                        let says = format!("{name}: {:.0} cm\u{b2} more torn skin (past {:.1}x)", ripped[pi], rctx.th.stretch);
                        over.push((pi, 1e12 + ripped[pi], says));
                        paying[pi].extend(worse_faces.iter().filter(|x| x.0 == pi && x.2).map(|x| x.1));
                        continue;
                    }
                    if cst <= free {
                        continue;
                    }
                    let mended = gain[pi].max(0.0);
                    let says = format!("{name}: {cst:.0} cm\u{b2} more stretched skin, {mended:.0} cm\u{b2} less torn");
                    if cst > free + 0.5 * mended {
                        over.push((pi, cst - free - 0.5 * mended, says));
                        paying[pi].extend(worse_faces.iter().filter(|x| x.0 == pi).map(|x| x.1));
                    } else if trade[pi].as_ref().is_none_or(|t| cst > t.0) {
                        trade[pi] = Some((cst, says));
                    }
                }
            }
        }
        if over.is_empty() {
            for (i, vs) in patches.iter().enumerate() {
                if let Some((_, r)) = &trade[i] {
                    let part = name(vs);
                    match traded.iter_mut().find(|b| b.part == part) {
                        Some(b) => b.verts += vs.len(),
                        None => traded.push(PutBack { part, why: r.clone(), verts: vs.len() }),
                    }
                }
            }
            break;
        }
        // The reason kept for a patch is the pose it is furthest over in.
        over.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
        let mut why: Vec<Option<usize>> = vec![None; patches.len()];
        for (pi, _, reason) in over {
            if why[pi].is_none() {
                reasons.push(reason);
                why[pi] = Some(reasons.len() - 1);
            }
        }
        for (pi, vs) in patches.iter().enumerate() {
            let Some(reason) = why[pi] else { continue };
            // The skin that pays, and the rings round it, inside the patch.
            let mut cut = vec![false; nv];
            let mut front: Vec<u32> = Vec::new();
            for &f in &paying[pi] {
                for &v in &model.tris[f as usize] {
                    if patch_of[v as usize] == pi && !cut[v as usize] {
                        cut[v as usize] = true;
                        front.push(v);
                    }
                }
            }
            for _ in 0..RINGS {
                let mut next = Vec::new();
                for &v in &front {
                    for &n in &model.adj[v as usize] {
                        if patch_of[n as usize] == pi && !cut[n as usize] {
                            cut[n as usize] = true;
                            next.push(n);
                        }
                    }
                }
                front = next;
            }
            let n_cut = vs.iter().filter(|&&v| cut[v as usize]).count();
            let whole = round >= TRIMS || n_cut == 0 || 2 * n_cut >= vs.len();
            for &v in vs {
                if whole || cut[v as usize] {
                    cur[v as usize] = input[v as usize].clone();
                    put_back[v as usize] = Some(reason);
                }
            }
        }
    }
    // What went back, by part: skin still changed is not "left alone".
    let gone: Vec<bool> = (0..nv).map(|v| put_back[v].is_some() && cur[v] == input[v]).collect();
    let mut back: Vec<PutBack> = Vec::new();
    for vs in crate::owner::areas(model, &gone) {
        let mut votes: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
        for &v in &vs {
            if let Some(r) = put_back[v as usize] {
                *votes.entry(r).or_default() += 1;
            }
        }
        let Some(reason) = votes.into_iter().max_by_key(|x| (x.1, std::cmp::Reverse(x.0))).map(|x| x.0) else { continue };
        let part = name(&vs);
        match back.iter_mut().find(|b| b.part == part) {
            Some(b) => b.verts += vs.len(),
            None => back.push(PutBack { part, why: reasons[reason].clone(), verts: vs.len() }),
        }
    }
    Guarded { weights: cur, back, traded }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slack_has_a_floor_and_a_share() {
        assert_eq!(slack(S_TORN, 0.0), 2.0);
        assert_eq!(slack(S_TORN, 100.0), 10.0);
        assert_eq!(slack(S_STRAINED, 0.0), 5.0);
        assert_eq!(slack(S_STRAINED, 200.0), 30.0);
    }

    #[test]
    fn worse_names_the_pose_and_the_kind() {
        let row = |s: f64, t: f64, c: f64| PoseShape {
            pose: "crouch".into(),
            stretched_cm2: s,
            torn_cm2: t,
            crushed_cm2: c,
            part: String::new(),
        };
        // Inside the slack, and crushed skin is not judged.
        assert_eq!(worse(&[row(10.0, 0.0, 50.0)], &[row(14.0, 1.9, 155.0)]), None);
        let w = worse(&[row(10.0, 0.0, 50.0)], &[row(40.0, 0.0, 50.0)]).unwrap();
        assert!(w.starts_with("crouch: stretched skin 10 -> 40"), "{w}");
        assert!(worse(&[row(10.0, 0.0, 50.0)], &[row(10.0, 2.5, 50.0)]).unwrap().contains("torn"));
    }
}
