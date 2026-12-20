# meshweights — build plan & roadmap

Standalone, engine-agnostic automatic skin-weight QA and repair for
game-bound characters and creatures (`weights` CLI, MIT Rust core, GPL
Blender extension). Designed to run as a weight gate after auto-rigging
and before animation or game-engine export across any character or
creature asset pipeline.

## Why

Tripo's auto-rig and other ML riggers give weights that pass structural
checks (rfcheck: ≤4 influences, weights sum to 1) but still deform badly:
elbows and knees collapse ("candy wrapper"), a hand vertex follows the
thigh, a cape tears off the back, the face pulls with the neck. rfcheck can't
see any of this because it doesn't move the rig. meshweights moves the rig,
measures what breaks, fixes it, and proves the fix with numbers and pictures.

## What it does

```
weights check  hero.glb [--poses rom.ron] [--json]   # score deformation, list bad regions
weights sheet  hero.glb --out sheet.png              # range-of-motion pose sheet, bad verts in red
weights fix    hero.glb --out fixed.glb [--method auto|smooth|geodesic|transfer|optimize]
weights compare a.glb b.glb --out ab.png             # same poses side by side, for a blind pair or the chat
```

`fix --method auto` builds several weight candidates, measures each on sets
of failing regions, picks the best plan exactly (gate first, then score; a
better candidate never picks a worse plan), blends at region seams with
widths in limb radii (not edge rings), and writes a report
(`fixed.report.json`) with before/after scores. Since 2026-10-05:
[`docs/pick-and-bands.md`](docs/pick-and-bands.md).

## Detection (moving the rig)

Range-of-motion (ROM) pose set per skeleton class (humanoid, quadruped,
custom): shoulders up/forward/back, elbows and knees to 140°, wrist and
ankle twist, spine bend and twist, head turn, finger curls, plus the asset's
own animation clips when present. For each pose, per vertex:

- **Volume loss:** local volume vs rest (catches candy wrapper at twisting
  joints).
