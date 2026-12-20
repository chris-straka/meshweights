//! The checker's headline: what a person watching the character notices,
//! measured, with where it is and how big an area.
//!
//! The 0-100 score is half the single worst region, so it counts faults
//! more than it measures quality (hand-made rigs scored 3 to 70). The
//! headline is instead **tears**: the share of the surface inside failing
//! findings, on the game's clips and on the range-of-motion poses apart.
//! Its findings are the owner's own words for what goes wrong
//! (2026-11-12): cloth moving with a bone it does not belong to, cloth not
//! following its limb, a stiff part (belt, buckle, pouch, plate) bending,
//! a limb passing through another, and stretch past 3.5x; plus the
//! checker's earlier ones (volume, bleed, visible speckle, pieces).
//!
//! Every amount is given for a body 1.75 m tall (the character scaled to
//! it), so rigs of any size read alike; areas in cm^2 and as a share of
//! the surface.

use crate::anatomy::Group;
use crate::math::{Quat, Vec3};
use crate::metrics::{Ctx, Eval};
use crate::report::Report;
use crate::scene::{Model, Skeleton, Weights};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::BTreeMap;

/// The body height every amount is scaled to.
pub const BODY_M: f64 = 1.75;

#[derive(Clone, Debug, Serialize)]
pub struct Thresholds {
    /// Wrong bone: a vertex this far (m, on a 1.75 m body) from where its
    /// own bones would put it.
    pub wrong_bone_m: f64,
    /// Not following: a mid-limb vertex this far off its limb's motion,
    /// in limb radii, and at least `lag_min_m`.
    pub lag_radii: f64,
    pub lag_min_m: f64,
    /// Stiff part: bends when some vertex is this far off the part's best
    /// rigid motion, as a share of the part's size, and at least
    /// `stiff_min_m`.
    pub stiff_share: f64,
    pub stiff_min_m: f64,
    /// Adrift: a small loose part whose gap to what it sits on grows by
    /// this much (m, on a 1.75 m body).
    pub adrift_m: f64,
    /// Face lags: skin of the face this far (m, on a 1.75 m body) from
    /// where the head bone alone puts it.
    pub face_lag_m: f64,
    /// A leg through its cloth: cloth this near the bone of the leg under
    /// it, as a share of the leg's radius there, and at least
    /// `cloth_inside_min_m` (m, on a 1.75 m body) under the leg's skin.
    pub cloth_inside: f64,
    pub cloth_inside_min_m: f64,
    /// A finding needs this many vertices and this much area (cm^2).
    pub min_verts: usize,
    pub min_area_cm2: f64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            // Set 2026-11-13 between the hand-made game rigs and the
            // generated cast on the hero's clips (bench/rig_score.py,
            // docs/rig-score.md): hand-made rigs reach 4-8 cm (wrong bone)
            // and 2-4 cm (not following), the cast 7-70 cm.
            wrong_bone_m: 0.06,
            lag_radii: 0.5,
            lag_min_m: 0.05,
            stiff_share: 0.08,
            stiff_min_m: 0.015,
            // A lace's bow or a buckle sits within a few millimetres of
            // its boot or belt in every pose when bound with it; bound to
            // another bone it is centimetres off as soon as that limb
            // moves.
            adrift_m: 0.02,
            // Set 2026-12-09 on 37 generated humanoids turned 60 degrees
            // and looked at: a chin up to 2.3 cm behind reads as a head
            // turning, one 7.6 cm behind as a jaw left on the neck.
            face_lag_m: 0.025,
            // Cloth is "not following" when the leg comes out through it:
            // nearer the leg's bone than six tenths of the leg's own
            // radius, the leg's skin is plainly outside the cloth.
            cloth_inside: 0.6,
            cloth_inside_min_m: 0.02,
            min_verts: 3,
            min_area_cm2: 2.0,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    /// wrong_bone, not_following, face_lags, stiff_bends, adrift, limb_through, stretch,
    /// volume, bleed, noise, unweighted, piece_bones, piece_follow
    pub kind: String,
    pub code: String,
    pub severity: String,
    /// The part, in words: "left thigh, front", "a band round the waist".
    pub part: String,
    pub area_cm2: f64,
    pub area_pct: f64,
    pub verts: usize,
    /// Where it is worst (a pose or a clip frame).
    pub worst: String,
    /// What happens, in words, with the amount.
    pub detail: String,
    #[serde(skip)]
    pub vertices: Vec<u32>,
    #[serde(skip)]
    pub worst_pose: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Section {
    /// "game clips" or "poses".
    pub name: String,
    pub frames: usize,
    pub clips: Vec<String>,
    pub source: String,
    /// Share of the surface (area) inside failing findings, %.
    pub tears_pct: f64,
    /// The same by vertex count, % (the measure before areas).
    pub tears_verts_pct: f64,
    /// Skin inside another part, cm^2 (limb through limb, worst pose per
    /// pair of parts).
    pub through_cm2: f64,
    pub findings: Vec<Finding>,
    /// The posed skin itself, pose by pose (`shape.rs`): stretched and
    /// torn area, and crushed area for information. Poses with none are
    /// left out; of a clip's frames only the worst twelve are kept.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skin: Vec<crate::shape::PoseShape>,
}

/// The head by place: what should move as one with the head bone. Read
/// off the rest shape and the file's own weights, so it is the same for
/// every candidate of a repair.
pub struct HeadZone {
    pub head: usize,
    /// Per joint: the head or a bone under it.
    pub chain: Vec<bool>,
    /// Per joint: a neck bone.
    pub neck: Vec<bool>,
    /// Per vertex: height over the head joint, in neck radii.
    pub over: Vec<f64>,
    /// Per vertex: how far into the head it lies, in neck radii. Above the
    /// head joint that is its height; below it, skin ahead of the neck
    /// (chin and jaw: outside 1.6 neck radii, no lower than one radius
    /// under the joint) counts by how far it is past those lines.
    /// Negative: neck or body.
    pub depth: Vec<f64>,
    /// Per vertex: how far round to the front it lies, seen from above
    /// (1 straight ahead of the head joint, 0 to the side, -1 behind).
    pub ahead: Vec<f64>,
    /// Per vertex: distance from the upright line through the head joint,
    /// in neck radii.
    pub out: Vec<f64>,
}

/// The face reaches this far from the upright line through the head joint
/// (neck radii: a nose tip is about 2, a chin 1.5). Skin further out is a
/// hood's rim, a hat's brim or a long beard, which need not turn as one
/// with the skull.
const FACE_REACH: f64 = 2.4;

impl HeadZone {
    /// A vertex's weight on the head's bones and on the neck's.
    pub fn shares(&self, sk: &Skeleton, vw: &[(u32, f64)]) -> (f64, f64) {
        let (mut h, mut n) = (0.0, 0.0);
        for &(j, x) in vw {
            let o = crate::helpers::owner(sk, j as usize);
            if self.chain[o] {
                h += x;
            } else if self.neck[o] {
                n += x;
            }
        }
        (h, n)
    }
}

/// The head zone of a humanoid with a head bone.
pub fn head_zone(model: &Model) -> Option<HeadZone> {
    let sk = &model.skel;
    let a = &sk.anatomy;
    if a.body != crate::anatomy::Body::Humanoid {
        return None;
    }
    let hj = *a.roles.get("head")?.first()?;
    let nj = sk.joints.len();
    let mut chain = vec![false; nj];
    let mut st = vec![hj];
    while let Some(j) = st.pop() {
        if !chain[j] {
            chain[j] = true;
            st.extend(sk.jchildren[j].iter().copied());
        }
    }
    let mut neck = vec![false; nj];
    let necks: &[usize] = a.roles.get("neck").map(|v| v.as_slice()).unwrap_or(&[]);
    for &j in necks {
        if !chain[j] {
            neck[j] = true;
        }
    }
    let h = height(model);
    let p0 = sk.head[hj];
    let (up, fwd) = (a.up.normalized(), a.forward.normalized());
    let axis = necks.first().map(|&j| p0 - sk.head[j]).filter(|d| d.len() > 1e-9).map(|d| d.normalized()).unwrap_or(up);
    let mut z = HeadZone { head: hj, chain, neck, over: Vec::new(), depth: Vec::new(), ahead: Vec::new(), out: Vec::new() };
    // The neck's radius: skin mostly on the neck, from the neck's axis.
    let mut rad: Vec<f64> = (0..model.nverts())
        .filter(|&v| z.shares(sk, &model.weights[v]).1 >= 0.5)
        .map(|v| {
            let d = model.rest[v] - p0;
            (d - axis * d.dot(axis)).len()
        })
        .collect();
    rad.sort_by(f64::total_cmp);
    let r = if rad.len() >= 8 { rad[rad.len() / 2] } else { 0.03 * h };
    // A collar or hair on the neck bone widens it; a neck is 5 to 6 cm
    // on a 1.75 m body.
    let r = r.clamp(0.025 * h, 0.04 * h);
    for p in &model.rest {
        let d = *p - p0;
        let s = d.dot(up) / r;
        let flat = d - up * d.dot(up);
        let (rho, f) = (flat.len() / r, flat.dot(fwd) / r);
        let chin = (rho - 1.6).min(s + 1.0).min(2.0 * f);
        z.over.push(s);
        z.depth.push(s.max(chin));
        z.ahead.push(if rho > 1e-9 { f / rho } else { 0.0 });
        z.out.push(rho);
    }
    Some(z)
}

/// How wide the band is over which [`face_to_head`] takes skin from its
/// own weights to the head bone alone, in neck radii: at the front (the
/// jaw must be the head's a little above the jawline) and at the back
/// (the nape stretches when the head nods, and needs a long blend).
const HOLD_BAND: (f64, f64) = (0.6, 2.0);
/// The ramp starts this far outside the head zone (neck radii), so skin at
/// the zone's edge (the underside of the chin) is already mostly the
/// head's.
const HOLD_MARGIN: f64 = 0.5;

/// The repair for a lagging face: skin in the head zone is given to the
/// head bone, wholly from `HOLD_BAND` neck radii into the head and by a
/// smooth ramp from the zone's edge, so the weights still blend into the
/// neck's below the jaw and at the back of the skull. Only skin the rig
/// already binds to the head (a fifth of its weight or more) and mostly
/// to head and neck together is touched: a collar or a hood on the chest
/// stays where it is.
pub fn face_to_head(model: &Model, w: &Weights) -> Weights {
    let Some(z) = head_zone(model) else { return w.clone() };
    let sk = &model.skel;
    let mut out = w.clone();
    let (bands, margin) = (HOLD_BAND, HOLD_MARGIN);
    for v in 0..model.nverts() {
        // The margin is for the front (the chin); the back keeps the zone's edge.
        let depth = z.depth[v] + margin * z.ahead[v].clamp(0.0, 1.0);
        if model.rigid[v] || depth <= 0.0 {
            continue;
        }
        let (wh, wn) = z.shares(sk, &w[v]);
        let e = ((wh - 0.1) / 0.2).clamp(0.0, 1.0) * ((wh + wn - 0.4) / 0.2).clamp(0.0, 1.0);
        // From the back band to the front one over the sides of the head.
        let c = ((z.ahead[v] + 0.3) / 0.6).clamp(0.0, 1.0);
        let band = bands.1 + (bands.0 - bands.1) * c;
        let x = (depth / band).clamp(0.0, 1.0);
        let t = x * x * (3.0 - 2.0 * x) * e;
        if t <= 1e-6 || wh >= 1.0 - 1e-9 {
            continue;
        }
        let target = wh + (1.0 - wh) * t;
        let scale = (1.0 - target) / (1.0 - wh);
        let mut vw: Vec<(u32, f64)> =
            w[v].iter().map(|&(j, x)| if z.chain[crate::helpers::owner(sk, j as usize)] { (j, x) } else { (j, x * scale) }).collect();
        vw.push((z.head as u32, target - wh));
        out[v] = crate::scene::prune_vw(&vw, w[v].len().max(4), 1e-4);
    }
    out
}

/// Rest-pose area per vertex (a third of each triangle round it), m^2.
pub fn vertex_areas(model: &Model) -> Vec<f64> {
    let mut a = vec![0.0; model.nverts()];
    for t in &model.tris {
        let (p, q, r) = (model.rest[t[0] as usize], model.rest[t[1] as usize], model.rest[t[2] as usize]);
        let ar = 0.5 * (q - p).cross(r - p).len() / 3.0;
        for &i in t {
            a[i as usize] += ar;
        }
    }
    a
}

/// Body height (rest, along +Y).
pub fn height(model: &Model) -> f64 {
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for p in &model.rest {
        lo = lo.min(p.y);
        hi = hi.max(p.y);
    }
    (hi - lo).max(1e-9)
}

fn pretty(role: &str) -> String {
    let (base, side) = match role.rsplit_once('.') {
        Some((b, "L")) => (b, "left "),
        Some((b, "R")) => (b, "right "),
        _ => (role, ""),
    };
    let base = base.trim_end_matches('*');
    let base = if base == "spine" { "back" } else { base };
    format!("{side}{}", base.replace('_', " "))
}

/// A bone in words: its role, else its name.
pub fn bone_label(model: &Model, j: usize) -> String {
    let j = crate::helpers::owner(&model.skel, j);
    let roles = &model.skel.anatomy.roles;
    // Single-bone roles first (a chain role names many).
    if let Some((r, _)) = roles.iter().filter(|(r, _)| !r.ends_with('*') && !r.starts_with("fingers")).find(|(_, js)| js.contains(&j)) {
        return pretty(r);
    }
    if let Some(sp) = roles.get("spine*")
        && let Some(i) = sp.iter().position(|&x| x == j)
    {
        return if i + 1 == sp.len() {
            "chest".into()
        } else if i == 0 {
            "waist".into()
        } else {
            "middle of the back".into()
        };
    }
    if let Some((r, _)) = roles.iter().find(|(_, js)| js.contains(&j)) {
        return pretty(r);
    }
    model.skel.names[j].clone()
}

/// Joint hops between every pair the checks ask about (cached per start).
struct Hops<'a> {
    model: &'a Model,
    cache: BTreeMap<usize, Vec<u32>>,
}

