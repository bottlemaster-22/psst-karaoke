"""Fits a recorded dance (24 joints, a body of ordinary build) to one of the two figures: weight, steps and
directions as danced, lengths as modelled, soles on the floor, arms out of the body and the hair."""
import numpy as np
from scipy.signal import butter, sosfiltfilt
from scipy.ndimage import maximum_filter1d, gaussian_filter1d, distance_transform_edt, binary_fill_holes, binary_opening, binary_closing, map_coordinates
from scipy.spatial.transform import Rotation as R
from scipy.linalg import solveh_banded
import aist, smpl, mend
from smpl import J
from doll import Doll

HIPS, SPINE, CHEST, NECK, HEAD = range(5)
CLAV, ARM, FORE, TWIST, HAND, THIGH, SHIN, FOOT, TOE = range(5, 23, 2)
FINGER, ROLL, EYE, CORE = 23, 53, 55, 57
X, Y, Z = np.eye(3)
SIGN = (1.0, -1.0)

unit = lambda v: v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)
sat = lambda x: np.clip(x, 0, 1)
def smooth(x): x = sat(x); return x * x * (3 - 2 * x)
dot = lambda a, b: (a * b).sum(-1)
turn = lambda m, v: np.einsum('...ij,...j->...i', m, v)
def low(x, hz, fps=60, order=2):
    """Without what goes faster than `hz`, and without shifting anything in time."""
    return sosfiltfilt(butter(order, hz, fs=fps, output='sos'), x, axis=0, padtype='odd', padlen=min(len(x) - 1, 40))
def soft(x, s): return gaussian_filter1d(x, s, axis=0, mode='nearest')
def low_turns(m, hz):
    q = R.from_matrix(m).as_quat()
    flip = np.cumprod(np.where((q[1:] * q[:-1]).sum(-1) < 0, -1, 1)); q[1:] *= flip[:, None]
    return R.from_quat(unit(low(q, hz))).as_matrix()
def frame(along, toward):
    """Columns: along the first, toward the second as far as it is square to that, and across."""
    x = unit(along); y = unit(toward - x * dot(toward, x)[..., None]); return np.stack([x, y, np.cross(x, y)], -1)
def between(a, b): return b @ np.swapaxes(a, -1, -2)
def mix(a, b, k):
    """From one turn part of the way to another."""
    d = R.from_matrix(np.swapaxes(a, -1, -2) @ b).as_rotvec(); k = np.broadcast_to(np.asarray(k, float), d.shape[:1])
    return a @ R.from_rotvec(d * k[:, None]).as_matrix()
rx, ry, rz = [lambda a, x=x: R.from_rotvec(np.asarray(a, float)[..., None] * x).as_matrix() for x in (X, Y, Z)]

def even(target, sure, stiff):
    """The smoothest line that goes where it is sure: `target` counts as much as `sure` says."""
    n = len(target); ab = np.zeros((3, n)); w = sure + 1e-6
    # stiff * |second difference|² as a banded system
    d = np.zeros((3, n)); e = stiff
    main = np.full(n, 6.0); main[[0, -1]] = 1; main[[1, -2]] = 5
    one = np.full(n - 1, -4.0); one[[0, -1]] = -2
    ab[2] = main * e + w; ab[1, 1:] = one * e; ab[0, 2:] = e
    return solveh_banded(ab, w[:, None] * target if target.ndim > 1 else w * target)

def marks(at, tri, lo, cell):
    """The cells of a grid the triangles go through, and which triangle each is of."""
    a, b, c = at[tri[:, 0]], at[tri[:, 1]], at[tri[:, 2]]; out, own = [], []
    long = np.maximum.reduce([np.linalg.norm(b - a, axis=1), np.linalg.norm(c - b, axis=1), np.linalg.norm(a - c, axis=1)]); steps = np.ceil(long / (cell * .7)).astype(int).clip(1, 59)
    for k in np.unique(steps):
        s = np.flatnonzero(steps == k); i, j = np.meshgrid(range(k + 1), range(k + 1), indexing='ij'); ok = i + j <= k; u, v = i[ok] / k, j[ok] / k
        p = a[s][:, None] * (1 - u - v)[None, :, None] + b[s][:, None] * u[None, :, None] + c[s][:, None] * v[None, :, None]
        out.append(np.round((p.reshape(-1, 3) - lo) / cell).astype(int)); own.append(np.repeat(s, len(u)))
    return np.concatenate(out), np.concatenate(own)

class Space:
    """What is inside of a figure as it was made. Its skin and its clothes are open shells one over the other: inside is
    what has some of them in nearly every direction."""
    def __init__(self, at, tri, joint, cell=.008):
        own = at[np.unique(tri)]; self.cell = cell; self.lo = own.min(0) - 3 * cell; n = np.ceil((own.max(0) + 3 * cell - self.lo) / cell).astype(int) + 1
        q, _ = marks(at, tri, self.lo, cell); shell = np.zeros(n, bool); shell[tuple(q.T)] = True
        votes = np.zeros(n, np.int8)
        for d in np.ndindex(3, 3, 3):
            d = np.array(d) - 1
            if not d.any(): continue
            ax = int(np.flatnonzero(d)[0]); hit = np.moveaxis(np.zeros(n, bool), ax, 0); full = np.moveaxis(shell, ax, 0); rest = [int(x) for k, x in enumerate(d) if k != ax]
            order = range(1, n[ax]) if d[ax] < 0 else range(n[ax] - 2, -1, -1)
            for i in order:
                was = hit[i + d[ax]] | full[i + d[ax]]; to = [slice(max(0, -x), m - max(0, x)) for x, m in zip(rest, was.shape)]; fr = [slice(max(0, x), m - max(0, -x)) for x, m in zip(rest, was.shape)]
                hit[i][tuple(to)] = was[tuple(fr)]
            votes += np.moveaxis(hit, 0, ax)
        self.shell = shell; self.inside = (votes >= 22) & ~shell
        self.shell = shell; p = np.stack(np.meshgrid(*[self.lo[k] + np.arange(n[k]) * cell for k in range(3)], indexing='ij'), -1); x, y = p[..., 0], p[..., 1]; j = joint
        name = np.full(n, HIPS); name[y > (j[SPINE, 1] + j[CHEST, 1]) / 2] = CHEST; name[y > j[HEAD, 1] - .005] = HEAD; side = (x < 0).astype(int)
        for top, bone in ((j[THIGH, 1] - .05, THIGH), (j[SHIN, 1], SHIN), (j[FOOT, 1] + .03, FOOT)): k = y < top; name[k] = bone + side[k]
        def beside(a, b): d = b - a; t = (p - a) @ d / (d @ d); return t, np.linalg.norm(p - a - d * t[..., None], axis=-1)
        for s in range(2):
            t, r = beside(j[ARM + s], j[FORE + s]); name[(t > .12) & (t <= 1) & (r < .055)] = ARM + s
            t, r = beside(j[FORE + s], j[HAND + s]); out = (x * SIGN[s] > abs(j[ARM + s, 0]) + .02) & (r < .12); name[out & (t > 0) & (t <= 1)] = FORE + s; name[out & (t > 1)] = HAND + s
        self.name = name
        self.depth = distance_transform_edt(self.inside | shell) * cell; self.inside |= shell & (self.depth > 1.5 * cell)
    def ask(self, what, lo, n, cell):
        """`what` on another grid."""
        out = np.zeros(n, what.dtype); i = [np.round((lo[k] + np.arange(n[k]) * cell - self.lo[k]) / self.cell).astype(int) for k in range(3)]; ok = [(x >= 0) & (x < what.shape[k]) for k, x in enumerate(i)]
        out[np.ix_(*ok)] = what[np.ix_(*[x[o] for x, o in zip(i, ok)])]; return out

