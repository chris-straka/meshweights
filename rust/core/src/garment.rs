//! Cloth round the legs and the arms, told by shape.
//!
//! A leg's own skin is a tube round that leg's bones alone. A skirt, a
//! robe or a long tunic is one tube round both legs; a coat tail, a tabard
//! or a pouch hangs beside a leg and goes round neither. Cloth like that
//! has no one bone it belongs to: it must blend the two legs and the hips
//! it hangs from, and whether a blend is good shows in the posed skin
//! (stretch, tears, a limb through it), not in which bones hold it. Read
//! as leg skin, today's clothed characters scored 4 to 30% torn on cloth
//! that hung well at the game camera (38 rigs, 2026-12-11).
//!
//! The same holds on the arms. A wide sleeve is a tube round the arm
//! wider than the arm itself; a shoulder cape hangs beside the arm. Read
//! as arm skin, a wide sleeve's stretch and fold read as the forearm
//! tearing, and a cape's weight on the arm reads as the arm not following.
//!
//! The test is the mesh cut level by level between the ankles and the
//! hips (for the legs), and across each arm from shoulder to wrist (for
//! the arms): every cut is asked which limb's bones pass through it, its
//! shape (closed and round the limb, not the trunk), and how wide it is
//! against the limb's own tube.

use crate::math::Vec3;
use crate::scene::Model;
use std::collections::BTreeMap;

/// What the surface at a vertex goes round, between the ankles and the hips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Wrap {
    /// A leg's own tube, the body above the legs, or not cut at all.
    #[default]
    Own,
    /// One tube round both legs, below where the legs part.
    Both,
    /// Round neither leg, at a height where each leg has its own tube.
    Beside,
}

/// What the surface at a vertex goes round across an arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ArmWrap {
    /// The arm's own tube, or not cut at all.
    #[default]
    Own,
    /// A tube round the arm wider than the arm's own tube (a wide sleeve).
    Sleeve,
    /// Round neither the arm nor the trunk, beside the arm where the arm
    /// has its own tube (a shoulder cape, a hanging sleeve panel).
    Beside,
}

const LEVELS: usize = 200;
/// A tube round both legs is cloth when its cut is this many times the
/// area of the two leg tubes under it.
const WIDER: f64 = 1.5;
/// Levels across each arm, from the shoulder joint to the wrist.
const ARM_LEVELS: usize = 80;
/// A cut round the arm is a sleeve when its radius is this many times the
/// radius of the arm's own tube (at the wrist, where the sleeve ends or the
/// arm is bare): a sleeve wider than that is cloth, a snug sleeve the
/// arm's own skin.
const WIDER_ARM: f64 = 2.0;
/// Where the arm's own tube is read: the last tenth before the wrist (the
/// widest it is there is taken, since a cuff flares a little, a stray loop
/// is narrow, and a hand narrows).
const WRIST_BAND: (f64, f64) = (0.85, 1.0);
/// How far beside the arm axis a cut is read as beside the arm: this many
/// times the arm's own tube radius at that level.
const BESIDE_REACH: f64 = 3.0;

/// Where a leg's bones cross a height, if they do.
fn chain_at(chain: &[Vec3], up: Vec3, y: f64) -> Option<Vec3> {
    chain.windows(2).find_map(|s| {
        let (a, b) = (s[0].dot(up), s[1].dot(up));
        let (lo, hi) = (a.min(b), a.max(b));
        (hi - lo > 1e-12 && y >= lo && y <= hi).then(|| s[0] + (s[1] - s[0]) * ((y - a) / (b - a)))
    })
}

fn find(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        parent[x as usize] = parent[parent[x as usize] as usize];
        x = parent[x as usize];
    }
    x
}

/// The axis of an arm's own cut: its direction, origin, span and the
/// radius of its tube at each level.
#[derive(Clone, Debug)]
struct ArmAxis {
    origin: Vec3,
    dir: Vec3,
    span: f64,
    tube: Vec<Option<f64>>,
}

