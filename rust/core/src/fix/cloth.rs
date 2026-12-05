//! Hanging cloth bound to a limb it does not lie on.
//!
//! Generated rigs (and any rig bound by distance alone) weight each vertex
//! to the bones nearest it, so cloth that hangs from the body (a cape's
//! hem, a sash, a pouch on the belt, a tunic's skirt) follows whatever limb
//! hangs beside it: a cape's hem rides the arm, a sash is held half by the
//! waist and half by the thigh. Cloth hangs from where it is tied on, and
//! moves with a limb only where that limb lies against it or swings
//! through where it hangs.

use crate::anatomy::Group;
use crate::metrics::Ctx;
use crate::scene::{Model, VW, Weights, normalize_vw};

use super::helpers::{dilate, prune_all, smooth};

/// Standoff from a limb's bone, in that limb's radii (the median distance
/// of the skin it carries): up to `TOUCH` the cloth lies on the limb and
/// keeps its weight there; from `FREE` on it hangs clear of it.
const TOUCH: f64 = 1.2;
const FREE: f64 = 1.6;
/// A vertex is hanging cloth when this much of its weight is on limbs it
/// stands clear of.
const LOOSE_MIN: f64 = 0.05;
/// Where this much of a vertex's weight is on limbs it hangs clear of, it
/// hangs: the torso holds it and its limbs keep at most `NUDGE`.
const HANGS: f64 = 0.25;
const NUDGE: f64 = 0.35;
/// Smoothing width along the cloth, in feature sizes (`Ctx::feature`).
const CLOTH_SMOOTH: f64 = 0.5;
/// How deep a limb passes into where the cloth hangs, in the limb's radii
/// from its bone: at `PUSH_NONE` it only touches the cloth, from
/// `PUSH_FULL` in it carries the cloth with it.
const PUSH_FULL: f64 = 0.7;
const PUSH_NONE: f64 = 1.0;
/// The middle of a limb bone (along it, 0 head to 1 tail), where skin is
/// its limb's alone: `SOUND` of its weight or more.
const MID: (f64, f64) = (0.25, 0.85);
const SOUND: f64 = 0.9;
/// Run of cloth from where it is tied on over which a limb takes it up, in
/// feature sizes.
const TIED: f64 = 1.0;
/// Smoothing width over the changed patch and its edge, in feature sizes.
const PATCH_SMOOTH: f64 = 0.3;
/// Edges shorter than this, in feature sizes, hold their two ends together.
const SHORT: f64 = 0.25;
/// Steps a limb's swing from rest to a pose is checked at.
const SWING_STEPS: usize = 6;

fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Hanging cloth rebound to what it hangs from.
///
/// A vertex is hanging cloth when part of its weight is on a limb bone it
/// stands clear of (farther from the bone than the limb's skin, by
/// `TOUCH`..`FREE` radii) and a path of such vertices leads up to skin the
/// torso carries (the belt a sash is tied to, the collar a cape hangs
/// from). Hands, feet and ribbons tied at an ankle, which stand off their
/// own bones but hang from a limb, are left alone.
///
/// Each such vertex gets two sets of weights. Hanging: weight on a limb it
/// stands clear of goes to the torso bone that limb hangs from (an arm's
/// to the chest, a leg's to the hips), and weight on a limb it does not
/// belong to goes whole. Carried: the weights of the nearest sound skin of
/// its own limb or the torso. The two are mixed by how deep one of its own
/// limbs passes into where it would hang, over the swing from rest to each
/// range-of-motion pose and over the frames of `motion` (the game's clips)
/// when given: a sash in front of a thigh is lifted by it, a cape's hem
/// behind an arm is not. Near where it is tied on it stays with the torso.
///
/// Skin that lies on the middle of a limb yet is tied partly to another
/// group's bones, next to such cloth (the face of a sash against the
/// thigh), takes the carried weights too. A small loose shell (a pouch or
/// a buckle modelled apart) beside torso skin is treated the same way and
/// then given one set of weights, its mean, so it moves as one. Then
/// smoothing along the cloth, over the changed patch, and across short
/// edges. None when nothing hangs.
///
/// The result is one candidate among the fix's others: the fix keeps it
/// only where its own rules hold (no new failing finding, no region above
/// its energy cap, no more torn skin).
pub fn hang_cloth(model: &Model, ctx: &Ctx, motion: Option<&Ctx>) -> Option<Weights> {
    let sk = &model.skel;
    let anat = &sk.anatomy;
    let nv = model.nverts();
    let owner = |j: u32| crate::helpers::owner(sk, j as usize);
    let torso = |j: usize| matches!(anat.group.get(j), Some(Group::Torso));
    let limb = |j: usize| matches!(anat.group.get(j), Some(Group::Limb(_)));
    // Each limb bone's radius: the median distance from it of the skin it
    // carries most (its region's, where the bone has none of its own: a
    // rig's upper arm can carry no skin of its own), else its chain's.
    let nj = sk.joints.len();
    let mut dists: Vec<Vec<f64>> = vec![Vec::new(); nj];
    for v in 0..nv {
        if let Some(&(j, x)) = model.weights[v].first()
            && x >= 0.5
            && !model.rigid[v]
        {
            let o = owner(j);
            dists[o].push(sk.seg_dist(o, model.rest[v]));
        }
    }
    let mut radius = vec![0.0f64; nj];
    for (o, d) in dists.iter_mut().enumerate() {
        if d.len() >= 3 {
            d.sort_by(f64::total_cmp);
            radius[o] = d[d.len() / 2];
        }
    }
    for (r, b) in ctx.region_bone.iter().enumerate() {
        if let Some(b) = *b
            && !ctx.regions[r].piece
            && radius[owner(b as u32)] <= 0.0
        {
            radius[owner(b as u32)] = ctx.region_radius[r];
        }
    }
    for o in 0..nj {
        if radius[o] <= 0.0 && limb(o) {
            let parent = sk.jparent[o].filter(|&p| limb(p)).map(|p| radius[p]).unwrap_or(0.0);
            let child = sk.jchildren[o].iter().map(|&c| radius[c]).fold(0.0, f64::max);
            radius[o] = if parent > 0.0 { parent } else { child };
        }
    }
    // The torso bone each limb hangs from (an arm from the chest, a leg
    // from the hips): weight a limb lets go of goes there.
    let root: Vec<Option<u32>> = (0..nj)
        .map(|o| {
            if !limb(o) {
                return None;
            }
            let mut x = sk.jparent[o];
            while let Some(p) = x {
                if torso(p) {
                    return Some(p as u32);
                }
                if !limb(p) {
                    return None;
                }
                x = sk.jparent[p];
            }
            None
        })
        .collect();
    // Share of each weight that stays on its limb (1 lying on it, 0 clear).
    let keep = |v: usize, j: u32| -> f64 {
        let o = owner(j);
        if !limb(o) || radius[o] <= 0.0 {
            return 1.0;
        }
        let s = sk.seg_dist(o, model.rest[v]) / radius[o];
        1.0 - smoothstep((s - TOUCH) / (FREE - TOUCH))
    };
    let free: Vec<f64> = (0..nv)
        .map(|v| {
            if model.rigid[v] || model.parts[model.vpart[v] as usize].piece {
                return 0.0;
            }
            model.weights[v].iter().map(|&(j, x)| x * (1.0 - keep(v, j))).sum()
        })
        .collect();
    let loose: Vec<bool> = free.iter().map(|&f| f >= LOOSE_MIN).collect();
    if !loose.iter().any(|&l| l) {
        return None;
    }
    let torso_part = |vw: &VW| -> VW { vw.iter().copied().filter(|&(j, x)| x > 0.0 && torso(owner(j))).collect() };
    let torso_share = |vw: &VW| torso_part(vw).iter().map(|e| e.1).sum::<f64>();
    // Skin the cloth hangs from: torso skin, not itself loose (a hood's
    // rim on the shoulders hangs from the head, and turns with it).
    let anchor: Vec<bool> = (0..nv).map(|v| !loose[v] && !model.rigid[v] && torso_share(&model.weights[v]) >= 0.5).collect();
    if !anchor.iter().any(|&a| a) {
        return None;
    }
    // Loose vertices reached from an anchor along the cloth (by edges
    // through loose vertices).
    let mut reached = anchor.clone();
    let mut st: Vec<usize> = (0..nv).filter(|&v| anchor[v]).collect();
    while let Some(v) = st.pop() {
        for &u in &model.adj[v] {
            let u = u as usize;
            if loose[u] && !reached[u] {
                reached[u] = true;
                st.push(u);
            }
        }
    }
    // Small loose shells (a pouch, a buckle) not reached along the mesh
    // hang too, where torso skin of another shell is a feature size away.
    let mut comp = vec![usize::MAX; nv];
    let mut shells: Vec<Vec<usize>> = Vec::new();
    for s in 0..nv {
        if comp[s] != usize::MAX {
            continue;
        }
        let id = shells.len();
        comp[s] = id;
        let mut st = vec![s];
        let mut vs = Vec::new();
        while let Some(v) = st.pop() {
            vs.push(v);
            for &u in &model.adj[v] {
                if comp[u as usize] == usize::MAX {
                    comp[u as usize] = id;
                    st.push(u as usize);
                }
            }
        }
        shells.push(vs);
    }
    let anchors: Vec<usize> = (0..nv).filter(|&v| anchor[v]).collect();
    let small = |vs: &[usize]| vs.len() * 33 < nv;
    let mut rigid_shells: Vec<usize> = Vec::new();
    for (id, vs) in shells.iter().enumerate() {
        if !small(vs) || !vs.iter().any(|&v| loose[v]) || vs.iter().any(|&v| anchor[v]) {
            continue;
        }
        // Tied on where it touches torso skin of another shell (a pouch
        // on its belt), not across the body (ribbons at an ankle).
        let near = vs
            .iter()
            .flat_map(|&v| anchors.iter().filter(|&&a| comp[a] != id).map(move |&a| (model.rest[a] - model.rest[v]).len()))
            .fold(f64::INFINITY, f64::min);
        if near > ctx.feature {
            continue;
        }
        for &v in vs {
            if loose[v] {
                reached[v] = true;
            }
        }
        rigid_shells.push(id);
    }
    let hung: Vec<bool> = (0..nv).map(|v| loose[v] && reached[v] && !anchor[v]).collect();
    // Whose cloth each vertex is, by the check's own rule (`owner::own_bones`):
    // weight on a limb it does not belong to (a cape's hem on the arm
    // beside it) always lets go.
    let (vbone, vgroup, foreign) = crate::owner::own_bones(model, ctx, &model.weights);
    let is_foreign = |v: usize, j: u32| foreign[v].as_ref().is_some_and(|(home, _)| !home.iter().any(|e| e.0 == j));
    // Skin a pushed cloth vertex can take its weights from: not loose, and
    // the limb's own or the torso's.
    // Skin held off its own limb: along the middle of a limb bone, yet
    // partly on another group's bones (the face of a sash that lies on the
    // thigh, tied half to the waist).
    let held: Vec<bool> = (0..nv)
        .map(|v| {
            let o = vbone[v];
            if loose[v] || model.rigid[v] || !limb(o) || model.parts[model.vpart[v] as usize].piece {
                return false;
            }
            let t = crate::math::segment_distance(model.rest[v], sk.head[o], sk.tail[o]).0;
            let on: f64 = model.weights[v].iter().filter(|e| anat.group.get(owner(e.0)) == Some(&vgroup[v])).map(|e| e.1).sum();
            (MID.0..=MID.1).contains(&t) && on < SOUND
        })
        .collect();
    // The part of it that belongs to hanging cloth: reached from it through
    // held skin.
    let mut lying = vec![false; nv];
    let mut st: Vec<usize> = (0..nv).filter(|&v| hung[v]).collect();
    while let Some(v) = st.pop() {
        for &u in &model.adj[v] {
            let u = u as usize;
            if held[u] && !lying[u] {
                lying[u] = true;
                st.push(u);
            }
        }
    }
    // How far along the cloth each such vertex is from where it is tied on.
    let mut tie = vec![f64::INFINITY; nv];
    {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let mut heap = BinaryHeap::new();
        for v in (0..nv).filter(|&v| anchor[v] && !lying[v]) {
            tie[v] = 0.0;
            heap.push(Reverse((0u64, v)));
        }
        while let Some(Reverse((bits, v))) = heap.pop() {
            let dv = f64::from_bits(bits);
            if dv > tie[v] {
                continue;
            }
            for &u in &model.adj[v] {
                let u = u as usize;
                if !hung[u] && !lying[u] {
                    continue;
                }
                let du = dv + (model.rest[u] - model.rest[v]).len();
                if du < tie[u] {
                    tie[u] = du;
                    heap.push(Reverse((du.to_bits(), u)));
                }
            }
        }
    }
    // Tied on there, it gives way to a limb over a short run of cloth (the
    // ends of a knot at the belt, in front of the hip).
    let taken = |v: usize| if tie[v].is_finite() { smoothstep(tie[v] / (TIED * ctx.feature)) } else { 1.0 };
    let skin: Vec<usize> =
        (0..nv).filter(|&v| !loose[v] && !held[v] && !model.rigid[v] && !model.parts[model.vpart[v] as usize].piece).collect();
    // How far each hanging vertex lies in a limb's way: hung from the torso
    // alone, how deep a limb of its own passes into it in some pose (a
    // thigh swinging forward into a sash in front of it). 1 where the limb
    // would go through it, 0 where the limb never reaches it.
    let hang_of = |v: usize| -> VW { normalize_vw(model.weights[v].iter().map(|&(j, x)| (root[owner(j)].unwrap_or(j), x)).collect()) };
    // A range-of-motion pose is the far end of a swing: the limb passes
    // everything on the way there. A clip's frames are the way itself.
    let judges: Vec<(&Ctx, usize)> = std::iter::once((ctx, SWING_STEPS)).chain(motion.map(|m| (m, 1))).collect();
    let mut push: Vec<f64> = vec![0.0; nv];
    for v in (0..nv).filter(|&v| hung[v]) {
        let hang = hang_of(v);
        // Its own limbs, every bone of them: a forearm swings through a
        // cape's hem that carries the upper arm's weight alone.
        // And the limb it hangs beside, whatever it is bound to (a hem
        // bound to an arm alone still hangs behind a thigh).
        let mine: Vec<&Group> = model.weights[v]
            .iter()
            .filter(|e| !is_foreign(v, e.0) && root[owner(e.0)].is_some())
            .filter_map(|e| anat.group.get(owner(e.0)))
            .chain(std::iter::once(&vgroup[v]))
            .collect();
        let own: Vec<usize> =
            (0..nj).filter(|&o| root[o].is_some() && radius[o] > 0.0 && anat.group.get(o).is_some_and(|g| mine.contains(&g))).collect();
        let mut depth = f64::INFINITY;
        for &(judge, steps) in &judges {
            for p in 0..judge.poses.len() {
                let at = crate::skin::lbs_vertex(&judge.mats[p], &hang, model.rest[v]);
                for &o in &own {
                    let (a, b) = judge.segs[p][o];
                    for i in 1..=steps {
                        // On the way from rest to the pose.
                        let t = i as f64 / steps as f64;
                        let (a0, b0) = (sk.head[o], sk.tail[o]);
                        let at_t = model.rest[v].lerp(at, t);
                        let a_t = a0.lerp(a, t);
                        let dir = (b0 - a0).lerp(b - a, t).normalized();
                        let b_t = a_t + dir * ((b0 - a0).len() * (1.0 - t) + (b - a).len() * t);
                        depth = depth.min(crate::math::segment_distance(at_t, a_t, b_t).1 / radius[o]);
                    }
                }
            }
        }
        push[v] = taken(v) * (1.0 - smoothstep((depth - PUSH_FULL) / (PUSH_NONE - PUSH_FULL)));
    }
    // Hanging weights: limb weight the cloth stands clear of goes to the
    // torso bone that limb hangs from; weight on a limb it does not belong
    // to goes whole.
    let on_skin = |v: usize| -> Option<VW> {
        let ok = |u: usize| {
            let Some(&(j, _)) = model.weights[u].first() else { return false };
            let o = owner(j);
            torso(o)
                || anat.group.get(o) == Some(&vgroup[v])
                || (limb(o) && model.weights[v].iter().any(|e| owner(e.0) == o && !is_foreign(v, e.0)))
        };
        let u = skin
            .iter()
            .copied()
            .filter(|&u| ok(u))
            .min_by(|&a, &b| (model.rest[a] - model.rest[v]).len2().total_cmp(&(model.rest[b] - model.rest[v]).len2()))?;
        // Never onto a limb the cloth does not belong to (the skin beside
        // it can carry some of the other leg's weight).
        let other = |j: u32| {
            let o = owner(j);
            let g = anat.group.get(o);
            is_foreign(v, j)
                || (limb(o)
                    && g != Some(&vgroup[v])
                    && !model.weights[v].iter().any(|e| !is_foreign(v, e.0) && anat.group.get(owner(e.0)) == g))
        };
        Some(normalize_vw(
            model.weights[u].iter().map(|&(j, x)| if other(j) { (root[owner(j)].unwrap_or(j), x) } else { (j, x) }).collect(),
        ))
    };
    let mut hang_w = model.weights.clone();
    // Pushed weights: those of the skin it lies on (the limb's own or the
    // torso's, never a limb it does not belong to).
    let mut push_w = model.weights.clone();
    for v in (0..nv).filter(|&v| hung[v]) {
        let mut out: VW = Vec::new();
        let mut moved: VW = Vec::new();
        for &(j, x) in &model.weights[v] {
            let o = owner(j);
            let k = if root[o].is_none() {
                1.0
            } else if is_foreign(v, j) {
                0.0
            } else {
                keep(v, j)
            };
            out.push((j, x * k));
            if let Some(t) = root[o] {
                moved.push((t, x * (1.0 - k)));
            }
        }
        // Cloth that hangs is held by the torso: the limb only nudges it.
        let on_limb: f64 = out.iter().filter(|e| root[owner(e.0)].is_some()).map(|e| e.1).sum();
        if free[v] >= HANGS && on_limb > NUDGE {
            let f = NUDGE / on_limb;
            for e in out.iter_mut() {
                if let Some(t) = root[owner(e.0)] {
                    moved.push((t, e.1 * (1.0 - f)));
                    e.1 *= f;
                }
            }
        }
        out.extend(moved);
        hang_w[v] = normalize_vw(out);
        push_w[v] = on_skin(v).unwrap_or_else(|| hang_w[v].clone());
    }
    // Smoothed along the cloth only (not into the skin it hangs beside),
    // so both faces of a strip and the stitched panels of a pouch move as
    // one; then the two are mixed by how far the cloth lies in the way.
    let along = |cur: &Weights| -> Weights {
        (0..nv)
            .map(|v| {
                if !hung[v] {
                    return cur[v].clone();
                }
                let ns: Vec<usize> = model.adj[v].iter().map(|&u| u as usize).filter(|&u| hung[u]).collect();
                if ns.is_empty() {
                    return cur[v].clone();
                }
                let k = ns.len() as f64;
                let mut acc: VW = cur[v].iter().map(|&(j, x)| (j, 0.5 * x)).collect();
                for u in ns {
                    acc.extend(cur[u].iter().map(|&(j, x)| (j, 0.5 * x / k)));
                }
                normalize_vw(acc)
            })
            .collect()
    };
    for _ in 0..super::helpers::passes(model, &hung, CLOTH_SMOOTH * ctx.feature) {
        hang_w = along(&hang_w);
        push = (0..nv)
            .map(|v| {
                if !hung[v] {
                    return push[v];
                }
                let ns: Vec<usize> = model.adj[v].iter().map(|&u| u as usize).filter(|&u| hung[u]).collect();
                if ns.is_empty() {
                    return push[v];
                }
                0.5 * push[v] + 0.5 * ns.iter().map(|&u| push[u]).sum::<f64>() / ns.len() as f64
            })
            .collect();
    }
    let mut cur = model.weights.clone();
    let mut changed = vec![false; nv];
    for v in (0..nv).filter(|&v| hung[v]) {
        let s = push[v];
        let mut acc: VW = hang_w[v].iter().map(|&(j, x)| (j, x * (1.0 - s))).collect();
        acc.extend(push_w[v].iter().map(|&(j, x)| (j, x * s)));
        cur[v] = normalize_vw(acc);
        changed[v] = true;
    }
    for v in (0..nv).filter(|&v| lying[v]) {
        if let Some(w) = on_skin(v) {
            let s = taken(v);
            let mut acc: VW = model.weights[v].iter().map(|&(j, x)| (j, x * (1.0 - s))).collect();
            acc.extend(w.iter().map(|&(j, x)| (j, x * s)));
            cur[v] = normalize_vw(acc);
            changed[v] = true;
        }
    }
    if !changed.iter().any(|&c| c) {
        return None;
    }
    let mut patch = dilate(model, &changed, 1);
    for &id in &rigid_shells {
        for &v in &shells[id] {
            patch[v] = false;
        }
    }
    let n_patch = super::helpers::passes(model, &patch, PATCH_SMOOTH * ctx.feature).max(1);
    let mut w = smooth(model, &cur, &patch, n_patch, 0.5);
    // Vertices a short edge apart (a seam's two sides, the folds of a
    // knot) move together: a small difference in weight there stretches
    // the edge many times over.
    let eps = SHORT * ctx.feature;
    for _ in 0..4 {
        w = (0..nv)
            .map(|v| {
                if !changed[v] || !patch[v] {
                    return w[v].clone();
                }
                let mut acc: VW = w[v].clone();
                let mut total = 1.0;
                for &u in &model.adj[v] {
                    let u = u as usize;
                    let len = (model.rest[u] - model.rest[v]).len();
                    if len < eps {
                        let k = (eps / len.max(eps / 3.0)).powi(2) - 1.0;
                        acc.extend(w[u].iter().map(|&(j, x)| (j, x * k)));
                        total += k;
                    }
                }
                if total > 1.0 { normalize_vw(acc) } else { w[v].clone() }
            })
            .collect();
    }
    for &id in &rigid_shells {
        let vs = &shells[id];
        let mut acc: VW = Vec::new();
        for &v in vs {
            acc.extend(w[v].iter().copied());
        }
        let mean = normalize_vw(acc);
        for &v in vs {
            if !model.rigid[v] {
                w[v] = mean.clone();
            }
        }
    }
    Some(prune_all(&w))
}