class Field:
    """How far any place is from the skin of something rigid, below 0 inside, all the way to its middle. It goes on for
    `reach` `into` what it is joined to, so that nothing is let out where the two meet."""
    def __init__(self, at, flesh, own, space, parts, cell=.008, pad=.16, reach=.05, into=(), hull=None, more=None):
        own = at[np.unique(own)]; self.cell = cell; self.lo = own.min(0) - pad; n = np.ceil((own.max(0) + pad - self.lo) / cell).astype(int) + 1; ask = lambda what: space.ask(what, self.lo, n, cell)
        def skin(tri):
            q, _ = marks(at, tri, self.lo, cell); q = q[((q >= 0) & (q < n)).all(1)]; out = np.zeros(n, bool); out[tuple(q.T)] = True; return out
        within = ask(space.inside); name = ask(space.name); full = skin(flesh); solid = (within | full) & np.isin(name, parts)
        if more is not None:
            # And what goes with it that is not flesh.
            tri, room = more; full = skin(tri); solid |= full | binary_opening(room.ask(room.inside, self.lo, n, cell) & ~within & (distance_transform_edt(~full) * cell < .05))
        if hull:
            # A skirt is as good as solid, legs and all.
            y = np.arange(n[1]) * cell + self.lo[1]; k = (y > hull[0]) & (y < hull[1]); x = full[:, k]; way = lambda v, ax: np.logical_or.accumulate(v, ax) & np.flip(np.logical_or.accumulate(np.flip(v, ax), ax), ax); solid[:, k] |= way(x, 0) & way(x, 2)
        if len(into): solid |= (ask(space.depth) > .012) & within & np.isin(name, into) & (distance_transform_edt(~solid) * cell < reach)
        solid = binary_fill_holes(solid)
        self.d = ((distance_transform_edt(~solid) - distance_transform_edt(solid)) * cell).astype(np.float32)
        self.d += np.where(self.d > 0, -.5 * cell, .5 * cell)
        self.g = np.stack(np.gradient(gaussian_filter1d(gaussian_filter1d(gaussian_filter1d(self.d, 1.2, 0), 1.2, 1), 1.2, 2), cell), 0).astype(np.float32)
    def __call__(self, p):
        q = ((p - self.lo) / self.cell).reshape(-1, 3).T; s = np.array(self.d.shape)[:, None]
        out = np.linalg.norm((q - np.clip(q, 0, s - 1)) * self.cell, axis=0)
        d = map_coordinates(self.d, q, order=1, mode='nearest') + out
        n = np.stack([map_coordinates(g, q, order=1, mode='nearest') for g in self.g], -1)
        return d.reshape(p.shape[:-1]), unit(n).reshape(p.shape)

class Body(Doll):
    """One of the figures and what the fit has to know of it."""
    def __init__(self, name):
        super().__init__(name); self.name = name; j = self.joint; m = self.main(); self.m = m
        self.arm = [np.linalg.norm(j[FORE] - j[ARM]), np.linalg.norm(j[HAND] - j[FORE])]
        self.leg = [np.linalg.norm(j[SHIN] - j[THIGH]), np.linalg.norm(j[FOOT] - j[SHIN])]
        self.hand = []
        for s in range(2):
            along = unit(j[FINGER + s * 15 + 6] - j[HAND + s]); self.hand.append((along, unit(np.cross(along, Z) * SIGN[s])))
        self.roots = [c['first'] for c in self.chains if c['kind'] in ('tail',)]
        skirt = [b for c in self.chains if c['kind'] == 'skirt' for b in range(c['first'], c['first'] + c['count'])]
        locks = [b for c in self.chains if c['kind'] not in ('skirt', 'tail', 'tie') and c['parent'] == HEAD for b in range(c['first'], c['first'] + c['count'])]
        tail = [b for c in self.chains if c['kind'] == 'tail' for b in range(c['first'], c['first'] + 2)]
        y = self.at[np.isin(m, skirt)][:, 1]; self.hem = (y.min() - .004, y.max() + .004); self.skirt = skirt; self.space = self.room()
        self.groups = [(HEAD, self.field([HEAD, EYE, EYE + 1], [HEAD], into=[CHEST], reach=.03, more=tail + locks)), (CHEST, self.field([CHEST, NECK, CLAV, CLAV + 1], [CHEST], reach=.09, into=[HIPS])),
            (HIPS, self.field([HIPS, SPINE], [HIPS], reach=.09, into=[CHEST], hull=self.hem, more=skirt))]
        self.touch = []
        for s in range(2):
            own = []
            for part, bones, n in (('upper', [ARM + s, ROLL + s], 24), ('fore', [FORE + s, TWIST + s], 44), ('hand', [HAND + s] + list(range(FINGER + 15 * s, FINGER + 15 * s + 15)), 40)):
                p = self.at[np.isin(m, bones)]
                if part == 'upper':
                    way = unit(j[FORE + s] - j[ARM + s]); p = p[(p - j[ARM + s]) @ way > .5 * self.arm[0]]
                pick = [0]; far = np.linalg.norm(p - p[0], axis=1)
                while len(pick) < min(n, len(p)): k = int(far.argmax()); pick.append(k); far = np.minimum(far, np.linalg.norm(p - p[k], axis=1))
                own.append(p[pick])
            self.touch.append(own)

    def room(self, more=()):
        """What is inside of the figure and of what hangs on `more`."""
        m = self.m[self.tri]; t = (m < CORE).all(1) | np.isin(m, list(more)).any(1); return Space(self.at, self.tri[t], self.joint)
    def field(self, bones, parts, more=(), **k):
        m = self.m[self.tri]; flesh = self.tri[(m < CORE).all(1)]; own = self.tri[np.isin(m, bones + list(more)).any(1)]
        return Field(self.at, flesh, own, self.space, parts, more=(self.tri[np.isin(m, list(more)).any(1)], self.room(more)) if len(more) else None, **k)

    def girth(self):
        """How far out the skin or the sleeve is along each arm, in balls along it: (part, how far along, radius)."""
        if hasattr(self, '_girth'): return self._girth
        j = self.joint; out = []
        for s in range(2):
            own = []
            for part, a, b, bones, at in ((0, j[ARM + s], j[FORE + s], [ARM + s, ROLL + s], (.4, .7, .95)), (1, j[FORE + s], j[HAND + s], [FORE + s, TWIST + s], (.1, .28, .46, .64, .82, 1.0)), (2, j[HAND + s], j[HAND + s] + self.hand[s][0] * .16, [HAND + s] + list(range(FINGER + 15 * s, FINGER + 15 * s + 15)), (.3, .7))):
                p = self.at[np.isin(self.m, bones)]; d = b - a; t = (p - a) @ d / (d @ d); r = np.linalg.norm(p - a - d * t[:, None], axis=1)
                for x in at:
                    k = np.abs(t - x) < .12; own.append((part, x, float(np.percentile(r[k], 78)) if k.sum() > 5 and part < 2 else .021 if part == 2 else .035))
            out.append(own)
        self._girth = out; return out

