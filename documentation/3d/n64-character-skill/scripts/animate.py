#!/usr/bin/env python3
"""Compile pose-keyframe JSON clips into glTF animations on the base skeleton.

  python3 animate.py --in explorer_rigged.glb --anim idle.json --anim walk.json --out explorer.glb

Clip format (angles in degrees, offsets in metres):
  {"name": "walk", "fps": 30, "duration": 1.0, "loop": true,
   "keys": [
     {"t": 0.0,  "rot": {"thigh_l": [-30,0,0], "thigh_r": [25,0,0]}, "move": {"hips": [0,-0.01,0]}},
     {"t": 0.25, "rot": {...}, "ease": "linear"},
     {"t": 0.5,  "mirror": 0}                      # left/right mirror of key 0
   ]}

Axes (bones have no bind rotation, so these are the same for every bone):
  X = character's left. Rotation about X pitches: +X swings a hanging limb BACKWARD,
      -X swings it FORWARD; +X on spine/head bends them FORWARD (nod).
  Y = up. Rotation about Y turns/twists; +Y turns toward the character's left.
  Z = forward. Rotation about Z rolls sideways; +Z raises the LEFT arm outward,
      -Z raises the RIGHT arm outward; +Z on spine leans toward the character's right.
  Euler order: X first, then Y, then Z (q = qZ * qY * qX), in the parent's frame.
  move: offset added to the bone's rest position (use "hips" for bob, "root" for travel).

Frame events (copied to the animation's extras.events for the engine):
  "events": [{"t": 0.38, "name": "hit"}, {"t": 0.5, "name": "cancel_window",
              "data": {"any": "json"}}]
  names are snake_case; 0 <= t <= duration. Typical names: footstep_l/footstep_r,
  swing, hit, takeoff, apex, land, cancel_window, sound:<id>, spawn:<id>.

A bone's track uses only the keys that mention it (directly or via "mirror").
Each key's "ease" ("inout" default, "linear", "in", "out", "hold") shapes the
segment that STARTS at that key. With "loop": true the first key's values are
repeated at t = duration, so loops close exactly. A clip that moves "root"
also gets an "<name>_inplace" copy without root motion. Root travel is always
linear and is never wrapped or mirrored: key it at t=0 and at t=duration.

Fluid motion (clip-level options):
  "smooth": true     Curves run THROUGH the keys instead of stopping at each
      one. Keys only slow down where a bone turns round. Angles are followed as
      written, so spins past 180 degrees work (-15, -135, -360). "ease" then only
      matters as "hold" (freeze until the next key) or "linear".
  "lag": {"head": 0.03, "forearm": 0.02}   Seconds a bone trails behind the
      body (no _l/_r = both sides). One-shot clips still start and end on their
      first and last key.
  "ground": "feet" | "clamp"   Moves the hips so the lowest sole is exactly on
      the floor ("feet", for clips that never leave it) or just never below it
      ("clamp", for runs and jumps), measured on each character's own shoes.
"""
import argparse
import json
import re
import sys

import numpy as np

from contact_sheet import load as load_model, pose_matrices, skin_prim
from gltf_io import compact, copy_document, read_glb


def euler_to_quat(deg):
    rx, ry, rz = np.radians(deg) / 2
    qx = np.array([np.sin(rx), 0, 0, np.cos(rx)])
    qy = np.array([0, np.sin(ry), 0, np.cos(ry)])
    qz = np.array([0, 0, np.sin(rz), np.cos(rz)])
    return qmul(qz, qmul(qy, qx))


def qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return np.array([aw * bx + ax * bw + ay * bz - az * by,
                     aw * by - ax * bz + ay * bw + az * bx,
                     aw * bz + ax * by - ay * bx + az * bw,
                     aw * bw - ax * bx - ay * by - az * bz])


def slerp(a, b, t):
    d = np.dot(a, b)
    if d < 0:
        b, d = -b, -d
    if d > 0.9995:
        r = a + t * (b - a)
        return r / np.linalg.norm(r)
    th = np.arccos(d)
    return (np.sin((1 - t) * th) * a + np.sin(t * th) * b) / np.sin(th)


