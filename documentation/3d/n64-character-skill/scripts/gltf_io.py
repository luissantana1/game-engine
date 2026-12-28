"""Minimal GLB read/write helpers (numpy only). Shared by the other scripts."""
import json
import struct

import numpy as np

COMP = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
NCOMP = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
NORM_DIV = {5120: 127.0, 5121: 255.0, 5122: 32767.0, 5123: 65535.0}


def read_glb(path):
    data = open(path, "rb").read()
    magic, version, _ = struct.unpack("<4sII", data[:12])
    if magic != b"glTF" or version != 2:
        raise ValueError(f"{path}: not a glTF 2.0 binary")
    off, gltf, binc = 12, None, b""
    while off < len(data):
        length, ctype = struct.unpack("<I4s", data[off:off + 8])
        chunk = data[off + 8:off + 8 + length]
        if ctype == b"JSON":
            gltf = json.loads(chunk)
        elif ctype == b"BIN\x00":
            binc = chunk
        off += 8 + length
    return gltf, binc


def read_accessor(gltf, binc, idx):
    """Return accessor data as float32/uint array of shape (count, ncomp); normalized ints become floats."""
    acc = gltf["accessors"][idx]
    n = NCOMP[acc["type"]]
    dtype = np.dtype(COMP[acc["componentType"]])
    bv = gltf["bufferViews"][acc["bufferView"]]
    start = bv.get("byteOffset", 0) + acc.get("byteOffset", 0)
    stride = bv.get("byteStride", 0) or n * dtype.itemsize
    count = acc["count"]
    if stride == n * dtype.itemsize:
        arr = np.frombuffer(binc, dtype=dtype, count=count * n, offset=start).reshape(count, n)
    else:
        raw = np.frombuffer(binc, dtype=np.uint8, count=stride * (count - 1) + n * dtype.itemsize, offset=start)
        arr = np.stack([raw[i * stride:i * stride + n * dtype.itemsize].view(dtype) for i in range(count)])
    if acc.get("normalized"):
        arr = arr.astype(np.float32) / NORM_DIV[acc["componentType"]]
    return arr.copy()


class GLBWriter:
    """Accumulates binary data and accessors for a new glTF document."""

    def __init__(self, gltf):
        self.gltf = gltf
        self.bin = bytearray()
        gltf.setdefault("accessors", [])
        gltf.setdefault("bufferViews", [])

    def add(self, arr, gltf_type, target=None, minmax=False, normalized=False):
        arr = np.ascontiguousarray(arr)
        ctype = {np.dtype(v): k for k, v in COMP.items()}[arr.dtype]
        while len(self.bin) % 4:
            self.bin.append(0)
        bv = {"buffer": 0, "byteOffset": len(self.bin), "byteLength": arr.nbytes}
        if target:
            bv["target"] = target
        self.bin += arr.tobytes()
        self.gltf["bufferViews"].append(bv)
        n = NCOMP[gltf_type]
        acc = {"bufferView": len(self.gltf["bufferViews"]) - 1, "componentType": ctype,
               "count": int(arr.shape[0]), "type": gltf_type}
        if normalized:
            acc["normalized"] = True
        if minmax:
            flat = arr.reshape(arr.shape[0], n)
            acc["min"] = [float(x) for x in flat.min(axis=0)]
            acc["max"] = [float(x) for x in flat.max(axis=0)]
        self.gltf["accessors"].append(acc)
        return len(self.gltf["accessors"]) - 1

    def add_image(self, png_bytes, mime="image/png"):
        while len(self.bin) % 4:
            self.bin.append(0)
        self.gltf["bufferViews"].append({"buffer": 0, "byteOffset": len(self.bin), "byteLength": len(png_bytes)})
        self.bin += png_bytes
        self.gltf.setdefault("images", []).append({"bufferView": len(self.gltf["bufferViews"]) - 1, "mimeType": mime})
        return len(self.gltf["images"]) - 1

    def save(self, path):
        while len(self.bin) % 4:
            self.bin.append(0)
        self.gltf["buffers"] = [{"byteLength": len(self.bin)}]
        js = json.dumps(self.gltf, separators=(",", ":")).encode()
        js += b" " * ((4 - len(js) % 4) % 4)
        total = 12 + 8 + len(js) + 8 + len(self.bin)
        with open(path, "wb") as f:
            f.write(struct.pack("<4sII", b"glTF", 2, total))
            f.write(struct.pack("<I4s", len(js), b"JSON") + js)
            f.write(struct.pack("<I4s", len(self.bin), b"BIN\x00") + bytes(self.bin))


def copy_document(gltf, binc):
    """Re-pack an existing document into a fresh GLBWriter (keeps all accessors/images)."""
    import copy
    g = copy.deepcopy(gltf)
    w = GLBWriter(g)
    w.bin = bytearray(binc)
    return w


def compact(w):
    """Drop accessors and buffer views nothing refers to (left behind by replaced clips)."""
    g = w.gltf
    refs = []  # (container, key) of every accessor index in use
    for m in g.get("meshes", []):
        for p in m["primitives"]:
            refs += [(p["attributes"], k) for k in p["attributes"]]
            refs += [(p, "indices")] if "indices" in p else []
            refs += [(t, k) for t in p.get("targets", []) for k in t]
    refs += [(s, "inverseBindMatrices") for s in g.get("skins", []) if "inverseBindMatrices" in s]
    refs += [(s, k) for an in g.get("animations", []) for s in an["samplers"] for k in ("input", "output")]
    keep = sorted({c[k] for c, k in refs})
    acc_at = {old: new for new, old in enumerate(keep)}
    g["accessors"] = [g["accessors"][i] for i in keep]
    for c, k in refs:
        c[k] = acc_at[c[k]]
    users = g["accessors"] + [i for i in g.get("images", []) if "bufferView" in i]
    views, data, view_at = [], bytearray(), {}
    for u in users:
        old = u["bufferView"]
        if old not in view_at:
            bv = dict(g["bufferViews"][old])
            start = bv.get("byteOffset", 0)
            while len(data) % 4:
                data.append(0)
            bv["byteOffset"] = len(data)
            data += w.bin[start:start + bv["byteLength"]]
            view_at[old] = len(views)
            views.append(bv)
        u["bufferView"] = view_at[old]
    g["bufferViews"], w.bin = views, data


def node_matrix(node):
    if "matrix" in node:
        return np.array(node["matrix"], dtype=np.float64).reshape(4, 4).T
    t = np.array(node.get("translation", [0, 0, 0]), dtype=np.float64)
    q = np.array(node.get("rotation", [0, 0, 0, 1]), dtype=np.float64)
    s = np.array(node.get("scale", [1, 1, 1]), dtype=np.float64)
    m = np.eye(4)
    m[:3, :3] = quat_to_mat(q) * s
    m[:3, 3] = t
    return m


def quat_to_mat(q):
    x, y, z, w = q
    return np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ])