def rolls(u, f, back, knee=False):
    """The axis an elbow or a knee bends about, square to the limb `u` whose lower half is `f`: sure where it is
    bent, going on evenly where it is straight. `back` is where it would be of an arm nobody turns."""
    n = len(u); c = np.cross(u, f); sin = np.linalg.norm(c, axis=1)
    # A frame that goes along with the limb and never turns about it.
    e = np.zeros((n, 3)); e[0] = unit(back[0] - u[0] * (back[0] @ u[0]))
    for t in range(1, n):
        v = np.cross(u[t - 1], u[t]); w = 1 + u[t - 1] @ u[t]; x = e[t - 1]
        x = x + np.cross(v, x) + np.cross(v, np.cross(v, x)) / max(w, .05); e[t] = unit(x - u[t] * (x @ u[t]))
    o = np.cross(u, e)
    a = np.arctan2(dot(c, o), dot(c, e)); b = np.arctan2(dot(back, o), dot(back, e))
    sure = smooth((sin - .12) / .35) * 1.0
    # A knee bends one way only: one that is stretched a little too far says nothing about which.
    if knee: sure *= smooth(dot(unit(c + 1e-9 * back), back) * 2)
    # Whole turns so that it never goes the long way round.
    want, have = np.zeros(n), None
    for t in range(n):
        x = a[t] if sure[t] > .02 else b[t]
        if have is not None: x += 2 * np.pi * np.round((have - x) / (2 * np.pi))
        want[t] = x
        if sure[t] > .02: have = x if have is None else have + (x - have) * min(1, sure[t] + .15)
        elif have is None: have = x
    th = even(want, sure + .0015, 9.0)
    return e * np.cos(th)[:, None] + o * np.sin(th)[:, None]

def bend(a, b, long, pole):
    """Where the middle joint goes of a limb from `a` toward `b`, and where its end comes to be."""
    l, m = long; far = b - a; way = unit(far); d = np.clip(np.linalg.norm(far, axis=-1), abs(l - m) + .02, (l + m) * .9992)
    along = (l * l - m * m + d * d) / (2 * d); out = np.sqrt(np.maximum(l * l - along * along, 0))
    side = unit(pole - way * dot(pole, way)[:, None])
    return a + way * along[:, None] + side * out[:, None], a + way * d[:, None]

def spans(on, least):
    """From where to where `on` holds without a break, at least so long."""
    e = np.flatnonzero(np.diff(np.concatenate([[0], on.astype(int), [0]]))); return [(a, b) for a, b in zip(e[::2], e[1::2]) if b - a >= least]

class Fit:
    """What comes out: `root`, and `g` (T, CORE, 3, 3): how each bone is turned in the room; `at` where it is."""

