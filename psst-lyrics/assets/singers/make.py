"""Turns the two downloaded models into what the app draws.

    python3 make.py hatsune_miku_-_idle_animation.glb kasane-teto.glb

Both keep the shape, the paint and the face their makers gave them (see README.md). What
happens here is what a small program needs to draw them well: one picture and one mesh each,
coarser cuts for when they are far away, and joints for the hair and the cloth that had none.

Needs numpy, scipy, pillow and meshoptimizer.
"""

import ctypes
import json
import os
import struct
import sys
from concurrent.futures import ProcessPoolExecutor

import meshoptimizer as mo
import numpy as np
from meshoptimizer._loader import lib
from PIL import Image, ImageDraw
from scipy.interpolate import CubicSpline
from scipy.ndimage import distance_transform_edt
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
from scipy.spatial import cKDTree

from glb import Glb, turned, unit

# The Python package forgets to say what this one takes.
_ints, _floats, _bytes, _size = ctypes.POINTER(ctypes.c_uint), ctypes.POINTER(ctypes.c_float), ctypes.POINTER(ctypes.c_ubyte), ctypes.c_size_t
lib.meshopt_simplifyWithAttributes.argtypes = [_ints, _ints, _size, _floats, _size, _size, _floats, _size, _floats, _size, _bytes, _size, ctypes.c_float, ctypes.c_uint, _floats]
lib.meshopt_simplifyWithAttributes.restype = _size

HERE = os.path.dirname(os.path.abspath(__file__))

# The joints every figure has, as `bones.rs` numbers them. Of what there are two the left
# comes first, and it is toward +x.
HIPS, SPINE, CHEST, NECK, HEAD = range(5)
CLAV, ARM, FORE, TWIST, HAND, THIGH, SHIN, FOOT, TOE = range(5, 23, 2)
FINGER, ROLL, EYE, LOOSE = 23, 53, 55, 57

# What the light does with a corner, as `doll.wgsl` knows it. A shell is cloth that is dark
# when one sees into it, and what is inside is in the dark always.
CLOTH, SKIN, HAIR, FACE, DRAWN, SHINY, SHELL, INSIDE = range(8)

SHAPES = [
    "a", "i", "u", "e", "o", "blink", "laugh", "wink_left", "wink_right", "grin", "smile",
    "brows_up", "brows_glad", "brows_sad", "brows_cross", "wide", "sparkle", "drowsy", "shout",
]


def finger(side, which, joint):
    return FINGER + side * 15 + which * 3 + joint


def smooth(x):
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


class Figure:
    """All of one model, in metres: soles on the floor, looking toward +z."""

    def __init__(self, name):
        self.name = name
        self.joints = {}
        self.parents = {}
        self.chains = []
        self.pieces = []
        self.regions = []

    def joint(self, bone, at, parent):
        self.joints[bone] = np.asarray(at, float)
        self.parents[bone] = parent

    def chain(self, kind, side, parent, points):
        """Something that hangs: joints at all `points` but the last, which is where it ends."""
        first = max([LOOSE - 1, *self.joints]) + 1
        for k, at in enumerate(points[:-1]):
            self.joint(first + k, at, parent if k == 0 else first + k - 1)
        self.chains.append({"kind": kind, "side": side, "parent": parent, "first": first, "count": len(points) - 1, "tip": [round(float(x), 5) for x in points[-1]]})
        return first

    def add(self, at, normal, uv, image, tint, weights, tris, kind=CLOTH, line=1.0, shapes=None):
        n = len(at)
        self.pieces.append(
            {
                "at": at,
                "normal": normal,
                "uv": uv,
                "image": image,
                "tint": np.asarray(tint, float),
                "weights": weights,
                "tris": tris,
                "kind": np.broadcast_to(np.asarray(kind), (n,)).copy(),
                "line": np.broadcast_to(np.asarray(line, float), (n,)).copy(),
                "shapes": shapes or {},
            }
        )

    def bones(self):
        return max(self.joints) + 1


def dense(piece, bones, to):
    """The weights of a piece with a column for each of our joints; `to` says for each of its
    own which of ours it goes to and how much."""
    out = np.zeros((len(piece["at"]), bones))
    rows = np.arange(len(out))
    for k in range(4):
        for own in np.unique(piece["bones"][:, k]):
            s = piece["bones"][:, k] == own
            for bone, share in to[own]:
                out[rows[s], bone] += piece["weights"][s, k] * share
    return out


def along(chain, t):
    """Weights along a chain of joints: `t` counts links from its first joint, and what is
    before that belongs to the parent."""
    count = chain["count"]
    t = np.clip(t, -1, count - 0.5)
    low = np.floor(t + 0.5).astype(int) - 1
    k = t + 0.5 - np.floor(t + 0.5)
    k = smooth(k)
    column = lambda j: np.where(j < 0, chain["parent"], chain["first"] + np.clip(j, 0, count - 1))
    return column(low), column(low + 1), 1 - k, k


def spread(out, rows, columns, share):
    np.add.at(out, (rows, columns), share)


# ---------------------------------------------------------------------------- Hatsune Miku