impl Hops<'_> {
    fn from(&mut self, a: usize) -> &Vec<u32> {
        let m = self.model;
        self.cache.entry(a).or_insert_with(|| {
            let n = m.njoints();
            let mut d = vec![u32::MAX; n];
            let mut q = std::collections::VecDeque::new();
            d[a] = 0;
            q.push_back(a);
            while let Some(x) = q.pop_front() {
                let mut nb: Vec<usize> = m.skel.jchildren[x].clone();
                nb.extend(m.skel.jparent[x]);
                for y in nb {
                    // Helpers sit on their driver: no hop.
                    let step = if crate::helpers::helper_of(&m.skel, y).is_some() || crate::helpers::helper_of(&m.skel, x).is_some() {
                        0
                    } else {
                        1
                    };
                    if d[y] == u32::MAX || d[y] > d[x] + step {
                        d[y] = d[x] + step;
                        q.push_back(y);
                    }
                }
            }
            d
        })
    }
}

/// Horn's best rigid motion of `a` onto `b` (rotation, about the
/// centroids); returns the largest vertex distance off it.
fn rigid_residual(a: &[Vec3], b: &[Vec3]) -> f64 {
    let n = a.len().max(1) as f64;
    let ca = a.iter().fold(Vec3::ZERO, |s, p| s + *p) / n;
    let cb = b.iter().fold(Vec3::ZERO, |s, p| s + *p) / n;
    let mut s = [[0.0f64; 3]; 3];
    for (p, q) in a.iter().zip(b) {
        let (x, y) = (*p - ca, *q - cb);
        let (xa, ya) = ([x.x, x.y, x.z], [y.x, y.y, y.z]);
        for i in 0..3 {
            for k in 0..3 {
                s[i][k] += xa[i] * ya[k];
            }
        }
    }
    let (sxx, sxy, sxz, syx, syy, syz, szx, szy, szz) = (s[0][0], s[0][1], s[0][2], s[1][0], s[1][1], s[1][2], s[2][0], s[2][1], s[2][2]);
    let nmat = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let v = top_eigenvector(nmat);
    let q = Quat { w: v[0], x: v[1], y: v[2], z: v[3] }.normalized();
    a.iter().zip(b).map(|(p, t)| (q.rotate(*p - ca) + cb - *t).len()).fold(0.0, f64::max)
}