/// The legs' and arms' cloth: what the surface at each vertex goes round,
/// and how thick each limb's own tube is under it.
#[derive(Clone, Debug, Default)]
pub struct Garment {
    /// Per vertex. All `Own` for a body without two legs.
    pub wrap: Vec<Wrap>,
    /// Per vertex, across either arm.
    pub arm_wrap: Vec<ArmWrap>,
    /// Per leg (left, right) and level: the radius of the leg's own tube
    /// (the circle of its cut's area), where it has one.
    tube: [Vec<Option<f64>>; 2],
    up: Vec3,
    bottom: f64,
    step: f64,
    /// The side of the arm each `arm_wrap` vertex goes round: 0 left,
    /// 1 right, `None` when not arm cloth.
    arm_side: Vec<Option<usize>>,
    /// Per arm side, its axis and tube, and its wrist radius.
    arm_axis: [Option<ArmAxis>; 2],
    arm_wrist: [Option<f64>; 2],
}

impl Garment {
    /// How thick the leg (0 left, 1 right) is at the height of a point at
    /// rest; `None` where the leg has no tube of its own (above the hips,
    /// below the ankles, inside a robe with no legs modelled).
    pub fn leg_radius(&self, side: usize, at_rest: Vec3) -> Option<f64> {
        if self.step <= 0.0 {
            return None;
        }
        let l = ((at_rest.dot(self.up) - self.bottom) / self.step).floor();
        if l < 0.0 {
            return None;
        }
        self.tube[side].get(l as usize).copied().flatten()
    }

    /// How thick the arm (0 left, 1 right) is at the height of a point at
    /// rest; `None` where the arm has no tube of its own.
    pub fn arm_radius(&self, side: usize, at_rest: Vec3) -> Option<f64> {
        let a = self.arm_axis.get(side)?.as_ref()?;
        let step = a.span / ARM_LEVELS as f64;
        if step <= 0.0 {
            return None;
        }
        let y = (at_rest - a.origin).dot(a.dir);
        if y < 0.0 {
            return None;
        }
        let l = ((y / step).floor() as usize).min(ARM_LEVELS - 1);
        a.tube.get(l).copied().flatten()
    }

    /// The radius of the arm's own tube at the wrist (read over the last
    /// tenth before it: the widest closed cut round the arm there).
    pub fn arm_wrist_radius(&self, side: usize) -> Option<f64> {
        self.arm_wrist.get(side).copied().flatten()
    }

    /// Which side an arm-cloth vertex hangs round.
    pub fn arm_cloth_side(&self, v: usize) -> Option<usize> {
        self.arm_side.get(v).copied().flatten()
    }
}