def miku(path):
    g = Glb(path)
    f = Figure("miku")
    scale, middle = 0.0028, g.nodes[g.node("mixamorig:Hips_00")]["translation"][0]
    place = lambda v: (v - np.array([middle, -1.6, 9.0])) * scale

    # The skin's root says where the joints are.
    root = np.linalg.inv(g.world[g.node("_rootJoint")])
    where = {}
    for k in g.json["skins"][0]["joints"]:
        name = g.nodes[k]["name"].split(":")[-1].rsplit("_", 1)[0]
        where[name] = (k, place((root @ g.world[k])[:3, 3]))
    at = {n: p for n, (_, p) in where.items()}
    halve = lambda a, b, k=0.5: a + (b - a) * k

    f.joint(HIPS, at["Hips"], -1)
    f.joint(SPINE, at["Spine"], HIPS)
    f.joint(CHEST, halve(at["Spine1"], at["Spine2"], 0.35), SPINE)
    f.joint(NECK, at["Neck"], CHEST)
    f.joint(HEAD, at["Head"], NECK)
    to = {where[n][0]: [(b, 1.0)] for n, b in (("Hips", HIPS), ("Spine", SPINE), ("Spine2", CHEST), ("Neck", NECK), ("Head", HEAD), ("HeadTop_End", HEAD))}
    to[where["Spine1"][0]] = [(SPINE, 0.45), (CHEST, 0.55)]
    for i, side in enumerate(("Left", "Right")):
        a = lambda n: at[side + n]
        f.joint(CLAV + i, a("Shoulder"), CHEST)
        f.joint(ARM + i, a("Arm"), CLAV + i)
        f.joint(ROLL + i, halve(a("Arm"), a("ForeArm"), 0.5), ARM + i)
        f.joint(FORE + i, a("ForeArm"), ARM + i)
        f.joint(TWIST + i, halve(a("ForeArm"), a("Hand"), 0.5), FORE + i)
        f.joint(HAND + i, a("Hand"), FORE + i)
        f.joint(THIGH + i, a("UpLeg"), HIPS)
        f.joint(SHIN + i, a("Leg"), THIGH + i)
        f.joint(FOOT + i, a("Foot"), SHIN + i)
        f.joint(TOE + i, a("ToeBase"), FOOT + i)
        f.joint(EYE + i, place(np.array([middle + (15.4 if i == 0 else -15.4), 519.0, 8.0])), HEAD)
        for n, b in (("Shoulder", CLAV), ("Arm", ARM), ("ForeArm", FORE), ("Hand", HAND), ("UpLeg", THIGH), ("Leg", SHIN), ("Foot", FOOT), ("ToeBase", TOE), ("Toe_End", TOE)):
            to[where[side + n][0]] = [(b + i, 1.0)]
        for n in ("1", "2", "3", "4"):
            to[where[side + "HandIndex" + n][0]] = [(HAND + i, 1.0)]

    pieces = {}
    for p in g.pieces():
        name = p["mesh"].replace("_imagetexture_0", "").replace("_Material.004_0", "")
        p["at"], p["normal"] = stood(g, name, p)
        p["at"] = place(p["at"])
        pieces[name] = p

    hands = hand_axes(f, pieces["hands"], scale)

    # Joints for what had none: her tails, her fringe, her skirt and her tie.
    tails = [Tail(f, i, pieces["Vert.011"]) for i in range(2)]
    fringe = {}
    for i, names in enumerate((("Vert.008",), ("Vert.009",), ("Vert.005", "Vert.013"), ("Vert.006", "Vert.010", "Vert.021"), ("Vert.004", "Vert.007", "Vert.012"))):
        v = np.concatenate([pieces[n]["at"] for n in names])
        top, tip = v[:, 1].max(), v[:, 1].min()
        ends = [top + (tip - top) * h for h in (0.42, 0.72, 1.0)]
        around = lambda y: v[np.abs(v[:, 1] - y) < 0.12 * (top - tip)].mean(0)
        first = f.chain("fringe", i, HEAD, [np.array([*around(y)[:1], y, around(y)[2]]) for y in ends])
        fringe.update({n: (first, ends) for n in names})
    skirt = Skirt(f, pieces["skirt"]["at"], [place(np.array([middle, y, 0.0]))[1] for y in (352.0, 282.0)])
    v = pieces["bluetie"]["at"]
    ends = [v[np.abs(v[:, 1] - y) < 0.035].mean(0) * [1, 0, 1] + [0, y, 0] for y in (1.292, 1.235, 1.157, 1.072, 0.982)]
    tie = f.chain("tie", 0, CHEST, ends)
    sleeves = Sleeves(f, pieces["armwarmers"]["at"], 4, (0.3, 0.68, 1.04))
    chain = {c["first"]: c for c in f.chains}

    names = {CLOTH: ("bluetie", "ribbonbelt", "shirt"), SHELL: ("armwarmers", "skirt"), DRAWN: ("EYEBALL", "EYEBROW", "EYELASH", "EYELID"), SHINY: ("13", "Sphere.002", "Vert", "Vert.022", "tiepin", "tiepin1"), SKIN: ("hands", "BODY")}
    kinds = {n: k for k, group in names.items() for n in group}
    bones = f.bones()
    for name, p in pieces.items():
        v, normal, uv, w, tris, shapes = p["at"], p["normal"], p["uv"], dense(p, bones, to), p["tris"], {}
        if name == "armwarmers":
            v, normal, uv, w, tris = ruled((v, normal, uv, w), tris, sleeves.down, (0.2, 0.43, 0.56, 0.8))
        if name == "bluetie":
            v, normal, uv, w, tris = ruled((v, normal, uv, w), tris, lambda v: v[:, 1], (1.18, 1.137, 1.096, 1.043))
        n = len(v)
        rows = np.arange(n)
        kind = np.full(n, kinds.get(name, HAIR))
        line = np.full(n, {HAIR: 0.8, DRAWN: 0.0}.get(kinds.get(name, HAIR), 1.0))
        if name == "Vert.011":
            v, normal, uv, tris, w = Tail.both(tails, bones)
            kind, line = np.full(len(v), HAIR), np.full(len(v), 0.8)
        elif name in fringe:
            first, ends = fringe[name]
            c = chain[first]
            a, b, x, y = along(c, np.where(v[:, 1] > ends[0], -0.5, np.interp(-v[:, 1], -np.array(ends), [0, 1, 2])))
            w = np.zeros((n, bones))
            spread(w, rows, a, x)
            spread(w, rows, b, y)
        elif name in ("skirt", "ribbonbelt"):
            w = skirt.weights(v, w, 1.0)
            if name == "skirt":
                # What her shirt covers keeps well under it, or it comes through when she moves.
                h = (skirt.high - v[:, 1]) / (skirt.high - skirt.low)
                flat = (v - [0.0, 0.0, skirt.middle[1]]) * [1.0, 0.0, 1.0]
                v = v - unit(flat) * (0.013 * (1 - smooth((h - 0.3) / 0.4)))[:, None]
        elif name == "shirt":
            w = skirt.weights(v, w, 1.0)
        elif name in ("bluetie", "tiepin", "tiepin1"):
            c = chain[tie]
            heights = [f.joints[c["first"] + j][1] for j in range(c["count"])] + [c["tip"][1]]
            y = v[:, 1] if name == "bluetie" else np.full(n, v[:, 1].mean())
            t = np.where(y > heights[0], -0.5, np.interp(-y, -np.array(heights), np.arange(len(heights))))
            a, b, x, k = along(c, t)
            w = np.zeros((n, bones))
            spread(w, rows, a, x)
            spread(w, rows, b, k)
        elif name == "hands":
            w = hands(v, w)
        if name in ("BODY", "armwarmers", "hands"):
            w = twisted(f, v, w, name == "armwarmers")
        if name == "armwarmers":
            w = sleeves.weights(v, w)
        if name == "BODY":
            high = v[:, 1] > place(np.array([middle, 484.0, 0.0]))[1]
            front = v[:, 2] > place(np.array([middle, 0.0, 2.0]))[2]
            kind[high & front] = FACE
        if name in ("BODY", "EYEBALL", "EYEBROW", "EYELASH", "EYELID"):
            shapes = miku_face(name, v / scale + np.array([0.0, -1.6, 9.0]), uv, scale)
        if name == "EYEBALL":
            w = np.zeros((n, bones))
            w[rows, np.where(v[:, 0] > 0, EYE, EYE + 1)] = 1.0
        if name == "BODY":
            # What a sleeve covers would only come through it.
            covered, thinner = within(f, v, pieces["armwarmers"]["at"])
            tris, v = tris[~covered[tris].all(1)], np.where(covered[:, None], thinner, v)
            # The model is bare under its skirt. Whatever a dance does: she wears shorts, in
            # the darkest of the skirt's own colours.
            y = v[:, 1][tris].mean(1)
            low, high = (place(np.array([middle, h, 0.0]))[1] for h in (292.0, 356.0))
            hidden = (y > low) & (y < high) & (np.abs(v[:, 0][tris]).max(1) < 70 * scale)
            own = np.unique(tris[hidden])
            again = np.searchsorted(own, tris[hidden])
            dark = darkest(g.image(p["image"]), pieces["skirt"]["uv"])
            f.add(v[own], normal[own], np.broadcast_to(dark, (len(own), 2)), 0, [1, 1, 1], w[own], again, CLOTH, 0.0)
            tris = tris[~hidden]
        f.add(v, normal, uv, 0, [1, 1, 1], w, tris, kind, line, shapes)
    f.regions = [(0, g.image(pieces["BODY"]["image"]), 0.971)]
    return f


def darkest(picture, uv):
    """Where among `uv` a picture is darkest."""
    px = np.asarray(picture.convert("L")).astype(float)
    at = np.clip((uv * np.array([px.shape[1], px.shape[0]])).astype(int), 0, np.array([px.shape[1], px.shape[0]]) - 1)
    return uv[np.argmin(px[at[:, 1], at[:, 0]])]


def within(f, v, sleeve):
    """Which corners of an arm are well inside its sleeve, and where they would be if it were
    thinner."""
    out, thinner = np.zeros(len(v), bool), v.copy()
    for i in range(2):
        shoulder, elbow, wrist = f.joints[ARM + i], f.joints[FORE + i], f.joints[HAND + i]
        way = unit(elbow - shoulder)
        side = np.sign(shoulder[0])
        top = np.percentile(((sleeve - shoulder) @ way)[sleeve[:, 0] * side > 0], 1)
        near = np.linalg.norm(np.cross(v - shoulder, unit(wrist - shoulder)), axis=1) < 0.075
        own = (v[:, 0] * side > 0) & near & ((v - shoulder) @ way > top + 0.012)
        on = shoulder + way * ((v - shoulder) @ way)[:, None]
        thinner = np.where(own[:, None], on + (v - on) * 0.6, thinner)
        out |= own
    return out, thinner


# What the parts of the download were all scaled by, instead of each by its own.
ALL = 127.30338


def stood(g, name, p):
    """Where a part of hers belongs. The download has (S − ALL + 1)·(S⁻¹·T + R·m) for a corner
    m of a part at T, turned by R and scaled by S; it belongs at T + R·S·m."""
    x = g.nodes[g.node(name)]
    s = np.array(x.get("scale", [1, 1, 1]), float)
    off, turn = np.array(x["translation"], float), turned(x["rotation"])
    k = s - (ALL - 1)
    m = (p["at"] / k - off / s) @ turn
    return off + (m * s) @ turn.T, unit((unit(p["normal"] / k) @ turn) / s @ turn.T)


def parted(each, tris, over, where=None):
    """Cuts triangles, or those of `where`, along the line on which `over` is nothing: it has a
    number for every corner. A new corner has what is due to it of the two it lies between."""
    over = np.where(np.abs(over) < 1e-7, 0.0, over)
    out, new, edges = [], [], {}

    def between(a, b):
        a, b = min(a, b), max(a, b)
        if (a, b) not in edges:
            edges[a, b] = len(each) + len(new)
            new.append(each[a] + (each[b] - each[a]) * over[a] / (over[a] - over[b]))
        return edges[a, b]

    for t, cut in zip(tris, np.ones(len(tris), bool) if where is None else where):
        s = np.sign(over[t])
        if not cut or s.min() >= 0 or s.max() <= 0:
            out.append(t)
        elif (s == 0).any():
            a, b, c = np.roll(t, -int(np.argmin(np.abs(s))))
            m = between(b, c)
            out += [(a, b, m), (a, m, c)]
        else:
            # The one that is alone on its side, and the two others.
            a, b, c = np.roll(t, -int(np.argmax(s != np.sign(s.sum()))))
            m, n = between(a, b), between(a, c)
            out += [(a, m, n), (m, b, c), (m, c, n)]
    return np.concatenate([each, np.reshape(new, (-1, each.shape[1]))]), np.array(out)