/// The eigenvector of the largest eigenvalue of a symmetric 4x4 matrix
/// (cyclic Jacobi).
fn top_eigenvector(m: [[f64; 4]; 4]) -> [f64; 4] {
    let mut a = m;
    let mut v = [[0.0f64; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..50 {
        let off: f64 = (0..4).flat_map(|i| (0..4).filter(move |&k| k != i).map(move |k| (i, k))).map(|(i, k)| a[i][k] * a[i][k]).sum();
        if off < 1e-24 {
            break;
        }
        for p in 0..3 {
            for q in p + 1..4 {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in &mut a {
                    let (akp, akq) = (row[p], row[q]);
                    row[p] = c * akp - s * akq;
                    row[q] = s * akp + c * akq;
                }
                let (rp, rq) = if p < q {
                    let (left, right) = a.split_at_mut(q);
                    (&mut left[p], &mut right[0])
                } else {
                    let (left, right) = a.split_at_mut(p);
                    (&mut right[0], &mut left[q])
                };
                for (ap, aq) in rp.iter_mut().zip(rq.iter_mut()) {
                    let (apk, aqk) = (*ap, *aq);
                    *ap = c * apk - s * aqk;
                    *aq = s * apk + c * aqk;
                }
                for row in v.iter_mut() {
                    let (vkp, vkq) = (row[p], row[q]);
                    row[p] = c * vkp - s * vkq;
                    row[q] = s * vkp + c * vkq;
                }
            }
        }
    }
    let best = (0..4).max_by(|&x, &y| a[x][x].total_cmp(&a[y][y])).unwrap_or(0);
    [v[0][best], v[1][best], v[2][best], v[3][best]]
}

/// A part that should stay stiff: its vertices and what to call it.
pub struct Stiff {
    pub verts: Vec<u32>,
    pub name: String,
    pub size: f64,
    /// Judged on the game's clips only (the belt line: a waist bends in a
    /// range-of-motion spine bend by design).
    pub clips_only: bool,
}

impl Stiff {
    /// How far off moving as one piece the part is with every vertex at
    /// `at` (metres on a 1.75 m body; `k` is the model's scale to it),
    /// when that is past the check's line.
    pub fn bends(&self, model: &Model, at: impl Fn(u32) -> Vec3, k: f64, th: &Thresholds) -> Option<f64> {
        let a: Vec<Vec3> = self.verts.iter().map(|&v| model.rest[v as usize]).collect();
        let b: Vec<Vec3> = self.verts.iter().map(|&v| at(v)).collect();
        let r = rigid_residual(&a, &b);
        (r > th.stiff_share * self.size && r * k > th.stiff_min_m).then_some(r * k)
    }
}

const STIFF_WORDS: &[&str] = &[
    "belt",
    "buckle",
    "pouch",
    "plate",
    "armor",
    "armour",
    "bag",
    "satchel",
    "scabbard",
    "sheath",
    "badge",
    "brooch",
    "bracer",
    "pauldron",
    "gauntlet",
    "helmet",
    "shield",
    "holster",
    "vambrace",
    "greave",
    "cuirass",
    "breastplate",
];

fn words(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_alphanumeric()).filter(|s| !s.is_empty()).map(|s| s.to_lowercase()).collect()
}

/// A small loose shell that sits on the body: its vertices, and for those
/// nearest the body (where it touches) the body vertex each sits on and
/// the gap to it at rest.
pub struct Loose {
    pub verts: Vec<u32>,
    pub contact: Vec<(u32, u32, f64)>,
    /// The loose part it hangs from (a pot from its ring): its place in
    /// the same list, always earlier. `None`: it sits on the body.
    pub host: Option<usize>,
}

impl Loose {
    /// How much farther the part is from what it sits on than at rest,
    /// where it touches, with every vertex at `at` (model units): the
    /// least over its contact, so a part that only tilts does not count.
    pub fn comes_away(&self, at: impl Fn(u32) -> Vec3) -> f64 {
        self.contact.iter().map(|&(v, b, gap)| (at(v) - at(b)).len() - gap).fold(f64::INFINITY, f64::min)
    }
}

/// The box round some vertices at rest.
fn rest_box(model: &Model, vs: &[u32]) -> (Vec3, Vec3) {
    let p = model.rest[vs[0] as usize];
    vs.iter().fold((p, p), |(a, b), &v| (a.min(model.rest[v as usize]), b.max(model.rest[v as usize])))
}

/// The gap between two boxes (0 where they overlap).
fn box_gap(a: &(Vec3, Vec3), b: &(Vec3, Vec3)) -> f64 {
    let d = (b.0 - a.1).max(a.0 - b.1).max(Vec3::ZERO);
    d.len()
}

/// The least distance from the vertices `vs` to the triangles `tris`, at
/// rest.
fn verts_to_tris(model: &Model, vs: &[u32], tris: &[[u32; 3]]) -> f64 {
    let mut best = f64::INFINITY;
    for &v in vs {
        let p = model.rest[v as usize];
        for t in tris {
            let (a, b, c) = (model.rest[t[0] as usize], model.rest[t[1] as usize], model.rest[t[2] as usize]);
            if box_gap(&(p, p), &(a.min(b).min(c), a.max(b).max(c))) >= best {
                continue;
            }
            let w = crate::transfer::closest_on_tri(p, a, b, c);
            best = best.min((a * w[0] + b * w[1] + c * w[2] - p).len());
        }
    }
    best
}

/// Small loose shells of the body's own mesh that sit on it (a lace's bow
/// on a boot, a buckle on a belt, a button: a vertex within `LOOSE_SITS`
/// of the height of one of the body's at rest) or hang from one that does
/// (a pot from a ring from a belt's tab: surface to surface within
/// `LOOSE_SITS`). Each is held by the body, unless a held loose part
/// above it is clearly nearer (by `LINK`), since a hanging thing lies
/// against the body too. Only from above: a pouch lying flat on the
/// thigh is nearer the body than the loop over it, and the loop does not
/// hang from the pouch. Parents come before what hangs from them. Named
/// pieces and rigid parts have their own checks.
pub fn loose_parts(model: &Model, h: f64) -> Vec<Loose> {
    /// Sits on its host: no farther than this share of the height.
    const LOOSE_SITS: f64 = 0.02;
    /// Its contact: the vertices within this share of the height of its
    /// nearest gap.
    const CONTACT: f64 = 0.005;
    /// Hangs from a loose part only when that is nearer than the body by
    /// this share of the height.
    const LINK: f64 = 0.001;
    let nv = model.nverts();
    let piece = |v: u32| model.rigid[v as usize] || model.parts[model.vpart[v as usize] as usize].piece;
    let parts: Vec<Vec<u32>> = crate::voxel::loose_shells(model).into_iter().filter(|vs| vs.len() >= 3).collect();
    if parts.is_empty() {
        return Vec::new();
    }
    let mut is_body = vec![false; nv];
    for vs in crate::voxel::mesh_shells(model).iter().filter(|vs| !crate::voxel::small_shell(vs.len(), nv)) {
        for &v in vs.iter().filter(|&&v| !piece(v)) {
            is_body[v as usize] = true;
        }
    }
    let body: Vec<u32> = (0..nv as u32).filter(|&v| is_body[v as usize]).collect();
    if body.is_empty() {
        return Vec::new();
    }
    let n = parts.len();
    let reach = LOOSE_SITS * h;
    let mut part_of = vec![usize::MAX; nv];
    for (i, vs) in parts.iter().enumerate() {
        for &v in vs {
            part_of[v as usize] = i;
        }
    }
    let mut ptris: Vec<Vec<[u32; 3]>> = vec![Vec::new(); n];
    let mut btris: Vec<[u32; 3]> = Vec::new();
    for t in &model.tris {
        match part_of[t[0] as usize] {
            usize::MAX if is_body[t[0] as usize] => btris.push(*t),
            usize::MAX => {}
            i => ptris[i].push(*t),
        }
    }
    let boxes: Vec<(Vec3, Vec3)> = parts.iter().map(|vs| rest_box(model, vs)).collect();
    // How high each part is: its middle along the body's up.
    let up = model.skel.anatomy.up;
    let up = if up.len() > 1e-9 { up.normalized() } else { Vec3 { x: 0.0, y: 1.0, z: 0.0 } };
    let high: Vec<f64> = parts.iter().map(|vs| vs.iter().map(|&v| model.rest[v as usize].dot(up)).sum::<f64>() / vs.len() as f64).collect();
    // Each part's hold: how near (plus `LINK` on a loose part) and on what.
    let mut hold: Vec<(f64, Option<usize>)> = (0..n)
        .into_par_iter()
        .map(|i| {
            let near_t: Vec<[u32; 3]> = btris.iter().filter(|t| box_gap(&boxes[i], &rest_box(model, &t[..])) <= reach).copied().collect();
            let near_v: Vec<u32> =
                body.iter().copied().filter(|&v| box_gap(&boxes[i], &(model.rest[v as usize], model.rest[v as usize])) <= reach).collect();
            let g = verts_to_tris(model, &parts[i], &near_t).min(verts_to_tris(model, &near_v, &ptris[i]));
            // Held by the body where a vertex of it is that near, as the
            // contact is measured between vertices.
            let near = parts[i].iter().any(|&v| near_v.iter().any(|&b| (model.rest[b as usize] - model.rest[v as usize]).len() <= reach));
            (if near { g } else { f64::INFINITY }, None)
        })
        .collect();
    // What each hangs from: the nearest loose part above it, where that
    // is clearly nearer than the body. Higher parts first, so a part's
    // host is settled before it.
    let body_gap: Vec<f64> = hold.iter().map(|e| e.0).collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| high[b].total_cmp(&high[a]).then(a.cmp(&b)));
    for (k, &j) in order.iter().enumerate() {
        let mut best = hold[j];
        for &i in &order[..k] {
            if high[i] <= high[j] || !hold[i].0.is_finite() || box_gap(&boxes[i], &boxes[j]) > reach {
                continue;
            }
            let g = verts_to_tris(model, &parts[i], &ptris[j]).min(verts_to_tris(model, &parts[j], &ptris[i]));
            if g <= reach && g + LINK * h < body_gap[j] && g + LINK * h < best.0 {
                best = (g + LINK * h, Some(i));
            }
        }
        hold[j] = best;
    }
    order.retain(|&i| hold[i].0.is_finite());
    let mut place = vec![0; n];
    for (k, &i) in order.iter().enumerate() {
        place[i] = k;
    }
    order
        .iter()
        .map(|&i| {
            let on: &[u32] = match hold[i].1 {
                Some(j) => &parts[j],
                None => &body,
            };
            let sits: Vec<(u32, u32, f64)> = parts[i]
                .iter()
                .map(|&v| {
                    let p = model.rest[v as usize];
                    let b = on
                        .iter()
                        .copied()
                        .min_by(|&a, &b| {
                            (model.rest[a as usize] - p).len2().total_cmp(&(model.rest[b as usize] - p).len2()).then(a.cmp(&b))
                        })
                        .unwrap_or(v);
                    (v, b, (model.rest[b as usize] - p).len())
                })
                .collect();
            let nearest = sits.iter().map(|e| e.2).fold(f64::INFINITY, f64::min);
            let contact = sits.into_iter().filter(|e| e.2 <= nearest + CONTACT * h).collect();
            Loose { verts: parts[i].clone(), contact, host: hold[i].1.map(|j| place[j]) }
        })
        .collect()
}