def fit(body, name, look=.6, seed=0, clear=True, mirror=False, span=None):
    poses, trans, scale, _ = mend.load(name)[:4]; G, P = smpl.fk(poses, trans); T = len(P); j = body.joint
    if mirror:
        S = np.diag([-1., 1, 1]); swap = [J[n[:-1] + {'L': 'R', 'R': 'L'}[n[-1]]] if n[-1] in 'LR' and n not in ('pelvis',) else J[n] for n in smpl.NAME]
        G = (S @ G @ S)[:, swap]; P = (P @ S)[:, swap]
    # Hits stay hits; what trembles is the measuring.
    for i in range(24): G[:, i] = low_turns(G[:, i], 9.0 if i not in (15, 12) else 6.5)
    P = low(P, 9.5)
    # Facing the watcher all in all, in the middle of the stage.
    fwd = unit(low(turn(G[:, 0], Z) * [1, 0, 1], .6)); yaw = np.arctan2(fwd[:, 0].mean(), fwd[:, 2].mean()); A = ry(-yaw); G = A @ G; P = P @ A.T
    out = Fit(); out.bpm = aist.bpm(name); out.name = name; g = np.tile(np.eye(3), (T, CORE, 1, 1)); at = np.zeros((T, CORE, 3)); out.g, out.at = g, at
    src_leg = np.linalg.norm(smpl.OFF[J['kneeL']]) + np.linalg.norm(smpl.OFF[J['ankleL']]); k = sum(body.leg) / src_leg
    ankles = P[:, [J['ankleL'], J['ankleR']]]; floor = np.percentile(ankles[..., 1].min(1), 6); high = j[FOOT, 1]
    mid = np.median(P[:, 0], 0); mid[1] = floor
    put = lambda p: (p - mid) * k + [0, high, 0]
    # -- trunk
    g[:, HIPS], g[:, CHEST] = G[:, 0], G[:, 9]; g[:, SPINE] = mix(g[:, HIPS], g[:, CHEST], .5)
    head = G[:, 15]
    # The dancer looks into a mirror or at the floor; a singer looks at whoever watches, and nods all the same.
    # How far that is counts from the front, however often somebody has turned round before.
    front = R.from_matrix(head).as_euler('YXZ'); body_yaw = np.arctan2(*low(turn(G[:, 9], Z), 1.2)[:, [0, 2]].T); face = smooth((np.cos(body_yaw) - .1) / .6)
    keep = front - np.stack([low(front[:, 0] * face, .7) * look, (low(front[:, 1], .7) - .03) * .85, low(front[:, 2] * face, .7) * .3], 1)
    head = R.from_euler('YXZ', keep).as_matrix()
    # As far as a neck allows.
    d = R.from_matrix(np.swapaxes(g[:, CHEST], 1, 2) @ head).as_rotvec(); a = np.linalg.norm(d, axis=1); most = 1.05
    head = g[:, CHEST] @ R.from_rotvec(d * (np.where(a > most * .7, most * .7 + most * .3 * np.tanh((a - most * .7) / (most * .3)), a) / np.maximum(a, 1e-6))[:, None]).as_matrix()
    g[:, HEAD] = head; g[:, NECK] = mix(g[:, CHEST], head, .5)
    # -- feet: where they stand they stand
    root = put(P[:, 0]) + 0.0
    feet, lifts, planted, stands = [], [], [], []
    for s, S in enumerate('LR'):
        a = put(ankles[:, s]); v = np.linalg.norm(np.gradient(a, axis=0)[:, [0, 2]], axis=1) * 60; up = a[:, 1] - high
        on = (soft(v, 1.5) < .34) & (up < .075); lock = a.copy(); w = np.zeros(T)
        for x, y in spans(on, 5):
            p = np.median(a[x:y, :][:, [0, 2]], 0); ramp = np.minimum(np.arange(y - x) + 1, np.arange(y - x)[::-1] + 1) / 5; r = smooth(ramp)
            lock[x:y, 0] += (p[0] - a[x:y, 0]) * r; lock[x:y, 2] += (p[1] - a[x:y, 2]) * r; w[x:y] = r
        a[:, [0, 2]] = soft(lock[:, [0, 2]], 1.0) if len(spans(on, 5)) else lock[:, [0, 2]]
        # Nobody floats a finger above the floor.
        up = np.maximum(up, 0); up = np.where(up < .018, 0, np.where(up < .05, (up - .018) * 1.5625, up)); a[:, 1] = high + soft(up, 1.0)
        feet.append(a); lifts.append(a[:, 1] - high); planted.append(w); stands.append(spans(on, 5))
    # Which way the toes go: with the knee.
    th, sh = [unit(P[:, J['knee' + S]] - P[:, J['hip' + S]]) for S in 'LR'], [unit(P[:, J['ankle' + S]] - P[:, J['knee' + S]]) for S in 'LR']
    hinge = [rolls(th[s], sh[s], turn(G[:, J['hip' + S]], X), knee=True) for s, S in enumerate('LR')]
    heel, yaws = [], []
    for s, S in enumerate('LR'):
        ahead = np.cross(hinge[s], th[s] + sh[s]) * [1, 0, 1]; ahead = ahead * np.sign(dot(ahead, turn(G[:, J['knee' + S]], Z)))[:, None]
        own = turn(G[:, J['ankle' + S]], Z) * [1, 0, 1]
        y0 = unit(unit(ahead) + .8 * unit(own)); y = np.unwrap(np.arctan2(y0[:, 0], y0[:, 2])) + np.radians(9) * SIGN[s]
        y = soft(y, 5)
        for x, z in spans(planted[s] > .3, 8):
            r = smooth(np.minimum(np.arange(z - x) + 1, np.arange(z - x)[::-1] + 1) / 9); y[x:z] += (np.median(y[x:z]) - y[x:z]) * r
        yaws.append(soft(y, 3))
        # On its ball as far as that lifts the ankle; then the foot is in the air and hangs.
        ball = j[TOE + s] - j[FOOT + s]; long = np.hypot(ball[1], ball[2]); rest = np.arcsin(-ball[1] / long)
        p = np.arcsin(np.clip((-ball[1] + np.minimum(lifts[s], .085)) / long, -1, 1)) - rest
        air = smooth((lifts[s] - .07) / .12); heel.append(soft(p * (1 - air) + np.radians(24) * air, 1.5))
    # -- legs
    for s in range(2):
        turned = ry(yaws[s]); tilt = turned @ rx(heel[s]); g[:, FOOT + s] = tilt; g[:, TOE + s] = mix(tilt, turned, smooth(1 - lifts[s] / .12) * sat(heel[s] / .1)); at[:, FOOT + s] = feet[s]
    hip = lambda s: root + turn(g[:, HIPS], j[THIGH + s] - j[HIPS])
    root[:, 1] += turn(G[:, 0], (smpl.OFF[1] + smpl.OFF[2]) / 2 * k)[:, 1] - turn(g[:, HIPS], (j[THIGH] + j[THIGH + 1]) / 2 - j[HIPS])[:, 1]
    long = sum(body.leg) * .9985; high_ = root[:, 1].copy()
    def sit():
        """No higher than both legs reach."""
        root[:, 1] = high_
        for _ in range(3):
            over = np.zeros(T)
            for s in range(2):
                h = hip(s); f = at[:, FOOT + s]; flat = ((h - f)[:, [0, 2]] ** 2).sum(1); over = np.maximum(over, h[:, 1] - f[:, 1] - np.sqrt(np.maximum(long ** 2 - flat, 0)))
            wide = np.maximum(over, 0); root[:, 1] -= soft(maximum_filter1d(wide, 7), 2.0)
        root[:] = low(root, 9.0)
    def legs(aside=None):
        line = []
        for s in range(2):
            h = hip(s); f = at[:, FOOT + s]; pole = np.cross(f - h, hinge[s]) # a knee bends one way only
            # A straight leg bends to where its toes are.
            pole = unit(unit(pole) * 1.0 + .35 * turn(g[:, FOOT + s], Z))
            if aside is not None: pole = unit(pole + aside[s])
            knee, end = bend(h, f, body.leg, pole); ax0 = np.cross(j[FOOT + s] - j[THIGH + s], Z); ax = np.cross(end - h, pole)
            g[:, THIGH + s] = between(frame(j[SHIN + s] - j[THIGH + s], ax0), frame(knee - h, ax)); g[:, SHIN + s] = between(frame(j[FOOT + s] - j[SHIN + s], ax0), frame(end - knee, ax))
            line.append((h, knee, end, end + turn(g[:, FOOT + s], j[TOE + s] - j[FOOT + s])))
        return line
    keep = root[:, [0, 2]].copy(); sit(); out.legs = []
    if clear is not None:
        move, aside = astride(body, legs, feet, at, stands, planted, turn(g[:, HIPS], Z), out.legs)
        for s in range(2): at[:, FOOT + s] = feet[s] + move[s]
        root[:, [0, 2]] = keep; sit(); line = legs(aside)
    else: line = legs()
    for s in range(2): at[:, FOOT + s] = line[s][2]
    out.root = root; out.planted = planted; out.lifts = lifts
    carry(body, out, trunk=True)
    # -- arms, only as much of them as is wanted: they are most of the work
    out.arms = []; out.skip = 0
    if span:
        out.skip = x = max(0, int(span[0])); y = min(T, int(span[1])); T = y - x; G, P, root = G[x:y], P[x:y], root[x:y]; out.g, out.at, out.root = out.g[x:y].copy(), out.at[x:y].copy(), root
        out.planted = [p[x:y] for p in planted]; out.lifts = [l[x:y] for l in lifts]
    for s, S in enumerate('LR'):
        u = unit(P[:, J['elbow' + S]] - P[:, J['shoulder' + S]]); f = unit(P[:, J['wrist' + S]] - P[:, J['elbow' + S]])
        out.arms.append((u, f, turn(G[:, J['shoulder' + S]], -Y * SIGN[s])))
    arms(body, out, clear)
    carry(body, out)
    return out

def shanks(body):
    """How thick a leg is along itself, in balls: from which joint, how far to the next one, how thick."""
    if hasattr(body, '_shanks'): return body._shanks
    j = body.joint; out = []
    for s in range(2):
        own = []
        for k, a, z, bones, at in ((0, THIGH + s, SHIN + s, [THIGH + s], (.35, .6, .85)), (1, SHIN + s, FOOT + s, [SHIN + s], (.1, .3, .5, .7, .9)), (2, FOOT + s, TOE + s, [FOOT + s, TOE + s], (-.35, .0, .5, 1.0, 1.4))):
            p = body.at[np.isin(body.m, bones)]; d = j[z] - j[a]; t = (p - j[a]) @ d / (d @ d); r = np.linalg.norm(p - j[a] - d * t[:, None], axis=1)
            for x in at: near = np.abs(t - x) < .12; own.append((k, x, float(np.percentile(r[near], 55)) if near.sum() > 4 else .035))
        out.append(own)
    body._shanks = out; return out