def ruled(each, tris, far, stops):
    """More rows of corners across a piece, so that it can bend there: one wherever `far` of a
    place is one of `stops`. `each` are tables with a row a corner, the places first."""
    wide = np.cumsum([x.shape[1] for x in each])[:-1]
    each = np.concatenate(each, 1)
    for s in stops:
        each, tris = parted(each, tris, far(each[:, :3]) - s)
    return *np.split(each, wide, 1), tris


class Tail:
    """One of her two tails. It came as one closed pipe. Down to her elbows it stays one, with
    joints down its middle. From there on it is cut lengthwise into locks that lie together as
    they were made, and strands of joints run down among them: so it opens like a fan."""

    TRUNK, STRANDS, LINKS = 4, 4, 9
    WHOLE = 0.46
    # In turns round the pipe, from its outer side over its back: where the strands run, and where
    # one lock ends and the next begins, with how much further down those two come apart.
    AROUND = (0.02, 0.27, 0.52, 0.77)
    SLITS = ((0.07, 0.05), (0.2, 0.0), (0.35, 0.12), (0.48, 0.04), (0.62, 0.18), (0.74, 0.02), (0.92, 0.1))
    ENDS = np.array([s for s, _ in SLITS] + [SLITS[0][0] + 1])
    # What there is for each corner while it is cut: its place, its normal, where in the picture it
    # looks; how far down the pipe it is, how far to its outer side and how far to its back.
    AT, NORMAL, LOOK, DOWN, OFF = slice(0, 3), slice(3, 6), slice(6, 8), 8, slice(9, 11)

    def __init__(self, f, side, piece):
        self.f, self.side, self.sign = f, side, 1 - 2 * side
        at, tris = piece["at"], piece["tris"]
        tris = tris[(at[tris][:, :, 0] * self.sign > 0).all(1)]
        # A few thin ends hang beside the pipe. They are open at their edges.
        place = welded(at)
        edges = np.sort(place[np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]])], axis=1)
        each, count = np.unique(edges, axis=0, return_counts=True)
        rim, busy = np.unique(each[count == 1]), np.bincount(place[tris].ravel())
        rim = np.isin(place, rim[busy[rim] < 5]) & (at[:, 1] < 1.5)
        beside = rim[tris].any(1)
        self.each = np.concatenate([at, piece["normal"], piece["uv"], np.zeros((len(at), 3))], 1)
        self.pipe, self.beside = tris[~beside], tris[beside]
        self.find(at[self.pipe])
        self.each[:, self.DOWN :] = self.seen(at)
        self.hang()

    def find(self, corners):
        """The middle of the pipe, from where it is tied to its tip."""
        line = [np.array([0.112 * self.sign, 1.553, -0.081])]
        for y in np.arange(1.48, 0.19, -0.04):
            # What a level plane cuts out of each triangle.
            a, b = corners[:, [0, 1, 2]], corners[:, [1, 2, 0]]
            k = (y - a[..., 1]) / np.where(a[..., 1] == b[..., 1], np.inf, b[..., 1] - a[..., 1])
            hit = (k > 0) & (k < 1)
            two = hit.sum(1) == 2
            ends = (a + (b - a) * k[..., None])[two][hit[two]].reshape(-1, 2, 3)
            line.append(np.average(ends.mean(1), axis=0, weights=np.linalg.norm(ends[:, 1] - ends[:, 0], axis=1)))
        flat = corners.reshape(-1, 3)
        self.tip = flat[flat[:, 1].argmin()]
        line = np.array([*line, self.tip])
        far = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(line, axis=0), axis=1))])
        self.long, self.down = far[-1], np.linspace(0, far[-1], 600)
        rough = CubicSpline(far, line)(self.down)
        even = lambda x: np.convolve(np.pad(x, 20, "reflect", reflect_type="odd"), np.ones(41) / 41, "valid")
        self.line = np.stack([even(x) for x in rough.T], 1)
        self.way = unit(np.gradient(self.line, axis=0))
        self.back = unit(np.array([0.0, 0.0, -1.0]) + self.way * self.way[:, 2:])
        self.out = np.cross(self.way, self.back) * self.sign

    def seen(self, v):
        """How far down the pipe corners are, how far to its outer side and how far to its back."""
        i = cKDTree(self.line).query(v)[1]
        off = v - self.line[i]
        seen = np.stack([self.down[i] + (off * self.way[i]).sum(1), (off * self.out[i]).sum(1), (off * self.back[i]).sum(1)], 1)
        # The tip is of all sides.
        seen[np.linalg.norm(v - self.tip, axis=1) < 0.004] = [self.long, 0, 0]
        return seen

    def at(self, down, turn=None, much=1.0):
        """The middle of the pipe that far down, or `much` of the way from there to its outside."""
        i = np.searchsorted(self.down, down).clip(0, len(self.down) - 1)
        if turn is None:
            return self.line[i]
        off = self.wide[i] * np.stack([np.cos(2 * np.pi * turn), np.sin(2 * np.pi * turn)], -1) * np.expand_dims(much, -1)
        return self.line[i] + self.out[i] * off[..., :1] + self.back[i] * off[..., 1:]

    def hang(self):
        """Joints: down the middle first, then in strands side by side."""
        seen = self.each[np.unique(self.pipe), self.DOWN :]
        some = self.down[::20]
        wide = np.array([np.percentile(np.abs(seen[np.abs(seen[:, 0] - s) < 0.12, 1:]), 80, axis=0) for s in some])
        self.wide = np.stack([np.interp(self.down, some, np.convolve(np.pad(x, 2, "edge"), np.ones(5) / 5, "valid")) for x in wide.T], 1)
        self.stops = [np.linspace(0, self.WHOLE, self.TRUNK + 1), np.linspace(self.WHOLE, self.long, self.LINKS + 1)]
        self.chains = [self.f.chain("tail", self.side, HEAD, self.at(self.stops[0]))]
        end = self.chains[0] + self.TRUNK - 1
        for k, turn in enumerate(self.AROUND):
            # All of them end in the one tip.
            much = 0.55 * smooth((self.long - self.stops[1]) / 0.25)
            self.chains.append(self.f.chain("strand", self.side * self.STRANDS + k, end, self.at(self.stops[1], turn, much)))

    def cut(self):
        """All of it, in rings that can bend and, further down, in locks: closed ones, each with
        walls of its own that lie against those beside it."""
        used, tris = np.unique(self.pipe, return_inverse=True)
        each, tris = self.each[used], tris.reshape(-1, 3)
        rings = np.concatenate([np.arange(0.05, self.WHOLE - 0.02, 0.0455), np.arange(self.WHOLE, self.long - 0.13, 0.037)])
        loose, thin = self.each, self.beside
        for s in rings:
            each, tris = parted(each, tris, each[:, self.DOWN] - s)
            loose, thin = parted(loose, thin, loose[:, self.DOWN] - s)
        for k, turn in enumerate(self.ENDS[:-1]):
            c, s = np.cos(2 * np.pi * turn), np.sin(2 * np.pi * turn)
            ahead, over = each[:, self.OFF] @ [c, s], each[:, self.OFF] @ [-s, c]
            # The first of them runs all the way down, for what counts round the pipe to begin at.
            low = each[tris, self.DOWN].min(1) > (self.WHOLE - 1e-4 if k else -1)
            each, tris = parted(each, tris, over, low & (ahead[tris].min(1) >= -1e-9))
        # The lock a triangle is of; the tip does not say.
        off = each[tris][:, :, self.OFF]
        far = np.linalg.norm(off, axis=2, keepdims=True)
        mid = (off / np.maximum(far, 1e-9)).sum(1)
        first = self.ENDS[0]
        lock = np.searchsorted(self.ENDS, first + (np.arctan2(mid[:, 1], mid[:, 0]) / (2 * np.pi) - first) % 1, "right") - 1
        own, which = np.unique(np.stack([tris.ravel(), np.repeat(lock, 3)], 1), axis=0, return_inverse=True)
        each, tris, lock = each[own[:, 0]], which.reshape(-1, 3), own[:, 1]
        # What is on a slit is at the end of its own lock and not at the other end of the count.
        low, high = self.ENDS[lock], self.ENDS[lock + 1]
        turn = np.arctan2(each[:, 10], each[:, 9]) / (2 * np.pi)
        turn = turn - np.round(turn - (low + high) / 2)
        turn = np.where((each[:, self.OFF] == 0).all(1), (low + high) / 2, np.clip(turn, low, high))
        # A hair's breadth between them, or a coarser cut could not tell them apart.
        edge = (np.minimum(turn - low, high - turn) < 1e-6) & (each[:, self.DOWN] > self.WHOLE + 1e-6)
        to = self.at(each[:, self.DOWN], (low + high) / 2, 0.8) - each[:, self.AT]
        each[edge, self.AT] += unit(to[edge]) * (0.0005 * smooth((each[edge, self.DOWN : self.DOWN + 1] - self.WHOLE) / 0.1))
        parts = [(each, tris, lock, turn)]
        for k in range(len(self.SLITS)):
            s = lock == k
            parts.append(self.walls(each[s], turn[s], k, [*rings[rings > self.WHOLE - 1e-6], self.long]))
        parts += self.thin(loose, thin, each, lock)
        start = np.cumsum([0, *(len(p[0]) for p in parts)])
        tris = np.concatenate([p[1] + n for p, n in zip(parts, start)])
        each, lock, turn = (np.concatenate([p[k] for p in parts]) for k in (0, 2, 3))
        return each, tris, lock, turn

    def thin(self, each, tris, pipe, lock):
        """The ends that hang beside the pipe, each with the lock it comes out of."""
        parts = []
        used, tris = np.unique(tris, return_inverse=True)
        each, tris = each[used], tris.reshape(-1, 3)
        place = welded(each[:, self.AT])
        count, which = connected_components(coo_matrix((np.ones(tris.size), (place[tris].ravel(), place[np.roll(tris, 1, 1)].ravel())), (place.max() + 1,) * 2), directed=False)
        for one in range(count):
            own = which[place] == one
            top = each[own][each[own, 1].argmax(), self.AT]
            k = lock[np.linalg.norm(pipe[:, self.AT] - top, axis=1).argmin()]
            back = np.cumsum(own) - 1
            parts.append((each[own], back[tris[own[tris[:, 0]]]], np.full(own.sum(), k), np.full(own.sum(), self.ENDS[k : k + 2].mean())))
        return parts

    def walls(self, each, turn, lock, rings):
        """What closes a lock on its inside: from both of its edges to a line further in."""
        low, high = self.ENDS[lock : lock + 2]
        mid = (low + high) / 2
        deep = self.at(np.array(rings), mid, 0.3 * smooth((self.long - np.array(rings)) / 0.2))
        deep[-1] = self.tip
        out, tris = [], []
        for edge in (low, high):
            own = each[(np.abs(turn - edge) < 1e-6) & (each[:, self.DOWN] > rings[0] - 1e-6) | (each[:, self.DOWN] == self.long)]
            own = own[np.unique(np.round(own[:, self.DOWN], 6), return_index=True)[1]]
            inner = own[[np.argmin(np.abs(own[:, self.DOWN] - s)) for s in rings]].copy()
            inner[:, self.AT], inner[:, self.DOWN] = deep, rings
            first, second = len(out), len(out) + len(own)
            out += [*own, *inner]
            j = 0
            for i in range(len(own) - 1):
                tris.append((first + i, first + i + 1, second + j))
                if own[i + 1, self.DOWN] > rings[j + 1] - 1e-6:
                    tris.append((first + i + 1, second + j + 1, second + j))
                    j += 1
        out, tris = np.array(out), np.array(tris)
        # It looks to the side at its edge and inward at the line inside.
        flat = np.cross(out[tris[:, 1], :3] - out[tris[:, 0], :3], out[tris[:, 2], :3] - out[tris[:, 0], :3])
        i = np.searchsorted(self.down, out[tris, self.DOWN].mean(1)).clip(0, len(self.down) - 1)
        inward = -self.out[i] * np.cos(2 * np.pi * mid) - self.back[i] * np.sin(2 * np.pi * mid)
        wrong = (flat * inward).sum(1) < 0
        flat[wrong] *= -1
        tris[wrong] = tris[wrong][:, ::-1]
        total = np.zeros((len(out), 3))
        np.add.at(total, tris.ravel(), np.repeat(flat, 3, 0))
        out[:, self.NORMAL] = unit(total)
        return out, tris, np.full(len(out), lock), np.full(len(out), mid)

    @staticmethod
    def both(tails, bones):
        """The corners and triangles of the two, and what holds each corner."""
        parts = [t.cut() for t in tails]
        n = len(parts[0][0])
        each = np.concatenate([p[0] for p in parts])
        w = np.zeros((len(each), bones))
        for t, (own, _, lock, turn), rows in zip(tails, parts, np.split(np.arange(len(each)), [n])):
            t.weigh(w, rows, own[:, Tail.DOWN], turn, lock)
        return each[:, Tail.AT], each[:, Tail.NORMAL], each[:, Tail.LOOK], np.concatenate([parts[0][1], parts[1][1] + n]), w

    def weigh(self, w, rows, down, turn, lock):
        """Down to where it is cut a corner goes with the middle, from there on with the two
        strands it lies between; and the further down, the more all across a lock goes one way."""
        low, high = self.ENDS[lock], self.ENDS[lock + 1]
        k = np.clip((turn - low) / (high - low), 0, 1)
        later = np.array([s for _, s in (*self.SLITS, self.SLITS[0])])
        apart = smooth((down - self.WHOLE - later[lock] * (1 - k) - later[lock + 1] * k) / 0.2)
        step = (turn + ((low + high) / 2 - turn) * apart - self.AROUND[0]) % 1 * self.STRANDS
        k = smooth((step % 1 - 0.15) / 0.7)
        # In links from where the strands begin; the pipe's last joint holds what is just above.
        t = (down - self.WHOLE) / (self.stops[1][1] - self.WHOLE)
        upper = t < -0.5
        told = [(self.chains[0], upper, down / self.stops[0][1], np.ones(len(down)))]
        for j, chain in enumerate(self.chains[1:]):
            told += [(chain, ~upper & (step.astype(int) % self.STRANDS == j), t, 1 - k), (chain, ~upper & ((step.astype(int) + 1) % self.STRANDS == j), t, k)]
        for first, s, t, share in told:
            a, b, x, y = along(next(c for c in self.f.chains if c["first"] == first), t[s])
            spread(w, rows[s], a, x * share[s])
            spread(w, rows[s], b, y * share[s])


