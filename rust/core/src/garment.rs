//! Cloth round the legs, told by shape.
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
//! The test is the mesh cut level by level between the ankles and the
//! hips: every closed cut is asked which leg's bones pass through it.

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

const LEVELS: usize = 200;
/// A tube round both legs is cloth when its cut is this many times the
/// area of the two leg tubes under it.
const WIDER: f64 = 1.5;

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

/// The legs' cloth: what the surface at each vertex goes round, and how
/// thick each leg's own tube is under it.
#[derive(Clone, Debug, Default)]
pub struct Garment {
    /// Per vertex. All `Own` for a body without two legs.
    pub wrap: Vec<Wrap>,
    /// Per leg (left, right) and level: the radius of the leg's own tube
    /// (the circle of its cut's area), where it has one.
    tube: [Vec<Option<f64>>; 2],
    up: Vec3,
    bottom: f64,
    step: f64,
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
}

/// Cut the body between the ankles and the hips and read the cloth off it.
pub fn legs(model: &Model) -> Garment {
    let nv = model.nverts();
    let mut out = Garment { wrap: vec![Wrap::Own; nv], ..Default::default() };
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
