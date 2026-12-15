#!/usr/bin/env python3
"""Turn a Sculta scene export into one rigidly skinned, N64-style glTF character.

  python3 assemble.py --in explorer.glb --skeleton ../skeleton.json \
      --decal face=face.png --out explorer_rigged.glb

Rules (see SKILL.md):
  * every Sculta part is named after a bone, or "<bone>__<piece>" (head__nose)
  * the part's pivot is that bone's joint position
  * decal_anchor(...) frames in the Sculta file become planar UV projections;
    pass a texture for each with --decal <anchor_name>=<png>
  * --tile <part>=<png>:<metres> wraps a small repeating texture (plaid, denim,
    straw) around a part with box mapping; the texture repeats every <metres>.
    The texture is MULTIPLIED by the vertex color, so colour tiled parts white
    in Sculta (vcolor(color=(1,1,1), ...)) to keep only the baked shading.
Output: one mesh node + skin + bone hierarchy. Bones have no bind rotation,
so bone-local axes are glTF axes: +X = character's left, +Y = up, +Z = forward.
"""
import argparse
import io
import json
import sys

import numpy as np
from PIL import Image

from gltf_io import GLBWriter, node_matrix, read_accessor, read_glb

TRI_BUDGET = 800


def bone_of(part_name, bones):
    b = part_name.split("__")[0]
    if b not in bones:
        sys.exit(f"part '{part_name}' does not map to a bone (known: {', '.join(bones)})")
    return b


def load_parts(gltf, binc):
    parts = []
    scene_nodes = gltf["scenes"][gltf.get("scene", 0)]["nodes"]

    def walk(ni, parent_m):
        node = gltf["nodes"][ni]
        m = parent_m @ node_matrix(node)
        if "mesh" in node:
            pos_l, nrm_l, col_l = [], [], []
            for prim in gltf["meshes"][node["mesh"]]["primitives"]:
                a = prim["attributes"]
                pos = read_accessor(gltf, binc, a["POSITION"]).astype(np.float64)
                nrm = read_accessor(gltf, binc, a["NORMAL"]).astype(np.float64)
                col = read_accessor(gltf, binc, a["COLOR_0"]).astype(np.float64) if "COLOR_0" in a else np.ones((len(pos), 4))
                if col.shape[1] == 3:
                    col = np.hstack([col, np.ones((len(col), 1))])
                idx = read_accessor(gltf, binc, prim["indices"]).ravel() if "indices" in prim else np.arange(len(pos))
                pos = (np.c_[pos, np.ones(len(pos))] @ m.T)[:, :3]
                nm = np.linalg.inv(m[:3, :3]).T
                nrm = nrm @ nm.T
                nrm /= np.linalg.norm(nrm, axis=1, keepdims=True) + 1e-12
                pos_l.append(pos[idx]); nrm_l.append(nrm[idx]); col_l.append(col[idx])
            pivot = m[:3, 3].copy()
            parts.append({"name": node["name"], "pos": np.vstack(pos_l), "nrm": np.vstack(nrm_l),
                          "col": np.vstack(col_l), "pivot": pivot})
        for c in node.get("children", []):
            walk(c, m)

    for ni in scene_nodes:
        walk(ni, np.eye(4))
    return parts


def project_decal(pos, nrm_face, dec):
    o, r, u, n = (np.array(dec[k], dtype=np.float64) for k in ("origin", "right", "up", "normal"))
    w, h = dec["size"][0], dec["size"][1]
    rel = pos - o
    uv = np.c_[0.5 + rel @ r / w, 0.5 - rel @ u / h]
    # triangles that face away from the projection get the transparent corner texel
    away = (nrm_face @ n) < 0.2
    uv.reshape(-1, 3, 2)[away] = 0.0
    return uv


def box_uv(pos, nrm_face, size):
    """Per-triangle box mapping: project onto the plane facing the dominant normal axis."""
    tri = pos.reshape(-1, 3, 3)
    ax = np.abs(nrm_face).argmax(axis=1)
    uv = np.zeros((len(tri), 3, 2))
    for a, (iu, iv) in {0: (2, 1), 1: (0, 2), 2: (0, 1)}.items():
        m = ax == a
        uv[m, :, 0] = tri[m][:, :, iu] / size
        uv[m, :, 1] = -tri[m][:, :, iv] / size
    return uv.reshape(-1, 2)