WARN = []

EASE = {"linear": lambda u: u, "inout": lambda u: u * u * (3 - 2 * u),
        "in": lambda u: u * u, "out": lambda u: 1 - (1 - u) ** 2, "hold": lambda u: 0.0}


def mirror_name(n):
    return n[:-2] + "_r" if n.endswith("_l") else n[:-2] + "_l" if n.endswith("_r") else n


def resolve(keys, bones):
    out = []
    for i, k in enumerate(keys):
        if "mirror" in k:
            src = keys[k["mirror"]]
            if "mirror" in src:
                sys.exit(f"key {i}: cannot mirror a key that is itself a mirror")
            rot = {mirror_name(b): [v[0], -v[1], -v[2]] for b, v in src.get("rot", {}).items()}
            mov = {mirror_name(b): [-v[0], v[1], v[2]] for b, v in src.get("move", {}).items() if b != "root"}
            k = {**k, "rot": {**rot, **k.get("rot", {})}, "move": {**mov, **k.get("move", {})}}
        for b in list(k.get("rot", {})) + list(k.get("move", {})):
            if b not in bones:
                sys.exit(f"key {i}: unknown bone '{b}'")
        out.append(k)
    return out


def smooth_curve(pts, times, duration, loop):
    """Cubic curve through (t, value, ease) points, sampled at `times`."""
    ts = np.array([p[0] for p in pts], float)
    vs = np.array([p[1] for p in pts], float)
    ease = [p[2] for p in pts]
    if len(ts) == 1:
        return np.repeat(vs, len(times), 0)
    if loop:  # repeat the cycle on both sides; full turns carry over
        turn = np.round((vs[-1] - vs[0]) / 360) * 360
        ts = np.r_[ts - duration, ts, ts + duration]
        vs = np.vstack([vs - turn, vs, vs + turn])
        ease = ease * 3
    h = np.diff(ts)
    slope = np.diff(vs, axis=0) / h[:, None]
    tan = np.zeros_like(vs)
    for i in range(1, len(ts) - 1):
        if "hold" in ease[i - 1:i + 1]:
            continue
        a, b = slope[i - 1], slope[i]
        m = (a * h[i] + b * h[i - 1]) / (h[i - 1] + h[i])
        if not loop:  # never overshoot a key: a hit pose stays the extreme
            m = np.where(a * b <= 0, 0, np.sign(m) * np.minimum(abs(m), 3 * np.minimum(abs(a), abs(b))))
        tan[i] = m
    out = []
    for t in times:
        t = min(max(t, ts[0]), ts[-1])
        j = min(max(int(np.searchsorted(ts, t + 1e-9, "right")) - 1, 0), len(ts) - 2)
        u = min((t - ts[j]) / h[j], 1.0)
        if ease[j] == "hold":
            out.append(vs[j] if u < 1 else vs[j + 1])
        elif ease[j] == "linear":
            out.append(vs[j] + (vs[j + 1] - vs[j]) * u)
        else:
            out.append((2 * u**3 - 3 * u**2 + 1) * vs[j] + (u**3 - 2 * u**2 + u) * h[j] * tan[j]
                       + (3 * u**2 - 2 * u**3) * vs[j + 1] + (u**3 - u**2) * h[j] * tan[j + 1])
    return np.array(out)


def lagged(times, lag, duration, loop):
    if loop or lag <= 0:
        return times - lag
    # One-shots ease in and out of the delay so both end poses are exact.
    ramp = min(3 * lag, duration / 2)
    return times - lag * np.clip(np.minimum(times, duration - times) / ramp, 0, 1)