class Skirt:
    """Twelve chains round the waist, the first in front and on toward the left."""

    def __init__(self, f, at, ends):
        self.high, self.low = ends
        self.f = f
        self.middle = np.array([0.0, (at[:, 2].min() + at[:, 2].max()) / 2])
        self.round = lambda v: np.arctan2(v[:, 0], v[:, 2] - self.middle[1])
        far = lambda v: np.hypot(v[:, 0], v[:, 2] - self.middle[1])
        turn, r = self.round(at), far(at)
        self.first = []
        span = self.high - self.low
        for k in range(12):
            way = k * np.pi / 6
            near = np.abs((turn - way + np.pi) % (2 * np.pi) - np.pi) < 0.35
            points = []
            for h in (0.06, 0.38, 0.7, 1.0):
                y = self.high - h * span
                s = near & (np.abs(at[:, 1] - y) < span * 0.22)
                s = s if s.any() else near
                out = np.percentile(r[s], 80)
                points.append([np.sin(way) * out, y, self.middle[1] + np.cos(way) * out])
            self.first.append(f.chain("skirt", k, HIPS, points))

    def weights(self, v, w, much):
        """What of `v` is below the waist and out where the skirt is goes with it."""
        out = np.zeros_like(w)
        rows = np.arange(len(v))
        h = (self.high - v[:, 1]) / (self.high - self.low)
        turn = (self.round(v) / (np.pi / 6)) % 12
        k = turn - np.floor(turn)
        k = smooth(k)
        for which, share in ((np.floor(turn).astype(int) % 12, 1 - k), ((np.floor(turn).astype(int) + 1) % 12, k)):
            for j, first in enumerate(self.first):
                s = which == j
                if not s.any():
                    continue
                c = next(c for c in self.f.chains if c["first"] == first)
                a, b, x, y = along(c, (np.clip(h[s], 0, 1) - 0.06) / 0.32)
                spread(out, rows[s], a, x * share[s])
                spread(out, rows[s], b, y * share[s])
        k = (smooth(h / 0.12) * much)[:, None]
        return w * (1 - k) + out * k