/// Cut the body between the ankles and the hips and across the arms, and
/// read the cloth off it.
pub fn legs(model: &Model) -> Garment {
    let nv = model.nverts();
    let mut out = Garment { wrap: vec![Wrap::Own; nv], arm_wrap: vec![ArmWrap::Own; nv], arm_side: vec![None; nv], ..Default::default() };
    arms(model, &mut out);
    let sk = &model.skel;
    let an = &sk.anatomy;
    let chain = |side: &str| -> Option<Vec<Vec3>> {
        let thigh = *an.roles.get(&format!("thigh.{side}"))?.first()?;
        let shin = *an.roles.get(&format!("shin.{side}"))?.first()?;
        Some(vec![sk.head[thigh], sk.head[shin], sk.tail[shin]])
    };
    let (Some(left), Some(right)) = (chain("L"), chain("R")) else { return out };
    let up = an.up.normalized();
    let e1 = an.up.cross(an.forward).normalized();
    let e2 = up.cross(e1).normalized();
    let top = left[0].dot(up).min(right[0].dot(up));
    let bottom = left[2].dot(up).max(right[2].dot(up));
    if top - bottom <= 1e-9 {
        return out;
    }
    let step = (top - bottom) / LEVELS as f64;
    // Levels sit between grid lines, so no vertex is exactly on one.
    let level_y = |l: usize| bottom + (l as f64 + 0.5) * step;
    let y: Vec<f64> = model.rest.iter().map(|p| p.dot(up)).collect();
    let flat = |p: Vec3| (p.dot(e1), p.dot(e2));

    // One cut per level: a segment per crossing triangle, joined where two
    // triangles share the crossed edge.
    struct Seg {
        tri: u32,
        a: (f64, f64),
        b: (f64, f64),
        edges: [(u32, u32); 2],
    }
    let mut cuts: Vec<Vec<Seg>> = (0..LEVELS).map(|_| Vec::new()).collect();
    for (ti, t) in model.tris.iter().enumerate() {
        if model.parts[model.vpart[t[0] as usize] as usize].piece {
            continue;
        }
        let ys = [y[t[0] as usize], y[t[1] as usize], y[t[2] as usize]];
        let (lo, hi) = (ys[0].min(ys[1]).min(ys[2]), ys[0].max(ys[1]).max(ys[2]));
        if hi < bottom || lo > top {
            continue;
        }
        let l0 = (((lo - bottom) / step - 0.5).ceil().max(0.0)) as usize;
        for (l, cut) in cuts.iter_mut().enumerate().skip(l0) {
            let yl = level_y(l);
            if yl > hi {
                break;
            }
            // The crossed edges, in the triangle's winding order: the cut
            // runs from the edge going up to the edge coming down, so every
            // cut of a closed surface turns the same way.
            let mut going_up = None;
            let mut coming_down = None;
            for k in 0..3 {
                let (i, j) = (t[k] as usize, t[(k + 1) % 3] as usize);
                let (yi, yj) = (y[i], y[j]);
                if (yi > yl) == (yj > yl) {
                    continue;
                }
                let p = model.rest[i] + (model.rest[j] - model.rest[i]) * ((yl - yi) / (yj - yi));
                let e = (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
                if yj > yi {
                    going_up = Some((flat(p), e));
                } else {
                    coming_down = Some((flat(p), e));
                }
            }
            if let (Some((a, ea)), Some((b, eb))) = (going_up, coming_down) {
                cut.push(Seg { tri: ti as u32, a, b, edges: [ea, eb] });
            }
        }
    }

    // Per level: its closed cuts, and which leg's bones pass through each.
    struct Loop {
        tris: Vec<u32>,
        left: bool,
        right: bool,
        /// Enclosed area (signed sum of the cut's segments).
        area: f64,
    }
    let turn = |p: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        let (ax, ay, bx, by) = (a.0 - p.0, a.1 - p.1, b.0 - p.0, b.1 - p.1);
        (ax * by - ay * bx).atan2(ax * bx + ay * by)
    };
    let mut levels: Vec<Vec<Loop>> = Vec::with_capacity(LEVELS);
    for (l, segs) in cuts.iter().enumerate() {
        let yl = level_y(l);
        let (Some(pl), Some(pr)) = (chain_at(&left, up, yl), chain_at(&right, up, yl)) else {
            levels.push(Vec::new());
            continue;
        };
        let (pl, pr) = (flat(pl), flat(pr));
        let mut parent: Vec<u32> = (0..segs.len() as u32).collect();
        let mut by_edge: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for (i, s) in segs.iter().enumerate() {
            for e in s.edges {
                match by_edge.get(&e) {
                    Some(&j) => {
                        let (a, b) = (find(&mut parent, i as u32), find(&mut parent, j));
                        parent[a as usize] = b;
                    }
                    None => {
                        by_edge.insert(e, i as u32);
                    }
                }
            }
        }
        let mut groups: BTreeMap<u32, (Vec<u32>, f64, f64, f64)> = BTreeMap::new();
        for (i, s) in segs.iter().enumerate() {
            let g = groups.entry(find(&mut parent, i as u32)).or_default();
            g.0.push(s.tri);
            g.1 += turn(pl, s.a, s.b);
            g.2 += turn(pr, s.a, s.b);
            g.3 += 0.5 * (s.a.0 * s.b.1 - s.b.0 * s.a.1);
        }
        let round = |a: f64| a.abs() > std::f64::consts::PI;
        levels.push(
            groups.into_values().map(|(tris, a, b, area)| Loop { tris, left: round(a), right: round(b), area: area.abs() }).collect(),
        );
    }

    // The leg tubes a tube round both legs is measured against: the two
    // legs' own cuts at the nearest level at or below it where each leg has
    // one (where the legs part). The trunk above the legs is hardly wider
    // than the two thighs under it (1.0 to 1.3 times their area on the
    // test mannequin and on today's trousered characters); a tunic's skirt,
    // a coat or a robe is 1.7 to 5 times and more.
    let mut legs_below: Vec<Option<f64>> = vec![None; LEVELS];
    let mut last = None;
    for l in 0..LEVELS {
        let biggest = |left: bool| {
            levels[l]
                .iter()
                .filter(|c| c.left == left && c.right != left)
                .map(|c| c.area)
                .fold(None, |m: Option<f64>, a| Some(m.map_or(a, |m| m.max(a))))
        };
        if let (Some(a), Some(b)) = (biggest(true), biggest(false)) {
            last = Some(a + b);
        }
        legs_below[l] = last;
    }
    // The feet's own height above the ankles: half a foot's length.
    let foot = ["foot.L", "foot.R"]
        .iter()
        .filter_map(|r| an.roles.get(*r).and_then(|js| js.first()).map(|&j| (sk.tail[j] - sk.head[j]).len()))
        .fold(0.0, f64::max);
    let feet = if foot > 0.0 { ((0.5 * foot / step).ceil() as usize).min(LEVELS / 4) } else { LEVELS / 8 };
    let mut votes = vec![[0u32; 3]; nv];
    for (l, loops) in levels.iter().enumerate() {
        let through_l = loops.iter().any(|c| c.left);
        let through_r = loops.iter().any(|c| c.right);
        for c in loops {
            let w = match (c.left, c.right) {
                (true, true) => match legs_below[l] {
                    Some(legs) if c.area >= WIDER * legs => 1,
                    // The legs never part (a robe to the floor with no legs
                    // modelled inside): cloth below the hips' own quarter.
                    None if l < LEVELS * 3 / 4 => 1,
                    _ => 0,
                },
                // Beside the legs, where both legs are inside something else
                // (their own tubes or a skirt): a bone outside its own leg
                // makes no cloth of that leg. Not at the feet: an instep
                // rises beside its own ankle.
                (false, false) if through_l && through_r && l >= feet => 2,
                _ => 0,
            };
            for &t in &c.tris {
                for &v in &model.tris[t as usize] {
                    votes[v as usize][w] += 1;
                }
            }
        }
    }
    let own_radius = |left: bool| -> Vec<Option<f64>> {
        levels
            .iter()
            .map(|loops| {
                loops
                    .iter()
                    .filter(|c| c.left == left && c.right != left)
                    .map(|c| c.area)
                    .fold(None, |m: Option<f64>, a| Some(m.map_or(a, |m| m.max(a))))
                    .map(|a| (a / std::f64::consts::PI).sqrt())
            })
            .collect()
    };
    out.tube = [own_radius(true), own_radius(false)];
    out.up = up;
    out.bottom = bottom;
    out.step = step;
    for (v, n) in votes.iter().enumerate() {
        out.wrap[v] = if n[1] > n[0] && n[1] >= n[2] {
            Wrap::Both
        } else if n[2] > n[0] {
            Wrap::Beside
        } else {
            Wrap::Own
        };
    }
    out
}

