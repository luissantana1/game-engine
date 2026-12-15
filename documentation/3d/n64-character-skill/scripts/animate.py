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
"""
import argparse
import json
import re
import sys

import numpy as np

from gltf_io import copy_document, read_glb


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
        variants = [(clip["name"], False)]
        if any("root" in k.get("move", {}) for k in keys):
            variants.append((clip["name"] + "_inplace", True))
        for name, inplace in variants:
            g["animations"] = [an for an in g["animations"] if an.get("name") != name]
            anim = {"name": name, "samplers": [], "channels": [],
                    "extras": {"loop": loop, "root_motion": not inplace and len(variants) > 1,
                               "duration": dur, "events": events}}
            for b, node in bones.items():
                for kind, path_name in (("rot", "rotation"), ("move", "translation")):
                    if inplace and b == "root" and kind == "move":
                        continue
                    tr = build_track(keys, b, kind, dur, loop, fps)
                    if tr is None:
                        continue
                    times, vals = tr
                    if kind == "move":
                        vals = vals + rest_t[b].astype(np.float32)
                    ti = w.add(times[:, None], "SCALAR", minmax=True)
                    vi = w.add(vals, "VEC4" if kind == "rot" else "VEC3")
                    anim["samplers"].append({"input": ti, "output": vi, "interpolation": "LINEAR"})
                    anim["channels"].append({"sampler": len(anim["samplers"]) - 1,
                                             "target": {"node": node, "path": path_name}})
            g["animations"].append(anim)
            made.append(name)
    w.save(a.out)
    print(json.dumps({"ok": True, "out": a.out, "animations": [an["name"] for an in g["animations"]],
                      "added": made, "warnings": WARN}))


if __name__ == "__main__":
    main()