class Sleeves:
    """Chains round each forearm, `around` of them, so that a wide cuff comes a little after the
    arm it is on. `stops` says where their joints are and where they end, in forearms."""

    def __init__(self, f, at, around, stops):
        self.f, self.around, self.stops = f, around, np.array(stops)
        self.chains = []
        for side in range(2):
            t, up, ahead = self.seen(at, side)
            turn, far = np.arctan2(ahead, up), np.hypot(up, ahead)
            elbow, wrist, above, before = self.frame(side)
            for k in range(around):
                a = 2 * np.pi * k / around
                near = (at[:, 0] * elbow[0] > 0) & (np.cos(turn - a) > 0.7)
                wide = [np.percentile(far[near & (np.abs(t - s) < 0.14)], 70) if around > 1 else 0.0 for s in stops]
                points = [elbow + (wrist - elbow) * s + (above * np.cos(a) + before * np.sin(a)) * r for s, r in zip(stops, wide)]
                f.chain("sleeve", side * around + k, FORE + side, points)
                self.chains.append(f.chains[-1])

    def frame(self, side):
        """Where a forearm begins and ends, and what is above it and before it."""
        elbow, wrist = self.f.joints[FORE + side], self.f.joints[HAND + side]
        before = unit(np.array([0.0, 0.0, 1.0]) - unit(wrist - elbow) * unit(wrist - elbow)[2])
        above = np.cross(before, unit(wrist - elbow))
        return elbow, wrist, above * np.sign(above[1]), before

    def down(self, v):
        """How far down its forearm each corner is."""
        return np.where(v[:, 0] > 0, self.seen(v, 0)[0], self.seen(v, 1)[0])

    def seen(self, v, side):
        elbow, wrist, above, before = self.frame(side)
        off = v - elbow
        return off @ (wrist - elbow) / ((wrist - elbow) @ (wrist - elbow)), off @ above, off @ before

    def weights(self, v, w):
        """What is far enough down a forearm goes with the chains there."""
        w = w.copy()
        for side in range(2):
            t, up, ahead = self.seen(v, side)
            much = smooth((t - self.stops[0]) / 0.3 + 1) * (v[:, 0] * self.f.joints[FORE + side][0] > 0)
            rows = np.nonzero(much > 0)[0]
            w[rows] *= (1 - much[rows])[:, None]
            t = np.maximum(np.interp(t[rows], self.stops, np.arange(len(self.stops))), (t[rows] - self.stops[0]) / (self.stops[1] - self.stops[0]) * (t[rows] < self.stops[0]))
            step = np.arctan2(ahead, up)[rows] / (2 * np.pi) * self.around % self.around
            k = smooth(step % 1) if self.around > 1 else np.zeros(len(rows))
            for which, share in ((step.astype(int) % self.around, 1 - k), ((step.astype(int) + 1) % self.around, k)):
                for j in range(self.around):
                    s = which == j
                    a, b, x, y = along(self.chains[side * self.around + j], t[s])
                    spread(w, rows[s], a, x * share[s] * much[rows[s]])
                    spread(w, rows[s], b, y * share[s] * much[rows[s]])
        return w


def hand_axes(f, hands, scale):
    """Joints for five fingers a hand, where there was one chain for all of them; gives back
    what weighs a corner of the hand to them."""
    # Along the hand and across it toward the thumb, in the units of the model.
    knuckles = [
        [(6.0, 6.0), (18.0, 9.5), (29.5, 8.8), (37.0, 7.0)],
        [(26.5, 1.4), (37.5, 0.2), (48.5, -0.9), (58.0, -1.8)],
        [(27.5, -4.6), (39.5, -6.0), (50.5, -7.2), (62.0, -8.0)],
        [(26.5, -10.6), (38.5, -12.0), (49.5, -13.2), (60.5, -14.2)],
        [(24.0, -16.0), (34.0, -17.8), (43.5, -19.2), (52.5, -20.3)],
    ]
    axes = []
    v = hands["at"]
    for side, k in enumerate((1.0, -1.0)):
        wrist = f.joints[HAND + side]
        way = np.array([0.7614 * k, -0.6483, 0.0])
        way = unit(way)
        palm = np.array([way[1] * k, -way[0] * k, 0.0])
        palm = palm * np.sign(palm @ np.array([-k, -1.0, 0.0]))
        thumb = np.array([0.0, 0.0, 1.0])
        own = v[:, 0] * k > 0
        q = np.stack([(v - wrist) @ way, (v - wrist) @ thumb, (v - wrist) @ palm], 1) / scale
        axes.append((own, q))
        for which, line in enumerate(knuckles):
            for j, (x, y) in enumerate(line[:3]):
                near = own & (np.hypot(q[:, 0] - x, (q[:, 1] - y) * 1.6) < 7.0)
                if which != 0:
                    near &= q[:, 1] < 5.0
                deep = np.median(q[near, 2]) if near.any() else 0.0
                f.joint(finger(side, which, j), wrist + (way * x + thumb * y + palm * deep) * scale, HAND + side if j == 0 else finger(side, which, j - 1))

    def weigh(v, w):
        w = w.copy()
        for side, (own, q) in enumerate(axes):
            x, y, deep = q.T
            edge = lambda a, b: a + (x - 31.0) * b
            which = np.select([y > edge(-1.7, -0.108), y > edge(-7.7, -0.127), y > edge(-13.6, -0.131)], [1, 2, 3], 4)
            # The thumb is what stands off beside the palm.
            thumb = (x > 2.0) & (x < 40.0) & (y > 4.4 - 0.02 * x) & ((x < 25.0) | (deep > 1.6))
            which = np.where(thumb, 0, which)
            for i in range(5):
                line = knuckles[i]
                s = own & (which == i)
                t = np.interp(x[s], [p[0] for p in line], [0.0, 1.0, 2.0, 3.0])
                before = (line[0][0] - x[s]) / 6.0
                t = np.where(before > 0, -np.clip(before, 0, 1) * 0.5, t)
                parts = [(HAND + side, 1 - smooth((t + 0.5) / 0.75)), (finger(side, i, 0), smooth((t + 0.5) / 0.75) - smooth((t - 0.8) / 0.4)), (finger(side, i, 1), smooth((t - 0.8) / 0.4) - smooth((t - 1.8) / 0.4)), (finger(side, i, 2), smooth((t - 1.8) / 0.4))]
                rows = np.nonzero(s)[0]
                loose = w[rows, HAND + side].copy()
                w[rows, HAND + side] = 0
                for bone, share in parts:
                    w[rows, bone] += loose * share
        return w

    return weigh


def twisted(f, v, w, sleeve):
    """Shares what turns about itself in an arm between its two halves. A sleeve goes with the
    arm it is on and not with the hand."""
    w = w.copy()
    for i in range(2):
        shoulder, elbow, wrist = f.joints[ARM + i], f.joints[FORE + i], f.joints[HAND + i]
        t = lambda a, b: np.clip(((v - a) @ (b - a)) / ((b - a) @ (b - a)), 0, 1)
        if sleeve:
            w[:, TWIST + i] += w[:, HAND + i]
            w[:, HAND + i] = 0
        part = w[:, FORE + i] * smooth((t(elbow, wrist) - 0.25) / 0.6)
        w[:, FORE + i] -= part
        w[:, TWIST + i] += part
        part = w[:, ARM + i] * smooth((t(shoulder, elbow) - 0.15) / 0.6)
        w[:, ARM + i] -= part
        w[:, ROLL + i] += part
    return w