def stalks(body, line):
    """Both legs in balls: where (T, n, 3) and how thick (n,)."""
    return [(np.stack([line[s][k] + (line[s][k + 1] - line[s][k]) * t for k, t, _ in own], 1), np.array([r for *_, r in own])) for s, own in enumerate(shanks(body))]

GIVE = np.zeros((13, 13)); GIVE[:2, :2] = -.022; GIVE[2, :3] = GIVE[:3, 2] = -.012

def astride(body, legs, feet, at, stands, planted, ahead, worst, rounds=36, room=.004):
    """What each foot is moved by, and each knee, so that no leg goes through the other. A foot that stands is put down a
    little elsewhere and stays there; one in the air goes round the other. Thighs may press against each other."""
    T = len(feet[0]); hold = [np.zeros((len(x), 3)) for x in stands]; air = [np.zeros((T, 3)) for _ in range(2)]; knee = [np.zeros((T, 3)) for _ in range(2)]; move = [np.zeros((T, 3)) for _ in range(2)]
    free = [1 - .8 * soft(p, 2) for p in planted]; kind = np.array([k for k, _, _ in shanks(body)[0]]); far_ = np.array([t for _, t, _ in shanks(body)[0]])
    foot = np.where(kind == 2, 1.0, np.where(kind == 1, np.maximum(far_, .45), .3)); bow = np.where(kind == 1, 1 - far_, np.where(kind == 0, far_, 0))
    for turn_ in range(rounds + 1):
        for s in range(2): at[:, FOOT + s] = feet[s] + move[s]
        (p, r), (q, k) = stalks(body, legs(knee)); d = p[:, :, None] - q[:, None]; long = np.linalg.norm(d, axis=-1); R_ = r[:, None] + k[None] + GIVE + room; pen = R_ - long; deep = pen.reshape(T, -1).max(1); worst.append(float(max(deep.max() - room, 0))); on = deep > 0
        if turn_ == rounds or not on.any(): break
        w = np.maximum(pen, 0) ** 2; c = (w[..., None] * d).sum((1, 2)) / np.maximum(w.sum((1, 2)), 1e-12)[:, None] * [1, 0, 1]; way = unit(c + 1e-9 * ahead)
        for x, y in spans(binary_closing(np.pad(on, 8), iterations=4)[8:-8], 1):
            i = np.flatnonzero(on[x:y]) + x; m = c[i[-1]] - c[i[0]]; u = way[i]
            if len(i) > 1 and u[0] @ u[-1] < .1 or np.linalg.norm(c[i], axis=1).min() < .012:
                # One goes past the other: round it on the side it is on, even if only by a little.
                n = unit(np.cross(m, Y)) if np.linalg.norm(m) > .02 else unit(ahead[i].mean(0) * [1, 0, 1]); side = (c[i] @ n).sum(); way[x:y] = n * (1 if side >= 0 else -1)
        a = np.einsum('tnmi,ti->tnm', d, way); far = np.where(pen > 0, -a + np.sqrt(np.maximum(a * a + R_ ** 2 - long ** 2, 0)), 0); w = far ** 2; tot = np.maximum(w.sum((1, 2)), 1e-12); both = free[0] + free[1]
        for s, (mine, sign) in enumerate(((far, 1), (np.swapaxes(far, 1, 2), -1))):
            v = np.swapaxes(w, 1, 2) if s else w; share = (free[s] / both)[:, None] * way * sign; z = np.maximum(foot, .3)[None, :, None]
            push = share * ((v * mine * foot[None, :, None] / z).sum((1, 2)) / tot)[:, None]; bowed = share * ((v * mine * bow[None, :, None]).sum((1, 2)) / tot)[:, None]
            knee[s] = soft(knee[s] + bowed * 3.0, 2.0); n = np.linalg.norm(knee[s], axis=1); knee[s] *= np.minimum(1, .5 / np.maximum(n, 1e-6))[:, None]
            air[s] += .7 * push
            for i, (x, y) in enumerate(stands[s]):
                m = np.linalg.norm(push[x:y], axis=1); hold[s][i] += .7 * push[x + int(m.argmax())]; hold[s][i] *= min(1, .1 / max(np.linalg.norm(hold[s][i]), 1e-6))
            # From one place it stands on to the next, and round whatever is in between.
            base = np.zeros((T, 3)); mask = np.zeros(T, bool)
            if len(stands[s]):
                at_, v_ = [], []
                for (x, y), h in zip(stands[s], hold[s]): at_ += [x, y - 1]; v_ += [h, h]; mask[x:y] = True
                v_ = np.array(v_); base = np.stack([np.interp(np.arange(T), at_, v_[:, i]) for i in range(3)], 1); base = np.where(mask[:, None], base, soft(base, 2.0))
            air[s][mask] = 0
            if turn_ < rounds - 6: air[s] = soft(air[s], 1.6); air[s][mask] = 0
            n = np.linalg.norm(air[s], axis=1); air[s] *= np.minimum(1, .16 / np.maximum(n, 1e-6))[:, None]; more = air[s] - 0; move[s] = base + soft(more, 1.0) * (~mask)[:, None]
    return move, knee

def carry(body, o, trunk=False):
    """Where the bones are, from how they are turned."""
    j, g, at = body.joint, o.g, o.at; at[:, HIPS] = o.root
    hang = lambda p, c: at[:, p] + turn(g[:, p], j[c] - j[p])
    at[:, SPINE] = hang(HIPS, SPINE); at[:, CHEST] = hang(SPINE, CHEST); at[:, NECK] = hang(CHEST, NECK); at[:, HEAD] = hang(NECK, HEAD)
    for s in range(2):
        at[:, THIGH + s] = hang(HIPS, THIGH + s); at[:, SHIN + s] = hang(THIGH + s, SHIN + s); at[:, FOOT + s] = hang(SHIN + s, FOOT + s); at[:, TOE + s] = hang(FOOT + s, TOE + s)
        g[:, EYE + s] = g[:, HEAD]; at[:, EYE + s] = hang(HEAD, EYE + s)
        if not trunk:
            at[:, CLAV + s] = hang(CHEST, CLAV + s); at[:, ARM + s] = hang(CLAV + s, ARM + s); at[:, FORE + s] = hang(ARM + s, FORE + s); at[:, HAND + s] = hang(FORE + s, HAND + s)

def shoulder(body, o, s, u):
    """The collar bone goes along with an arm that goes up or ahead; where that puts the shoulder."""
    j, k = body.joint, SIGN[s]; way = turn(np.swapaxes(o.g[:, CHEST], 1, 2), u)
    up = np.radians(26) * smooth((way[:, 1] + .15) / 1.15); ahead = np.radians(14) * smooth(way[:, 2]) - np.radians(8) * smooth(-way[:, 2]) + np.radians(16) * sat(-way[:, 0] * k)
    o.g[:, CLAV + s] = o.g[:, CHEST] @ rz(soft(up, 2) * k) @ ry(-soft(ahead, 2) * k)
    o.at[:, CLAV + s] = o.at[:, CHEST] + turn(o.g[:, CHEST], j[CLAV + s] - j[CHEST])
    return o.at[:, CLAV + s] + turn(o.g[:, CLAV + s], j[ARM + s] - j[CLAV + s])