def build_smooth_track(keys, bone, kind, duration, loop, fps, lag):
    pts = sorted(((k["t"], k[kind][bone], k.get("ease", "smooth")) for k in keys if bone in k.get(kind, {})),
                 key=lambda p: p[0])
    if not pts:
        return None
    if loop:
        pts = [p for p in pts if p[0] < duration - 1e-6]
    times = np.linspace(0, duration, int(round(duration * fps)) + 1)
    base = bone[:-2] if bone[-2:] in ("_l", "_r") else bone
    vals = smooth_curve(pts, lagged(times, lag.get(bone, lag.get(base, 0)), duration, loop), duration, loop)
    if kind == "rot":
        vals = np.array([euler_to_quat(v) for v in vals])
        for i in range(1, len(vals)):
            if np.dot(vals[i - 1], vals[i]) < 0:
                vals[i] = -vals[i]
    return times.astype(np.float32), vals.astype(np.float32)


def sole_heights(model, bones, tracks, count):
    """Height of the lowest foot vertex on every frame, root travel ignored."""
    g, _, skin, ibm, prims = model
    names = [g["nodes"][j]["name"] for j in skin["joints"]]
    feet = [names.index("foot_l"), names.index("foot_r")]
    soles = []
    for p in prims:
        main = p["JOINTS_0"][np.arange(len(p["POSITION"])), p["WEIGHTS_0"].argmax(1)]
        on = np.isin(main.astype(int), feet)
        if on.any():
            soles.append({k: p[k][on] for k in ("POSITION", "NORMAL", "JOINTS_0", "WEIGHTS_0")})
    low = []
    for i in range(count):
        over = {}
        for (b, kind), (_, vals) in tracks.items():
            if b == "root":
                continue
            v = vals[i] if kind == "rot" else vals[i] + g["nodes"][bones[b]].get("translation", [0, 0, 0])
            over.setdefault(bones[b], {})["rotation" if kind == "rot" else "translation"] = v
        jm, _ = pose_matrices(g, skin, ibm, over)
        low.append(min(skin_prim(p, jm)[0][:, 1].min() for p in soles))
    return np.array(low)


def build_tracks(clip, keys, bones, model):
    """{(bone, "rot" | "move"): (times, values)} for every bone the clip drives."""
    fps, dur, loop = clip.get("fps", 30), float(clip["duration"]), clip.get("loop", True)
    lag = clip.get("lag", {})
    for b in lag:
        if b not in bones and b + "_l" not in bones:
            sys.exit(f"{clip['name']}: unknown bone '{b}' in lag")
    tracks = {}
    for b in bones:
        for kind in ("rot", "move"):
            if clip.get("smooth") and b != "root":
                tr = build_smooth_track(keys, b, kind, dur, loop, fps, lag)
            else:
                tr = build_track(keys, b, kind, dur, loop, fps)
            if tr is not None:
                tracks[b, kind] = tr
    ground = clip.get("ground")
    if ground not in (None, "feet", "clamp"):
        sys.exit(f"{clip['name']}: ground must be 'feet' or 'clamp'")
    if ground:
        times = np.linspace(0, dur, int(round(dur * fps)) + 1).astype(np.float32)
        low = sole_heights(model, bones, tracks, len(times))
        if ground == "clamp":
            low = np.minimum(low, 0)
        move = tracks.get(("hips", "move"), (times, np.zeros((len(times), 3), np.float32)))[1]
        tracks["hips", "move"] = (times, (move - np.outer(low, [0, 1, 0])).astype(np.float32))
    return tracks


