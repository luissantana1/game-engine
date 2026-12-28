#!/usr/bin/env python3
"""CPU contact-sheet renderer for checking a character and its clips by eye.

  python3 contact_sheet.py explorer.glb --anim walk --frames 6 --out walk_sheet.png
  python3 contact_sheet.py explorer.glb --out rest_sheet.png          # bind pose only
  python3 contact_sheet.py explorer.glb --anim walk_inplace --views side,iso --out walk.gif [--speed 0.25]

Rows = views (front, side, back, iso), columns = evenly spaced frames.
COLOR_0 is linear (glTF rule) and is converted to sRGB for display.
Shading follows the engine rule: colour = mix(vertex_color, texture, texture_alpha)
for decals, vertex_color * texture for tiled parts, times (ambient + diffuse), bilinear texture filtering, Gouraud lighting.
A .gif plays the clip at its real speed (views side by side); --speed 0.25 slows it down.
Loops repeat; one-shots pause on their last pose.
Root motion is removed from framing so the character stays centred; the
label shows how far the root has travelled.
"""
import argparse
import io

import numpy as np
from PIL import Image, ImageDraw

from gltf_io import node_matrix, quat_to_mat, read_accessor, read_glb

VIEWS = {  # camera looks along -dir (dir points from target toward camera)
    "front": np.array([0.0, 0.0, 1.0]),
    "side": np.array([1.0, 0.0, 0.0]),
    "back": np.array([0.0, 0.0, -1.0]),
    "iso": np.array([0.7, 0.45, 0.8]),
}
LIGHT = np.array([0.4, 0.8, 0.6]) / np.linalg.norm([0.4, 0.8, 0.6])


