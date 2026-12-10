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
failures and never measured; both were undone on 2026-11-25. Next:

1. **Creature range of motion:** derive any change from the dev set (12
   dev artist animals, 5 bench creatures) and show it on a real
   run before it replaces the ±45° default; the held-out sets score it
   once.
2. **Raw pre-`fix` generated creatures:** run `creature_calib.py
   --require-raw` on un-fixed auto-rigged creatures so `fix` makes visible
   claims.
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
- Last measured run: the 10 generated cast rigs on the benchmark worker, 2026-11-16 (`docs/phase-4.md`). 0 of 10 got worse. Mean tears went from 3.58% to 3.12% (uncut) and 3.00% (leg cut). The audit could not find the artifacts or rerun the suite.

### Its benchmark

- **Number:** tears, the share of surface inside failing findings, on the game’s clips and the poses (`docs/rig-score.md`). `fix` must never make tears worse (`tests/never_worse.rs`).
- **Blind pairs:** claims are judged at the game’s follow camera, with a can't-tell control and a planted left/right swap (`docs/blind.md`). The old 0-100 score is retired wherever judge and tears agree against it.
- **Trust for humans: fair.** It can fail (control, planted). The lines were set between hand-made rigs (median 0.36%) and the generated cast (median 4.1%).
- **Problems:**
  - No held-out set. The 2026-11-16 ranking change (59733da: `EDIT_MU` 0.04, energy caps) was tuned and measured on the same 10 cast rigs.
  - Creatures are not calibrated. Tears' lines come from human clips. Four-legged bodies get no clips, only poses (`rig-score.md`, "Known limits"). On hand-made low-poly animals the old score read 3.7 to 21.9 (retopo `docs/log.md`, Round 1). Yet tears is what judges every creature cut and creature rig.
  - The blind judge is one model on small counts (5 of 6 claims).

### Where it falls short

- Generated cast rigs it can't repair: `cast_07` still 8.4% / 6.7% tears after `fix`, and `cast_08` 4.7% (`docs/phase-4.md`).
- Overhead clips: `attack_3` (arms overhead) fails the recheck (`docs/phase-5.md`).
- Bodies that touch themselves: crotch and armpit skin bridges between limbs on fused generated bodies (`docs/research-2026-11.md`, ranked list). Bodywrap's base body has a leg-through-torso warning of 123 cm² at `hip_forward` (audit, `body-tools.md:58`).
- Creatures: creature 1 has 10.8% tears on decimate's cut (retopo `docs/log.md:41`). Quaternius hooves weighted to IK bones read as "wrong bone" (`rig-score.md:155`).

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

### Name

Use `meshweights` for the folder, repo and add-on, and keep the command `weights`. Today there are four names for one tool, and the rename already broke two callers.