/// A stiff word, its plural, or it with a number (`buckle2`).
fn stiff_word(w: &str) -> bool {
    STIFF_WORDS.iter().any(|s| {
        w.strip_prefix(s).is_some_and(|rest| rest.is_empty() || rest == "s" || rest == "es" || rest.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Stiff parts: pieces named for one (`belt`, `buckle`...) and small,
/// solid loose shells off the head (a buckle or a boot's heel cap
/// modelled apart). A fused body's belt is not found (see below).
pub fn stiff_parts(model: &Model, vgroup: &[Group], h: f64) -> Vec<Stiff> {
    let nv = model.nverts();
    let mut out: Vec<Stiff> = Vec::new();
    let size_of = |vs: &[u32]| {
        let (mut a, mut b) = (model.rest[vs[0] as usize], model.rest[vs[0] as usize]);
        for &v in vs {
            a = a.min(model.rest[v as usize]);
            b = b.max(model.rest[v as usize]);
        }
        (b - a).len()
    };
    // Named pieces.
    let mut taken = vec![false; nv];
    for (pi, part) in model.parts.iter().enumerate() {
        if part.rigid {
            continue;
        }
        if words(&part.name).iter().any(|w| stiff_word(w)) {
            let vs: Vec<u32> = (0..nv as u32).filter(|&v| model.vpart[v as usize] as usize == pi).collect();
            if vs.len() >= 4 {
                for &v in &vs {
                    taken[v as usize] = true;
                }
                out.push(Stiff { size: size_of(&vs), name: format!("the {}", part.name), verts: vs, clips_only: false });
            }
        }
    }
    // Small loose shells.
    let mut comp = vec![u32::MAX; nv];
    let mut shells: Vec<Vec<u32>> = Vec::new();
    for s in 0..nv {
        if comp[s] != u32::MAX {
            continue;
        }
        let id = shells.len() as u32;
        comp[s] = id;
        let mut st = vec![s];
        let mut vs = Vec::new();
        while let Some(v) = st.pop() {
            vs.push(v as u32);
            for &u in &model.adj[v] {
                if comp[u as usize] == u32::MAX {
                    comp[u as usize] = id;
                    st.push(u as usize);
                }
            }
        }
        shells.push(vs);
    }
    for vs in &shells {
        if vs.len() >= 8 && vs.len() * 33 < nv && !vs.iter().any(|&v| taken[v as usize] || model.rigid[v as usize]) {
            let sz = size_of(vs);
            // A buckle or a pouch: off the head (lashes, teeth, brows are
            // faces), and solid, not a strip or a card (hair, frills).
            let (mut a, mut b) = (model.rest[vs[0] as usize], model.rest[vs[0] as usize]);
            for &v in vs {
                a = a.min(model.rest[v as usize]);
                b = b.max(model.rest[v as usize]);
            }
            let e = b - a;
            let (thin, thick) = (e.x.min(e.y).min(e.z), e.x.max(e.y).max(e.z));
            let on_head = vs.iter().filter(|&&v| vgroup[v as usize] == Group::Head).count() * 2 > vs.len();
            if sz < 0.12 * h && thin > 0.35 * thick && !on_head {
                for &v in vs {
                    taken[v as usize] = true;
                }
                out.push(Stiff { size: sz, name: "a small loose part".into(), verts: vs.clone(), clips_only: false });
            }
        }
    }
    // Painted parts (a band of one colour round the waist, a patch unlike
    // what is round it) were tried on the fused generated bodies and left
    // out (2026-11-13): on 36 rigs they found one patch, the tip of a
    // beard; a belt the colour of the vest it sits on is not a patch
    // (docs/rig-score.md).
    // The belt line (the ring of torso skin between the hips joint and the
    // first spine joint) was tried as a stiff part on the clips and left
    // out (2026-11-13): hand-made rigs' waists bend as much in a run (3.3
    // cm on the Quaternius and MPFB bodies) as the game hero's (2.5 cm),
    // so it flagged good rigs and told nothing (docs/rig-score.md).
    out
}

/// Front, back, or a side of a group of vertices, seen from its bone.
fn side_word(model: &Model, vs: &[u32], j: usize) -> &'static str {
    let a = &model.skel.anatomy;
    let c = vs.iter().fold(Vec3::ZERO, |s, &v| s + model.rest[v as usize]) / vs.len().max(1) as f64;
    let (h, t) = (model.skel.head[j], model.skel.tail[j]);
    let d = (t - h).normalized();
    let mut r = c - h;
    r = r - d * r.dot(d);
    if r.len() < 1e-9 {
        return "";
    }
    let left = a.up.cross(a.forward).normalized();
    let (f, l, u) = (r.dot(a.forward), r.dot(left), r.dot(a.up));
    // A limb lying sideways (a T-pose arm) has its top and underside along
    // up, not front and back (review 2026-11-13).
    if u.abs() > f.abs() && u.abs() > l.abs() {
        return if u > 0.0 { "top" } else { "underside" };
    }
    if f.abs() >= l.abs() {
        if f > 0.0 { "front" } else { "back" }
    } else {
        let limb_side = match &a.group[j] {
            Group::Limb(s) if s.ends_with(".L") => 1.0,
            Group::Limb(s) if s.ends_with(".R") => -1.0,
            _ => 0.0,
        };
        if limb_side == 0.0 {
            if l > 0.0 { "left side" } else { "right side" }
        } else if l * limb_side > 0.0 {
            "outer side"
        } else {
            "inner side"
        }
    }
}

/// Splits flagged vertices into connected areas (by mesh edges).
pub fn areas(model: &Model, flagged: &[bool]) -> Vec<Vec<u32>> {
    let mut seen = vec![false; flagged.len()];
    let mut out = Vec::new();
    for s in 0..flagged.len() {
        if !flagged[s] || seen[s] {
            continue;
        }
        seen[s] = true;
        let mut st = vec![s];
        let mut vs = Vec::new();
        while let Some(v) = st.pop() {
            vs.push(v as u32);
            for &u in &model.adj[v] {
                if flagged[u as usize] && !seen[u as usize] {
                    seen[u as usize] = true;
                    st.push(u as usize);
                }
            }
        }
        out.push(vs);
    }
    out
}

/// Each vertex's own bone and group, and where a vertex carries weight on
/// a bone it does not belong to (the `wrong_bone` rule), its weights on its
/// own bones alone (normalized) and the foreign bone with most weight.
#[allow(clippy::type_complexity)]
pub fn own_bones(model: &Model, ctx: &Ctx, w: &Weights) -> (Vec<usize>, Vec<Group>, Vec<Option<(Vec<(u32, f64)>, u32)>>) {
    let nv = model.nverts();
    let h = height(model);
    let sk = &model.skel;
    let anat = &sk.anatomy;
    // Each vertex's bone: the nearest by distance through the body that
    // carries weight (an unweighted IK bone at a hoof owns nothing), else
    // its region's.
    let mut weighted = vec![false; sk.joints.len()];
    for vw in w {
        for &(j, x) in vw {
            if x > 0.0 {
                weighted[crate::helpers::owner(sk, j as usize)] = true;
            }
        }
    }
    let vbone: Vec<usize> = (0..nv)
        .map(|v| {
            let near = ctx.geo.near[v].iter().map(|e| crate::helpers::owner(sk, e.0 as usize)).find(|&j| weighted[j]);
            let by_distance = match (near, ctx.region_bone[ctx.vregion[v] as usize]) {
                (Some(j), _) => j,
                (None, Some(j)) => crate::helpers::owner(sk, j),
                (None, None) => crate::helpers::owner(sk, ctx.geo.nearest(v).map(|e| e.0 as usize).unwrap_or(0)),
            };
            // Skin the artist gave mostly to the torso or head is torso or
            // head skin, whatever the distance through the body says (a
            // chibi's collar under a big hood read as forearm skin: KayKit's
            // Mage, 2026-11-14). Limb-to-limb faults (a fused crotch, a
            // poncho on a forearm) have their main weight on a limb and are
            // judged as before.
            match w[v].first() {
                Some(&(j, x)) if x >= 0.6 => {
                    let j = crate::helpers::owner(sk, j as usize);
                    let core = matches!(anat.group.get(j), Some(Group::Torso | Group::Head));
                    let limb_by_distance = matches!(anat.group.get(by_distance), Some(Group::Limb(_)));
                    if core && limb_by_distance { j } else { by_distance }
                }
                _ => by_distance,
            }
        })
        .collect();
    let vgroup: Vec<Group> = vbone.iter().map(|&j| anat.group.get(j).cloned().unwrap_or_default()).collect();
    let bgroup = |j: usize| anat.group.get(j).cloned().unwrap_or_default();

    // ---- candidates: wrong bone (weight on another limb).
    let mut hops = Hops { model, cache: BTreeMap::new() };
    // A limb's first bones (and any bone of its above them): where a limb
    // meets the torso.
    let mut proximal = vec![false; sk.joints.len()];
    for (role, js) in &anat.roles {
        let first = ["shoulder.", "upper_arm.", "thigh."].iter().any(|p| role.starts_with(p)) || role.contains("_upper.");
        if first {
            for &j in js {
                let mut x = Some(j);
                while let Some(q) = x {
                    if !matches!(bgroup(q), Group::Limb(_)) {
                        break;
                    }
                    proximal[q] = true;
                    x = sk.jparent[q];
                }
            }
        }
    }
    for h in &sk.helpers {
        proximal[h.joint] = proximal[h.driver];
    }
    let mut foreign: Vec<Option<(Vec<(u32, f64)>, u32)>> = vec![None; nv];
    let leg_cloth: Vec<bool> = (0..nv).map(|v| ctx.leg_cloth(model, v)).collect();
    let arm_cloth: Vec<Option<usize>> = (0..nv).map(|v| ctx.arm_cloth(model, v)).collect();
    // Lateral position from the midline (character's left positive).
    let leftv = anat.up.cross(anat.forward).normalized();
    let mid = anat.roles.get("hips").map(|h| sk.head[h[0]].dot(leftv)).unwrap_or(0.0);
    let lat: Vec<f64> = (0..nv).map(|v| model.rest[v].dot(leftv) - mid).collect();
    for v in 0..nv {
        if model.rigid[v] {
            continue;
        }
        let r = vbone[v];
        let gr = &vgroup[v];
        let mut home = Vec::new();
        let mut far: Option<(u32, f64)> = None;
        for &(b, x) in &w[v] {
            let bo = crate::helpers::owner(sk, b as usize);
            let gb = bgroup(bo);
            // The same part, the torso and head together, and the torso
            // with a limb's first bones (armpit, groin, flank) blend; a
            // limb never follows another limb, nor the torso a forearm,
            // hand, shin or foot.
            let core = |g: &Group| matches!(g, Group::Torso | Group::Head);
            // A torso vertex may follow the first bones of the limb on its
            // own side (or either, near the midline): a left buttock on the
            // right thigh is wrong (review 2026-11-13).
            let same_side = match &gb {
                Group::Limb(n) if n.ends_with(".L") => lat[v] > -0.02 * h,
                Group::Limb(n) if n.ends_with(".R") => lat[v] < 0.02 * h,
                _ => true,
            };
            // Cloth round the legs (a skirt, a robe, a coat tail) blends
            // the two legs and the trunk it hangs from: no one of them is
            // its bone. What a blend does to it shows in the posed skin.
            // Cloth round an arm (a wide sleeve, a shoulder cape) follows
            // that arm's own bones and the trunk, never the other arm.
            let leg = |g: &Group| matches!(g, Group::Limb(n) if n.starts_with("leg."));
            let arm_of = |g: &Group, side: usize| matches!(g, Group::Limb(n) if n == if side == 0 { "arm.L" } else { "arm.R" });
            // A cape hangs from the chest, not the hips or the head.
            let arm_core = |bo: usize, g: &Group| matches!(g, Group::Torso) && anat.roles.get("hips").is_none_or(|hs| !hs.contains(&bo));
            // A tail's root grows from the hips: its root blends the trunk
            // it sits on (the pug's tail root on the hips, the horse's rump
            // on the tail root). Skin further down the tail, or a leg's
            // skin following the tail, is still wrong.
            let tail_root = |j: usize| anat.roles.get("tail*").and_then(|js| js.first()).is_some_and(|&t| t == j);
            let ok = bo == r
                || gb == *gr
                || (core(&gb) && core(gr))
                || (core(gr) && proximal[bo] && same_side)
                || (core(&gb) && proximal[r])
                || (core(&gb) && hops.from(r)[bo] <= 1)
                || (tail_root(bo) && core(gr))
                || (tail_root(r) && core(&gb))
                || (leg_cloth[v] && (leg(&gb) || core(&gb)))
                || (arm_cloth[v].is_some_and(|side| arm_of(&gb, side) || arm_core(bo, &gb)));
            if ok {
                home.push((b, x));
            } else if far.is_none_or(|f| x > f.1) {
                far = Some((bo as u32, x));
            }
        }
        if let Some((fb, _)) = far {
            if home.iter().map(|x| x.1).sum::<f64>() < 0.05 {
                home = vec![(r as u32, 1.0)];
            }
            foreign[v] = Some((crate::scene::normalize_vw(home), fb));
        }
    }
    (vbone, vgroup, foreign)
}

/// The headline for one pose group. `motion`: these are the game's clips
/// (a limb through another fails there; in range-of-motion extremes it is
/// a warning, full bends poke). `rep`/`ev`: the check of the same poses.
#[allow(clippy::too_many_arguments)]
pub fn assess(
    model: &Model,
    ctx: &Ctx,
    ev: &Eval,
    rep: &Report,
    w: &Weights,
    motion: bool,
    name: &str,
    clips: Vec<String>,
    source: String,
) -> Section {
    let th = Thresholds::default();
    let nv = model.nverts();
    let h = height(model);
    let k = BODY_M / h; // metres on the model -> metres on a 1.75 m body
    let varea = vertex_areas(model);
    let total_area: f64 = varea.iter().sum::<f64>().max(1e-12);
    let cm2 = |vs: &[u32]| vs.iter().map(|&v| varea[v as usize]).sum::<f64>() * k * k * 1e4;
    let sk = &model.skel;
    let anat = &sk.anatomy;
    let (vbone, vgroup, foreign) = own_bones(model, ctx, w);
    // The face: skin in the head zone ahead of the head joint that the
    // file binds to the head (a fifth or more) and mostly to head and neck.
    let zone = head_zone(model);
    let face: Vec<u32> = zone
        .as_ref()
        .map(|z| {
            (0..nv)
                .filter(|&v| {
                    z.depth[v] >= 0.0
                        && z.ahead[v] > 0.0
                        && z.out[v] <= FACE_REACH
                        && !model.rigid[v]
                        && !model.parts[model.vpart[v] as usize].piece
                })
                .filter(|&v| {
                    let (wh, wn) = z.shares(sk, &model.weights[v]);
                    wh >= 0.2 && wh + wn >= 0.5
                })
                .map(|v| v as u32)
                .collect()
        })
        .unwrap_or_default();

    // ---- candidates: not following (mid-limb, round the limb).
    let limb_roles = ["upper_arm.L", "upper_arm.R", "forearm.L", "forearm.R", "thigh.L", "thigh.R", "shin.L", "shin.R"];
    let limb_bones: Vec<usize> = limb_roles.iter().filter_map(|r| anat.roles.get(*r).map(|v| v[0])).collect();
    let mut lag_ref: Vec<Option<Vec<(u32, f64)>>> = vec![None; nv];
    for v in 0..nv {
        let b = vbone[v];
        // Cloth round the legs hangs from the hips: held back by them is
        // how it hangs.
        if model.rigid[v] || !limb_bones.contains(&b) || model.parts[model.vpart[v] as usize].piece || ctx.cloth(model, v) {
            continue;
        }
        // Skin with other skin between it and the limb's bone is not round
        // the limb (the flank beside an arm that hangs down).
        if ctx.behind[v] {
            continue;
        }
        let (hd, tl) = (sk.head[b], sk.tail[b]);
        let len = (tl - hd).len().max(1e-9);
        let t = (model.rest[v] - hd).dot((tl - hd) / len) / len;
        let radius = ctx.region_radius[ctx.vregion[v] as usize];
        if !(0.3..=0.8).contains(&t) || radius <= 0.0 || sk.seg_dist(b, model.rest[v]) > 2.0 * radius {
            continue;
        }
        let chain: Vec<usize> = std::iter::once(b).chain(sk.jchildren[b].iter().copied()).collect();
        let own: Vec<(u32, f64)> = w[v].iter().copied().filter(|&(j, _)| chain.contains(&crate::helpers::owner(sk, j as usize))).collect();
        let s: f64 = own.iter().map(|x| x.1).sum();
        if (0.2..0.999).contains(&s) {
            lag_ref[v] = Some(crate::scene::normalize_vw(own));
        }
    }
    let stiff = stiff_parts(model, &vgroup, h);
    let loose = loose_parts(model, h);
    let sep = ctx.th.intersect_sep * model.scale;

    // Cloth round the legs, and the leg bones it can end up inside of.
    let cloth_vs: Vec<u32> = (0..nv as u32)
        .filter(|&v| ctx.leg_cloth(model, v as usize) && !model.rigid[v as usize] && !model.parts[model.vpart[v as usize] as usize].piece)
        .collect();
    let leg_bones: Vec<(usize, usize)> = [("thigh.L", 0), ("shin.L", 0), ("thigh.R", 1), ("shin.R", 1)]
        .iter()
        .filter_map(|(r, side)| anat.roles.get(*r).and_then(|js| js.first()).map(|&j| (*side, j)))
        .collect();
    // Cloth round the arms, and the arm bones it can end up inside of.
    let arm_cloth_vs: Vec<(u32, usize)> = (0..nv as u32)
        .filter(|&v| !model.rigid[v as usize] && !model.parts[model.vpart[v as usize] as usize].piece)
        .filter_map(|v| ctx.arm_cloth(model, v as usize).map(|side| (v, side)))
        .collect();
    let arm_bones: Vec<(usize, usize)> = [("upper_arm.L", 0), ("forearm.L", 0), ("upper_arm.R", 1), ("forearm.R", 1)]
        .iter()
        .filter_map(|(r, side)| anat.roles.get(*r).and_then(|js| js.first()).map(|&j| (*side, j)))
        .collect();

    struct PoseOut {
        wrong: Vec<(u32, f64)>,
        lag: Vec<(u32, f64)>,
        /// Cloth inside a leg: vertex, depth (m on a 1.75 m body), the leg bone.
        inside: Vec<(u32, f64, usize)>,
        /// Cloth inside an arm: vertex, depth (m on a 1.75 m body), the arm bone.
        arm_inside: Vec<(u32, f64, usize)>,
        face: Vec<(u32, f64)>,
        stiff: Vec<(usize, f64)>,
        adrift: Vec<(usize, f64)>,
        through: Vec<(u32, u32)>,
    }
    let per: Vec<PoseOut> = (0..ctx.poses.len())
        .into_par_iter()
        .map(|p| {
            let m = &ctx.mats[p];
            let posed = crate::skin::lbs(model, m, w);
            let wrong = (0..nv)
                .filter_map(|v| {
                    foreign[v].as_ref().map(|(home, _)| (v as u32, (crate::skin::lbs_vertex(m, home, model.rest[v]) - posed[v]).len() * k))
                })
                .filter(|x| x.1 > th.wrong_bone_m)
                .collect();
            let lag = (0..nv)
                .filter_map(|v| {
                    let r = lag_ref[v].as_ref()?;
                    let d = (crate::skin::lbs_vertex(m, r, model.rest[v]) - posed[v]).len();
                    let radius = ctx.region_radius[ctx.vregion[v] as usize];
                    (d > th.lag_radii * radius && d * k > th.lag_min_m).then_some((v as u32, d * k))
                })
                .collect();
            // A leg through its cloth: the cloth ends up well inside the
            // leg's own skin.
            let inside = cloth_vs
                .iter()
                .filter_map(|&v| {
                    let x = posed[v as usize];
                    let mut worst: Option<(f64, usize)> = None;
                    for &(side, j) in &leg_bones {
                        let (a, b) = ctx.segs[p][j];
                        let (t, d) = crate::math::segment_distance(x, a, b);
                        let at = sk.head[j] + (sk.tail[j] - sk.head[j]) * t;
                        let Some(r) = ctx.garment.leg_radius(side, at) else { continue };
                        // Cloth that lies closer than the leg's radius at
                        // rest (a sash tied on the thigh) is measured from
                        // where it lies.
                        let reach = r.min(sk.seg_dist(j, model.rest[v as usize]));
                        let deep = reach - d;

                        if d < th.cloth_inside * reach && deep * k > th.cloth_inside_min_m && worst.is_none_or(|w| deep > w.0) {
                            worst = Some((deep, j));
                        }
                    }
                    worst.map(|(deep, j)| (v, deep * k, j))
                })
                .collect();
            // An arm through its cloth: the cloth ends up well inside the
            // arm's own skin.
            let arm_inside = arm_cloth_vs
                .iter()
                .filter_map(|&(v, side)| {
                    let x = posed[v as usize];
                    let mut worst: Option<(f64, usize)> = None;
                    for &(_, j) in arm_bones.iter().filter(|&&(bs, _)| bs == side) {
                        let (a, b) = ctx.segs[p][j];
                        let (t, d) = crate::math::segment_distance(x, a, b);
                        let at = sk.head[j] + (sk.tail[j] - sk.head[j]) * t;
                        let Some(r) = ctx.garment.arm_radius(side, at) else { continue };
                        // A sleeve that is the arm's own surface has no
                        // inner arm to pass through; only cloth lying
                        // clearly outside the arm's own tube can be pierced.
                        let rest_d = sk.seg_dist(j, model.rest[v as usize]);
                        if rest_d <= 1.15 * r {
                            continue;
                        }
                        let reach = r;
                        let deep = reach - d;
                        if d < th.cloth_inside * reach && deep * k > th.cloth_inside_min_m && worst.is_none_or(|w| deep > w.0) {
                            worst = Some((deep, j));
                        }
                    }
                    worst.map(|(deep, j)| (v, deep * k, j))
                })
                .collect();
            let stiff = stiff
                .iter()
                .enumerate()
                .filter(|(_, s)| motion || !s.clips_only)
                .filter_map(|(si, s)| {
                    let a: Vec<Vec3> = s.verts.iter().map(|&v| model.rest[v as usize]).collect();
                    let b: Vec<Vec3> = s.verts.iter().map(|&v| posed[v as usize]).collect();
                    let r = rigid_residual(&a, &b);
                    if std::env::var_os("WF_DEBUG_STIFF").is_some() {
                        eprintln!(
                            "stiff {} pose {} residual {:.2} cm ({:.1}% of size)",
                            s.name,
                            ctx.poses[p].name,
                            r * k * 100.0,
                            100.0 * r / s.size
                        );
                    }
                    (r > th.stiff_share * s.size && r * k > th.stiff_min_m).then_some((si, r * k))
                })
                .collect();
            // A loose part comes away from what it sits on: even where
            // it touches, the gap grows.
            let adrift = loose
                .iter()
                .enumerate()
                .filter_map(|(li, l)| {
                    let grow = l.comes_away(|v| posed[v as usize]);
                    (grow.is_finite() && grow * k > th.adrift_m).then_some((li, grow * k))
                })
                .collect();
            let through = crate::metrics::intersect_pairs(model, &posed, sep)
                .into_iter()
                .filter(|&(a, b)| {
                    let (ga, gb) = (&vgroup[model.tris[a as usize][0] as usize], &vgroup[model.tris[b as usize][0] as usize]);
                    ga != gb && !(matches!(ga, Group::Torso | Group::Head) && matches!(gb, Group::Torso | Group::Head))
                })
                .collect();
            // The face against the head bone's own motion.
            let face = zone
                .as_ref()
                .map(|z| {
                    face.iter()
                        .map(|&v| (v, (m[z.head].transform_point(model.rest[v as usize]) - posed[v as usize]).len() * k))
                        .filter(|x| x.1 > th.face_lag_m)
                        .collect()
                })
                .unwrap_or_default();
            PoseOut { wrong, lag, inside, arm_inside, face, stiff, adrift, through }
        })
        .collect();

    let pose_name = |p: usize| ctx.poses.get(p).map(|x| x.name.clone()).unwrap_or_default();
    let mut findings: Vec<Finding> = Vec::new();
    let push =
        |findings: &mut Vec<Finding>, kind: &str, code: &str, sev: &str, part: String, vs: Vec<u32>, worst: usize, detail: String| {
            let a = cm2(&vs);
            if vs.is_empty() || (code != "D_SPIKE" && (vs.len() < th.min_verts || a < th.min_area_cm2)) {
                return;
            }
            findings.push(Finding {
                kind: kind.into(),
                code: code.into(),
                severity: sev.into(),
                part,
                area_cm2: (a * 10.0).round() / 10.0,
                area_pct: (vs.iter().map(|&v| varea[v as usize]).sum::<f64>() / total_area * 1e4).round() / 100.0,
                verts: vs.len(),
                worst: pose_name(worst),
                detail,
                vertices: vs,
                worst_pose: worst,
            });
        };
    // Per-vertex worst over poses, for the two vertex-wise checks.
    let worst_of = |get: &dyn Fn(&PoseOut) -> &Vec<(u32, f64)>| {
        let mut best = vec![(0.0f64, 0usize); nv];
        for (p, po) in per.iter().enumerate() {
            for &(v, d) in get(po) {
                if d > best[v as usize].0 {
                    best[v as usize] = (d, p);
                }
            }
        }
        best
    };
    let wrong = worst_of(&|po| &po.wrong);
    // Wrong bone: areas per (region bone, foreign bone).
    let mut by: BTreeMap<(usize, u32), Vec<u32>> = BTreeMap::new();
    for v in 0..nv {
        if wrong[v].0 > 0.0
            && let Some((_, fb)) = foreign[v]
        {
            by.entry((vbone[v], fb)).or_default().push(v as u32);
        }
    }
    for ((rb, fb), vs) in by {
        let mut flag = vec![false; nv];
        for &v in &vs {
            flag[v as usize] = true;
        }
        for area in areas(model, &flag) {
            let (amt, worst) = area.iter().map(|&v| wrong[v as usize]).fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
            let part = format!("{}, {}", bone_label(model, rb), side_word(model, &area, rb));
            let detail =
                format!("moves with the {} (up to {:.0} cm from where its own bones put it)", bone_label(model, fb as usize), amt * 100.0);
            push(&mut findings, "wrong_bone", "D_WRONG_BONE", "fail", part, area, worst, detail);
        }
    }
    let lag = worst_of(&|po| &po.lag);
    let mut by: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for v in 0..nv {
        if lag[v].0 > 0.0 {
            by.entry(vbone[v]).or_default().push(v as u32);
        }
    }
    for (b, vs) in by {
        let mut flag = vec![false; nv];
        for &v in &vs {
            flag[v as usize] = true;
        }
        for area in areas(model, &flag) {
            let (amt, worst) = area.iter().map(|&v| lag[v as usize]).fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
            // What pulls it: the largest weight off its limb.
            let mut pull: BTreeMap<usize, f64> = BTreeMap::new();
            let chain: Vec<usize> = std::iter::once(b).chain(sk.jchildren[b].iter().copied()).collect();
            for &v in &area {
                for &(j, x) in &w[v as usize] {
                    let o = crate::helpers::owner(sk, j as usize);
                    if !chain.contains(&o) {
                        *pull.entry(o).or_default() += x;
                    }
                }
            }
            let by_whom = pull.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|(j, _)| bone_label(model, *j)).unwrap_or_default();
            let lab = bone_label(model, b);
            let part = format!("{lab}, {}", side_word(model, &area, b));
            let detail = format!("does not follow the {lab}: held back by the {by_whom}, up to {:.0} cm off", amt * 100.0);
            push(&mut findings, "not_following", "D_NOT_FOLLOWING", "fail", part, area, worst, detail);
        }
    }
    // A leg through its cloth.
    let mut deepest: Vec<(f64, usize, usize)> = vec![(0.0, 0, 0); nv];
    for (p, po) in per.iter().enumerate() {
        for &(v, d, j) in &po.inside {
            if d > deepest[v as usize].0 {
                deepest[v as usize] = (d, p, j);
            }
        }
    }
    let mut by: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for (v, d) in deepest.iter().enumerate() {
        if d.0 > 0.0 {
            by.entry(d.2).or_default().push(v as u32);
        }
    }
    for (b, vs) in by {
        let mut flag = vec![false; nv];
        for &v in &vs {
            flag[v as usize] = true;
        }
        for area in areas(model, &flag) {
            let (amt, worst, _) = area.iter().map(|&v| deepest[v as usize]).fold((0.0, 0, 0), |a, b| if b.0 > a.0 { b } else { a });
            let lab = bone_label(model, b);
            let part = format!("cloth over the {lab}, {}", side_word(model, &area, b));
            let detail = format!("does not follow the {lab}: the leg comes through it, up to {:.0} cm of it inside the leg", amt * 100.0);
            push(&mut findings, "not_following", "D_NOT_FOLLOWING", "fail", part, area, worst, detail);
        }
    }
    // An arm through its cloth.
    let mut deepest: Vec<(f64, usize, usize)> = vec![(0.0, 0, 0); nv];
    for (p, po) in per.iter().enumerate() {
        for &(v, d, j) in &po.arm_inside {
            if d > deepest[v as usize].0 {
                deepest[v as usize] = (d, p, j);
            }
        }
    }
    let mut by: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for (v, d) in deepest.iter().enumerate() {
        if d.0 > 0.0 {
            by.entry(d.2).or_default().push(v as u32);
        }
    }
    for (b, vs) in by {
        let mut flag = vec![false; nv];
        for &v in &vs {
            flag[v as usize] = true;
        }
        for area in areas(model, &flag) {
            let (amt, worst, _) = area.iter().map(|&v| deepest[v as usize]).fold((0.0, 0, 0), |a, b| if b.0 > a.0 { b } else { a });
            let lab = bone_label(model, b);
            let part = format!("cloth over the {lab}, {}", side_word(model, &area, b));
            let detail = format!("does not follow the {lab}: the arm comes through it, up to {:.0} cm of it inside the arm", amt * 100.0);
            push(&mut findings, "not_following", "D_NOT_FOLLOWING", "fail", part, area, worst, detail);
        }
    }
    // The face lagging behind the head.
    if let Some(z) = &zone {
        let fl = worst_of(&|po| &po.face);
        let flag: Vec<bool> = fl.iter().map(|x| x.0 > 0.0).collect();
        for area in areas(model, &flag) {
            let (amt, worst) = area.iter().map(|&v| fl[v as usize]).fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
            let mut pull: BTreeMap<usize, f64> = BTreeMap::new();
            for &v in &area {
                for &(j, x) in &w[v as usize] {
                    let o = crate::helpers::owner(sk, j as usize);
                    if !z.chain[o] {
                        *pull.entry(o).or_default() += x;
                    }
                }
            }
            let by_whom = pull.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|(j, _)| bone_label(model, *j)).unwrap_or_default();
            let low = area.iter().filter(|&&v| z.over[v as usize] < 1.0).count() * 2 >= area.len();
            let part = if low { "chin and jaw" } else { "face" };
            let detail =
                format!("lags behind the head: held back by the {by_whom}, up to {:.1} cm from where the head bone puts it", amt * 100.0);
            push(&mut findings, "face_lags", "D_FACE_LAG", "fail", part.into(), area, worst, detail);
        }
    }
    // Stiff parts.
    let mut sbest: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
    for (p, po) in per.iter().enumerate() {
        for &(si, r) in &po.stiff {
            let e = sbest.entry(si).or_insert((0.0, p));
            if r > e.0 {
                *e = (r, p);
            }
        }
    }
    for (si, (r, p)) in sbest {
        let s = &stiff[si];
        let detail = format!("bends: up to {:.1} cm off moving as one piece ({:.0}% of its size)", r * 100.0, 100.0 * r / k / s.size);
        push(&mut findings, "stiff_bends", "D_STIFF_BENDS", "fail", s.name.clone(), s.verts.clone(), p, detail);
    }
    // Loose parts adrift. Small by nature (a bow is a few vertices and
    // under a square centimetre), so not held to the area floor.
    let mut abest: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
    for (p, po) in per.iter().enumerate() {
        for &(li, d) in &po.adrift {
            let e = abest.entry(li).or_insert((0.0, p));
            if d > e.0 {
                *e = (d, p);
            }
        }
    }
    for (li, (d, p)) in abest {
        let l = &loose[li];
        let mut on: BTreeMap<u32, usize> = BTreeMap::new();
        for &(_, b, _) in &l.contact {
            *on.entry(ctx.vregion[b as usize]).or_insert(0) += 1;
        }
        let host =
            on.iter().max_by_key(|e| (*e.1, std::cmp::Reverse(*e.0))).map(|e| ctx.regions[*e.0 as usize].label.clone()).unwrap_or_default();
        let a = cm2(&l.verts);
        findings.push(Finding {
            kind: "adrift".into(),
            code: "D_ADRIFT".into(),
            severity: "fail".into(),
            part: if l.host.is_some() {
                format!("a small loose part hanging from another, on the {host}")
            } else {
                format!("a small loose part on the {host}")
            },
            area_cm2: (a * 10.0).round() / 10.0,
            area_pct: (l.verts.iter().map(|&v| varea[v as usize]).sum::<f64>() / total_area * 1e4).round() / 100.0,
            verts: l.verts.len(),
            worst: pose_name(p),
            detail: format!("comes away from what it {}: {:.1} cm off", if l.host.is_some() { "hangs from" } else { "sits on" }, d * 100.0),
            vertices: l.verts.clone(),
            worst_pose: p,
        });
    }
    type PairMap = BTreeMap<(String, String), (Vec<u32>, BTreeMap<usize, usize>)>;
    type PairBest = BTreeMap<(String, String), (f64, usize, Vec<u32>, String)>;
    // Limb through limb: per pair of parts, the pose with the most area.
    let mut tbest: PairBest = BTreeMap::new();
    for (p, po) in per.iter().enumerate() {
        let mut pairs: PairMap = BTreeMap::new();
        for &(a, b) in &po.through {
            let (va, vb) = (model.tris[a as usize][0] as usize, model.tris[b as usize][0] as usize);
            let (ga, gb) = (vgroup[va].name(), vgroup[vb].name());
            let (key, first, second, tb) = if ga <= gb { ((ga, gb), a, b, vb) } else { ((gb, ga), b, a, va) };
            let e = pairs.entry(key).or_default();
            e.0.extend(model.tris[first as usize]);
            e.0.extend(model.tris[second as usize]);
            *e.1.entry(vbone[tb]).or_default() += 1;
        }
        for (key, (mut vs, into)) in pairs {
            vs.sort_unstable();
            vs.dedup();
            let a = cm2(&vs);
            let into_bone = into.iter().max_by_key(|x| x.1).map(|x| *x.0).unwrap_or(0);
            let e = tbest.entry(key).or_insert((0.0, p, Vec::new(), String::new()));
            if a > e.0 {
                *e = (a, p, vs, bone_label(model, into_bone));
            }
        }
    }
    for ((ga, gb), (a, p, vs, into)) in tbest {
        let sev = if motion { "fail" } else { "warn" };
        let part = format!(
            "{} and {}",
            ga.replace(".L", " (left)").replace(".R", " (right)"),
            gb.replace(".L", " (left)").replace(".R", " (right)")
        );
        let detail = format!("pass through each other: {a:.0} cm\u{b2} of skin inside the other part (into the {into})");
        push(&mut findings, "limb_through", "D_LIMB_THROUGH", sev, part, vs, p, detail);
    }
    // The checker's own findings of these poses, as areas.
    let mask = crate::report::finding_mask(ctx, ev, rep);
    for f in &rep.findings {
        let (kind, bit) = match f.code.as_str() {
            "D_STRETCH" => ("stretch", crate::metrics::F_STRETCH),
            "D_VOLUME" => ("volume", crate::metrics::F_THIN),
            "D_BLEED" => ("bleed", crate::metrics::F_BLEED),
            "D_NOISE" => ("noise", crate::metrics::F_NOISE),
            "D_UNWEIGHTED" => ("unweighted", crate::metrics::F_UNWEIGHTED),
            "D_PIECE_FOLLOW" => ("piece_follow", crate::metrics::F_FOLLOW),
            "D_SPIKE" => ("spike", crate::metrics::F_SPIKE),
            _ => continue,
        };
        // Weight-only findings belong to the poses' section, where every
        // part of the body is moved; the clips' section shows motion.
        if motion && matches!(kind, "bleed" | "unweighted") {
            continue;
        }
        let vs: Vec<u32> = (0..nv as u32)
            .filter(|&v| ctx.regions[ctx.vregion[v as usize] as usize].name == f.region && mask[v as usize] & bit != 0)
            .collect();
        if vs.is_empty() {
            continue;
        }
        let mut votes: BTreeMap<u32, usize> = BTreeMap::new();
        for &v in &vs {
            *votes.entry(ev.worst_pose[v as usize]).or_default() += 1;
        }
        let worst = votes.into_iter().max_by_key(|x| x.1).map(|x| x.0 as usize).unwrap_or(0);
        let label = ctx.regions.iter().find(|r| r.name == f.region).map(|r| r.label.clone()).unwrap_or_else(|| f.region.clone());
        let j = ctx.regions.iter().position(|r| r.name == f.region).and_then(|r| ctx.region_bone[r]);
        let part = match j {
            Some(j) => format!("{label}, {}", side_word(model, &vs, j)),
            None => label,
        };
        let detail = match kind {
            "stretch" => format!("skin stretches past {:.1}x", ctx.th.stretch),
            "volume" => "the limb collapses to under half its thickness".into(),
            "spike" => "spikes out from its neighbours".into(),
            _ => f.detail.clone(),
        };
        push(&mut findings, kind, &f.code, &f.severity, part, vs, worst, detail);
    }
    // Tears: the skin inside failing findings. A limb inside another is
    // reported beside it (`through_cm2`), not as a tear: it is as often
    // the clip's doing (a hand swung into the chest, a body lying on its
    // arm) as the weights'.
    let mut torn = vec![false; nv];
    let mut through = vec![false; nv];
    for f in findings.iter().filter(|f| f.kind == "limb_through") {
        for &v in &f.vertices {
            through[v as usize] = true;
        }
    }
    for f in findings.iter().filter(|f| f.severity == "fail" && f.kind != "limb_through") {
        for &v in &f.vertices {
            torn[v as usize] = true;
        }
    }
    let tears_area: f64 = (0..nv).filter(|&v| torn[v]).map(|v| varea[v]).sum();
    let tears_verts = torn.iter().filter(|&&t| t).count();
    findings.sort_by(|a, b| (a.severity != "fail").cmp(&(b.severity != "fail")).then_with(|| b.area_cm2.total_cmp(&a.area_cm2)));
    let mut skin: Vec<crate::shape::PoseShape> =
        crate::shape::by_pose(model, ctx, w).into_iter().filter(|r| r.weight() + r.crushed_cm2 > 0.0).collect();
    if motion && skin.len() > 12 {
        let mut cut: Vec<f64> = skin.iter().map(|r| r.weight()).collect();
        cut.sort_by(|a, b| b.total_cmp(a));
        let line = cut[11];
        let mut left = 12;
        skin.retain(|r| {
            let keep = r.weight() >= line && left > 0;
            left -= keep as usize;
            keep
        });
    }
    Section {
        name: name.into(),
        frames: ctx.poses.len(),
        clips,
        source,
        tears_pct: (tears_area / total_area * 1e4).round() / 100.0 + 0.0,
        tears_verts_pct: (tears_verts as f64 / nv.max(1) as f64 * 1e4).round() / 100.0 + 0.0,
        through_cm2: ((0..nv).filter(|&v| through[v]).map(|v| varea[v]).sum::<f64>() * k * k * 1e4).round() + 0.0,
        findings,
        skin,
    }
}

/// What is bad, in a line a person can act on: the body part, what it
/// does and the pose it does it in, largest area first.
pub fn verdict(sections: &[Section]) -> String {
    let mut bad: Vec<&Finding> = Vec::new();
    for f in sections.iter().flat_map(|s| &s.findings).filter(|f| f.severity == "fail" && f.kind != "limb_through") {
        if !bad.iter().any(|g| g.kind == f.kind && g.part == f.part) {
            bad.push(f);
        }
    }
    if bad.is_empty() {
        return "nothing bad found in the poses tested".into();
    }
    bad.sort_by(|a, b| b.area_cm2.total_cmp(&a.area_cm2));
    let say = |f: &Finding| {
        // Weight-only findings are the same in every pose.
        match f.kind.as_str() {
            "bleed" => {
                let bone = f.detail.split("weighted to ").nth(1).and_then(|s| s.split(' ').next()).unwrap_or("a far bone");
                format!("{} follows {bone}, a bone far from it (in every pose, {:.0} cm\u{b2})", f.part, f.area_cm2)
            }
            "noise" | "unweighted" => format!("{} {} ({:.0} cm\u{b2})", f.part, f.detail, f.area_cm2),
            _ => format!("{} {} (in {}, {:.0} cm\u{b2})", f.part, f.detail.trim_start_matches("the limb "), f.worst, f.area_cm2),
        }
    };
    let mut s = format!("bad: {}", bad.iter().take(4).map(|f| say(f)).collect::<Vec<_>>().join("; "));
    if bad.len() > 4 {
        s += &format!("; and {} smaller", bad.len() - 4);
    }
    s
}

/// The text a person reads first.
pub fn text(sections: &[Section]) -> String {
    let mut s = String::new();
    for sec in sections {
        let what = if sec.clips.is_empty() {
            format!("{} ({})", sec.name, sec.frames)
        } else {
            format!("{} ({}, {} frames, from {})", sec.name, sec.clips.join(" "), sec.frames, sec.source)
        };
        s += &format!("{what}: torn {:.2}% of the surface; {:.0} cm\u{b2} of limbs inside other parts\n", sec.tears_pct, sec.through_cm2);
        for f in &sec.findings {
            let mark = if f.severity == "fail" { "" } else { " (warning)" };
            s += &format!(
                "  {}{mark}: {}: {} - {:.0} cm\u{b2}, worst in {}\n",
                f.kind.replace('_', " "),
                f.part,
                f.detail,
                f.area_cm2,
                f.worst
            );
        }
        let mut skin: Vec<&crate::shape::PoseShape> = sec.skin.iter().collect();
        skin.sort_by(|a, b| b.weight().total_cmp(&a.weight()));
        for r in skin.iter().filter(|r| r.weight() > 0.0).take(4) {
            s += &format!(
                "  skin in {}: {:.0} cm\u{b2} stretched past 2x ({:.0} torn), mostly {}; {:.0} cm\u{b2} crushed flat\n",
                r.pose, r.stretched_cm2, r.torn_cm2, r.part, r.crushed_cm2
            );
        }
    }
    s
}

/// Vertices inside failing findings (limbs inside other parts aside) of
/// one pose group under weights `w`.
pub fn torn(model: &Model, ctx: &Ctx, w: &Weights, motion: bool) -> Vec<bool> {
    torn_but(model, ctx, w, motion, &[])
}

/// The headline's section of one pose group under weights `w`.
pub fn section(model: &Model, ctx: &Ctx, w: &Weights, motion: bool) -> Section {
    let ev = crate::metrics::evaluate_with(model, ctx, w, false);
    let rep = crate::report::build("guard", model, ctx, &ev);
    assess(model, ctx, &ev, &rep, w, motion, "", Vec::new(), String::new())
}

/// [`torn`] without the findings of the kinds in `skip`.
pub fn torn_but(model: &Model, ctx: &Ctx, w: &Weights, motion: bool, skip: &[&str]) -> Vec<bool> {
    let sec = section(model, ctx, w, motion);
    let mut t = vec![false; model.nverts()];
    for f in sec.findings.iter().filter(|f| f.severity == "fail" && f.kind != "limb_through" && !skip.contains(&f.kind.as_str())) {
        for &v in &f.vertices {
            t[v as usize] = true;
        }
    }
    t
}

/// A repair judged by what is seen: regions where `output` tears more
/// skin than `input` (on any pose group: the poses, the game's clips) get
/// the input's weights back, round after round; if the whole is still
/// worse, the input comes back. Returns the weights and the regions put
/// back.
pub fn guard(model: &Model, groups: &[(&Ctx, bool)], input: &Weights, output: &Weights) -> (Weights, Vec<String>) {
    let Some(&(rctx, _)) = groups.first() else { return (output.clone(), Vec::new()) };
    let area = vertex_areas(model);
    let k = BODY_M / height(model);
    let nr = rctx.regions.len();
    // Torn area per group (poses, clips), per region: each group is judged
    // on its own, as the fix's never-worse check does (round 3: judged as
    // one union, a fix that tore less on both could still be refused, and
    // one that traded the clips for the poses kept).
    let per_region = |w: &Weights| -> Vec<Vec<f64>> {
        groups
            .iter()
            .map(|&(c, m)| {
                let t = torn(model, c, w, m);
                let mut a = vec![0.0; nr];
                for v in (0..model.nverts()).filter(|&v| t[v]) {
                    a[rctx.vregion[v] as usize] += area[v] * k * k * 1e4;
                }
                a
            })
            .collect()
    };
    let total = |a: &[Vec<f64>]| -> Vec<f64> { a.iter().map(|g| g.iter().sum::<f64>()).collect() };
    let ain = per_region(input);
    let tin = total(&ain);
    let worse_whole = |a: &[Vec<f64>]| total(a).iter().zip(&tin).any(|(x, y)| *x > *y + 1e-9);
    let everything = || (input.clone(), vec!["everything (the whole tore more than the input)".into()]);
    let aout = per_region(output);
    let mut cur = output.clone();
    let mut back = vec![false; nr];
    for _ in 0..6 {
        let ac = per_region(&cur);
        let worse: Vec<usize> =
            (0..nr).filter(|&r| !back[r] && ac.iter().zip(&ain).any(|(c, i)| c[r] > i[r] + (0.1 * i[r]).max(2.0))).collect();
        if worse.is_empty() {
            break;
        }
        for &r in &worse {
            back[r] = true;
        }
        for v in 0..model.nverts() {
            if back[rctx.vregion[v] as usize] {
                cur[v] = input[v].clone();
            }
        }
    }
    // The last round's change is judged too (review 2026-11-13). Regions
    // put back without a seam can tear where they meet the rest (round 3,
    // the cut messenger: 248/354 cm2 became 294/398): then the output as
    // it was stands, if it is no worse than the input as a whole.
    if !back.iter().any(|&b| b) {
        return if worse_whole(&aout) { everything() } else { (cur, Vec::new()) };
    }
    // Of the two that are no worse than the input as a whole, the one
    // tearing less in all stands (round 3, split-legs asset: putting back two
    // regions that got worse on one group took the clips from 0.33 to
    // 0.74 %).
    let acur = per_region(&cur);
    let sum = |a: &[Vec<f64>]| total(a).iter().sum::<f64>();
    match (!worse_whole(&acur), !worse_whole(&aout)) {
        (true, true) if sum(&aout) < sum(&acur) => (output.clone(), Vec::new()),
        (true, _) => {
            let names = (0..nr).filter(|&r| back[r]).map(|r| rctx.regions[r].label.clone()).collect();
            (cur, names)
        }
        (false, true) => (output.clone(), Vec::new()),
        (false, false) => everything(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    #[test]
    fn rigid_residual_is_zero_for_a_rigid_motion() {
        let a: Vec<Vec3> = (0..20).map(|i| v3(i as f64 * 0.1, (i * i) as f64 * 0.01, (i % 3) as f64 * 0.2)).collect();
        let q = Quat::from_axis_angle(v3(0.3, 1.0, 0.2), 0.8);
        let b: Vec<Vec3> = a.iter().map(|p| q.rotate(*p) + v3(1.0, 2.0, 3.0)).collect();
        assert!(rigid_residual(&a, &b) < 1e-9);
        let mut c = b.clone();
        c[5].y += 0.1;
        let r = rigid_residual(&a, &c);
        assert!(r > 0.05 && r < 0.1, "{r}");
    }

    #[test]
    fn stiff_words_are_whole_words() {
        assert!(words("Belt_Buckle.001").iter().any(|w| stiff_word(w)));
        assert!(words("pouches_L").iter().any(|w| stiff_word(w)));
        assert!(!words("Beltane_hair").iter().any(|w| stiff_word(w)));
    }
}
