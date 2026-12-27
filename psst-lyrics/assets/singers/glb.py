"""Reads what `make.py` needs of a .glb file into plain arrays."""

import io
import json
import struct

import numpy as np
from PIL import Image

KINDS = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


def unit(a):
    return a / (np.linalg.norm(a, axis=-1, keepdims=True) + 1e-12)


def turned(q):
    """The matrix of a quaternion."""
    x, y, z, w = q
    return np.array(
        [
            [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
            [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
            [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
        ]
    )


class Glb:
    def __init__(self, path):
        with open(path, "rb") as f:
            self.raw = f.read()
        (size,) = struct.unpack_from("<I", self.raw, 12)
        self.json = json.loads(self.raw[20 : 20 + size])
        self.base = 28 + size
        self.nodes = self.json["nodes"]
        self.world = [None] * len(self.nodes)
        for root in self.json["scenes"][0]["nodes"]:
            self._walk(root, np.eye(4))

    def _walk(self, k, parent):
        x = self.nodes[k]
        if "matrix" in x:
            own = np.array(x["matrix"], float).reshape(4, 4).T
        else:
            own = np.eye(4)
            own[:3, :3] = turned(x.get("rotation", [0, 0, 0, 1])) * np.array(x.get("scale", [1, 1, 1]))
            own[:3, 3] = x.get("translation", [0, 0, 0])
        self.world[k] = parent @ own
        for child in x.get("children", []):
            self._walk(child, self.world[k])

    def array(self, i):
        a = self.json["accessors"][i]
        kind, width = np.dtype(KINDS[a["componentType"]]), WIDTH[a["type"]]
        views = self.json["bufferViews"]
        if "bufferView" in a:
            view = views[a["bufferView"]]
            at = self.base + view.get("byteOffset", 0) + a.get("byteOffset", 0)
            step = view.get("byteStride") or kind.itemsize * width
            raw = np.frombuffer(self.raw, np.uint8, (a["count"] - 1) * step + kind.itemsize * width, at)
            rows = np.lib.stride_tricks.as_strided(raw, (a["count"], kind.itemsize * width), (step, 1))
            out = rows.copy().view(kind).reshape(a["count"], width)
        else:
            out = np.zeros((a["count"], width), kind)
        if "sparse" in a:
            s = a["sparse"]
            at = lambda part: self.base + views[part["bufferView"]].get("byteOffset", 0) + part.get("byteOffset", 0)
            which = np.frombuffer(self.raw, KINDS[s["indices"]["componentType"]], s["count"], at(s["indices"]))
            out[which] = np.frombuffer(self.raw, kind, s["count"] * width, at(s["values"])).reshape(-1, width)
        if a.get("normalized"):
            out = out.astype(np.float32) / np.iinfo(kind).max
        return out

    def image(self, i):
        view = self.json["bufferViews"][self.json["images"][i]["bufferView"]]
        at = self.base + view.get("byteOffset", 0)
        return Image.open(io.BytesIO(self.raw[at : at + view["byteLength"]])).convert("RGB")

    def node(self, name):
        return next(i for i, x in enumerate(self.nodes) if x.get("name") == name)

    def pieces(self):
        """Each piece of each mesh: corners as they are stored, triangles, paint and weights."""
        for node, x in enumerate(self.nodes):
            if "mesh" not in x:
                continue
            mesh = self.json["meshes"][x["mesh"]]
            joints = self.json["skins"][x["skin"]]["joints"]
            for p in mesh["primitives"]:
                a = p["attributes"]
                paint = self.json["materials"][p["material"]]
                flat = paint.get("pbrMetallicRoughness", {})
                picture = flat.get("baseColorTexture")
                yield {
                    "node": node,
                    "mesh": mesh["name"],
                    "paint": paint.get("name"),
                    "tint": np.array(flat.get("baseColorFactor", [1, 1, 1, 1]), float)[:3],
                    "image": None if picture is None else self.json["textures"][picture["index"]]["source"],
                    "at": self.array(a["POSITION"]).astype(float),
                    "normal": self.array(a["NORMAL"]).astype(float),
                    "uv": self.array(a["TEXCOORD_0"]).astype(float),
                    "bones": np.array(joints)[self.array(a["JOINTS_0"]).astype(int)],
                    "weights": self.array(a["WEIGHTS_0"]).astype(float),
                    "tris": self.array(p["indices"]).reshape(-1, 3).astype(int),
                    "shapes": [t.get("POSITION") for t in p.get("targets", [])],
                    "names": mesh.get("extras", {}).get("targetNames", []),
                }