def miku_face(name, v, uv, scale):
    """Her mouth and her eyes are modelled to open and close, the inside of the mouth too, but
    came without anything that does it: so this says where their corners go."""
    x, y, z = v.T
    ax = np.abs(x)
    k = np.sign(x)
    n = len(v)
    out = {s: np.zeros((n, 3)) for s in SHAPES}
    line = lambda points: np.interp(ax, *zip(*points))
    # Round the opening of the eye: over it, its two ends and under it, outside and inside.
    over = [(9.1, 523.3, 27.3), (13.4, 525.8, 26.6), (19.2, 526.2, 24.5), (23.7, 524.2, 21.5), (9.3, 523.2, 26.4), (13.5, 525.6, 25.6), (19.1, 526.0, 23.6), (23.5, 524.0, 20.7)]
    ends = [(8.1, 520.0, 28.0), (26.1, 521.5, 17.6), (8.4, 520.0, 27.0), (25.8, 521.4, 16.9)]
    under = [(9.1, 517.1, 27.1), (12.5, 513.1, 25.1), (19.5, 512.9, 23.8), (22.7, 515.7, 20.9), (9.3, 517.2, 26.0), (12.6, 513.3, 24.2), (19.3, 513.1, 22.7), (22.5, 515.9, 20.0)]
    among = lambda points: (np.linalg.norm(np.stack([ax, y, z], 1)[:, None] - np.array(points)[None], axis=2) < 0.2).any(1)
    upper = line([(8.1, 520.4), (9.1, 523.3), (13.4, 525.8), (19.2, 526.2), (23.7, 524.2), (26.1, 521.6)])
    shut = line([(8.1, 519.6), (9.1, 518.3), (13.0, 516.0), (19.4, 515.6), (23.2, 517.2), (26.1, 520.4)])
    glad = line([(8.1, 517.6), (9.1, 518.9), (13.0, 521.2), (19.4, 521.3), (23.2, 519.6), (26.1, 517.4)])
    if name == "BODY":
        lid, end, low = among(over), among(ends), among(under)
        assert lid.sum() and end.sum() and low.sum()
        for shape, to in (("blink", shut), ("laugh", glad)):
            out[shape][:, 1] = np.select([lid, end, low], [to + 0.15 - y, to - y, to - 0.15 - y], 0.0)
            out[shape][:, 2] = np.select([lid, end, low], [0.75, 0.5, 0.5], 0.0)
        out["drowsy"][:, 1] = np.where(lid, (shut - y) * 0.42, 0.0)
        out["wide"][:, 1] = np.select([lid, low], [0.9, -0.3], 0.0)
        lips(out, v, uv)
    elif name == "EYELASH":
        for shape, to in (("blink", shut), ("laugh", glad)):
            out[shape][:, 1] = to + np.clip((y - upper) * 1.3, -1.3, 1.1) - y
            out[shape][:, 2] = 0.95
        out["drowsy"][:, 1] = (out["blink"][:, 1]) * 0.42
        out["wide"][:, 1] = np.where(y > 519.5, 0.9, 0.0)
    elif name == "EYEBALL":
        for shape in ("blink", "laugh"):
            out[shape][:, 2] = -3.4
    elif name == "EYELID":
        out["blink"][:, 1] = -1.6
        out["laugh"][:, 1] = -0.7
        out["drowsy"][:, 1] = -0.7
        out["wide"][:, 1] = 0.6
    elif name == "EYEBROW":
        # 0 at its inner end, 1 at its outer one.
        t = np.clip((ax - 7.3) / 14.6, 0, 1)
        out["brows_up"][:, 1] = 2.4
        out["brows_glad"][:, 1] = 1.0 + 1.1 * np.sin(np.pi * t)
        out["brows_sad"][:, 1] = 1.7 - 2.6 * t
        out["brows_cross"][:, 1] = -2.0 + 2.9 * t
        out["blink"][:, 1] = -0.35
        out["wide"][:, 1] = 1.1
    for shape, side in (("wink_left", 1.0), ("wink_right", -1.0)):
        out[shape] = out["laugh"] * (k == side)[:, None]
    return {s: d * scale for s, d in out.items() if np.abs(d).max() > 0}


def lips(out, v, uv):
    x, y, z = v.T
    ax = np.abs(x)
    near = (ax < 17.0) & (y > 484.0) & (y < 503.0) & (z > 17.0)
    # What is below the line between her lips. A few corners lie on it.
    below = y < 497.25 + 0.022 * ax * ax
    for p in ((0.0, 497.32, 34.41), (0.0, 497.32, 33.01), (2.95, 497.74, 32.93), (2.83, 497.46, 32.25), (7.71, 498.62, 30.56)):
        below |= np.linalg.norm(np.stack([ax, y, z], 1) - np.array(p), axis=1) < 0.08
    below &= near
    lip = near & (ax < 9.3) & (y > 493.0)
    # How far the jaw takes a corner along: all of the lip's middle, less of its corners and
    # of the chin.
    bow = np.where(ax < 8.6, np.sqrt(np.clip(1 - (ax / 8.75) ** 2, 0, 1)), 0.0)
    wide = smooth((17.0 - ax) / 13.0)
    k = smooth((y - 487.5) / 7.0)
    jaw = np.where(below, k * np.where(ax < 9.0, np.maximum(bow, 0.0), wide * 0.35) + (1 - k) * wide * 0.42, 0.0)
    for shape, (open_, width, lift) in {
        "a": (6.2, 0.9, 0.7), "i": (1.9, 1.08, 0.35), "u": (2.0, 0.5, 0.2), "e": (3.6, 1.0, 0.5), "o": (4.6, 0.62, 0.5),
        "shout": (8.0, 0.96, 1.0), "grin": (2.7, 1.12, 0.3), "smile": (0.0, 1.05, 0.0),
    }.items():
        d = out[shape]
        d[:, 1] -= jaw * open_
        d[:, 2] -= jaw * open_ * 0.12
        d[:, 1] += np.where(lip & ~below & (z > 29.0), bow * lift, 0.0)
        round_ = near * smooth((14.0 - ax) / 6.0) * smooth((y - 489.0) / 5.0) * smooth((503.5 - y) / 3.0)
        d[:, 0] += x * (width - 1) * round_
        if width < 0.8:
            # Rounded lips stand out a little.
            d[:, 2] += lip * bow * (1 - width) * 1.6
        if shape in ("grin", "smile"):
            d[:, 1] += round_ * smooth((ax - 3.0) / 5.0) * 1.3


# ---------------------------------------------------------------------------- Kasane Teto

TETO_SHAPES = {
    "a": "あ", "i": "い", "u": "う", "e": "え", "o": "お", "blink": "まばたき", "laugh": "笑い", "wink_left": "ウィンク２", "wink_right": "ウィンク２右",
    "grin": "にっこり", "smile": "口角上げ", "brows_up": "上", "brows_glad": "にこり", "brows_sad": "困る", "brows_cross": "怒り", "wide": "見開き",
    "sparkle": "ハイライト", "drowsy": "じと目", "shout": "叫び",
}


def teto(path):
    g = Glb(path)
    f = Figure("teto")
    scale = 1.288
    joints = g.json["skins"][0]["joints"]
    name = {k: g.nodes[k]["name"] for k in joints}
    at = {name[k]: g.world[k][:3, 3] * scale for k in joints}
    to = {k: [(HEAD, 1.0)] for k in joints}
    node = {n: k for k, n in name.items()}

    def put(bone, own, parent, where=None):
        f.joint(bone, at[own] if where is None else where, parent)
        to[node[own]] = [(bone, 1.0)]

    put(HIPS, "下半身", -1, np.array([0.0, 0.765, 0.014]) * scale)
    put(SPINE, "上半身", HIPS)
    put(CHEST, "上半身2", SPINE)
    put(NECK, "首", CHEST)
    put(HEAD, "頭", NECK)
    to[node["スカート親"]] = [(HIPS, 1.0)]
    for i, side in enumerate("左右"):
        for bone, own, parent in (
            (CLAV, "肩", CHEST), (ARM, "腕", CLAV + i), (ROLL, "腕捩", ARM + i), (FORE, "ひじ", ARM + i), (TWIST, "手捩", FORE + i), (HAND, "手首", FORE + i),
            (THIGH, "足", HIPS), (SHIN, "ひざ", THIGH + i), (FOOT, "足首", SHIN + i), (TOE, "つま先", FOOT + i), (EYE, "目", HEAD),
        ):
            put(bone + i, side + own, parent)
        for which, (own, numbers) in enumerate((("親指", "０１２"), ("人指", "１２３"), ("中指", "１２３"), ("薬指", "１２３"), ("小指", "１２３"))):
            for j, number in enumerate(numbers):
                put(finger(i, which, j), side + own + number, HAND + i if j == 0 else finger(i, which, j - 1))

    def hang(kind, side, parent, names, more):
        points = [at[n] for n in names]
        first = f.chain(kind, side, parent, [*points, points[-1] + (points[-1] - points[-2]) * more])
        for j, n in enumerate(names):
            to[node[n]] = [(first + j, 1.0)]
        return first

    rounds = [hang("skirt", k, HIPS, [f"スカート{k + 1:02}_{j}" for j in (1, 2, 3)], 0.95) for k in range(12)]
    for k, own in enumerate(("前髪中", "左前髪", "右前髪")):
        hang("fringe", k, HEAD, [f"{own}{j}" for j in (1, 2, 3)], 0.9)
    for i, side in enumerate("左右"):
        hang("lock", i, HEAD, [f"{side}横髪{j}" for j in (1, 2, 3, 4)], 0.8)
        hang("drill", i, HEAD, [f"{side}ドリル{j}" for j in range(6)], 0.6)
    for i, own in enumerate(("飾帯前", "飾帯後")):
        hang("strap", i, rounds[3] + 1, [f"{own}{j}" for j in (1, 2, 3, 4, 5)], 0.5)

    def kind_of(paint, mesh):
        if mesh == "Face":
            return {"肌_顔": (FACE, 1.0), "肌_顎下と首": (SKIN, 0.8)}.get(paint, (DRAWN, 0.0))
        if paint.startswith("髪"):
            return HAIR, 0.8
        if paint.startswith("肌"):
            return SKIN, 0.9
        if paint.startswith("スカート") or paint == "上着_付け袖":
            return SHELL, 1.0
        if paint.startswith(("ボタン", "ブーツ", "装備")):
            return SHINY, 0.0 if paint.startswith("ボタン") else 0.9
        # The trimmings are too small for a line of their own.
        return CLOTH, 0.0 if paint in ("装飾_パイピング", "上着_切替線", "装飾_ローズ", "胸ポケット_フラップ", "胸ポケット_本体") else 1.0

    pieces = list(g.pieces())
    # Her cuffs are narrow: one chain a sleeve is enough for them to come after the arm.
    cuffs = ("上着_付け袖", "上着_袖口", "装飾_パイピング", "装飾_ローズ", "胸ポケット_フラップ", "胸ポケット_本体", "ボタン_金具", "ボタン_留め具")
    sleeves = Sleeves(f, np.concatenate([p["at"] * scale for p in pieces if p["paint"] == "上着_付け袖"]), 1, (0.86, 1.1, 1.38))
    bones = f.bones()
    for p in pieces:
        shapes = {}
        for ours, own in TETO_SHAPES.items():
            if own in p["names"] and p["shapes"][p["names"].index(own)] is not None:
                shapes[ours] = g.array(p["shapes"][p["names"].index(own)]).astype(float) * scale
        kind, line = kind_of(p["paint"], p["mesh"])
        if p["paint"] == "上着_袖口":
            # A cuff is closed by a bowl that goes back into the sleeve.
            ways = np.stack([unit(f.joints[HAND + i] - f.joints[FORE + i]) for i in range(2)])
            way = ways[(p["at"][:, 0] < 0).astype(int)]
            kind = np.where((p["normal"] * way).sum(1) > 0.3, INSIDE, CLOTH)
        w = dense(p, bones, to)
        if p["paint"] in cuffs:
            on = w[:, FORE : FORE + 2].sum(1) + w[:, TWIST : TWIST + 2].sum(1) > 0.5
            w[on] = sleeves.weights(p["at"][on] * scale, w[on])
        f.add(p["at"] * scale, p["normal"], p["uv"], p["image"], p["tint"], w, p["tris"], kind, line, shapes)
    # How finely each picture is kept: what is seen close up best.
    fine = {0: 0.5, 1: 0.3, 2: 0.4, 3: 0.2, 4: 0.12, 5: 0.5, 6: 0.4, 7: 0.2, 8: 0.5, 9: 0.25, 10: 0.4}
    f.regions = [(k, g.image(k), s) for k, s in fine.items()]
    return f