def check_texture(path, tile=False):
    im = Image.open(path).convert("RGBA")
    w, h = im.size
    warn = []
    if max(w, h) > 64 or w & (w - 1) or h & (h - 1):
        warn.append(f"{path}: {w}x{h}; N64 style wants power-of-two sizes of 64 or less (32x32 typical)")
    a = np.asarray(im)[:, :, 3]
    if tile and (a < 255).any():
        warn.append(f"{path}: tiled textures should be fully opaque")
    if not tile and (a[0].any() or a[-1].any() or a[:, 0].any() or a[:, -1].any()):
        warn.append(f"{path}: border pixels must be fully transparent (clamped UVs sample the border)")
    arr = np.asarray(im).copy()
    arr[arr[:, :, 3] == 0, :3] = 255  # transparent texels are white so plain glTF viewers show the vertex color
    buf = io.BytesIO()
    Image.fromarray(arr, "RGBA").save(buf, format="PNG")
    return buf.getvalue(), warn


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--in", dest="inp", required=True)
    ap.add_argument("--skeleton", required=True)
    ap.add_argument("--decal", action="append", default=[], help="anchor_name=texture.png")
    ap.add_argument("--tile", action="append", default=[], help="part=texture.png:metres_per_repeat")
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    gltf, binc = read_glb(args.inp)
    skel = json.load(open(args.skeleton))["bones"]
    names = [b["name"] for b in skel]
    parts = load_parts(gltf, binc)
    decals = {d["name"]: d for d in gltf.get("asset", {}).get("extras", {}).get("sculta_decals", [])}
    textures = dict(d.split("=", 1) for d in args.decal)
    for k in textures:
        if k not in decals:
            sys.exit(f"--decal {k}: no decal_anchor named '{k}' in {args.inp} (found: {list(decals)})")

    # joint positions: from the part named exactly like the bone; root at origin
    joint = {"root": np.zeros(3)}
    for p in parts:
        if p["name"] in names:
            joint[p["name"]] = p["pivot"]
    missing = [n for n in names if n not in joint]
    if missing:
        sys.exit(f"no part provides these bones: {missing}")

    out = {"asset": {"version": "2.0", "generator": "n64-character assemble.py"},
           "scene": 0, "scenes": [{"nodes": []}], "nodes": [], "meshes": [], "materials": [], "skins": []}
    w = GLBWriter(out)

    # bone nodes
    for b in skel:
        par = b["parent"]
        t = joint[b["name"]] - (joint[par] if par else 0)
        out["nodes"].append({"name": b["name"], "translation": [float(x) for x in t]})
    for i, b in enumerate(skel):
        if b["parent"]:
            pi = names.index(b["parent"])
            out["nodes"][pi].setdefault("children", []).append(i)
        else:
            out["scenes"][0]["nodes"].append(i)

    # materials
    out["materials"].append({"name": "vertex_color",
                             "pbrMetallicRoughness": {"baseColorFactor": [1, 1, 1, 1], "metallicFactor": 0, "roughnessFactor": 1},
                             "extras": {"n64": {"shading": "vertex_color"}}})
    out["samplers"] = [{"magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071}]
    out["textures"], out["images"] = [], []
    warnings = []
    decal_mat = {}
    for name, path in textures.items():
        png, warn = check_texture(path)
        warnings += warn
        img = w.add_image(png)
        out["textures"].append({"sampler": 0, "source": img, "name": name})
        out["materials"].append({"name": f"decal_{name}",
                                 "pbrMetallicRoughness": {"baseColorTexture": {"index": len(out["textures"]) - 1},
                                                          "metallicFactor": 0, "roughnessFactor": 1},
                                 "extras": {"n64": {"shading": "vertex_color", "blend": "decal_over_vertex_color"}}})
        decal_mat[name] = len(out["materials"]) - 1

    tiles = {}
    tile_mat = {}
    for spec in args.tile:
        part, rest = spec.split("=", 1)
        path, size = rest.rsplit(":", 1)
        if part not in {p["name"] for p in parts}:
            sys.exit(f"--tile {spec}: no part named '{part}'")
        tiles[part] = (path, float(size))
        if path not in tile_mat:
            png, warn = check_texture(path, tile=True)
            warnings += warn
            if len(out["samplers"]) == 1:
                out["samplers"].append({"magFilter": 9729, "minFilter": 9729, "wrapS": 10497, "wrapT": 10497})
            img = w.add_image(png)
            out["textures"].append({"sampler": 1, "source": img, "name": path})
            out["materials"].append({"name": f"tile_{len(tile_mat)}",
                                     "pbrMetallicRoughness": {"baseColorTexture": {"index": len(out["textures"]) - 1},
                                                              "metallicFactor": 0, "roughnessFactor": 1},
                                     "extras": {"n64": {"shading": "vertex_color", "blend": "multiply"}}})
            tile_mat[path] = len(out["materials"]) - 1

    # group triangles into primitives by material
    groups = {}
    tri_total = 0
    for p in parts:
        bi = names.index(bone_of(p["name"], names))
        ntri = len(p["pos"]) // 3
        tri_total += ntri
        dec = [d for d in decals.values() if d["part"] == p["name"] and d["name"] in decal_mat]
        if len(dec) > 1:
            sys.exit(f"part {p['name']}: only one textured decal per part is supported")
        if dec and p["name"] in tiles:
            sys.exit(f"part {p['name']}: cannot have both a decal and a tiled texture")
        key = decal_mat[dec[0]["name"]] if dec else tile_mat[tiles[p["name"]][0]] if p["name"] in tiles else 0
        g = groups.setdefault(key, {"pos": [], "nrm": [], "col": [], "jnt": [], "uv": []})
        g["pos"].append(p["pos"]); g["nrm"].append(p["nrm"]); g["col"].append(p["col"])
        g["jnt"].append(np.full(len(p["pos"]), bi))
        if dec:
            tri = p["pos"].reshape(-1, 3, 3)
            fn = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
            fn /= np.linalg.norm(fn, axis=1, keepdims=True) + 1e-12
            g["uv"].append(project_decal(p["pos"], fn, dec[0]))
        elif p["name"] in tiles:
            tri = p["pos"].reshape(-1, 3, 3)
            fn = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
            g["uv"].append(box_uv(p["pos"], fn, tiles[p["name"]][1]))

    prims = []
    for mat, g in sorted(groups.items()):
        pos = np.vstack(g["pos"]).astype(np.float32)
        n = len(pos)
        jnt = np.zeros((n, 4), np.uint8)
        jnt[:, 0] = np.concatenate(g["jnt"])
        wts = np.zeros((n, 4), np.float32)
        wts[:, 0] = 1.0
        attrs = {"POSITION": w.add(pos, "VEC3", 34962, minmax=True),
                 "NORMAL": w.add(np.vstack(g["nrm"]).astype(np.float32), "VEC3", 34962),
                 "COLOR_0": w.add(np.clip(np.vstack(g["col"]), 0, 1).astype(np.float32), "VEC4", 34962),
                 "JOINTS_0": w.add(jnt, "VEC4", 34962),
                 "WEIGHTS_0": w.add(wts, "VEC4", 34962)}
        if g["uv"]:
            attrs["TEXCOORD_0"] = w.add(np.vstack(g["uv"]).astype(np.float32), "VEC2", 34962)
        idx = np.arange(n, dtype=np.uint16 if n < 65535 else np.uint32)
        prims.append({"attributes": attrs, "indices": w.add(idx, "SCALAR", 34963), "material": mat, "mode": 4})
    out["meshes"].append({"name": "body", "primitives": prims})

    ibm = np.zeros((len(names), 16), np.float32)
    for i, n in enumerate(names):
        m = np.eye(4, dtype=np.float32)
        m[:3, 3] = -joint[n]
        ibm[i] = m.T.ravel()  # column-major
    out["skins"].append({"name": "base_humanoid", "joints": list(range(len(names))),
                         "skeleton": 0, "inverseBindMatrices": w.add(ibm, "MAT4")})
    out["nodes"].append({"name": "body", "mesh": 0, "skin": 0})
    out["scenes"][0]["nodes"].append(len(out["nodes"]) - 1)
    if not out["textures"]:
        for k in ("textures", "images", "samplers"):
            out.pop(k)

    if tri_total > TRI_BUDGET:
        warnings.append(f"{tri_total} triangles; N64 budget is about {TRI_BUDGET}")
    w.save(args.out)
    print(json.dumps({"ok": True, "out": args.out, "triangles": tri_total, "bones": len(names),
                      "parts": len(parts), "decals": list(textures), "tiled": list(tiles), "warnings": warnings}, indent=1))


if __name__ == "__main__":
    main()
