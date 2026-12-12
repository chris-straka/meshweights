#!/usr/bin/env python3
"""`weights fix` on today's cast, the way the game's build runs it, with the
rigs it was tuned beside and the rigs it never saw laid side by side.

    python3 bench/cast_today.py --manifest M.json --out DIR --label NAME --hero hero.glb
                                [--weights BIN] [--poses poses/humanoid_game.ron] [--jobs N]
                                [--only id,id] [--fix-motion]
    python3 bench/cast_today.py --out DIR --table LABEL [LABEL_B]

The manifest stays outside the repo (it names private files):

    {"rigs": [{"id": "t01", "set": "tuning",   "raw": "/abs/raw.glb"},
              {"id": "h01", "set": "held_out", "raw": "/abs/raw.glb", "shipped": "/abs/in_game.glb"}]}

`raw` is the rig before any `weights fix` (the build's `<name>_unfixed.glb`).
`set` says whether the rig was there to be looked at while the fix was being
made ("tuning") or first appeared after the last change to it ("held_out").

Per rig, into DIR/raw/ID/ once and DIR/LABEL/ID/:
- `weights check raw` on the hero's clips (`--motion`) and the game's poses;
- `weights fix raw --poses <game poses>` exactly as `gk tripo build
  --fix-weights` calls it (no clips, unless --fix-motion), then the same
  check of the result.
From each check: tears (% of the surface in failing findings) on clips and
poses, and the posed skin itself summed over a group's frames: cm² stretched
past 2x and torn past the stretch limit (`headline[].skin`), which move when
the picture moves, whatever bone the skin follows.

--table prints one label (raw -> fixed), or two labels' fixed results side
by side, per rig and per set, and writes DIR/LABEL/table.md and rows.json.
"""

import argparse
import concurrent.futures
import json
import os
import statistics
import subprocess
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CLIPS = "walk,run,attack_1,dodge,hit,death"


def load(p):
    try:
        with open(p) as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def measure(d):
    """The numbers kept from one `weights check --json`."""
    if not d:
        return None
    out = {"score": d.get("score"), "pass": d.get("pass")}
    for h in d.get("headline", []):
        key = "clips" if h.get("clips") else "poses"
        skin = h.get("skin", [])
        kinds = {}
        for f in h.get("findings", []):
            if f.get("severity") == "fail" and f.get("kind") != "limb_through":
                kinds[f["kind"]] = round(kinds.get(f["kind"], 0.0) + f.get("area_cm2", 0.0), 1)
        out[key] = {
            "tears": h.get("tears_pct"),
            "frames": h.get("frames"),
            "stretched": round(sum(s["stretched_cm2"] for s in skin), 1),
            "torn": round(sum(s["torn_cm2"] for s in skin), 1),
            "torn_worst": round(max([s["torn_cm2"] for s in skin] or [0.0]), 1),
            "torn_worst_pose": max(skin, key=lambda s: s["torn_cm2"])["pose"] if skin else None,
            "through": h.get("through_cm2"),
            "kinds": kinds,
        }
    return out


def check(weights, rig, hero, poses, out):
    if not os.path.exists(out):
        cmd = [weights, "check", rig, "--poses", poses, "--json"]
        if hero:
            cmd += ["--motion", hero, "--motion-clips", CLIPS]
        p = subprocess.run(cmd, capture_output=True, text=True)
        with open(out, "w") as f:
            f.write(p.stdout)
    return measure(load(out))


def one(args, rig):
    rid = rig["id"]
    raw_dir = os.path.join(args.out, "raw", rid)
    lab_dir = os.path.join(args.out, args.label, rid)
    os.makedirs(raw_dir, exist_ok=True)
    os.makedirs(lab_dir, exist_ok=True)
    row = {"id": rid, "set": rig.get("set", "tuning")}
    row["raw"] = check(args.checker, rig["raw"], args.hero, args.poses, os.path.join(raw_dir, "check.json"))
    if rig.get("shipped"):
        row["shipped"] = check(
            args.checker, rig["shipped"], args.hero, args.poses, os.path.join(raw_dir, "shipped.json")
        )
    fixed = os.path.join(lab_dir, "fixed.glb")
    said = os.path.join(lab_dir, "fix.txt")
    if not (os.path.exists(fixed) and os.path.exists(said)):
        cmd = [args.weights, "fix", rig["raw"], "--out", fixed, "--poses", args.poses]
        cmd += ["--report", os.path.join(lab_dir, "report.json")]
        if args.fix_motion:
            cmd += ["--motion", args.hero, "--motion-clips", CLIPS]
        t0 = time.time()
        p = subprocess.run(cmd, capture_output=True, text=True)
        with open(said, "w") as f:
            f.write(p.stdout + p.stderr + f"\nexit {p.returncode} in {time.time() - t0:.1f}s\n")
        stale = os.path.join(lab_dir, "check.json")
        if os.path.exists(stale):
            os.remove(stale)
    text = open(said).read()
    row["verdict"] = next(
        (w for w in ("FIXED", "IMPROVED", "UNCHANGED") if any(l.startswith(w) for l in text.splitlines())),
        "ERROR",
    )
    row["secs"] = float(text.rsplit(" in ", 1)[-1].split("s")[0]) if " in " in text else None
    row["fixed"] = (
        check(args.checker, fixed, args.hero, args.poses, os.path.join(lab_dir, "check.json"))
        if os.path.exists(fixed)
        else None
    )
    return row