# ---------------------------------------------------------------------------- Pictures


def srgb(c):
    c = np.asarray(c, float)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - 0.055)


def linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def paint(f, wide):
    """All of a model's pictures and plain colours as one, and where in it each corner looks."""
    pad = 6
    boxes = []
    for image, picture, scale in f.regions:
        own = [p for p in f.pieces if p["image"] == image]
        size = np.array(picture.size)
        uv = np.concatenate([p["uv"] for p in own]) * size
        lo, hi = np.floor(uv.min(0)).astype(int), np.ceil(uv.max(0)).astype(int)
        span = hi - lo
        used = Image.new("L", tuple(span), 0)
        draw = ImageDraw.Draw(used)
        tinted = {}
        for p in own:
            corners = p["uv"] * size - lo
            plain = np.allclose(p["tint"], 1)
            mask = None if plain else Image.new("L", tuple(span), 0)
            for t in corners[p["tris"]]:
                draw.polygon([tuple(q) for q in t], fill=255, outline=255)
                if mask:
                    ImageDraw.Draw(mask).polygon([tuple(q) for q in t], fill=255, outline=255)
            if mask:
                tinted[tuple(p["tint"])] = np.asarray(mask) > 0
        used = np.asarray(used) > 0
        ys, xs = np.clip(np.arange(lo[1], hi[1]), 0, size[1] - 1), np.clip(np.arange(lo[0], hi[0]), 0, size[0] - 1)
        colour = np.asarray(picture)[np.ix_(ys, xs)].astype(float) / 255
        for tint, mask in tinted.items():
            colour = np.where(mask[..., None], srgb(linear(colour) * np.array(tint)), colour)
        # What no triangle shows takes the colour of the nearest that does, so that nothing
        # foreign comes in at the edges where the picture is small.
        near = distance_transform_edt(~used, return_distances=False, return_indices=True)
        colour = colour[near[0], near[1]]
        small = tuple(np.maximum(np.round(span * scale), 1).astype(int))
        shrunk = Image.fromarray((colour * 255 + 0.5).astype(np.uint8)).resize(small, Image.LANCZOS)
        shrunk = np.pad(np.asarray(shrunk), ((pad, pad), (pad, pad), (0, 0)), mode="edge")
        boxes.append((image, lo, size, small, shrunk, used.mean()))
    plain = sorted({tuple(p["tint"]) for p in f.pieces if p["image"] is None})
    for tint in plain:
        square = np.broadcast_to((srgb(tint) * 255 + 0.5).astype(np.uint8), (24, 24, 3))
        boxes.append((tint, None, None, (24, 24), square, 1.0))
    # Shelf by shelf, the tallest first.
    places, x, y, high = {}, 0, 0, 0
    for i in sorted(range(len(boxes)), key=lambda i: -boxes[i][4].shape[0]):
        h, w = boxes[i][4].shape[:2]
        spot = None
        for s in places.values():
            # Room under something lower than its shelf.
            if s["free"][0] >= w and s["free"][1] >= h:
                spot = s
                break
        if spot:
            places[i] = {"at": spot["corner"], "free": (0, 0), "corner": (0, 0)}
            cx, cy = spot["corner"]
            spot["corner"], spot["free"] = (cx + w, cy), (spot["free"][0] - w, spot["free"][1])
            continue
        if x + w > wide:
            x, y, high = 0, y + high, 0
        high = max(high, h)
        places[i] = {"at": (x, y), "corner": (x, y + h), "free": (w, high - h)}
        x += w
    tall = (y + high + 255) // 256 * 256
    sheet = np.zeros((tall, wide, 3), np.uint8)
    for i, s in places.items():
        h, w = boxes[i][4].shape[:2]
        sheet[s["at"][1] : s["at"][1] + h, s["at"][0] : s["at"][0] + w] = boxes[i][4]
    blank = np.zeros((tall, wide), bool)
    for i, s in places.items():
        h, w = boxes[i][4].shape[:2]
        assert not blank[s["at"][1] : s["at"][1] + h, s["at"][0] : s["at"][0] + w].any(), "two pictures in one place"
        blank[s["at"][1] : s["at"][1] + h, s["at"][0] : s["at"][0] + w] = True
    for p in f.pieces:
        i = next(i for i, b in enumerate(boxes) if (b[0] == p["image"] if p["image"] is not None else b[0] == tuple(p["tint"])))
        _, lo, size, small, _, _ = boxes[i]
        corner = np.array(places[i]["at"], float)
        if lo is None:
            px = np.broadcast_to(corner + 12.0, p["uv"].shape)
        else:
            span = np.ceil(np.concatenate([q["uv"] for q in f.pieces if q["image"] == p["image"]]).max(0) * size).astype(int) - lo
            px = corner + pad + (p["uv"] * size - lo) * np.array(small) / span
        p["look"] = px / np.array([wide, tall])
    print(f.name, "picture", wide, "x", tall, "used", round(blank.mean(), 2))
    return Image.fromarray(sheet)


# ---------------------------------------------------------------------------- The mesh


def welded(at, size=1e-5):
    """A number for each place, the same for all corners there."""
    _, which = np.unique(np.round(at / size).astype(np.int64), axis=0, return_inverse=True)
    return which.ravel()


def girth(f):
    """How far the figure reaches to the side, ahead and back at some heights, without its arms
    and what hangs from its head."""
    at = np.concatenate([p["at"] for p in f.pieces])
    w = np.concatenate([p["weights"] for p in f.pieces])
    loose = [b for c in f.chains if c["kind"] not in ("skirt",) for b in range(c["first"], c["first"] + c["count"])]
    arms = [b for b in range(f.bones()) if ARM <= b < THIGH or FINGER <= b < ROLL + 2]
    body = w[:, sorted({*loose, *arms})].sum(1) < 0.3
    out = []
    for y in np.arange(0.5, 1.45, 0.05):
        s = body & (np.abs(at[:, 1] - y) < 0.03)
        if s.sum() < 6:
            continue
        out.append([round(float(n), 4) for n in (y, np.percentile(np.abs(at[s, 0]), 98), np.percentile(at[s, 2], 98), np.percentile(at[s, 2], 2))])
    return out


def thighs(f):
    """How thick a thigh is, with what lies close on it, at its top and at each third of it."""
    at = np.concatenate([p["at"] for p in f.pieces])
    w = np.concatenate([p["weights"] for p in f.pieces])
    out = []
    for t in (0.12, 0.33, 0.66, 1.0):
        most = []
        for i in range(2):
            a, b = f.joints[THIGH + i], f.joints[SHIN + i]
            way = (b - a) / ((b - a) @ (b - a))
            s = (w[:, THIGH + i] > 0.55) & (np.abs((at - a) @ way - t) < 0.1)
            if s.sum() > 3:
                most.append(np.percentile(np.linalg.norm(np.cross(at[s] - a, unit(b - a)), axis=1), 96))
        out.append(round(float(np.mean(most)), 4) if most else out[-1])
    return out