def arms(body, o, clear):
    pair = []
    for s in range(2):
        u, f, back = o.arms[s]; S = shoulder(body, o, s, u); o.detour = None; own = (body, o, s, S, u, f, back)
        if not clear: pair.append(freed(*own, None, 0)); continue
        # Once as the skin has it and once the one way round; at each moment what gets it out farther.
        ways = detour(*own, .025); plain = freed(*own, None, 64)
        if not ways.any(): pair.append(plain); continue
        a = sunk(body, o, s); freed(*own, ways, 64); b = sunk(body, o, s)
        keep = np.zeros_like(ways)
        for x, y in spans((ways ** 2).sum(1) > 0, 1):
            p, q = max(x - 5, 0), y + 5
            if b[p:q].max() + .3 * b[p:q].mean() < a[p:q].max() + .3 * a[p:q].mean() - .002: keep[x:y] = ways[x:y]
        pair.append(freed(*own, keep if keep.any() else None, 72))
    if clear:
        apart(body, o, pair)
        for s in range(2): even_out(body, o, s)

def even_out(body, o, s, most=1.9):
    """Where getting out of the way made an arm jump, it takes a few moments more for it."""
    j = body.joint; bones = (ARM + s, FORE + s, HAND + s); q = [R.from_matrix(o.g[:, b]).as_quat() for b in bones]
    for a in q:
        for t in range(1, len(a)):
            if a[t] @ a[t - 1] < 0: a[t] = -a[t]
    for r in range(14):
        g = [R.from_quat(a).as_matrix() for a in q]; e = o.at[:, ARM + s] + turn(g[0], j[FORE + s] - j[ARM + s]); w = e + turn(g[1], j[HAND + s] - j[FORE + s]); h = w + turn(g[2], j[FINGER + s * 15 + 6] - j[HAND + s])
        x = np.zeros(len(e)); x[1:-1] = np.max([np.linalg.norm(np.diff(p, 2, axis=0), axis=1) * 60 for p in (e, w, h * .7 + w * .3)], 0)
        if x.max() < most: break
        much = np.clip(gaussian_filter1d(np.where(x > most, 1.0, 0), 2.6) * 6, 0, 1)[:, None]
        for a in q: a[:] = unit(a * (1 - much) + gaussian_filter1d(a, 1.5, axis=0, mode='nearest') * much)
    for b, m in zip(bones, g): o.g[:, b] = m
    o.at[:, FORE + s], o.at[:, HAND + s] = e, w

def sunk(body, o, s):
    """How deep an arm is in the head, moment by moment."""
    j = body.joint; g, field = body.groups[0]; out = np.zeros(len(o.at))
    for part, bone in ((1, FORE + s), (2, HAND + s)):
        q = body.touch[s][part]; p = o.at[:, bone][:, None] + np.einsum('tij,nj->tni', o.g[:, bone], q - j[bone])
        d, _ = field(np.einsum('tji,tnj->tni', o.g[:, g], p - o.at[:, g][:, None]) + j[g]); out = np.maximum(out, -d.min(1))
    return out

class Arm:
    """An arm on its way out of whatever it is in: how far its elbow and its wrist have been moved."""
    def __init__(self, body, o, s, S, u, f, back, ways=None):
        l, m = body.arm; self.body, self.o, self.s, self.S, self.back, self.ways = body, o, s, S, back, ways; self.E, self.W = S + u * l, S + u * l + f * m; self.oe, self.ow = np.zeros_like(S), np.zeros_like(S); self.cur = None
    def place(self, anew):
        body, o, s, S = self.body, self.o, self.s, self.S; l, m = body.arm; T = len(S)
        e = S + unit(self.E + self.oe - S) * l
        w = self.W + self.ow; d = w - S; far = np.linalg.norm(d, axis=1); most = (l + m) * .997; w = S + d * np.minimum(1, most / np.maximum(far, 1e-6))[:, None]
        e, w = bend(S, w, body.arm, e - S); cur = self.cur
        if anew or cur is None: u, f = unit(e - S), unit(w - e); lay(body, o, s, S, u, f, rolls(u, f, self.back))
        else:
            # Between two looks at the turns only the places change.
            for b, a0, p0, p1 in ((ARM + s, S, cur[0] - S, e - S), (FORE + s, e, cur[1] - cur[0], w - e), (HAND + s, w, cur[1] - cur[0], w - e)):
                x, y = unit(p0), unit(p1); v = np.cross(x, y); c = 1 + dot(x, y); K = np.zeros((T, 3, 3)); K[:, 0, 1], K[:, 0, 2], K[:, 1, 0], K[:, 1, 2], K[:, 2, 0], K[:, 2, 1] = -v[:, 2], v[:, 1], v[:, 2], -v[:, 0], -v[:, 1], v[:, 0]
                o.g[:, b] = (np.eye(3) + K + K @ K / np.maximum(c, .05)[:, None, None]) @ o.g[:, b]; o.at[:, b] = a0
        self.cur = (e, w)
    def push(self):
        self.o.detour = self.ways; return push(self.body, self.o, self.s, self.S, *self.cur, .009)
    def ease(self, sig): self.oe, self.ow = soft(self.oe, sig), soft(self.ow, sig)

def freed(body, o, s, S, u, f, back, ways, rounds):
    """Lays an arm out of whatever it is in, on `ways` round the head where there are any."""
    arm = Arm(body, o, s, S, u, f, back, ways); worst = []
    for r in range(rounds + 1):
        arm.place(r % 6 == 0 or r == rounds)
        if r == rounds: break
        pe, pw, deep = arm.push(); worst.append(deep.max()); arm.oe += .8 * pe; arm.ow += .8 * pw
        if r % 2 == 0 and r < rounds - 14: arm.ease(max(1.6, 7.0 * (1 - r / 30)))
        elif r % 2 == 0 and r < rounds - 2: arm.ease(.8)
    arm.worst = worst; return arm

def balls(body, o, s):
    """Where an arm is and how thick, in balls: (T, n, 3), (n,), and what of a push the elbow and the wrist take."""
    own = body.girth()[s]; S, E, W = o.at[:, ARM + s], o.at[:, FORE + s], o.at[:, HAND + s]; tip = W + turn(o.g[:, HAND + s], body.hand[s][0]) * .16; line = (S, E, W, tip)
    p = np.stack([line[k] + (line[k + 1] - line[k]) * t for k, t, _ in own], 1); r = np.array([x[2] for x in own]); e = np.array([[0, .5 * t, 0][k] if k == 0 else (1 - t if k == 1 else 0) for k, t, _ in own]); w = np.array([0 if k == 0 else t if k == 1 else 1.0 for k, t, _ in own]); return p, r, e, w