- **Edge stretch:** edge length ratio vs rest, beyond a threshold.
- **Wrong-bone bleed:** a vertex weighted to a bone far away along the
  surface (geodesic distance from the bone's segment).
- **Weight noise:** high weight Laplacian (jagged, speckled weights).
- **Self-intersection:** triangles passing through other parts of the body
  (arm into torso, cape into legs).
- **Pieces:** capes/hair/skirts follow the right bones (shares rfcheck's
  `P_PIECE_BONES` rule).

Output: per-region scores (left forearm, right knee, cape...), a JSON
report, and a pose sheet with bad vertices painted red.

## Repair (candidate methods)

1. **Clean-up:** prune to 4 influences, renormalize, remove tiny weights,
   localized Laplacian smoothing on flagged regions only.
2. **Geodesic voxel binding:** voxelize the mesh and compute weights from
   geodesic distance through the voxels (Dionne & de Lasa 2013, the method
   behind Maya's geodesic voxel bind). Robust on non-manifold, multi-shell,
   self-intersecting AI meshes, where Blender's bone heat fails.
3. **Transfer + inpaint:** copy weights from a known-good rigged base where
   the surfaces match closely, and inpaint the rest (robust skin weight
   transfer via weight inpainting, Abdrashitov et al., SIGGRAPH Asia 2023).
   A fitted base body supplied via `--source` is used for humanoids.
4. **Optimize:** minimize deformation error over the ROM pose set with
   smoothness and locality terms, starting from the best candidate
   (bounded-biharmonic-style constraints: weights in [0,1], partition of
   unity, sparse).
5. **ML candidate:** SkinTokens weights for the rig's own skeleton
   (`weights fix --skintokens` runs `skintokens skin` via `$SKINTOKENS_BIN`
   or `PATH`) as one more candidate, never trusted blindly; it gets scored
   like the rest (higher raw and fixed quality on humanoid test rigs than
   the retired UniRig baseline).

The original Tripo weights are always candidate 0, so a fix never scores
worse than what came in.

## Stack

- `rust/`: core (MIT): mesh, skeleton, linear blend skinning, metrics,
  voxel geodesics, solvers. Reads/writes GLB with `gltf`. Byte-deterministic.
- `weights` CLI over the core.
- `blender/weightforge/` (GPL): panel with check, sheet, fix, and a heatmap
  view; talks to the CLI over files.
- Pose sheets rendered headless with Blender, or in-process (wgpu), whichever
  the P0 spike shows is simpler.
- Licences: check every paper's reference code and every crate before use.
  No GPL code in the Rust core.

## Phases and gates

| Phase | Builds | Gate (numbers in [`docs/archive/`](docs/README.md)) |
|---|---|---|
| P0 | Core: GLB read/write, skinning, ROM pose sets (RON), `check` with volume/stretch/bleed/noise metrics, JSON report | Synthetic fixtures with injected faults (noise, hand→thigh bleed, missing elbow falloff, cape on wrong bone): every fault found, 0 false alarms on the clean twin |
| P1 | `sheet`: ROM pose sheet with red bad-vertex overlay; `compare` A/B sheet | Golden images on the fixture mannequin; sheet readable on a phone (checked by eye) |
| P2 | `fix` methods 1-2 (clean-up, geodesic voxel binding) + per-region picking and seam blending | On fixtures: weight error vs ground truth drops ≥80%; deformation score better on every faulted region; output passes rfcheck |
| P3 | Methods 3-4 (transfer + inpaint, optimization) | Beats P2 on the 10 worst regions of the real test set |
| P4 | Real assets: 10+ auto-rigged characters (humanoid + creature), SkinTokens candidate | Report per asset; judged in blind picture pairs at the game camera ([`docs/blind.md`](docs/blind.md)), ≥8/10 rated better or equal |
| P5 | Blender extension + weight-gate CLI integration (`weights check`, then `fix` on failure) | End-to-end headless Blender + CLI run: faulted rig fails check → fixed → passes, with before/after sheets |

## Non-human & quadruped calibration roadmap

Real-clip tears already separate hand-made artist animals from generated
creatures, but the creature gate is **FAIL** on its last real run
(2026-11-20, `docs/rig-score.md`): ±45° per-bone poses tear deep
55–107 bone artist rigs, and pre-fixed creature inputs give sub-pixel
claims. Raw pre-`fix` inputs (`creature_calib.py --require-raw`) and the
opt-in `--gait` clips exist. A softer default range of motion and an
easier planted case were tried on 2026-11-22..24, tuned on held-out
failures and never measured; both were undone on 2026-11-25.

2026-12-19: the checker's own creature misreads were fixed first
(`docs/rig-score.md`, "Creature anatomy fixes"): facing from the feet's
toes, an appendage's bone tail as its far reach, and a tail root blending
the trunk. Dev artist median tears 4.96% -> 4.02% on poses and 8.54% ->
6.27% on clips; the held-out artist set (scored once) fell 2.06% -> 1.50%
and 2.19% -> 1.00%, none worse. Next:

1. **Creature range of motion:** derive any change from the dev set (12
   dev artist animals, 5 bench creatures) and show it on a real
   run before it replaces the ±45° default; the held-out sets score it
   once. Still open: the 12 held-out artist animals' poses (median 1.50%)
   now sit below the 3 held-out generated creatures (median 3.67%), but
   the dev generated creatures are pre-fixed. On the dev set the legged
   class's ±45° generic poses on its single trunk bone (`Body` / `Thorax`
   / `Abdomen`) are 40,511 of 82,523 cm² of artist pose tears; the
   legged trunk is now posed by named-direction bends at 20°, dev
   spider 16.68 → 13.19, trex 8.24 → 4.12, velociraptor 6.12 → 4.10,
   held-out median 1.43 / 1.00 (poses / clips). Separation still fails
   against the 1.08 / 2.60 raw generated creatures (`docs/rig-score.md`).
2. **Raw pre-`fix` generated creatures:** run `creature_calib.py
   --require-raw` on un-fixed auto-rigged creatures so `fix` makes visible
   claims. Done 2026-12-19 on the 5 dev bench creatures' raw route inputs
   (fixed two blind planted-case defects that blocked it: frame choice and
   dark-paint lift). Medians: artists 4.02 / 6.27 % (poses / clips) >=
   generated before 1.08 / 2.60 %, so separation FAILS; two of the five
   raw inputs still read pre-fixed by the detector (`shadow_beast` 1,191
   verts changed and 0 distinct claims, `upriver_rooted` 0 verts changed).
3. **Planted swaps the judge can see:** the planted case stays one mirrored
   role pair at its worst tearing frame; where the judge misses it, report
   that as a finding rather than choosing a frame that makes it easier.

## Rules

- Never ship a fix without before/after numbers and a sheet.
- Never move vertices; meshweights only changes weights (topology and shape
  belong to upstream mesh tools).
- Keep the bone names and hierarchy the GLB came with; renaming and
  retargeting belong to upstream rigging and animation tools.

## Pipeline review and work items

meshweights (repo weightforge, command weights)

Checks skin weights by bending the rig (range-of-motion poses and the game’s clips), reports torn skin as "tears", and repairs the weights (`weights fix`). It is the weight gate in both rig routes: human (motion `tools/tripo_rig.py`, step 4: fix, then check) and creature (skintokens `tools/creature_route.py:80,228,326`). It is also the bend judge in retopo's and skintokens' benches.

### Works today?

- Callers: `tripo_rig.py`, `creature_route.py`, `creature_blind.py`, `pick_score.py`, bodywrap `tools/base_body/job_rig.sh`, retopo `bench/creature/gamebench.sh` (as `weights-new` on the benchmark worker).
- Both route callers fall back to `<sibling>/weightforge/rust/target/release/weights` (motion `tripo_rig.py:154`, skintokens `creature_route.py:127`). Since the rename that path doesn't exist, so they work only when `weights` is on PATH or `WEIGHTS_BIN` is set.
- Tests: 14 integration files in `rust/core/tests` (`never_worse`, `p0_gate`, `p2_gate`, `blind` and others), 25 unit tests, `rust/cli/tests/cli_contract.rs`, and a headless Blender test (`blender/tests/test_headless.py`).
- Last measured run: 38 of today's clothed cast rigs, raw, on this machine, 2026-12-11 (`bench/cast_today.py`; `docs/rig-score.md`, "Clothed bodies"). With the checker corrected for clothing, mean tears go from 4.33% to 3.58% in the clips and from 4.63% to 3.13% on the poses, and torn skin in the clips from 1,354 to 674 cm² a rig. On the poses no rig has more tears than raw; in the clips 4 of 38 do, because the build does not give `fix` the clips (with them: none). The fix before this work, read by the same checker: 3.97% and 4.01%, torn 1,286 cm². Twist helpers left one-sided: 7 of 73 pairs (before: 12 to 13, all made by the fix).
- The run before: the 10 generated cast rigs on the benchmark worker, 2026-11-16 (`docs/archive/phase-4.md`). 0 of 10 got worse. Mean tears went from 3.58% to 3.12% (uncut) and 3.00% (leg cut). The audit could not find the artifacts or rerun the suite.

### Its benchmark

- **Number:** tears, the share of surface inside failing findings, on the game’s clips and the poses (`docs/rig-score.md`). `fix` must never make tears worse (`tests/never_worse.rs`).
- **Blind pairs:** claims are judged at the game’s follow camera, with a can't-tell control and a planted left/right swap (`docs/blind.md`). The old 0-100 score is retired wherever judge and tears agree against it.
- **Trust for humans: fair on bodies in body suits, lower on clothed ones.** It can fail (control, planted). The lines were set between hand-made rigs (median 0.36%) and the generated cast of 2026-11 (median 4.1%), all without loose clothing.
- **Overfitting check, 2026-12-11** (`docs/rig-score.md`, "Clothed bodies"):
  - The fix's gain was not fitted to particular rigs: on rigs made before its last change it cut tears 10% (clips) and 12% (poses), on rigs made after it 13% and 15%. Small on both.
  - The checker was fitted to a kind of body. On today's clothed cast it read 4 to 33% torn on rigs that show nothing torn at the game camera; most of it was cloth (skirts, coat tails, robes over unused leg bones) and the flank under a hanging arm. The fix believed it and made one robe worse while reporting it better.
  - Corrected the same day (unused bones, cloth round the legs, skin beside a limb); numbers in the doc. With the corrected checker the new fix cuts clip tears 15% on the tuning rigs and 18% on the six held-out rigs nobody looked at (poses 35% and 29%).
- **Problems:**
  - The held-out set of today's cast is used up: three of its nine rigs were looked at while the cloth rules were designed. Freeze the next generated characters before anyone looks at them (meshweights-12).
  - The cloth rules covered the legs only in that run (arms added later: meshweights-13). Wide sleeves and shoulder capes were judged as arm skin then.
  - The older held-out set (`bench/held_out.json`, 2 humans and 3 creatures) and the 10 cast rigs of 2026-11 are on the benchmark worker and were not rerun for the 2026-12-11 changes; the 7 older auto-rigged bodies on this machine were: six the same as with the old fix or better, one creature now left unchanged because the old fix's result for it reads as another body.
  - Creatures are not calibrated. Tears' lines come from human clips. Four-legged bodies get no clips, only poses (`rig-score.md`, "Known limits"). On hand-made low-poly animals the old score read 3.7 to 21.9 (retopo `docs/log.md`, Round 1). Yet tears is what judges every creature cut and creature rig.
  - The blind judge is one model on small counts (5 of 6 claims).

### Where it falls short

On today's cast (38 clothed rigs, 2026-12-11), after `fix`:

- Small gain in the clips: the area in failing findings falls 15% (67,236 → 57,343 cm² over the 38 rigs), tears 17%. At the game camera, in the poses the cast plays, a fixed rig cannot be told from the raw one; the gain shows in the hero's combat clips.
- Cloth with no bones of its own: a long coat or robe when the character kneels or falls, the shins folding up through the back of it (16% of what is still flagged, 15 rigs). Weights alone cannot settle it (meshweights-14).
- Sleeves and capes: ragged or wide sleeves moving with the thigh they touch (10%, 5 rigs), wizard sleeves stretching (5%, 3 rigs), a robe's sleeve spreading into a wing when the arm points (1 rig, unchanged by `fix`). The cloth rules cover the legs only (meshweights-13).
- Bodies that touch themselves: the inner thigh moving with the other thigh where the legs are one surface at the crotch (10%, 24 rigs), and the armpit proper (3%, 12 rigs).
- Limbs collapsing in deep bends (`volume` on thighs, upper arms, forearms: 22%).
- The poses-only build: 4 of 38 rigs come out with more tears in the clips than raw (meshweights-15).
- Twist helpers one-sided: every raw cast rig has its helpers unweighted, and `fix` weights them region by region; 7 of 73 pairs still come out one-sided (the guards gave the re-blend back). `check` prints the pair; how much it shows at the game camera was not measured.

From the older corpus (on the benchmark worker; not rerun on 2026-12-11):

- Generated cast rigs it can't repair: `cast_07` still 8.4% / 6.7% tears after `fix`, and `cast_08` 4.7% (`docs/archive/phase-4.md`).
- Overhead clips: `attack_3` (arms overhead) fails the recheck (`docs/archive/phase-5.md`).
- Bodies that touch themselves: crotch and armpit skin bridges between limbs on fused generated bodies (`docs/archive/research-2026-11.md`, ranked list). Bodywrap's base body has a leg-through-torso warning of 123 cm² at `hip_forward` (audit, `body-tools.md:58`).
- Creatures: creature 1 has 10.8% tears on decimate's cut (retopo `docs/log.md:41`). Quaternius hooves weighted to IK bones read as "wrong bone" (`rig-score.md`, "Known limits").

### Code health

1. Float comparisons that panic on bad input. `partial_cmp(..).unwrap()` runs on numbers read from the GLB:
   - `rust/core/src/scene.rs:348,363,446,489,502,527,539,575`
   - `rust/core/src/anatomy.rs:400,438,495`
   A NaN bone position panics instead of exiting 2 with a message.
2. Write errors swallowed. `rust/cli/src/main.rs:473,563,909` use `let _ = std::fs::write(...)`, so `findings.json`, `before_after.json` and a verdict can go missing with exit 0.
3. Files that do too much:
   - `rust/core/src/fix.rs` is 1,967 lines: candidates, ranking and guards in one file (audit).
   - `rust/cli/src/main.rs` is 1,443 lines with hand-written argument parsing.
4. Stale docs:
   - `PLAN.md` still routes results "to the inbox" and through genforge `gen character`.
   - `docs/phase-4.md` asks for "Owner inbox sign-off", against the owner's no-Dailies rule.
   - The PLAN title still says weightforge.
5. Four names for one tool: folder `meshweights`, repo `weightforge`, command `weights`, add-on `blender/weightforge`. That is why the callers' fallback paths broke in the rename. Hard-coded paths in this repo are clean: only the documented `../skintokens` default (`main.rs:142`).

### Other uses

- **Creatures of every body plan:** wings, tails, tentacles, snakes, many legs. They need their own poses and the creature-gait clips in the check.
- **The stylised game (chunky toon with thick outlines):** an inverted-hull outline shows every tear loudly. Big heads and short limbs need range-of-motion poses scaled to the body, not a 1.75 m human.
- **Cloth and capes:** chains for garments (TailorRig's idea in the research file). Rigid props on characters: `stiff_bends` already exists.
- **Faces:** shape keys are out of scope today.

### Work items

- **meshweights-1. Calibrate tears on creatures.**
  - Why: tears judges every creature cut and rig, but its lines come from humans.
  - What: tears on skintokens' 12 hand-made animals (the artists' rigs), against the 5 generated bench creatures before and after `fix`, on poses and creature-gait clips, plus blind pairs at the game camera.
  - The last documented real run failed. Use the existing `bench/creature_calib.py --require-raw` on pre-fix creatures. Tune on the development set and score the held-out sets once. The check passes when the hand-made median is below the generated median and the blind judge (control and planted valid) agrees with tears on at least 80% of claims. If not, fix the checker first.
  - Who: Opus. Needs: meshweights-5.
- **meshweights-2. Freeze a held-out set.**
  - What: 2 humans and 3 creatures never used in tuning. Listed by kind, with sha256s; the files stay outside the repo.
  - Gate: `bench/blind_bench.py` refuses ranking claims without a held-out run.
  - Who: Fable. Needs: none.
- **meshweights-3. Gate-writing: robust input and fix goldens.**
  - What: `rust/core/tests/robust_input.rs`. A GLB with a NaN node translation exits 2 with a message. An unwritable output folder exits non-zero. Plus `bench/fix_golden.sh`, which records the sha256 of every `weights fix` output on `tests/fixtures/`.
  - Gate: the new tests fail on today's main for the right reason. The golden list is committed.
  - Who: Opus. Needs: none.
- **meshweights-4. No panics, no silent writes.**
  - What: replace the `partial_cmp().unwrap()` calls in code-health finding 1 with `total_cmp` or an error. Report failed writes.
  - Gate: `cd rust && cargo fmt --all --check && cargo build --release && cargo test --release` green with zero warnings, `robust_input.rs` passing, and `bench/fix_golden.sh --check` unchanged.
  - Who: Carbon. Needs: meshweights-3.
- **meshweights-5. Creature clips in the check.**
  - Why: four legs get poses only today.
  - What: `weights check --motion` takes the creature-gait clips the creature route makes.
  - Gate: on the 5 bench creatures, clip tears are reported, and the planted swap is flagged on clips.
  - Who: Opus. Needs: none.
- **meshweights-6. Re-measure the 11-16 ranking on held-out rigs.**
  - Gate: `bench/blind_bench.py` on the held-out set. Tears are never worse, tears improve on most, and the control and planted case are valid.
  - Who: Opus. Needs: meshweights-2.
- **meshweights-7. Cut-cell geodesic graph in place of the voxel graph.**
  - Why: it stops near-touching thighs and armpits bridging. It is the research file's first pick.
  - Gate: same as meshweights-6, on the cast and the held-out set, plus `tests/never_worse.rs`.
  - Who: Opus. Needs: meshweights-2, -6.
- **meshweights-8. Split `fix.rs`, no behaviour change.**
  - What: candidates, ranking and guards each in their own module.
  - Gate: `bench/fix_golden.sh --check` identical and the full cargo gate in meshweights-4.
  - Who: Carbon. Needs: meshweights-3.
- **meshweights-9. Docs say what is true.**
  - What: take out inbox, Dailies and genforge `gen character` wording; rename the PLAN title.
  - Gate: `grep -rniE "inbox|dailies|gen character" PLAN.md README.md docs` prints nothing, and `cargo test --release` still passes.
  - Who: Carbon. Needs: none.
- **meshweights-10. Callers find the binary.**
  - What: fix the stale `weightforge/rust/...` fallbacks (motion `tripo_rig.py:154`, skintokens `creature_route.py:127`), in those repos.
  - Gate: `grep -rn "weightforge/rust" ../*/tools` prints nothing.
  - Who: Carbon. Needs: none.
- **meshweights-11. Catch coarse-mesh single-vertex / hard-boundary spikes and guard `geodesic-band` on open meshes.**
  - Why: on a coarse (~2k-tri) open humanoid (`D_OPEN_MESH`), `geodesic-band` repairing a tiny armpit sliver can paint an adjacent ribcage vertex ~99% onto `upper_arm`, causing a large visible armpit spike in `arm_up` while the sheet reports `(0)`. Four blind spots combine: long coarse rest edges (~84–137 mm) keep edge stretch under the 3.5x `D_STRETCH` threshold (2.7x in `arm_up`); even where `arms_overhead` crosses 3.5x, a 1-vertex-per-region split across `upper_arm` and `spine` regions falls below `region_min_bad = 3` (`report.rs` `finding_mask` hides it); `outlier()` (`metrics.rs`) treats a vertex touching a 1.0-weighted armpit neighbor as a hard boundary so it skips the Laplacian `kink` check; and `own_bones` (`owner.rs`) allows same-side torso-to-`upper_arm` blends while geodesic regions assign the vertex to `upper_arm`.
  - What: (1) add a posed silhouette / Laplacian spike or absolute-displacement check (scaled to body height) that fires on coarse single-vertex hard-boundary spikes without waiting for 3.5x edge ratio or 3 vertices in the same region, and (2) guard `geodesic-band` (especially when `solid.trusted == false` / `D_OPEN_MESH`) so clearing an armpit stretch cannot create a spike or tank adjacent chest/spine scores.
  - Gate: add a synthetic coarse-mesh single-vertex armpit-spike regression test in `rust/core/tests/` that fails on today's `main` (scores 0 bad in `arm_up`) and passes with the spike flagged in `check` and painted on `sheet`, plus `weights fix` never introduces a spike; keep the P0 gate, `never_worse.rs`, and full cargo checks (`cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test --locked --release`) green.
  - Who: Opus. Needs: none.

- **meshweights-12. Freeze a held-out set of clothed cast rigs.**
  - Why: the nine rigs made after 2026-12-10 were the held-out set for the 2026-12-11 changes and are used up (three were looked at during design).
  - What: the next 8 or more generated characters, raw, listed by kind with sha256s before anyone runs `check` on them; files stay outside the repo. `bench/cast_today.py` takes them as `"set": "held_out"`.
  - Gate: a change to `fix` or to a line is scored on them once, beside the tuning set.
  - Who: Fable. Needs: none.
  - Done 2026-12-19: 16 raw clothed humanoid rigs (`cast_01`..`cast_16`, 56 joints, 4,412 to 7,598 verts) frozen before any `check` ran on them. None was in the 2026-12-11 manifest and each is a distinct mesh from its character's scored version (chosen on file identity and vertex count, not on any score). Fleet data set `meshweights-cast-heldout` on f, y8 and z; repo list `bench/cast_held_out.json` has id, kind, sha256 only. Per-machine `cast_today.py` manifests sit outside the repo (`~/rigwork/meshweights_cast_heldout/manifest.json`). Score once.
- **meshweights-13. Cloth on the arms.**
  - Why: after the leg rules, the largest findings left on today's cast are wide sleeves (stretch on forearms, 500 to 1,200 cm² a sleeve on two robed rigs) and shoulder capes (upper arm "volume" and "not following").
  - What: the garment cuts of `garment.rs` across each arm (a sleeve is a cut far wider than the arm's own tube at the wrist; a cape is skin beside the arm), judged like leg cloth: by the arm coming through it and by its own stretch.
  - Gate: a mannequin with a wide sleeve and one with a shoulder cape fail today for the wrong reason and pass; a sleeve bound to the other arm still fails; held-out set of meshweights-12.
  - Who: Opus. Needs: meshweights-12.
  - Done 2026-12-20: `garment::arms` cuts 80 levels shoulder to wrist; a closed arm-round-not-trunk loop is a sleeve at 2x the wrist tube (widest closed arm-round-not-trunk loop over the last tenth before the wrist), a non-round close cut beside the arm is beside-cloth. `Ctx::arm_cloth` limits cloth to that arm's region or the torso (not the hand or hips); `owner::own_bones` lets it follow the same arm's bones and chest, not the other arm/hips/head; `assess` skips lag and volume and reports an arm through its cloth. Controls in `rust/core/tests/garment.rs` (12 tests) all pass: wide sleeve correct passes / bound to the other arm fails (`wrong_bone`), shoulder cape classed beside and passing, tight bare arm not cloth, wrist tube ignores a stray loop, widens for a flared cuff, sleeve split still tears, cape the arm comes through is `not_following`. `bench/fix_golden.sh --check` unchanged; cargo fmt/clippy/test release green. Tuning (26, old→new fixed means): clips tears 1.85→1.75 (−5%), poses 2.60→2.59 (−1%), torn and stretched slightly worse (driven by `t01`'s lost tear-smooth repair; docs/rig-score.md). Frozen held-out 16 scored once: raw→fixed clips tears 4.51→3.31 (−27%), poses 8.20→5.35 (−35%), torn cm² −22%/−41%, stretched −32%/−21%; one rig `cast_01` has more clips tears. Conservative failures kept: `t14` right forearm wrong-bone on hips stays; `t10` single wide upper-arm cut stays skin.
- **meshweights-14. Cloth that a kneeling leg comes through.**
  - Why: a long coat or robe has no bones of its own. When the character kneels or falls, the shins fold up through the back of it (`cloth over the shin`, 31 findings on 38 rigs). Weights alone can only choose between the cloth staying behind and the cloth riding up with the shin.
  - What: decide per garment which is less wrong at the game camera (blind pairs), or give long garments a bone chain (TailorRig's idea, `docs/archive/research-2026-11.md`); the second moves outside "weights only".
  - Who: owner's call first.
- **meshweights-15. The build gives `fix` the clips.**
  - Why: the game's build runs `weights fix --poses ...` without `--motion`, so the never-worse guard and the posed-surface guard see the poses only. On the 38 cast rigs of 2026-12-11, 4 came out with more tears in the clips than raw; given the clips, none did in either group, clips tears fell 19% instead of 17% and torn skin in the clips 58% instead of 50% (poses tears 26% instead of 32%), for about 1.5 times the run time.
  - What: pass the hero's clips (`--motion`, `--motion-clips`) in the build's fix step. The change is in the build tool, not here.
  - Who: Carbon. Needs: none.

### Name

Use `meshweights` for the folder, repo and add-on, and keep the command `weights`. Today there are four names for one tool, and the rename already broke two callers.