def cuts(at, look, normal, bone, tris, movers, steps):
    """The same shape with ever fewer triangles, and how far each strays from it."""
    span = float(mo.simplify_scale(at.astype(np.float32)))
    extra = np.concatenate([normal * 0.02, look * 0.5, bone * 0.02], 1).astype(np.float32)
    fine = tris.astype(np.uint32).ravel()
    out = [(tris, 0.0)]

    def sample(t, n):
        a, b, c = at[t[:, 0]], at[t[:, 1]], at[t[:, 2]]
        area = np.linalg.norm(np.cross(b - a, c - a), axis=1)
        rng = np.random.default_rng(7)
        i = rng.choice(len(t), n, p=area / area.sum())
        u, v = rng.random((2, n, 1))
        over = (u + v) > 1
        u, v = np.where(over, 1 - u, u), np.where(over, 1 - v, v)
        return a[i] * (1 - u - v) + b[i] * u + c[i] * v

    points = sample(tris, 60000)
    for step in steps:
        goal = int(len(tris) * step) * 3
        lock = (movers & (step > 0.2)).astype(np.uint8)
        room = np.zeros(len(fine), np.uint32)
        n = mo.simplify_with_attributes(room, fine, at.astype(np.float32), extra, np.ones(extra.shape[1], np.float32), vertex_lock=lock, target_index_count=goal, target_error=0.06, options=mo.SIMPLIFY_PRUNE)
        cut = room[:n].reshape(-1, 3).astype(int)
        far = cKDTree(sample(cut, 400000)).query(points, workers=2)[0]
        # A dense sample is itself a little off the surface it is of.
        base = 0.0006
        out.append((cut, max(float(np.percentile(far, 99)) - base, 0.0001)))
    print("  cuts", [(len(t), round(s * 1000, 2)) for t, s in out], "mm; scale", round(span, 2))
    return out


def packed(f, picture, steps):
    """One list of corners and one of triangles for all of it, and the file."""
    names = sorted({s for p in f.pieces for s in p["shapes"]}, key=SHAPES.index)
    at = np.concatenate([p["at"] for p in f.pieces])
    normal = np.concatenate([p["normal"] for p in f.pieces])
    look = np.concatenate([p["look"] for p in f.pieces])
    kind = np.concatenate([p["kind"] for p in f.pieces])
    line = np.concatenate([p["line"] for p in f.pieces])
    weights = np.concatenate([p["weights"] for p in f.pieces])
    moves = np.stack([np.concatenate([p["shapes"].get(s, np.zeros((len(p["at"]), 3))) for p in f.pieces]) for s in names], 1) if names else np.zeros((len(at), 0, 3))
    start = np.cumsum([0, *(len(p["at"]) for p in f.pieces)])
    tris = np.concatenate([p["tris"] + n for p, n in zip(f.pieces, start)])
    normal = unit(normal)

    # The line round a figure grows out of its corners: those in one place go one way.
    place = welded(at)
    flat = np.cross(at[tris[:, 1]] - at[tris[:, 0]], at[tris[:, 2]] - at[tris[:, 0]])
    turned_ = np.einsum("ij,ij->i", flat, normal[tris].sum(1)) < 0
    flat[turned_] *= -1
    tris[turned_] = tris[turned_][:, ::-1]
    total = np.zeros((place.max() + 1, 3))
    np.add.at(total, place[tris].ravel(), np.repeat(unit(flat), 3, 0))
    out = total[place]
    weak = np.linalg.norm(out, axis=1) < 0.2
    out = np.where(weak[:, None], normal, unit(out))

    # The four joints that hold a corner most, in whole numbers that add up.
    top = np.argsort(-weights, axis=1)[:, :4]
    share = np.take_along_axis(weights, top, 1)
    lost = 1 - share.sum(1) / weights.sum(1)
    share = share / share.sum(1, keepdims=True) * 255
    whole = np.floor(share).astype(int)
    for _ in range(3):
        short = 255 - whole.sum(1)
        rest = share - whole
        rest[whole >= 255] = -1
        rows = np.nonzero(short > 0)[0]
        whole[rows, np.argmax(rest[rows], 1)] += 1
    assert (whole.sum(1) == 255).all()
    top[whole == 0] = 0

    small = lambda n: np.clip(np.round(unit(n) * 127), -127, 127).astype(np.int8)
    record = np.zeros(len(at), np.dtype([("at", "<f4", 3), ("normal", "i1", 4), ("look", "<u2", 2), ("bones", "u1", 4), ("weights", "u1", 4), ("out", "i1", 4), ("mover", "<u2"), ("spare", "<u2")]))
    record["at"] = np.round(at, 6)
    record["normal"][:, :3] = small(normal)
    record["normal"][:, 3] = kind
    record["look"] = np.clip(np.round(look * 65535), 0, 65535)
    record["bones"], record["weights"] = top, whole
    record["out"][:, :3] = small(out)
    record["out"][:, 3] = np.round(line * 127)
    moved = np.abs(moves).max(axis=(1, 2)) > 2e-5 if names else np.zeros(len(at), bool)
    offsets = np.round(moves * 1e5).astype(np.int32).reshape(len(at), -1)
    key = np.concatenate([record.view(np.uint8).reshape(len(at), -1), offsets.view(np.uint8).reshape(len(at), -1)], 1)
    _, first, which = np.unique(key, axis=0, return_index=True, return_inverse=True)
    tris = which.ravel()[tris]
    record, moves, moved, bone, at, look, normal = record[first], moves[first], moved[first], weights[first], at[first], look[first], normal[first]
    a, b, c = tris.T
    tris = tris[(a != b) & (b != c) & (a != c)]

    # The joints as three numbers, so that a cut keeps the rows of corners a limb bends at.
    where = np.array([f.joints.get(b, np.zeros(3)) for b in range(f.bones())])
    all_ = cuts(at, look, normal, bone @ where, tris, moved, steps)

    # Coarse ones first: what they use lies together.
    lists = []
    for cut, _ in all_:
        flat = cut.astype(np.uint32).ravel()
        done = np.zeros_like(flat)
        mo.optimize_vertex_cache(done, flat, len(flat), len(record))
        lists.append(done)
    order, seen = np.full(len(record), -1), 0
    for flat in reversed(lists):
        used, at_ = np.unique(flat, return_index=True)
        fresh = [v for v in used[np.argsort(at_)] if order[v] < 0]
        order[fresh] = np.arange(seen, seen + len(fresh))
        seen += len(fresh)
    back = np.argsort(np.where(order < 0, 1 << 30, order))[:seen]
    record, moves, moved = record[back].copy(), moves[back], moved[back]
    lists = [order[flat] for flat in lists]
    assert seen < 65536
    movers = np.nonzero(moved)[0]
    record["mover"][movers] = np.arange(1, len(movers) + 1)
    # One row a shape; the first of each is nothing at all.
    table = np.zeros((len(names), len(movers) + 1, 4), np.float16)
    if names:
        table[:, 1:, :3] = moves[movers].transpose(1, 0, 2)

    head = {
        "joints": [[round(float(x), 5) for x in f.joints.get(b, np.zeros(3))] for b in range(f.bones())],
        "parents": [int(f.parents.get(b, -1)) for b in range(f.bones())],
        "chains": f.chains,
        "girth": girth(f),
        "thigh": thighs(f),
        "shapes": names,
        "corners": len(record),
        "movers": len(movers) + 1,
        "cuts": [{"count": len(flat), "strays": round(s, 5)} for flat, (_, s) in zip(lists, all_)],
        "picture": list(picture.size),
    }
    text = json.dumps(head, ensure_ascii=False, separators=(",", ":")).encode()
    text += b" " * (-(len(text) + 8) % 16)
    blocks = [record.tobytes(), table.tobytes(), b"".join(flat.astype("<u2").tobytes() for flat in lists)]
    with open(os.path.join(HERE, f.name + ".bin"), "wb") as out_:
        out_.write(b"DOLL" + struct.pack("<I", len(text)) + text + b"".join(blocks))
    picture.save(os.path.join(HERE, f.name + ".webp"), lossless=True, quality=100, method=6)
    sizes = [os.path.getsize(os.path.join(HERE, f.name + e)) // 1024 for e in (".bin", ".webp")]
    print(" ", f.name, "bones", f.bones(), "corners", len(record), "that move", len(movers), "shapes", len(names), "weight lost at most", round(float(lost.max()), 3), "KB", sizes)


def one(job):
    make, path, wide, steps = job
    f = make(path)
    packed(f, paint(f, wide), steps)


if __name__ == "__main__":
    jobs = [(miku, sys.argv[1], 2048, (0.5, 0.25, 0.12)), (teto, sys.argv[2], 2048, (0.5, 0.25, 0.12))]
    with ProcessPoolExecutor(2) as pool:
        list(pool.map(one, jobs))