/// Cut across each arm from the shoulder joint to the wrist and read its
/// cloth off it: a closed cut round the arm but not the trunk is a sleeve
/// when it is wider than the arm's own tube, and a cut beside the arm
/// (round neither) where the arm has its own tube is beside the arm.
fn arms(model: &Model, out: &mut Garment) {
    let sk = &model.skel;
    let an = &sk.anatomy;
    let nv = model.nverts();
    let up = an.up.normalized();
    let g = |r: &str| an.roles.get(r).and_then(|v| v.first().copied());
    let hips_h = g("hips").map(|j| sk.head[j]).unwrap_or(Vec3::ZERO);
    // Per vertex: votes for Own (0), Sleeve (1), Beside (2), per side.
    let mut votes = vec![[[0u32; 3]; 2]; nv];
    let turn = |p: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        let (ax, ay, bx, by) = (a.0 - p.0, a.1 - p.1, b.0 - p.0, b.1 - p.1);
        (ax * by - ay * bx).atan2(ax * bx + ay * by)
    };
    struct Seg {
        tri: u32,
        a: (f64, f64),
        b: (f64, f64),
        edges: [(u32, u32); 2],
    }
    struct Lp {
        tris: Vec<u32>,
        radius: f64,
        closed: bool,
        arm_round: bool,
        trunk_round: bool,
        min_d: f64,
    }
    struct Grp {
        tris: Vec<u32>,
        wa: f64,
        wt: f64,
        area: f64,
        closed: bool,
        min_d: f64,
    }
    for (side, sfx) in [(0usize, "L"), (1usize, "R")] {
        let (Some(ua), Some(fa), Some(ha)) = (g(&format!("upper_arm.{sfx}")), g(&format!("forearm.{sfx}")), g(&format!("hand.{sfx}")))
        else {
            continue;
        };
        let chain = vec![sk.head[ua], sk.head[fa], sk.head[ha]];
        let origin = chain[0];
        let d = (chain[2] - chain[0]).normalized();
        let span = (chain[2] - chain[0]).dot(d);
        if span <= 1e-9 {
            continue;
        }
        let e1 = if d.cross(up).len() > 0.3 { d.cross(up).normalized() } else { d.cross(an.forward).normalized() };
        let e2 = d.cross(e1).normalized();
        let flat = |q: Vec3| ((q - origin).dot(e1), (q - origin).dot(e2));
        let step = span / ARM_LEVELS as f64;
        let y0 = origin.dot(d);
        let hs: Vec<f64> = model.rest.iter().map(|q| q.dot(d)).collect();
        let mut cuts: Vec<Vec<Seg>> = (0..ARM_LEVELS).map(|_| Vec::new()).collect();
        for (ti, t) in model.tris.iter().enumerate() {
            if model.parts[model.vpart[t[0] as usize] as usize].piece {
                continue;
            }
            let ys = [hs[t[0] as usize], hs[t[1] as usize], hs[t[2] as usize]];
            let (lo, hi) = (ys[0].min(ys[1]).min(ys[2]), ys[0].max(ys[1]).max(ys[2]));
            if hi < y0 || lo > y0 + span {
                continue;
            }
            let l0 = (((lo - y0) / step).floor().max(0.0)) as usize;
            for (l, cut) in cuts.iter_mut().enumerate().skip(l0) {
                let yl = y0 + (l as f64 + 0.5) * step;
                if yl > hi {
                    break;
                }
                if yl < lo {
                    continue;
                }
                let mut going_up = None;
                let mut coming_down = None;
                let mut es = [(0u32, 0u32); 2];
                let mut n = 0;
                for k in 0..3 {
                    let (i, j) = (t[k] as usize, t[(k + 1) % 3] as usize);
                    if (ys[k] > yl) == (ys[(k + 1) % 3] > yl) {
                        continue;
                    }
                    let q = model.rest[i] + (model.rest[j] - model.rest[i]) * ((yl - ys[k]) / (ys[(k + 1) % 3] - ys[k]));
                    let e = (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
                    if n < 2 {
                        es[n] = e;
                    }
                    n += 1;
                    if ys[(k + 1) % 3] > ys[k] {
                        going_up = Some(flat(q));
                    } else {
                        coming_down = Some(flat(q));
                    }
                }
                if n == 2
                    && let (Some(pa), Some(pb)) = (going_up, coming_down)
                {
                    cut.push(Seg { tri: ti as u32, a: pa, b: pb, edges: es });
                }
            }
        }
        // Per level: its cut loops, their winding round the arm point and
        // the trunk point, area, closure, and nearest point to the arm axis.
        let ud = up.dot(d);
        let mut level_loops: Vec<Vec<Lp>> = Vec::with_capacity(ARM_LEVELS);
        for (l, segs) in cuts.iter().enumerate() {
            let yl = y0 + (l as f64 + 0.5) * step;
            let Some(pa3) = chain_at(&chain, d, yl) else {
                level_loops.push(Vec::new());
                continue;
            };
            let pa = flat(pa3);
            let tp3 = if ud.abs() > 0.25 { hips_h + up * ((yl - hips_h.dot(d)) / ud) } else { hips_h - d * (hips_h.dot(d) - yl) };
            let tp = flat(tp3);
            let n = segs.len();
            let mut parent: Vec<u32> = (0..n as u32).collect();
            let mut by_edge: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
            for (i, s) in segs.iter().enumerate() {
                for e in s.edges {
                    by_edge.entry(e).or_default().push(i as u32);
                }
            }
            let mut paired = vec![0usize; n];
            for v in by_edge.values() {
                for &i in v.iter().skip(1) {
                    let (ra, rb) = (find(&mut parent, i), find(&mut parent, v[0]));
                    if ra != rb {
                        parent[ra as usize] = rb;
                    }
                }
                if v.len() == 2 {
                    paired[v[0] as usize] += 1;
                    paired[v[1] as usize] += 1;
                }
            }
            let mut groups: BTreeMap<u32, Grp> = BTreeMap::new();
            for (i, s) in segs.iter().enumerate() {
                let gr = groups.entry(find(&mut parent, i as u32)).or_insert(Grp {
                    tris: Vec::new(),
                    wa: 0.0,
                    wt: 0.0,
                    area: 0.0,
                    closed: true,
                    min_d: f64::MAX,
                });
                gr.tris.push(s.tri);
                gr.wa += turn(pa, s.a, s.b);
                gr.wt += turn(tp, s.a, s.b);
                gr.area += 0.5 * (s.a.0 * s.b.1 - s.b.0 * s.a.1);
                gr.closed &= paired[i] == 2;
                for q in [s.a, s.b] {
                    gr.min_d = gr.min_d.min(((q.0 - pa.0).powi(2) + (q.1 - pa.1).powi(2)).sqrt());
                }
            }
            let mut lps = Vec::new();
            for g in groups.into_values() {
                let radius = (g.area.abs() / std::f64::consts::PI).sqrt();
                if radius < 1e-4 {
                    continue;
                }
                let arm_round = g.closed && g.wa.abs() > std::f64::consts::PI && g.wt.abs() <= std::f64::consts::PI;
                lps.push(Lp {
                    tris: g.tris,
                    radius,
                    closed: g.closed,
                    arm_round,
                    trunk_round: g.wt.abs() > std::f64::consts::PI,
                    min_d: g.min_d,
                });
            }
            level_loops.push(lps);
        }
        // The arm's own tube at the wrist: the widest closed cut round the
        // arm (not the trunk) over the last tenth before the wrist. A
        // flared cuff widens it, a stray tiny loop or narrowing hand does
        // not shrink it.
        let mut wrist: Option<f64> = None;
        for (l, lps) in level_loops.iter().enumerate() {
            let t = (l as f64 + 0.5) / ARM_LEVELS as f64;
            if t < WRIST_BAND.0 || t > WRIST_BAND.1 {
                continue;
            }
            for lp in lps.iter().filter(|lp| lp.arm_round) {
                wrist = Some(wrist.map_or(lp.radius, |w: f64| w.max(lp.radius)));
            }
        }
        let Some(wrist) = wrist else { continue };
        // Per level: vote every cut loop, and keep the arm's own tube
        // (the narrowest arm-round cut, ignoring a stray loop thinner than
        // half the wrist's).
        let mut tube = vec![None; ARM_LEVELS];
        for (l, lps) in level_loops.iter().enumerate() {
            let own = lps
                .iter()
                .filter(|lp| lp.arm_round && lp.radius >= 0.5 * wrist)
                .map(|lp| lp.radius)
                .fold(None, |m: Option<f64>, r| Some(m.map_or(r, |m| m.min(r))));
            tube[l] = own;
            for lp in lps {
                let cat = if lp.arm_round {
                    if lp.radius >= WIDER_ARM * wrist { 1 } else { 0 }
                } else if !lp.trunk_round
                    && own.is_some_and(|r| {
                        // A closed cut beside the arm clears the arm's own
                        // tube; an open panel (a cape) may hang against it.
                        let out = if lp.closed { 2.0 * r } else { 0.0 };
                        lp.min_d >= out && lp.min_d <= BESIDE_REACH * r
                    })
                {
                    2
                } else {
                    0
                };
                for &ti in &lp.tris {
                    for &v in &model.tris[ti as usize] {
                        votes[v as usize][side][cat] += 1;
                    }
                }
            }
        }
        out.arm_axis[side] = Some(ArmAxis { origin, dir: d, span, tube });
        out.arm_wrist[side] = Some(wrist);
    }
    for (v, vv) in votes.iter().enumerate() {
        // Each arm's cuts reach across the whole body: a loop far from one
        // arm is the other arm's cloth or skin, not this one's. Read each
        // side on its own, then take the side whose cloth votes win there.
        let mut best: Option<(ArmWrap, usize, u32)> = None;
        for (side, &n) in vv.iter().enumerate() {
            let (wrap, count) = if n[1] > n[0] && n[1] >= n[2] {
                (ArmWrap::Sleeve, n[1])
            } else if n[2] > n[0] {
                (ArmWrap::Beside, n[2])
            } else {
                continue;
            };
            if best.is_none_or(|b| count > b.2) {
                best = Some((wrap, side, count));
            }
        }
        if let Some((wrap, side, _)) = best {
            out.arm_wrap[v] = wrap;
            out.arm_side[v] = Some(side);
        }
    }
}