def load(path):
    g, b = read_glb(path)
    body = next(n for n in g["nodes"] if "skin" in n)
    skin = g["skins"][body["skin"]]
    ibm = read_accessor(g, b, skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
    prims = []
    for p in g["meshes"][body["mesh"]]["primitives"]:
        a = p["attributes"]
        idx = read_accessor(g, b, p["indices"]).ravel() if "indices" in p else None
        get = lambda k: read_accessor(g, b, a[k]) if k in a else None
        pr = {k: get(k) for k in ("POSITION", "NORMAL", "COLOR_0", "JOINTS_0", "WEIGHTS_0", "TEXCOORD_0")}
        if idx is not None:
            pr = {k: (v[idx] if v is not None else None) for k, v in pr.items()}
        if pr["COLOR_0"] is None:
            pr["COLOR_0"] = np.ones((len(pr["POSITION"]), 4))
        tex = None
        mat = g["materials"][p["material"]] if "material" in p else {}
        ti = mat.get("pbrMetallicRoughness", {}).get("baseColorTexture", {}).get("index")
        if ti is not None:
            img = g["images"][g["textures"][ti]["source"]]
            bv = g["bufferViews"][img["bufferView"]]
            raw = b[bv.get("byteOffset", 0):bv.get("byteOffset", 0) + bv["byteLength"]]
            tex = np.asarray(Image.open(io.BytesIO(raw)).convert("RGBA"), np.float32) / 255
            tex[:, :, :3] = tex[:, :, :3] ** 2.2  # sRGB texture -> linear
        pr["tex"] = tex
        pr["blend"] = mat.get("extras", {}).get("n64", {}).get("blend", "decal_over_vertex_color")
        prims.append(pr)
    return g, b, skin, ibm, prims


def sample_anim(g, b, anim, t):
    """Return {node: {'translation'|'rotation': value}} at time t."""
    out = {}
    for ch in anim["channels"]:
        s = anim["samplers"][ch["sampler"]]
        times = read_accessor(g, b, s["input"]).ravel()
        vals = read_accessor(g, b, s["output"])
        t2 = min(max(t, times[0]), times[-1])
        i = int(np.clip(np.searchsorted(times, t2) - 1, 0, len(times) - 2))
        u = 0.0 if times[i + 1] == times[i] else (t2 - times[i]) / (times[i + 1] - times[i])
        a0, a1 = vals[i], vals[i + 1]
        if ch["target"]["path"] == "rotation" and np.dot(a0, a1) < 0:
            a1 = -a1  # shortest path, as glTF players do
        v = a0 * (1 - u) + a1 * u
        if ch["target"]["path"] == "rotation":
            v = v / np.linalg.norm(v)
        out.setdefault(ch["target"]["node"], {})[ch["target"]["path"]] = v
    return out


def pose_matrices(g, skin, ibm, over):
    glob = {}

    def walk(ni, parent):
        n = dict(g["nodes"][ni])
        n.update({k: list(v) for k, v in over.get(ni, {}).items()})
        m = parent @ node_matrix(n)
        glob[ni] = m
        for c in g["nodes"][ni].get("children", []):
            walk(c, m)

    for root in g["scenes"][0]["nodes"]:
        walk(root, np.eye(4))
    return np.array([glob[j] @ ibm[k] for k, j in enumerate(skin["joints"])]), glob


def skin_prim(pr, jm):
    j = pr["JOINTS_0"].astype(int)
    w = pr["WEIGHTS_0"]
    m = np.einsum("vk,vkab->vab", w, jm[j])
    p = np.einsum("vab,vb->va", m, np.c_[pr["POSITION"], np.ones(len(w))])[:, :3]
    n = np.einsum("vab,vb->va", m[:, :3, :3], pr["NORMAL"])
    n /= np.linalg.norm(n, axis=1, keepdims=True) + 1e-12
    return p, n


def bilinear(tex, uv):
    h, w = tex.shape[:2]
    x = np.clip(uv[:, 0] * w - 0.5, 0, w - 1)
    y = np.clip(uv[:, 1] * h - 0.5, 0, h - 1)
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    x1, y1 = np.minimum(x0 + 1, w - 1), np.minimum(y0 + 1, h - 1)
    fx, fy = (x - x0)[:, None], (y - y0)[:, None]
    return (tex[y0, x0] * (1 - fx) * (1 - fy) + tex[y0, x1] * fx * (1 - fy)
            + tex[y1, x0] * (1 - fx) * fy + tex[y1, x1] * fx * fy)


def render(meshes, view_dir, center, extent, size):
    W, H = size
    d = view_dir / np.linalg.norm(view_dir)
    right = np.cross([0, 1, 0], d)
    right /= np.linalg.norm(right)
    up = np.cross(d, right)
    scale = H / extent
    img = np.ones((H, W, 3), np.float32) * 0.86
    zbuf = np.full((H, W), -np.inf, np.float32)
    for pos, nrm, col, uv, tex, blend in meshes:
        rel = pos - center
        sx = rel @ right * scale + W / 2
        sy = H * 0.5 - rel @ up * scale
        sz = rel @ d
        for t in range(0, len(pos), 3):
            xs, ys, zs = sx[t:t + 3], sy[t:t + 3], sz[t:t + 3]
            x0, x1 = int(max(np.floor(xs.min()), 0)), int(min(np.ceil(xs.max()), W - 1))
            y0, y1 = int(max(np.floor(ys.min()), 0)), int(min(np.ceil(ys.max()), H - 1))
            if x0 > x1 or y0 > y1:
                continue
            area = (xs[1] - xs[0]) * (ys[2] - ys[0]) - (xs[2] - xs[0]) * (ys[1] - ys[0])
            if abs(area) < 1e-9:
                continue
            gx, gy = np.meshgrid(np.arange(x0, x1 + 1) + 0.5, np.arange(y0, y1 + 1) + 0.5)
            w0 = ((xs[1] - gx) * (ys[2] - gy) - (xs[2] - gx) * (ys[1] - gy)) / area
            w1 = ((xs[2] - gx) * (ys[0] - gy) - (xs[0] - gx) * (ys[2] - gy)) / area
            w2 = 1 - w0 - w1
            inside = (w0 >= 0) & (w1 >= 0) & (w2 >= 0)
            if not inside.any():
                continue
            bw = np.stack([w0[inside], w1[inside], w2[inside]], 1)
            z = bw @ zs
            py, px = gy[inside].astype(int), gx[inside].astype(int)
            closer = z > zbuf[py, px]
            if not closer.any():
                continue
            bw, z, py, px = bw[closer], z[closer], py[closer], px[closer]
            light = 0.55 + 0.45 * np.clip((bw @ nrm[t:t + 3]) @ LIGHT, 0, 1)
            c = bw @ col[t:t + 3, :3]
            if tex is not None and uv is not None:
                tuv = bw @ uv[t:t + 3]
                if blend == "multiply":
                    c = c * bilinear(tex, tuv - np.floor(tuv))[:, :3]
                else:
                    s = bilinear(tex, tuv)
                    c = c * (1 - s[:, 3:4]) + s[:, :3] * s[:, 3:4]
            img[py, px] = np.clip(c * light[:, None], 0, 1) ** (1 / 2.2)  # linear -> sRGB
            zbuf[py, px] = z
    return (img * 255).astype(np.uint8)


GIF_STEP = 0.03  # GIF delays come in 10 ms steps; 30 ms is close to 30 fps


def save_gif(tiles, times, views, size, path, hold):
    """One frame per time, the views side by side."""
    W, H = size
    frames = []
    for t in times:
        im = Image.new("RGB", (W * len(views), H))
        for i, v in enumerate(views):
            im.paste(Image.fromarray(tiles[t, v]), (i * W, 0))
        frames.append(im)
    # One palette for the whole clip, so colours don't flicker.
    strip = Image.new("RGB", (W * len(views), H * min(len(frames), 8)))
    for i in range(strip.height // H):
        strip.paste(frames[i * len(frames) // (strip.height // H)], (0, i * H))
    pal = strip.quantize(96)
    frames = [f.quantize(palette=pal, dither=Image.Dither.NONE) for f in frames]
    ms = [round(GIF_STEP * 1000)] * len(frames)
    ms[-1] += hold
    frames[0].save(path, save_all=True, append_images=frames[1:], duration=ms, loop=0)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("glb")
    ap.add_argument("--anim", help="animation name; omit for the bind pose")
    ap.add_argument("--frames", type=int, default=6)
    ap.add_argument("--times", help="exact times to render, e.g. 0,0.28,0.38,0.5 (use your key times)")
    ap.add_argument("--views", default="front,side,back,iso")
    ap.add_argument("--size", default="170x210")
    ap.add_argument("--speed", type=float, default=1.0, help="GIF playback speed, e.g. 0.25")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    gif = a.out.lower().endswith(".gif")
    if gif and not a.anim:
        raise SystemExit("a .gif needs --anim")
    W, H = (int(x) for x in a.size.split("x"))
    g, b, skin, ibm, prims = load(a.glb)
    root_node = skin["joints"][0]
    anim, times = None, [0.0]
    if a.anim:
        anim = next((x for x in g.get("animations", []) if x.get("name") == a.anim), None)
        if anim is None:
            raise SystemExit(f"no animation '{a.anim}'; have {[x.get('name') for x in g.get('animations', [])]}")
        end = max(read_accessor(g, b, s["input"]).max() for s in anim["samplers"])
        loop = anim.get("extras", {}).get("loop", True)
        frames = max(2, round(end / a.speed / GIF_STEP) + (not loop)) if gif else a.frames
        times = list(np.linspace(0, end, frames, endpoint=not loop))
        if a.times:
            times = [float(x) for x in a.times.split(",")]
    bind_pos = np.vstack([p["POSITION"] for p in prims])
    lo, hi = bind_pos.min(0), bind_pos.max(0)
    extent = (hi[1] - lo[1]) * 1.25
    base_center = np.array([(lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2, (lo[2] + hi[2]) / 2])
    views = a.views.split(",")
    # frame every rendered pose (jumps, crouches), horizontal root travel removed
    posed = {}
    lo2, hi2 = lo.copy(), hi.copy()
    for t in times:
        over = sample_anim(g, b, anim, t) if anim else {}
        jm, glob = pose_matrices(g, skin, ibm, over)
        travel = glob[root_node][:3, 3]
        pts = [skin_prim(pr, jm) for pr in prims]
        posed[t] = (pts, travel)
        allp = np.vstack([p for p, _ in pts]) - np.array([travel[0], 0, travel[2]])
        lo2, hi2 = np.minimum(lo2, allp.min(0)), np.maximum(hi2, allp.max(0))
    extent = max(extent, (hi2[1] - lo2[1]) * 1.15)
    base_center[1] = (lo2[1] + hi2[1]) / 2
    if gif:
        tiles = {}
        for t in times:
            pts, travel = posed[t]
            meshes = [(p, n, pr["COLOR_0"], pr["TEXCOORD_0"], pr["tex"], pr["blend"])
                      for pr, (p, n) in zip(prims, pts)]
            for v in views:
                tiles[t, v] = render(meshes, VIEWS[v], base_center + [travel[0], 0, travel[2]], extent, (W, H))
        save_gif(tiles, times, views, (W, H), a.out, 0 if loop else 500)
        print(f"ok {a.out} ({len(views)} views, {len(times)} frames)")
        return
    sheet = Image.new("RGB", (W * len(times), (H + 16) * len(views)), (255, 255, 255))
    draw = ImageDraw.Draw(sheet)
    for ci, t in enumerate(times):
        pts, travel = posed[t]
        center = base_center + np.array([travel[0], 0, travel[2]])
        meshes = []
        for pr, (p, n) in zip(prims, pts):
            meshes.append((p, n, pr["COLOR_0"], pr["TEXCOORD_0"], pr["tex"], pr["blend"]))
        for ri, v in enumerate(views):
            tile = render(meshes, VIEWS[v], center, extent, (W, H))
            sheet.paste(Image.fromarray(tile), (ci * W, ri * (H + 16) + 16))
            label = f"{v} t={t:.2f}" + (f" root z={travel[2]:+.2f}" if abs(travel).max() > 1e-4 else "")
            draw.text((ci * W + 4, ri * (H + 16) + 2), label, fill=(0, 0, 0))
    sheet.save(a.out)
    print(f"ok {a.out} ({len(views)} views x {len(times)} frames)")


if __name__ == "__main__":
    main()
