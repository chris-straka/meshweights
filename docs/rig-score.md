# The rig checker's headline (2026-11-13)

What `weights check` now leads with, why, what was fixed in the checker
on the way, and the numbers the lines were set from. Supplementary
visual reports live outside this repository.

## Why

The 0-100 score is half the mean and half the single worst region, so it
counts faults rather than measuring quality: hand-made professional rigs
scored 3 to 70, the owner's own generated cast 20 to 78. The owner cannot
judge grey extreme poses and said what they do notice (2026-11-12): cloth
moving with the wrong bone, cloth not following its limb, stiff things
bending, limbs passing through each other, big stretch. The headline
measures those, on the game's own clips as well as on the poses.

## The headline

Per pose group (the game's clips, then the range-of-motion poses):

- **tears**: the share of the surface (area) inside failing findings.
  The vertex share is kept beside it (`tears_verts_pct`; the bench shelf
  and wrap-vs-graft reports used it).
- **findings as areas**, each named by part and side ("left thigh, outer
  side"), with the frame where it is worst and the amount, all on a body
  scaled to 1.75 m:
  - `wrong_bone`: a vertex is pulled more than 6 cm off where its own
    bones would put it by weight on a bone it does not belong to. It
    belongs to its own part's bones; the torso and head blend; torso skin
    may follow a limb's first bones (shoulder, upper arm, thigh: armpit,
    groin, a dog's flank) but not its forearm, hand, shin or foot; a limb
    never follows another limb.
  - `not_following`: skin round the middle of a limb (30-80% along the
    bone, within two limb radii) more than 5 cm and half a limb radius off
    the motion of its own bone and its children, held back by a bone off
    the limb.
  - `stiff_bends`: a part that should move as one piece is more than
    1.5 cm and 8% of its size off its best rigid motion. Stiff parts are
    pieces named for one (belt, buckle, pouch, plate, armour, bag,
    scabbard, bracer...) and small solid loose shells off the head.
  - `adrift`: a small loose shell of the body's own mesh (under 3% of its
    vertices: a lace's bow, a button, a buckle modelled apart) that in
    some frame is more than 2 cm farther from what holds it than at rest,
    measured where it touches (the vertices within 0.5% of the height of
    its nearest gap, each against the vertex it sits on). The body holds
    it where a vertex of it is within 2% of the height of a vertex of a
    big shell at rest. A loose part above it holds it instead (a pot
    hangs from a ring, the ring from a belt's tab) where that part is
    held itself and is nearer, surface to surface, than the body by 0.1%
    of the height: a hanging thing lies against the body too. Only from
    above, so a loop does not hang from the pouch under it. Counted
    whatever its area: a bow is under a square centimetre. Such a shell is
    too thin for the distance flood through the body to reach, so its
    home bone is that of the nearest vertex the flood did reach.
  - `limb_through`: skin of one part inside another (arm into torso, leg
    into leg), per pair of parts at its worst frame. Reported beside the
    tears (`through_cm2`), not in them: the clips cause it as often as the
    weights (a hand swung into the chest, a body lying on its arm). A
    failing finding on the clips, a warning on the poses (full bends poke
    by nature).
  - `stretch` (past 3.5x, the owner's line of 2026-11-11), `volume`,
    `bleed`, `noise` (speckle that shows), `unweighted`, `piece_follow`,
    as areas. `piece_bones` (rfcheck's contract rule) stays in the
    findings list, not the headline.

The score, `pass` and the old findings list are unchanged in the JSON
(external pipeline callers read them; `fix` gates on them).

Since 2026-11-15 a claim can be judged blind at the game camera
(`weights blind`, `weights blind-score`; [`blind.md`](blind.md)): where a
judge and tears agree against the score, that claim's score verdict
is retired, and the `compare --zoom` headline ranks by pass then
tears on the same rule. Tears is the kept measure throughout.

## The clips

`--motion character.glb` plays the source's clips (default `walk,run,
attack_1,dodge,hit,death`) on the checked rig, put on by bone role:
per frame, each source bone's world rotation change from rest is applied
to the target bone of the same role after aligning their rest
directions, with a yaw when the rigs face different ways. Measured
against external retargeting output for the same rig without contact
easing: within 1.8 cm at every joint. Contact passes (which ease hands
out of the body) move wrists up to 12 cm more, so an already-animated
rig is best checked on its own embedded clips; role transfer handles rigs
with different skeletons or naming conventions (CesiumMan, Victoria, the
fox). Clips are sampled at 15 frames a second.

## What was wrong in the checker, and the fix

- **Only the first skin was read.** Every skin's joints now merge into
  one list; each primitive's rest shape comes from its own skin; writing
  maps back per skin and appends a joint a skin lacks.
- **Bone roles came from substrings** (`ring` in `Eye_Ring` made it a
  finger; `bone_N` skeletons had no roles). Roles now come from structure
  and the mesh (`core/src/anatomy.rs`): feet are chains ending at the
  floor, clustered by distance or by meeting low in the tree; legs climb
  from them to the joint holding no other foot; the heaviest legs win
  (skirt chains weigh less). Two legs and an upright spine is a humanoid:
  the spine runs from the hips (where the legs meet) to the joint owning
  the crown; arms are the subtrees reaching farthest to each side; the
  head is the joint above the chest with the most vertices. In a leg the
  thigh is the last joint at hip height and the knee the joint halfway
  down; in an arm the hand is the first joint past 72% of the arm's
  reach, the upper arm starts after a clavicle (a whole-word name hint
  inside the chain structure found) or at the first joint clear of the
  midline, and the elbow is the joint nearest the middle of the arc.
  Four legs: a quadruped (`poses/quadruped.ron`); other counts: legged
  (leg swings and bends). Sides come from position. On the owner's cast
  and graft the roles equal the old name roles exactly; on the shelf they
  fix CesiumMan and RiggedFigure (generic before), the fox, horse and pug
  (quadrupeds now), and the VRM arms (roll bones were taken for arms).
- **Bone tails by one global vote**: 30 grafted finger bones following
  Blender's +Y convention flipped it for the whole body and swung the
  thighs ~55 degrees (a false shin bleed). Each joint is now decided on
  its own: it ends at the child on its +Y axis, else at the child
  continuing the chain.
- **Rigid-parented parts were untested.** An unskinned mesh under a joint
  is loaded riding it (`Model::rigid`), checked (it can pass through the
  body), never written, never changed by `fix`.
- **Noise tripped on 24 of 25 shelf models.** A speckle now counts only
  where it shows (some pose kinks it off its neighbours by a third of an
  edge) and only when it stands out of its neighbours (a coarse mesh's
  joint vertex halfway between them does not). Low-poly rigs: 5-14
  findings each before, 0 now; Snow 65 before, 2.
- **Flat skeletons** (deform bones exported without the bones joining
  them: 309 of Victoria's 312 joints were roots) bent one bone at a time,
  so a forearm bend left the hand behind. Such joints are now linked by
  position (`Skeleton::link_flat`) and posed through the links.

## Calibration (`bench/rig_score.py`, 2026-11-13)

Tears on the hero's six clips, % of the surface:

- hand-made game rigs (Quaternius UBC male/female, knight, two robots;
  Khronos CesiumMan, RiggedFigure; both VRM samples; the MPFB base):
  median 0.36 (0 to 1.0; the knight 7.1, its armour collapses lying
  down in the death clip). The old score's median for them was 15.
- the owner's ten generated cast rigs: median 4.1 (1.0 to 10.6).
  Old score median 61.
- the game's hero file: 8.8.

The lines were set between the two groups: on these clips hand-made
rigs reach 4-8 cm (wrong bone) and 2-4 cm (not following), the cast
7-70 cm. Tried and left out, with numbers:

- the belt line (the ring of torso skin between the hips and the first
  spine joint) as a stiff part on the clips: hand-made waists bend as
  much in a run (3.3 cm) as the game hero's (2.5 cm);
- painted parts on a fused body (a band of one colour round the waist,
  a patch unlike its surroundings): over 36 rigs they found one patch,
  the tip of a beard; the cast hero's belt is the colour of the vest it
  sits on.

So a belt on a fused generated body is not found yet; a modelled-apart
or named one is.

### Creature calibration (`bench/creature_calib.py`)

`bench/creature_calib.py` calibrates tears on hand-made artist animals
against raw pre-`fix` generated creatures (before and after `weights fix`) on poses
and creature-gait clips (`--creature-motion PATH`, own clips, or `--gait`
built-in neutral locomotion clips), and pairs every generated creature's before/after
at the game camera (`weights blind`).

#### Raw pre-`fix` benchmark workflow

- Generated directories discover `<name>.glb`, `<name>/raw.glb`, or `<name>/unfixed.glb`
  (parallel to artist `<name>/truth.glb`), keeping benchmark evaluation pointed at
  un-fixed inputs rather than second-pass already-fixed rigs.
- Each measured entry inspects `<stem>.report.json` (`verts_changed`, `mean_l1_change`)
  and `<blind>.key.json` (`distinct_claims`, `max_claim_rmse`) to flag pre-fixed
  inputs whose before/after deltas are sub-pixel (`total_claims == 0`).
- Passing `--require-raw` fails Mode 1 (`--out`) or Mode 2 (`--score`) whenever any
  generated input looks already fixed (`verts_changed == 0` or zero distinct
  visible blind claims). Passing `--gait` enables synthesized `walk`, `trot`,
  `lunge`, and `attack` clips when no motion source or own animations exist.

The calibration `--score` gate passes only when artist medians stay below
generated medians, zero generated creatures worsen after `weights fix`, all
blind control and planted-swap gates pass, raw pre-`fix` checks pass (under
`--require-raw`), and the blind judge agrees with tears on at least 80% of
judged claims.

#### Real-corpus calibration runs (2026-11-20, `meshweights-1`, fleet `j92vghq2`)

Measured with `weights` on the cut-cell geodesic graph (post-`meshweights-8`
split, `fix_golden.sh --check` 105/105 on fleet `9avuccsq`) across two
real creature sets, each judged by a fresh blind visual judge before
opening answer keys. This is the last real run; nothing since has
re-measured it, so these numbers stand.

1. **Standard dev calibration (12 Quaternius/Khronos artist animals vs 5 bench creatures, poses only — bench refs were rigged `--no-clips`):**
   - Medians (poses tears %): **Artist `3.83%`** < **Generated before `fix` `4.24%`** → **after `fix` `2.62%`** (`0/5` worse; separation **PASS**). Artist clips median: `2.91%`.
   - Blind game-camera gates (40 pairs): **`5/5` controls PASS**, **`5/5` planted swaps caught by eye and tears (`planted_ok` + `planted_tears_ok`)**, **`0/30` non-control/non-planted claims visibly distinct** (`cant_tell` on all 30 — the 5 bench refs were already pre-fixed by the creature route, so a second `weights fix` pass produces sub-pixel differences at 75° / 3.0 m).
   - Overall `creature_calib.py --score` gate: **FAIL** (`total_claims == 0`, cannot establish `>= 80%` claim agreement on already-fixed refs; raw un-fixed creature rigs are needed to generate visible before/after claims).
2. **Held-out calibration (12 frozen non-Quaternius CC0/CC-BY held-out artists from `skintokens-1` vs 3 frozen held-out creatures from `meshweights-heldout`):**
   - Medians (**clips** tears %): **Artist `0.47%`** < **Generated before `fix` `2.59%`** → **after `fix` `1.96%`** (`0/3` worse; **5.5x clips separation PASS**).
   - Medians (**poses** tears %): **Artist `4.92%`** >= **Generated before `fix` `4.54%`** → **after `fix` `1.52%`** (`0/3` worse; **poses separation FAIL**).
   - Blind game-camera gates (23 pairs): **`3/3` controls PASS**, **`3/3` planted swaps flagged by tears**, **`2/3` planted swaps caught by eye** (`creature_02` missed on a symmetric `attack@0.53s` lunge under a thick mane, matching `docs/blind.md`), **`0/17` claims visibly distinct** (`cant_tell`).
   - Overall `creature_calib.py --score` gate: **FAIL** (poses separation failed, `creature_02` planted eye miss, `total_claims == 0`).
   - **Actionable checker finding:** Real-clip tears cleanly separate hand-made non-Quaternius animals (`0.47%` median; `kaiju`, `m2m_dragon`, `m2m_snake`, `m2m_spider`, `octopus_dense`, `whale` all `0.00%`) from generated creatures (`2.59%`), whereas generic 45° poses bend every joint of 55–107 bone artist rigs (`bee_dense` `30.08%`, `shark_dense` `12.44%`, `eagle` `7.39%`, `panda` `7.00%`) blindly and invert the median. Calibrating creature tears reliably requires creature-specific clips/ROM poses and raw (pre-`weights fix`) generated creature inputs.

#### Held-out sets are for scoring, not tuning

Two sets are frozen for scoring a finished change once: the 12 held-out
artist animals (from `skintokens-1`) and the 5 rigs in `bench/held_out.json`. Range-of-motion poses, planted
swaps and blind frame choice are tuned on the dev set only (the 12 dev
artist animals and the 5 bench creatures), then run once on
the held-out sets. A change whose design came from a held-out failure has
to be re-derived on the dev set before its held-out run counts.

A third set was frozen on 2026-12-19 for the clothed cast
(`meshweights-12`): 16 raw (pre-`fix`) clothed humanoid rigs,
`cast_01`..`cast_16` (`bench/cast_held_out.json`: id, kind, sha256 only).
They were picked by file identity and vertex count against the 38-rig
2026-12-11 manifest, before any `check` was run on them, so the set has no
score history. `bench/cast_today.py` runs them as `"set": "held_out"`.
The files are the fleet data set `meshweights-cast-heldout`, outside the
repo; score once.

2026-11-25: the 11-22..24 changes that were tuned on held-out failures
were undone: the softened creature range of motion (18° single bends,
26° chain spreads, unposed eye/horn/ear/claw/feather and small leaf
bones, softer leg and quadruped angles), the whole-limb-chain planted
swap, planted frames picked by pixel difference, and the synthesized
`asymmetric_stride` frame. None was measured on a real run. The default
range of motion is again ±45° bend and twist per weighted bone for
bodies without a preset, `poses/quadruped.ron` at its 11-20 angles, and
30°/25° leg swings with 40° lower-leg bends on other legged bodies. The
planted case is again one mirrored role pair shown at the frame where it
tears most. Tests pin each (`creature_clips.rs`
`deep_55_to_107_bone_creatures_keep_the_full_45_degree_generic_rom`,
`tests/blind.rs` `planted_swap_is_one_role_pair_at_its_worst_tearing_frame`).

#### Creature arithmetic on the dev set: raw pre-fix generated creatures (2026-12-19)

`bench/creature_calib.py --require-raw` now runs the whole dev set to
completion (12 dev artist animals + the 5 dev bench creatures, raw
pre-`fix` rigs taken from the creature route's own inputs). Medians
(poses / clips tears %):

| group | poses | clips |
|---|---:|---:|
| dev artists (12) | 4.02 | 6.27 |
| generated, before fix (5) | 1.08 | 2.60 |
| generated, after fix (5) | 0.26 | 0.00 |

0 of 5 generated worsen. Two of the five raw inputs are flagged
pre-fixed by the detector (`shadow_beast` 1,191 verts changed, 0
distinct blind claims; `upriver_rooted` 0 verts changed — that raw rig
is already clean, 0.00% on poses), so the `--require-raw` verdict is
still FAIL and the pose/clip **separation fails**: the artists read
higher (4.02 / 6.27) than the generated creatures (1.08 / 2.60).

Two defects in the blind planted case had blocked this run; both are
fixed and pinned by unit tests (`blind::tests`):

- `planted_bad` took the largest failing finding of the swapped rig.
  A weight-only `bleed` finding reads the same in every pose and votes
  for the rest pose; on `upriver_rooted` a bleed tied a `wrong_bone`
  for the largest area and won the tie, so the planted picture was
  pixel-identical to the good one (RMSE 0.00; gk refuses < 5).
  `planted_frame` now uses the finding's worst pose, or the frame where
  the swap moves that skin most when the worst pose does not move it.
- `blind_colors` dimmed the character's own paint onto the dark
  backdrop; raw generated route outputs carry a near-black base-colour
  texture (mean luma 0.07), leaving charcoal on charcoal. Dimmed
  colours are now lifted to a mid-grey mean when below 0.35; bright
  paints are unchanged.

Planted cell RMSE (good vs swapped, gate gk > 5): abyss_horned
1.84 → 9.41, lurker 2.59 → 6.60, shadow_beast 2.27 → 9.49,
upriver_rooted 0.00 → 5.40.

#### Dev-set shape of the separation gap (2026-12-19)

Where the 12 dev artists' pose tears sit (cm², same checker):

| animal | ±45° generic poses | legged 30° legs | class presets |
|---|---:|---:|---:|
| spider | 24,323 | 15,882 | 0 |
| trex | 11,520 | 0 | 387 |
| velociraptor | 4,668 | 640 | 0 |
| rat | 0 | 0 | 18,752 |
| apatosaurus | 0 | 0 | 7,661 |
| cow | 0 | 0 | 5,520 |

The legged class's ±45° per-bone generic poses on the single trunk bone
(`Body` / `Thorax` / `Abdomen`) are 40,511 of 82,523 cm² across the
twelve. Softening that range of motion was tried on 2026-11-22..24 and
undone (it hid tears, `deep_55_to_107_bone_creatures_keep_the_full_45_degree_generic_rom`
pins the full range). Any ROM change for legged bodies has to be derived
on this dev set, keep that stress test, and then be shown on a real
`creature_calib.py` run before it replaces ±45°.

**Done 2026-12-19: legged trunk posed by named bends.** Derived on the
12 dev artist animals, where the ±45° generic poses on the legged
class's single trunk bone are the largest single share of pose tears.
`poses.rs` `default_poses` now poses the legged class's `spine*` with
named-direction bends (up / down / side / twist at 20°, the quadruped
preset's own directions) instead of `generic()`'s arbitrary perpendicular ±45°;
every other bone off the legs keeps its ±45° stress pose, and
`creature_clips.rs` `legged_trunk_is_posed_by_named_bends_not_generic_45`
pins both (fails on the old code: a trunk joint at 45°).

Dev artist animals, before -> after (`weights check --json`, poses
tears %): spider 16.68 -> 13.19, trex 8.24 -> 4.12, velociraptor
6.12 -> 4.10; the other nine unchanged. Dev-set 12-animal median poses
4.02 -> 3.97; `--require-raw` run (`creature_calib.py`, 12 dev artists
+ 5 raw bench creatures) still fails separation — artists 3.97 / 6.27
(poses / clips) vs generated-before 1.08 / 2.60 — and two of the five
raw inputs still read pre-fixed.

Held-out artist animals (scored once, 12): median poses 1.43, clips
1.00 (`bee_dense` 29.97 / 72.32 still dominates; the legged trunk change
does not touch it).

#### Creature anatomy fixes (2026-12-19)

Three anatomy reads on hand-made creature rigs were wrong, and the
checker flagged the rigs for it. Each was derived from the 12 dev artist
animals and scored once on the 12 held-out artist animals and the 3
held-out generated creatures (`weights check --json`, no clip transfer):

1. **Facing came from the last leg segment** (`anatomy.rs`), which on the
   rat, bat and dragon ends backward along the heel, so the neck read as a
   tail and the poses bent the wrong way. The feet's own low leaves now
   decide (falling back to the last segment when they disagree).
2. **An appendage reached only to its joints' heads**, so a head bone
   pointing forward with no forward child did not reach: the spider's
   thorax+head read as a tail and its abdomen as the head. A bone's tail
   now counts as its far end.
3. **A tail root blending the trunk read as the wrong bone** (`owner.rs`):
   the pug's tail root (`Back`) on its `Hips` bone and the horse's rump on
   the tail root were flagged. The tail's first bone now blends a torso or
   head bone, like the neck; tail skin on a leg is still flagged.

Dev artist animals, before -> after (`weights check`, tears %):

| animal | poses | clips |
|---|---:|---:|
| pug | 11.01 -> 4.19 | 7.91 -> 7.82 |
| rat | 14.21 -> 14.48 | 20.39 -> 14.59 |
| spider | 28.09 -> 16.68 | 16.75 -> 13.27 |
| horse | 3.57 -> 3.57 | 9.17 -> 4.72 |
| cow | 3.85 -> 3.85 | 10.48 -> 9.05 |
| **median (12)** | **4.96 -> 4.02** | **8.54 -> 6.27** |

Held-out artist animals (scored once, 12): median poses 2.06 -> 1.50,
clips 2.19 -> 1.00. `whale` poses 6.99 -> 1.90, `shark_dense` 10.16 -> 3.52
(clips 6.34 -> 2.01), `m2m_snake` 1.49 -> 0.00, `m2m_trex` clips 6.62 ->
5.99, `eagle` 1.12 -> 0.95; none worse. Held-out generated creatures:
`creature_03` poses 0.42 -> 0.40; `creature_01` 6.12, `creature_02` 4.37
unchanged. What is left on the artists is their own weight faults
(`limb_through` on clips does not count in tears) and the many-legged
rigs' leg-to-leg weights (the spider still reads 16.7% on poses).

The creature calibration gate (`creature_calib.py --score`) still needs
raw pre-`fix` generated creatures for visible claims; the five dev bench
creatures on this machine are already fixed.

#### Creature anatomy and gait clips

- **Structural creature anatomy (`anatomy.rs`):** Unpaired midline drooping chains (`DEF-tail.*`) are pruned before leg selection so heavy low tails never evict hind legs; quadruped anterior ribcage segments stay in `spine*`/`Torso` while `neck` and `head` separate cleanly even when neck mass exceeds skull mass; level-spine winged bipeds classify as `Legged` instead of `Humanoid`; structural roles cover `wing*.L/R`, `fin*.L/R`, `jaw`, and radial `limbK*` tentacles.
- **Neutral gait clips (`motion::creature_gait_clips`, `--gait`):** Synthesizes anatomy-driven `walk`, `trot`, `lunge`, and `attack` clips for clip-less non-humanoids when `--motion` is absent and `--gait` is passed. Opt-in; it adds a clip group and never replaces the range of motion.
- `poses/winged.ron` and `poses/multi_limb.ron` are softer opt-in presets (`--poses`), not the default.
- **Next empirical gate:** Re-run `bench/creature_calib.py --require-raw` end-to-end with raw un-fixed auto-rigged creature outputs (the frozen held-out creatures in `meshweights-heldout` are pre-fixed), tuned on the dev set and run once on the held-out sets. Until then the creature gate is **FAIL**.

## The posed skin and the face (2026-12-09)

Tears are mostly rules about which bone a piece of skin follows. On five
generated characters `fix` took tears from about 4% to about 2%, while a
second measure read off the posed surface alone (edge stretch and
collapsed area per pose, plain linear skinning in numpy) said several
poses got worse. Both were laid against close-up renders of the same
poses before and after, same camera, in clay, with stretch painted, and
in the character's paint. What the pictures showed:

- Neither measure was right alone. Tears credited the fix for meeting
  the bone rules and did not see what the skin then did: a wide flat web
  of stretched skin from torso to sleeve under a raised arm, a thigh
  coming through the tunic that used to ride on it. The second measure's
  worst single edge jumps with one face of a 2,000-vertex body, and its
  area past 2x also rose where the picture got smoother (a notch on a
  buttock gone, the skin round it evenly stretched).
- The fix trades one visible fault for another. Notches, slits and dents
  go; webs and pass-throughs come. At whole-body size most of it is hard
  to see.
- More crushed area (faces under a quarter of their size) did not show
  in the two cases looked at: the faces lie inside the fold of a bent
  knee or hip. Less of it once came with a dent gone.

So the check now also reports the **posed skin itself**, pose by pose
(`shape.rs`): area stretched past 2x, area torn past the stretch limit,
and, for information only, area crushed. `fix` is held to it patch by
patch (a patch: a connected area of changed weights): in every pose, the
stretched skin a patch adds (torn skin counted four times) may be no more
than a slack (15% of the pose's, at least 5 cm²) plus half the skin the
patch takes out of the tears. Half was set on the two cases above: the
web (256 cm² more stretched skin for some 130 cm² mended) goes back, a
change that mends several times what it stretches stays and is listed as
a trade in the closing lines. Torn skin (past the stretch limit) is not
for trading: a patch that adds more of it to a pose than its slack (10%
of the pose's, at least 2 cm² and at least two middling faces of the
mesh: one face of a 2,000-vertex body is 5 to 10 cm²) goes back whatever
it mends. A patch kept
for 2,380 cm² of mended shin had opened a hole at the hip in a crouch
(torn skin 8 to 50 cm² there), plain in the picture. So no pose comes
back with more torn skin; by stretched skin alone a pose can come back
with more, and the closing lines say where.

Where the check finds a lagging face, `fix` gives the skin of the head
zone to the head bone (`owner::face_to_head`): wholly from 0.6 neck radii
into the zone at the front and 2 at the back (a short blend at the nape
stretched it in a nod), starting half a radius outside the zone at the
front so the underside of the chin comes along. The same guard judges
it, on its own and after the body's changes: its patches are the head's,
so a thigh's torn skin is not laid at its door (it was, when the two were
one patch, and two face repairs went back for it).

**The face.** Generated rigs often bind the chin and jaw a quarter to a
half to the neck bone, so the lower face stays behind when the head
turns. Nothing caught it: torso and head blend freely under the
wrong-bone rule. `face_lags` measures it directly: skin of the head zone
(above the head joint, or ahead of the neck outside 1.6 neck radii and no
lower than one radius under the joint), ahead of the joint and within
2.4 neck radii of the upright line through it (past that it is a hood's
rim, a hat's brim or a long beard: the first hooded character looked at
had 1,350 cm² of hood flagged before this limit), that the rig binds at least a fifth to the head's bones and at least half to head and
neck together, and that a pose leaves more than 2.5 cm from where the
head bone alone would put it. The line was set by eye on 60 degree
turns: a chin 2.3 cm behind reads as a head turning, one 7.6 cm behind as
a jaw left on the neck.

## Clothed bodies: today's cast and the overfitting check (2026-12-11)

The lines above were set on bodies in body suits: hand-made rigs, the ten
generated cast rigs of 2026-11 and five generated characters on
2026-12-09. The game's cast today is clothed in one shell (robes, tunic
skirts, tabards, coats, wide sleeves, shoulder capes), each generated
whole and rigged by the generator's own humanoid rig, then put through
`fix`. Is the tool fitted to its old benchmark?

**The set.** 38 cast rigs as generated, before any repair
(`bench/cast_today.py`; files and names stay outside the repo). Split by
date against the last change to the algorithm before this work (16d468f,
2026-12-10): 26 existed before it (**tuning**: the fix and its lines could
have been set with them in view), 9 were generated after it
(**held-out**), 3 in the 45 minutes between are reported apart. The split
is by file date; which rigs were actually looked at during tuning is not
recorded anywhere. Each rig is checked raw, fixed exactly as the game's
build does it (`weights fix --poses poses/humanoid_game.ron`, no clips),
and checked again, on the hero's six clips (walk, run, attack, dodge,
hit, death) and on the game's poses.

**What the checker said before this work, and what the pictures said.**

| set | n | clips tears %, raw → fixed | poses tears %, raw → fixed |
|---|---|---|---|
| tuning | 26 | 6.80 → 6.11 | 10.42 → 9.12 |
| held-out | 9 | 10.72 → 9.29 | 13.13 → 11.12 |

Every one of 36 rigs was then shot raw and fixed in the game, at the game
camera in the game's lighting, standing, walking, kneeling, sitting,
pointing, arms out and lying. Raw, they look right: no rig shows a tear
at that distance in those poses, except one robe whose sleeve spreads
into a wing when it points. Fixed, 35 are indistinguishable from raw, and
that one robe is worse (spikes out of the hem when it kneels and sits).
A headline of 4 to 33% torn against pictures with nothing torn is a
checker that is wrong, and close-ups of its largest findings showed what
it was calling torn: cloth.

**Findings.**

1. *The fix's gain was not fitted to particular rigs.* It cut tears by
   10% (clips) and 12% (poses) on the tuning set and by 13% and 15% on
   the held-out set. The gain is as small on rigs it could have been tuned on as on
   rigs it never saw.
2. *The checker was fitted to a kind of body.* Its rules say which bone a
   piece of skin may follow, and they were drawn on bodies without loose
   clothing. On a clothed body most of what failed was cloth doing what
   cloth does: a skirt blending both thighs ("wrong bone"), a coat tail
   hanging from the hips ("not following"), a robe over legs the rig left
   without weight ("bleed" against bones that move nothing), and on
   nearly every rig the flank under the armpit, which lies nearest the
   hanging arm's bone and is held by the chest ("upper arm not
   following").
3. *The fix believed the checker.* On one robe it bound the hem to leg
   bones the rig had left unused; torn skin in the clips went from
   516 to 19,487 cm² while the fix reported an improvement, because the
   build gives it the poses only and it judged itself by rules that were
   wrong there. Across the tuning set the old fix left *more* torn skin
   than it found (243 → 835 cm² a rig in the clips).
4. *The held-out set is now used.* Three of its nine rigs were looked at
   closely (reports and close-ups) while the rules below were designed,
   and all nine were scored several times. The table below gives the six
   that were only scored on their own line. The next change needs a
   fresh held-out set: the next characters generated, frozen before
   anyone looks at them.

**What changed in the checker** (each with a mannequin test that fails
without it; no existing line was moved):

- *Bones a rig leaves unused are not part of the body* (`dead_joints`):
  an unweighted chain with no weighted joint below it is not a region,
  not a bone skin can be "nearer" to, and not a bone a repair may bind
  to. Trunk weight on skin that hangs beside a limb the trunk is an
  ancestor of is not bleed.
- *Cloth round the legs* (`garment.rs`): 200 level cuts between ankles
  and hips; a closed cut that goes round both legs and is at least 1.5
  times as large as the two leg tubes below it is cloth, and so is a cut
  that goes round neither leg beside them (a coat tail, a tabard).
  Measured on the cast: trunks and trousers 1.0 to 1.3 times the legs, a
  tunic 1.87, coats 1.7 to 3, robes 5 and more. Cloth may blend both
  thighs and the hips and hang from the hips. It is judged by what it
  can do wrong: the leg coming through it (cloth nearer the posed leg
  bone than 0.6 of that leg's radius and at least 2 cm under its skin
  fails as `not_following`, "cloth over the ...") and its own stretch
  and tearing.
- *Skin beside a limb is not skin round it* (`behind_skin`): skin in a
  limb's region with other skin between it and the limb's bone (the
  flank beside a hanging arm) is not judged as that limb's skin held
  back. Where arm and trunk are one fused surface nothing lies between,
  and the finding stands.

**What changed in the fix.**

- It binds nothing to an unused bone, every bone that carried skin in
  the input still carries some (one the repair emptied gets its own
  share back where it held most), and a result that reads as a different
  body (a limb or the head on another bone, legs where the input had
  none, a bone moved from the spine into the tail) is not returned. A
  chain such as the spine may take in a bone that had no role. The first
  forms of these rules were too blunt or too loose: they cost two of the
  seven older bodies their repair, and then let a creature's result read
  as another body (3% torn by the fix's own check, 11% read back); the
  regression run caught both.
- The posed-surface guard put a whole patch back for the worst corner of
  it: a repair of 600 vertices from an arm to the chest went back for
  112 cm² torn at one end, and 12 of the 38 rigs lost a repair that way.
  A patch over its allowance now gives back the skin that pays (the faces
  that stretch or tear more, two rings round them) and is judged again by
  the same rule; after four rounds, or if most of it pays, it goes back
  whole. What is kept has passed the same test as before.

**Numbers with the corrected checker** (means per rig; "old fix" is the
fix before this work, its outputs read by the same checker; torn and
stretched are the posed skin, cm² on a 1.75 m body):

| set | n | measure | raw | old fix | new fix | cut, old fix | cut, new fix | new fix: rigs better / same / worse than raw |
|---|---|---|---|---|---|---|---|---|
| tuning | 26 | clips tears % | 3.78 | 3.64 | 3.23 | 4% | 15% | 16 / 7 / 3 |
| tuning | 26 | poses tears % | 3.74 | 3.41 | 2.44 | 9% | 35% | 24 / 2 / 0 |
| tuning | 26 | clips torn cm² | 243 | 835 | 44 | −244% | 82% | 10 / 14 / 2 |
| tuning | 26 | poses torn cm² | 130 | 625 | 44 | −379% | 66% | 13 / 10 / 3 |
| tuning | 26 | clips stretched cm² | 3,570 | 4,380 | 3,309 | −23% | 7% | 12 / 5 / 9 |
| tuning | 26 | poses stretched cm² | 1,626 | 2,467 | 1,421 | −52% | 13% | 16 / 5 / 5 |
| held-out | 9 | clips tears % | 6.20 | 5.24 | 4.78 | 16% | 23% | 8 / 0 / 1 |
| held-out | 9 | poses tears % | 7.67 | 6.15 | 5.30 | 20% | 31% | 9 / 0 / 0 |
| held-out | 9 | clips torn cm² | 4,906 | 2,907 | 2,610 | 41% | 47% | 6 / 3 / 0 |
| held-out | 9 | poses torn cm² | 2,459 | 1,576 | 1,465 | 36% | 40% | 5 / 3 / 1 |
| held-out | 9 | clips stretched cm² | 12,846 | 9,835 | 8,732 | 23% | 32% | 6 / 1 / 2 |
| held-out | 9 | poses stretched cm² | 7,481 | 5,864 | 5,366 | 22% | 28% | 5 / 0 / 4 |
| held-out, only scored | 6 | clips tears % | 4.81 | 4.25 | 3.93 | 12% | 18% | 5 / 0 / 1 |
| held-out, only scored | 6 | poses tears % | 7.24 | 5.87 | 5.11 | 19% | 29% | 6 / 0 / 0 |
| held-out, only scored | 6 | clips torn cm² | 1,990 | 1,924 | 1,131 | 3% | 43% | 3 / 3 / 0 |
| held-out, only scored | 6 | poses torn cm² | 1,140 | 1,045 | 658 | 8% | 42% | 2 / 3 / 1 |
| held-out, only scored | 6 | clips stretched cm² | 6,140 | 6,180 | 5,103 | −1% | 17% | 3 / 1 / 2 |
| held-out, only scored | 6 | poses stretched cm² | 4,003 | 3,856 | 3,134 | 4% | 22% | 2 / 0 / 4 |
| between | 3 | clips tears % | 3.38 | 3.09 | 3.00 | 9% | 11% | 3 / 0 / 0 |
| between | 3 | poses tears % | 3.26 | 2.74 | 2.54 | 16% | 22% | 3 / 0 / 0 |
| between | 3 | clips torn cm² | 326 | 325 | 325 | 0% | 0% | 1 / 2 / 0 |
| between | 3 | poses torn cm² | 163 | 162 | 162 | 1% | 1% | 1 / 2 / 0 |
| between | 3 | clips stretched cm² | 3,362 | 3,641 | 4,149 | −8% | −23% | 0 / 1 / 2 |
| between | 3 | poses stretched cm² | 1,329 | 1,406 | 1,477 | −6% | −11% | 0 / 0 / 3 |
| all | 38 | clips tears % | 4.33 | 3.97 | 3.58 | 8% | 17% | 27 / 7 / 4 |
| all | 38 | poses tears % | 4.63 | 4.01 | 3.13 | 13% | 32% | 36 / 2 / 0 |
| all | 38 | clips torn cm² | 1,354 | 1,286 | 674 | 5% | 50% | 17 / 19 / 2 |
| all | 38 | poses torn cm² | 684 | 814 | 390 | −19% | 43% | 19 / 15 / 4 |
| all | 38 | clips stretched cm² | 5,751 | 5,614 | 4,660 | 2% | 19% | 18 / 7 / 13 |
| all | 38 | poses stretched cm² | 2,989 | 3,188 | 2,360 | −7% | 21% | 21 / 5 / 12 |

What the numbers say:

- *The raw rigs.* The corrected checker reads the same raw rigs at 3.78%
  (tuning) and 6.20% (held-out) torn in the clips where the old one read
  6.80% and 10.72%: over 40% of the old headline on this cast was cloth
  and flank.
- *The old fix* cut tears by 4% and 9% (tuning, clips and poses) and by
  16% and 20% (held-out), and left the skin itself worse on the tuning
  set (torn 243 → 835 cm² a rig in the clips). Summed over the 38 rigs,
  the area in failing findings in the clips did not move: 67,236 →
  67,748 cm².
- *The new fix* cuts tears by 15% and 35% (tuning) and by 23% and 31%
  (held-out; 18% and 29% on the six only scored), and torn skin in the
  clips by 82% and 47%. Failing area in the clips: 67,236 → 57,343 cm²
  (−15%). On the poses the gain is the same size on rigs it never saw
  as on the tuning set; in the clips it is somewhat smaller on the six
  held-out rigs nobody looked at (18% against 15% to 23% elsewhere), so
  some of it may be fitted to what was looked at.
- *Per rig.* On the poses, which the build gives the fix, no rig has
  more tears than raw (36 better, 2 the same). On the clips, which it
  does not, 4 of 38 have more (by 0.02 to 1.4 points), and a few have a
  little more torn skin (in the clips one rig 0 → 24 cm² and one 38 →
  42; on the poses three rigs 3 to 9 cm² more). Given the clips as well (`--motion`, `--motion-clips`),
  no rig has more tears than raw in either group: clips tears fall 19%
  and torn skin in the clips 58% (poses tears 26% instead of 32%: more
  is refused; two rigs keep 6 to 9 cm² more torn skin), for about 1.5
  times the run time. The build should pass them.
- *In the game.* The six rigs with the largest changes were shot again
  with the new fix. The robe the old fix damaged kneels and sits as it
  does raw (no spikes); its sleeve still spreads into a wing when it
  points, as it does raw. One wizard's wide sleeve, a flat panel raw
  and with the old fix when the arm points or is held out, hangs from
  the arm like cloth with the new fix. The others cannot be told from
  raw at the game camera in the cast's own poses. The measured gains are in the hero's
  clips (run, dodge, death), which push a rig much further than standing,
  walking, kneeling and pointing do.

**Twist helpers made one-sided by the fix.** A rig check run over the
cast the same day (outside this repo) found left and right twist helpers
holding skin on one side only, so that one shoulder or hip turns
differently from the other, and `fix` adding it to rigs that had none.
On this set it is all the fix: every raw rig comes with its helpers
unweighted (0 of 73 pairs one-sided), and the fix weights them region by
region, so the left arm can come out re-blended and the right one not.
One-sided pairs (trail of the larger side over 1.5 cm, the other under
half of it): old fix 13 of 74, the fix before the twist rule 12 of 73,
the new fix 7 of 73, and the rigs the game ships today 16 of 72.
Re-blending *both* sides of a one-sided pair (tried first) got it to 5 but
overrode the band each side had picked and cost 7% more torn skin across
the set; re-blending only the side that holds less costs nothing measurable
(on the 13 rigs it touches, tears 58.7 → 56.8 summed in the clips and
59.4 → 58.1 on the poses, torn skin within 1.4%). The 7 left are pairs
where the guards gave the re-blend back. How much a one-sided pair shows
was not measured here: the rig check's own before/after pictures show
little at the game's distance, and its largest case is rags on a helper.

What is still flagged after the new fix (clips, all 38 rigs, share of
the failing area):

| finding | share | rigs | what it is |
|---|---|---|---|
| `not_following`, cloth over the shin | 16% | 15 | a long coat or robe when the character kneels or falls: the shins fold up through the back of it. Real, and not something weights alone can settle (the cloth has no bones). |
| `wrong_bone`, forearm | 10% | 5 | ragged or wide sleeves that touch the thigh and move with it. |
| `wrong_bone`, thigh | 10% | 24 | the inner thigh moving with the other thigh: the legs are one surface at the crotch. |
| `volume`, thigh / upper arm / forearm | 22% | 26 / 16 / 10 | the limb collapsing in deep bends; on the arms partly sleeves and shoulder capes. |
| `stretch`, forearm | 5% | 3 | wizard sleeves. |
| `not_following`, upper arm | 3% | 12 | the armpit proper (raw: 76 findings on 33 rigs before the flank rule, 26 on 15 with it). |

Limits of this run:

- The cloth rules cover the legs in this run (arms were added on
  2026-12-20, below). Sleeves and capes were judged as arm skin then.
- The six clips are the hero's combat clips. What the cast plays (stand,
  walk, kneel, sit, point, lie) was looked at in pictures, not measured.
- The older corpus on the benchmark worker (`cast_01`..`cast_10`,
  `bench/held_out.json`) was not rerun. The seven older auto-rigged
  bodies on this machine were: six of the
  seven come out the same as with the old fix or better (one human body
  10.7% → 0% torn on the poses, one 0.26% → 0%). One creature (five
  bones) is now left unchanged at 9.7%: the old fix's result for it
  (4.0%) reads as another body, its spine's last bone in the tail, so
  that number was measured on other poses.
- One mannequin golden changed (`mannequin_noise`, method `geodesic`):
  the mannequin's own flank had read as its upper arms not following,
  which sent a valid repair of the speckle there back; the result now
  passes (failing findings 4 → 0, exit 1 → 0). Re-recorded on macOS
  arm64; the Linux file and `all.txt` still hold the old hashes for that
  one case until it is recorded there.

## Cloth on the arms (2026-12-20, `meshweights-13`)

The leg cloth rules left wide sleeves and shoulder capes judged as arm
skin: a sleeve's fold read as the forearm collapsing, and a cape's weight
on the arm read as the arm not following. `garment::legs` now cuts across
each arm too, at 80 levels from the shoulder joint to the wrist. A closed
cut round that arm (not the trunk) is a **sleeve** when its radius is at
least 2x the arm's own tube at the wrist; a cut beside the arm (round
neither the arm nor the trunk) where the arm has its own tube is
**beside** the arm (a shoulder cape). The wrist tube is the widest closed
cut round the arm over the last tenth before the wrist, so a stray tiny
loop does not shrink it, a flared cuff widens it (a snug sleeve is not a
wide one), and a narrowing hand does not enter it. The arm's own tube at
a level is the narrowest arm-round loop at least half the wrist radius;
a loop that is the arm's only closed cut stays the arm's own skin (an
ambiguous wide loop is a conservative failure, not cloth).

Cloth on an arm may blend that arm's own bones and the chest (not the
other arm, the hips or the head), is skipped by `not_following` and
`volume` like leg cloth, and is judged by the arm coming through it
(cloth ends deep inside the arm's own tube, reported as `cloth over the
...` with the arm coming through) and by its own stretch. Cloth that is
the arm's own surface (within 1.15x its own tube at rest) has no inner
arm to pass through and skips that check.

Controls (`rust/core/tests/garment.rs`, 12 tests): a wide sleeve on the
correct arm is cloth and passes; the same mesh bound to the other arm
stays failing (`wrong_bone`); a shoulder cape is beside-cloth and, held
by the chest over the shoulder with the upper arm below, passes; a cape
the raised arm comes through is `not_following`; a tight bare arm is not
cloth; the wrist tube reads the skin, ignores a stray tiny loop and a
hand, and widens for a flared cuff; a sleeve split at the elbow still
tears. `bench/fix_golden.sh --check` is unchanged (105 lines); full cargo
gates are green.

**Tuning set comparison** (26 tuning rigs; old binary from main versus
this work, same poses and hero clips; means per rig):

| measure | old mean | new mean | cut of the sum | better / same / worse |
|---|---:|---:|---:|---:|
| clips tears % | 1.85 | 1.75 | 5% | 3 / 19 / 4 |
| poses tears % | 2.60 | 2.59 | 1% | 5 / 16 / 5 |
| clips torn cm² | 21.77 | 25.58 | -18% | 1 / 24 / 1 |
| poses torn cm² | 31.24 | 35.52 | -14% | 2 / 23 / 1 |
| clips stretched cm² | 817 | 857 | -5% | 2 / 22 / 2 |
| poses stretched cm² | 1,351 | 1,360 | -1% | 4 / 19 / 3 |

The change is small on the tuning set and slightly negative on torn and
stretched skin, driven by one rig (`t01`): its old fix took a tear-smooth
repair on the left upper arm/sleeve that the new cloth rule no longer
calls for, so clips torn rose 47 → 154 cm² and poses torn 85 → 222 cm²
(old → new fixed). Conservative failures remain: `t14`'s right forearm
still reports 210 cm² `wrong_bone` moving with the hips, because sleeve
cloth may follow the chest and its arm's bones, not the hips; `t10`'s
single ~100 mm upper-arm cut against a 17 mm wrist stays own skin (no
inner tube to compare against).

**Frozen held-out set, single final evaluation** (`meshweights-12`'s 16
raw clothed humanoids, scored once with the final binary):

| measure | raw mean | fixed mean | cut of the sum | better / same / worse |
|---|---:|---:|---:|---:|
| clips tears % | 4.51 | 3.31 | 27% | 8 / 5 / 3 |
| poses tears % | 8.20 | 5.35 | 35% | 15 / 1 / 0 |
| clips torn cm² | 555 | 431 | 22% | 6 / 7 / 3 |
| poses torn cm² | 784 | 459 | 41% | 12 / 3 / 1 |
| clips stretched cm² | 3,696 | 2,507 | 32% | 10 / 4 / 2 |
| poses stretched cm² | 3,857 | 3,028 | 21% | 11 / 2 / 3 |

One held-out rig (`cast_01`) has more clips tears after fix (14.55 →
17.58%); no rig has more poses tears. No old-binary baseline was run on
the frozen 16 (it was scored once, as frozen).

## Known limits

- The Blender Studio rigs on the shelf are film rigs: their deform bones
  follow controls through constraints, IK stretch bones deform, and
  correctives are shape keys. Neither their deform-only export (flat)
  nor a game-skeleton rebuild in Blender poses like the rig does in
  Blender; five of ten read as humanoids after the rebuild. Their numbers
  measure those files as a game would play them, not the rigs.
- Four-legged and other bodies get no clips by default (the reference
  clips target humanoids); their default headline is on the poses. Pass
  `--gait` (built-in creature `walk`, `trot`, `lunge`, `attack`) or
  `--motion <clips.glb>` to add a clip group on un-animated creatures.
- Quaternius animals weight their hooves to IK foot bones under the root:
  bending a leg leaves the hoof behind. That is reported (wrong bone);
  their own clips would key those bones.