def crossed(body, o, room, memo=None):
    """What moves two arms out of each other, on one side of each other for as long as they touch, and less of it for the
    one that has the body behind it: for each arm what its elbow and its wrist take; and how deep they are."""
    p, r, pe, pw = balls(body, o, 0); q, k, qe, qw = balls(body, o, 1); T = len(p); d = p[:, :, None] - q[:, None]; long = np.linalg.norm(d, axis=-1); R_ = r[:, None] + k[None] + room; pen = R_ - long; pen[:, :3, :3] = -1
    deep = pen.reshape(T, -1).max(1); on = deep > 0; out = [np.zeros((T, 3)) for _ in range(4)]
    if not on.any(): return out, np.maximum(deep, 0)
    w = np.maximum(pen, 0); w = w * w; tot = np.maximum(w.sum((1, 2)), 1e-12); own = (w[..., None] * d).sum((1, 2)) / tot[:, None]; way = unit(own); C = o.g[:, CHEST]
    # Where on each of them it is, and which way the body is not from there.
    free = []
    for x, m in ((p, w.sum(2)), (q, w.sum(1))):
        c = (m[..., None] * x).sum(1) / tot[:, None] - o.at[:, CHEST]; c -= C[..., 1] * dot(c, C[..., 1])[:, None]; free.append(unit(c))
    reach = lambda x, y, n: np.where(pen[x:y] > 0, -(a := np.einsum('tnmi,ti->tnm', d[x:y], n)) + np.sqrt(np.maximum(a * a + R_ ** 2 - long[x:y] ** 2, 0)), 0)
    if memo is None: memo = {}
    if not memo: memo.update(way=np.zeros((T, 3)), on=np.zeros(T, bool))
    fl, fr = [unit(o.at[:, HAND + s] - o.at[:, FORE + s]) for s in range(2)]
    for x, y in spans(binary_closing(np.pad(on, 6), iterations=2)[6:-6], 1):
        if memo['on'][x:y].any():
            i = np.flatnonzero(memo['on']); j_ = i[np.abs(np.arange(x, y)[:, None] - i[None]).argmin(1)]; way[x:y] = memo['way'][j_]; continue
        i = x + np.flatnonzero(on[x:y]); side = way[i]; a, b = side[0], side[-1]
        if min(np.min(dot(side[1:], side[:-1])) if len(i) > 1 else 1, a @ b) > .2: continue
        # Through each other or turned about: they pass on the side that takes the least, square to both or one before, above or beside the other.
        c = np.cross(fl[x:y], fr[x:y]); much = np.linalg.norm(c, axis=1)
        for t in range(1, y - x):
            if c[t] @ c[t - 1] < 0: c[t] = -c[t]
        few = [C[x:y, :, 2], C[x:y, :, 1], C[x:y, :, 0]] + ([unit(soft(c, 2.0))] if much.mean() > .35 else []); best = None
        for n in few:
            for sign in (1, -1):
                v = n * sign; far = reach(x, y, v).max((1, 2)); into = np.maximum(-dot(v, free[0][x:y]), 0) + np.maximum(dot(v, free[1][x:y]), 0)
                cost = far.max() + .4 * far.mean() + .035 * into[on[x:y]].mean() + .02 * (2 - v[i[0] - x] @ a - v[i[-1] - x] @ b)
                if best is None or cost < best[0]: best = (cost, v)
        way[x:y] = best[1]; memo['way'][x:y] = best[1]; memo['on'][x:y] = True
    far = reach(0, T, way); w = far * far; tot = np.maximum(w.sum((1, 2)), 1e-12); l = np.maximum(.5 + .5 * dot(way, free[0]), .08); m = np.maximum(.5 - .5 * dot(way, free[1]), .08); l = l / (l + m)
    pf, qf = np.where(np.arange(len(r)) < 3, 0, 1.0), np.where(np.arange(len(k)) < 3, 0, 1.0); a = np.where(qf[None, None] > 0, l[:, None, None], 1.0) * pf[None, :, None]; b = np.where(pf[None, :, None] > 0, 1 - l[:, None, None], 1.0) * qf[None, None]
    for n, (part, x, z_) in enumerate(((a, pe[:, None], pw[:, None]), (-b, qe[None], qw[None]))):
        z = np.maximum(x * x + z_ * z_, .25); out[2 * n] = way * ((w * far * part * x / z).sum((1, 2)) / tot)[:, None]; out[2 * n + 1] = way * ((w * far * part * z_ / z).sum((1, 2)) / tot)[:, None]
    return out, np.maximum(deep, 0)

def apart(body, o, pair, rounds=44, room=.002):
    """Both arms at once: out of each other, and of everything else as before."""
    worst, memo = [], {}
    for r in range(rounds + 1):
        for arm in pair: arm.place(r % 6 == 0 or r == rounds)
        if r == rounds: break
        both, deep = crossed(body, o, room, memo); worst.append(deep.max())
        if r == 0 and deep.max() < .004: break
        for n, arm in enumerate(pair):
            pe, pw, _ = arm.push(); arm.oe += .8 * pe + .7 * both[2 * n]; arm.ow += .8 * pw + .7 * both[2 * n + 1]
            if r % 2 == 0 and r < rounds - 12: arm.ease(max(1.5, 5.0 * (1 - r / 20)))
            elif r % 2 == 0 and r < rounds - 2: arm.ease(.8)
    o.crossed = worst

def lay(body, o, s, S, u, f, h):
    """The bones of an arm that goes along `u` and then `f` and bends about `h`; the hand drags behind."""
    j = body.joint; along, palm = body.hand[s]; h0 = np.cross(unit(j[FORE + s] - j[ARM + s]), Z)
    o.g[:, ARM + s] = between(frame(j[FORE + s] - j[ARM + s], h0), frame(u, h)); fore = between(frame(j[HAND + s] - j[FORE + s], h0), frame(f, h)); o.g[:, FORE + s] = fore
    o.at[:, ARM + s] = S; o.at[:, FORE + s] = S + u * body.arm[0]; o.at[:, HAND + s] = o.at[:, FORE + s] + f * body.arm[1]
    # A hand is a weight on a spring at the end of the arm.
    lag = np.zeros_like(f); x, v = f[0].copy(), np.zeros(3); dt = 1 / 60; w = 2 * np.pi * 5.2; z = .62
    for t in range(len(f)):
        for _ in range(3):
            v += ((f[t] - x) * w * w - 2 * z * w * v) * dt / 3; x = x + v * dt / 3
        x = unit(x); lag[t] = x
    lag = np.concatenate([lag[2:], lag[-1:], lag[-1:]])          # a hand is not that late
    d = lag - f * dot(lag, f)[:, None]; n = np.linalg.norm(d, axis=1); most = .62; d = d * (most * np.tanh(n / most) / np.maximum(n, 1e-6))[:, None]
    way = unit(f + d); v = np.cross(f, way); K = np.zeros((len(f), 3, 3)); K[:, 0, 1], K[:, 0, 2], K[:, 1, 0], K[:, 1, 2], K[:, 2, 0], K[:, 2, 1] = -v[:, 2], v[:, 1], v[:, 2], -v[:, 0], -v[:, 1], v[:, 0]
    bent = np.eye(3) + K + K @ K / (1 + dot(f, way))[:, None, None]
    # The palm: easy, a little toward the floor.
    o.g[:, HAND + s] = bent @ fore @ R.from_rotvec(along * SIGN[s] * -np.radians(getattr(o, 'palm', 22.0))).as_matrix()