FIELDS = [
    ("clips tears %", "clips", "tears"),
    ("poses tears %", "poses", "tears"),
    ("clips torn cm2", "clips", "torn"),
    ("poses torn cm2", "poses", "torn"),
    ("clips stretched cm2", "clips", "stretched"),
    ("poses stretched cm2", "poses", "stretched"),
]


def get(m, group, key):
    try:
        return m[group][key]
    except (KeyError, TypeError):
        return None


def fmt(v):
    return "-" if v is None else (f"{v:.2f}" if abs(v) < 100 else f"{v:.0f}")


def table(out, label, other=None):
    rows = load(os.path.join(out, label, "rows.json")) or []
    rows_b = {r["id"]: r for r in (load(os.path.join(out, other, "rows.json")) or [])} if other else {}
    a_name, b_name = ("raw", label) if not other else (label, other)
    lines = []
    head = "| rig | set | " + " | ".join(f"{n} ({a_name} -> {b_name})" for n, _, _ in FIELDS) + " | verdict |"
    lines += [head, "|" + "---|" * (len(FIELDS) + 3)]
    pairs = {}
    for r in sorted(rows, key=lambda r: (r["set"], r["id"])):
        a = r["raw"] if not other else r["fixed"]
        b = r["fixed"] if not other else (rows_b.get(r["id"]) or {}).get("fixed")
        cells = []
        for _, g, k in FIELDS:
            va, vb = get(a, g, k), get(b, g, k)
            cells.append(f"{fmt(va)} -> {fmt(vb)}")
            if va is not None and vb is not None:
                pairs.setdefault((r["set"], g, k), []).append((va, vb))
        verdict = r.get("verdict", "") if not other else (rows_b.get(r["id"]) or {}).get("verdict", "")
        lines.append(f"| {r['id']} | {r['set']} | " + " | ".join(cells) + f" | {verdict} |")
    lines.append("")
    lines.append(
        f"| set | n | measure | {a_name} mean | {b_name} mean | {a_name} median | {b_name} median | better | same | worse | cut of the sum |"
    )
    lines.append("|" + "---|" * 11)
    for s in sorted({k[0] for k in pairs}):
        for name, g, k in FIELDS:
            p = pairs.get((s, g, k), [])
            if not p:
                continue
            va = [x for x, _ in p]
            vb = [y for _, y in p]
            better = sum(1 for x, y in p if y < x - 1e-9)
            worse = sum(1 for x, y in p if y > x + 1e-9)
            cut = 100.0 * (1.0 - sum(vb) / sum(va)) if sum(va) > 0 else 0.0
            lines.append(
                f"| {s} | {len(p)} | {name} | {fmt(statistics.mean(va))} | {fmt(statistics.mean(vb))} | "
                f"{fmt(statistics.median(va))} | {fmt(statistics.median(vb))} | {better} | "
                f"{len(p) - better - worse} | {worse} | {cut:.0f}% |"
            )
    text = "\n".join(lines) + "\n"
    name = "table.md" if not other else f"vs_{other}.md"
    with open(os.path.join(out, label, name), "w") as f:
        f.write(text)
    print(text)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--manifest")
    ap.add_argument("--out", required=True)
    ap.add_argument("--label")
    ap.add_argument("--hero")
    ap.add_argument("--weights", default=os.path.join(ROOT, "rust", "target", "release", "weights"))
    ap.add_argument("--checker", help="the binary that checks every file (default: --weights); one checker for all labels of a DIR")
    ap.add_argument("--poses", default=os.path.join(ROOT, "poses", "humanoid_game.ron"))
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--only")
    ap.add_argument("--fix-motion", action="store_true")
    ap.add_argument("--table", nargs="+")
    args = ap.parse_args()
    args.checker = args.checker or args.weights
    if args.table:
        table(args.out, *args.table[:2])
        return
    if not (args.manifest and args.label and args.hero):
        ap.error("--manifest, --label and --hero are needed to run")
    rigs = load(args.manifest)["rigs"]
    if args.only:
        keep = set(args.only.split(","))
        rigs = [r for r in rigs if r["id"] in keep]
    os.makedirs(os.path.join(args.out, args.label), exist_ok=True)
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as ex:
        rows = list(ex.map(lambda r: one(args, r), rigs))
    path = os.path.join(args.out, args.label, "rows.json")
    old = {r["id"]: r for r in (load(path) or [])} if args.only else {}
    old.update({r["id"]: r for r in rows})
    with open(path, "w") as f:
        json.dump(sorted(old.values(), key=lambda r: r["id"]), f, indent=1)
    table(args.out, args.label)


if __name__ == "__main__":
    main()