def build_track(keys, bone, kind, duration, loop, fps):
    pts = [(k["t"], k[kind][bone], k.get("ease", "inout")) for k in keys if bone in k.get(kind, {})]
    if not pts:
        return None
    pts.sort(key=lambda p: p[0])
    if loop and not (bone == "root" and kind == "move"):  # root travel is never wrapped
        if pts[0][0] > 1e-6:
            pts.insert(0, (0.0, pts[-1][1], pts[-1][2]))  # wrap-around start
        pts.append((duration, pts[0][1], "inout"))
    n = int(round(duration * fps)) + 1
    times = np.linspace(0, duration, n)
    conv = euler_to_quat if kind == "rot" else (lambda v: np.array(v, float))
    vals = [conv(v) for _, v, _ in pts]
    res = []
    for t in times:
        if t <= pts[0][0]:
            res.append(vals[0]); continue
        if t >= pts[-1][0]:
            res.append(vals[-1]); continue
        j = max(i for i in range(len(pts)) if pts[i][0] <= t)
        t0, t1 = pts[j][0], pts[j + 1][0]
        ease = "linear" if (bone == "root" and kind == "move") else pts[j][2]
        u = EASE[ease]((t - t0) / (t1 - t0))
        res.append(slerp(vals[j], vals[j + 1], u) if kind == "rot" else vals[j] + (vals[j + 1] - vals[j]) * u)
    res = np.array(res, np.float32)
    if kind == "rot":
        for i in range(1, len(res)):  # keep quaternion signs continuous for LINEAR playback
            if np.dot(res[i - 1], res[i]) < 0:
                res[i] = -res[i]
        for (ta, va, _), (tb, vb, _) in zip(pts, pts[1:]):
            ang = np.degrees(2 * np.arccos(min(1.0, abs(float(np.dot(conv(va), conv(vb)))))))
            if ang > 150:
                WARN.append(f"{bone}: {ang:.0f} deg between t={ta} and t={tb}; rotations near or over 180 deg "
                            "take the short way round. Add an in-between key.")
    return times.astype(np.float32), res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--in", dest="inp", required=True)
    ap.add_argument("--anim", action="append", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()

    gltf, binc = read_glb(a.inp)
    w = copy_document(gltf, binc)
    g = w.gltf
    skin = g["skins"][0]
    bones = {g["nodes"][j]["name"]: j for j in skin["joints"]}
    rest_t = {n: np.array(g["nodes"][j].get("translation", [0, 0, 0])) for n, j in bones.items()}
    g.setdefault("animations", [])
    made = []
    model = load_model(a.inp)
    for path in a.anim:
        clip = json.load(open(path))
        fps, dur, loop = clip.get("fps", 30), float(clip["duration"]), clip.get("loop", True)
        keys = resolve(clip["keys"], bones)
        events = []
        for ev in clip.get("events", []):
            if not (0 <= float(ev["t"]) <= dur + 1e-6):
                sys.exit(f"{path}: event {ev} is outside 0..{dur}")
            if not re.fullmatch(r"[a-z0-9_]+(:[a-z0-9_]+)?", ev["name"]):
                sys.exit(f"{path}: event name '{ev['name']}' must be snake_case (optionally kind:id)")
            e = {"t": round(float(ev["t"]), 4), "name": ev["name"]}
            if "data" in ev:
                e["data"] = ev["data"]
            events.append(e)
        events.sort(key=lambda e: e["t"])
        tracks = build_tracks(clip, keys, bones, model)
        variants = [(clip["name"], False)]
        if any("root" in k.get("move", {}) for k in keys):
            variants.append((clip["name"] + "_inplace", True))
        for name, inplace in variants:
            old = next((i for i, an in enumerate(g["animations"]) if an.get("name") == name), None)
            anim = {"name": name, "samplers": [], "channels": [],
                    "extras": {"loop": loop, "root_motion": not inplace and len(variants) > 1,
                               "duration": dur, "events": events}}
            for b, node in bones.items():
                for kind, path_name in (("rot", "rotation"), ("move", "translation")):
                    if inplace and b == "root" and kind == "move":
                        continue
                    if (b, kind) not in tracks:
                        continue
                    times, vals = tracks[b, kind]
                    if kind == "move":
                        vals = vals + rest_t[b].astype(np.float32)
                    ti = w.add(times[:, None], "SCALAR", minmax=True)
                    vi = w.add(vals, "VEC4" if kind == "rot" else "VEC3")
                    anim["samplers"].append({"input": ti, "output": vi, "interpolation": "LINEAR"})
                    anim["channels"].append({"sampler": len(anim["samplers"]) - 1,
                                             "target": {"node": node, "path": path_name}})
            if old is None:
                g["animations"].append(anim)
            else:  # keep the clip order stable when a clip is rebuilt
                g["animations"][old] = anim
            made.append(name)
    compact(w)
    w.save(a.out)
    print(json.dumps({"ok": True, "out": a.out, "animations": [an["name"] for an in g["animations"]],
                      "added": made, "warnings": WARN}))


if __name__ == "__main__":
    main()