ROUND = .14
WAYS = [unit(np.array(v, float)) for v in ((0, 0, 1), (0, 1, 0), (1, 0, 0), (0, 1, 1), (1, 0, 1), (1, 1, 0), (1, 1, 1), (0, 1, -.6), (1, .6, -.6))]

def leave(deep, c):
    """How far it is out of a ball for what is `deep` in it, on a way that has `c` in common with the shortest one."""
    r = np.maximum(ROUND - deep, 0); return np.where(deep > 0, -r * c + np.sqrt(np.maximum(ROUND ** 2 - r * r * (1 - c * c), 0)), 0)

def detour(body, o, s, S, u, f, back, room):
    """Where an arm goes right through the head: one way round it all the while, as the head has it. The shortest way out
    is to the back a moment after it was to the front, and nothing moves for that."""
    from scipy.ndimage import binary_closing, binary_dilation
    freed(body, o, s, S, u, f, back, None, 0)
    j = body.joint; g, field = body.groups[0]; T = len(o.at); d, n = [], []
    for part, bone in ((1, FORE + s), (2, HAND + s)):
        q = body.touch[s][part]; p = o.at[:, bone][:, None] + np.einsum('tij,nj->tni', o.g[:, bone], q - j[bone])
        a, b = field(np.einsum('tji,tnj->tni', o.g[:, g], p - o.at[:, g][:, None]) + j[g]); d.append(a - room); n.append(b)
    deep, n = np.maximum(-np.concatenate(d, 1), 0), np.concatenate(n, 1); on = deep.max(1) > .003; w = deep ** 2
    m = (w[..., None] * n).sum(1) / np.maximum(w.sum(1), 1e-12)[:, None]; sure = np.linalg.norm(m, axis=1); m = m / np.maximum(sure, 1e-6)[:, None]
    # Only while it crosses: where it is in from both sides, or where the way out turns round.
    bad = on & (sure < .5)
    for k in range(1, 7):
        flips = on[k:] & on[:-k] & (dot(m[k:], m[:-k]) < .1)
        for i in np.flatnonzero(flips): bad[i:i + k + 1] = True
    bad = np.pad(bad, 8); bad = binary_dilation(binary_closing(bad, iterations=4), iterations=2)[8:-8]; out = np.zeros((T, 3))
    for x, y in spans(bad, 1):
        near = [m[k] for k in (x - 1, y) if 0 <= k < T and on[k]]; best = None
        for v in WAYS:
            v = v * [SIGN[s], 1, 1]; far = leave(deep[x:y], n[x:y] @ v).max(1); cost = far.max() + .3 * far.mean() + (.03 if v[2] < 0 else 0) - .025 * sum(v @ q for q in near)
            if best is None or cost < best[0]: best = (cost, v)
        out[x:y] = best[1]
    return out

def push(body, o, s, S, E, W, room, whole=False):
    """What moves the elbow and the wrist of an arm out of what it is in, and how deep it is."""
    j = body.joint; T = len(E); pe, pw, deep = np.zeros((T, 3)), np.zeros((T, 3)), np.zeros(T); total = np.zeros(T)
    for part, bone in enumerate((ARM + s, FORE + s, HAND + s)):
        q = body.touch[s][part]; p = o.at[:, bone][:, None] + np.einsum('tij,nj->tni', o.g[:, bone], q - j[bone])
        if part == 0: way = unit(j[FORE + s] - j[ARM + s]); t = sat((q - j[ARM + s]) @ way / body.arm[0])
        elif part == 1: way = unit(j[HAND + s] - j[FORE + s]); t = sat((q - j[FORE + s]) @ way / body.arm[1])
        else: t = np.full(len(q), 1.15)
        for i, (g, field) in enumerate(body.groups):
            if g == CHEST and part == 0: continue
            own = np.einsum('tji,tnj->tni', o.g[:, g], p - o.at[:, g][:, None]) + j[g]
            # A hand on a hip lies on it; what is near the hair keeps well off, for that moves.
            d, n = field(own); d = d - (room + {HIPS: -.004, CHEST: .004, HEAD: .016}[g])
            in_ = np.maximum(-d, 0); m = in_.max(1); deep = np.maximum(deep, m)
            if not (in_ > 0).any(): continue
            w = in_ ** 2
            if g == HEAD and part and o.detour is not None:
                v = o.detour; on = (v * v).sum(1) > 0; in_ = np.where(on[:, None], leave(in_, np.einsum('tni,ti->tn', n, v)), in_); n = np.where(on[:, None, None], v[:, None], n)
            n = np.einsum('tij,tnj->tni', o.g[:, g], n); total += w.sum(1)
            if part == 0: pe += np.einsum('tn,tni->ti', w * in_ / np.maximum(t, .5), n)
            else:
                a, b = 1 - np.minimum(t, 1), t; z = a * a + b * b
                pe += np.einsum('tn,tni->ti', w * in_ * a / z, n); pw += np.einsum('tn,tni->ti', w * in_ * b / z, n)
        # Thighs are round.
        for q_ in range(2):
            a, b = o.at[:, THIGH + q_], o.at[:, SHIN + q_]; ab = b - a; r = .088 if body.name == 'miku' else .07
            x = sat(np.einsum('tni,ti->tn', p - a[:, None], ab) / dot(ab, ab)[:, None]); c = p - (a[:, None] + x[..., None] * ab[:, None]); dd = np.linalg.norm(c, axis=-1); in_ = np.maximum(r + room - dd, 0)
            if not (in_ > 0).any() or part == 0: continue
            deep = np.maximum(deep, in_.max(1)); w = in_ ** 2; total += w.sum(1); a_, b_ = 1 - np.minimum(t, 1), t; z = a_ * a_ + b_ * b_
            pe += np.einsum('tn,tni->ti', w * in_ * a_ / z, unit(c)); pw += np.einsum('tn,tni->ti', w * in_ * b_ / z, unit(c))
    # The other arm: two hands in one place is one too many.
    k = np.maximum(total, 1e-12)[:, None]; return pe / k, pw / k, deep

def inside(body, o, every=2):
    """For each corner of the arms: how deep it is in the head, its hair, the chest or the waist, at worst per moment."""
    j = body.joint; out = {}
    for s in range(2):
        for part, bone in (('upper', ARM + s), ('fore', FORE + s), ('hand', HAND + s)):
            q = body.touch[s][['upper', 'fore', 'hand'].index(part)]; p = o.at[::every, bone][:, None] + np.einsum('tij,nj->tni', o.g[::every, bone], q - j[bone])
            for g, field in body.groups:
                if g == CHEST and part == 'upper': continue
                own = np.einsum('tji,tnj->tni', o.g[::every, g], p - o.at[::every, g][:, None]) + j[g]; d, _ = field(own)
                out[(s, part, g)] = np.maximum(-d.min(1), 0)
    return out
