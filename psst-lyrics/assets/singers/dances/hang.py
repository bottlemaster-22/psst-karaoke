"""What hangs on a figure while it dances: hair, skirt, tie, straps. Chains of points that keep their length, fall,
are held back by the air and pushed aside by whatever they meet; stiff where they are tied, free at their end.
All dances of a figure are gone through at once."""
import numpy as np
from fit import *

RATE = 60
class Solid:
    """Something rigid that goes with a bone, quick to ask: how far, and which way out."""
    def __init__(self, bone, field, rest):
        f = field; self.bone = bone; self.lo = f.lo; self.cell = f.cell; self.rest = rest; self.n = np.array(f.d.shape)
        self.d = f.d.ravel(); self.g = unit(np.moveaxis(f.g, 0, -1).reshape(-1, 3)).astype(np.float32); self.s = np.array([self.n[1] * self.n[2], self.n[2], 1])
    def __call__(self, p):
        """`p` (M,3) as at rest; only for those that are inside the box."""
        q = (p - self.lo) / self.cell; i = np.floor(q).astype(int); f = q - i; b = i @ self.s; sx, sy, sz = self.s
        d = self.d; x, y, z = f.T
        c = lambda o: d[b + o]
        e = (c(0) * (1 - z) + c(sz) * z) * (1 - y) + (c(sy) * (1 - z) + c(sy + sz) * z) * y
        g = (c(sx) * (1 - z) + c(sx + sz) * z) * (1 - y) + (c(sx + sy) * (1 - z) + c(sx + sy + sz) * z) * y
        return e * (1 - x) + g * x, self.g[np.round(q).astype(int).clip(0, self.n - 1) @ self.s]
    def near(self, p):
        q = (p - self.lo) / self.cell; return ((q >= 1) & (q < self.n - 2)).all(-1)

def solids(body):
    """What of a figure what hangs on it can meet."""
    out = {}; j = body.joint; f = body.field
    out['head'] = Solid(HEAD, f([HEAD, EYE, EYE + 1], [HEAD], into=[CHEST], reach=.03), j[HEAD]); out['chest'] = Solid(CHEST, body.groups[1][1], j[CHEST])
    out['waist'] = Solid(HIPS, f([HIPS, SPINE], [HIPS], reach=.09, into=[CHEST]), j[HIPS]); out['skirt'] = Solid(HIPS, body.groups[2][1], j[HIPS])
    for s in range(2):
        out[f'upper{s}'] = Solid(ARM + s, f([ARM + s, ROLL + s], [ARM + s], cell=.006, pad=.1), j[ARM + s]); out[f'fore{s}'] = Solid(FORE + s, f([FORE + s, TWIST + s], [FORE + s], cell=.006, pad=.1), j[FORE + s])
        out[f'hand{s}'] = Solid(HAND + s, f([HAND + s] + list(range(FINGER + 15 * s, FINGER + 15 * s + 15)), [HAND + s], cell=.006, pad=.1), j[HAND + s])
        out[f'thigh{s}'] = Solid(THIGH + s, f([THIGH + s], [THIGH + s], cell=.007, pad=.1, reach=.04, into=[HIPS]), j[THIGH + s])
        out[f'boot{s}'] = Solid(FOOT + s, f([FOOT + s, TOE + s], [FOOT + s], cell=.008, pad=.1), j[FOOT + s])
    return out

class Moves:
    """The dances of one figure side by side, and where every bone is at any moment of all of them."""
    LEAD = 2.0
    def __init__(self, fits):
        self.fits = fits; self.T = [len(o.at) for o in fits]; n = max(self.T); lead = int(self.LEAD * RATE)
        at, q = [], []
        for o in fits:
            # Comes into it as if it had been danced the other way about before.
            i = np.concatenate([np.arange(lead, 0, -1) % len(o.at), np.arange(len(o.at)), np.full(n - len(o.at) + 4, len(o.at) - 1)])
            at.append(o.at[i]); q.append(R.from_matrix(o.g[i].reshape(-1, 3, 3)).as_quat().reshape(len(i), -1, 4))
        self.at = np.stack(at, 1); q = np.stack(q, 1)
        flip = np.cumprod(np.where((q[1:] * q[:-1]).sum(-1, keepdims=True) < 0, -1.0, 1.0), axis=0); q[1:] *= flip
        self.q = q; self.lead = lead; self.n = len(self.at)
    def when(self, t, bones):
        """Places and turns at `t` pictures: (N, bones, 3) and matrices."""
        i = int(np.floor(t)); f = t - i; a = np.clip([i - 1, i, i + 1, i + 2], 0, self.n - 1)
        w = np.array([-.5 * f + f * f - .5 * f ** 3, 1 - 2.5 * f * f + 1.5 * f ** 3, .5 * f + 2 * f * f - 1.5 * f ** 3, -.5 * f * f + .5 * f ** 3])
        p = np.tensordot(w, self.at[a][:, :, bones], 1); q = unit(np.tensordot(w, self.q[a][:, :, bones], 1)); return p, matrix(q)

def matrix(q):
    x, y, z, w = np.moveaxis(q, -1, 0); m = np.empty(q.shape[:-1] + (3, 3))
    m[..., 0, 0] = 1 - 2 * (y * y + z * z); m[..., 0, 1] = 2 * (x * y - z * w); m[..., 0, 2] = 2 * (x * z + y * w)
    m[..., 1, 0] = 2 * (x * y + z * w); m[..., 1, 1] = 1 - 2 * (x * x + z * z); m[..., 1, 2] = 2 * (y * z - x * w)
    m[..., 2, 0] = 2 * (x * z - y * w); m[..., 2, 1] = 2 * (y * z + x * w); m[..., 2, 2] = 1 - 2 * (x * x + y * y); return m

def swing(a, b):
    """The shortest turn from one direction to another, as matrices."""
    v = np.cross(a, b); c = np.maximum(1 + dot(a, b), .02); K = np.zeros(v.shape + (3,))
    K[..., 0, 1], K[..., 0, 2], K[..., 1, 0], K[..., 1, 2], K[..., 2, 0], K[..., 2, 1] = -v[..., 2], v[..., 1], v[..., 2], -v[..., 0], -v[..., 1], v[..., 0]
    return np.eye(3) + K + K @ K / c[..., None, None]

class Set:
    """Chains of the same make. `rest` (C, n+1, 3) where their points are at rest; `bone` what they are tied to."""
    def __init__(self, body, chains, bone, **k):
        self.chains = chains; self.bone = bone; self.rest = np.array([[*body.joint[c['first']:c['first'] + c['count']], c['tip']] for c in chains]) if not isinstance(chains[0], list) else np.array([[*[body.joint[b] for c in g for b in range(c['first'], c['first'] + c['count'])], g[-1]['tip']] for g in chains])
        self.joint = body.joint[bone]; self.link = np.diff(self.rest, axis=1); self.long = np.linalg.norm(self.link, axis=2); self.C, self.n = self.long.shape
        n = self.n; u = np.arange(1, n + 1) / n; self.u = u
        self.g, self.drag, self.hold, self.thick, self.meets = k['g'], k['drag'], k['hold'](u), k['thick'](u), k['meets']
        self.ties = k.get('ties', []); self.tie = k.get('tie', lambda u: 0 * u)(u); self.visc = k.get('visc', .02); self.wind = k.get('wind', 0.0); self.most = k.get('most'); self.legs = k.get('legs', False); self.pull = k.get('pull', 1.0); self.calm = k.get('calm', 0.0); self.fast = k.get('fast', .35); self.near = k.get('near', .008); self.lid = k.get('lid'); self.part = k.get('part', 0.0); self.slip = k.get('slip', 0.0); self.behind = k.get('behind', 0.0); self.even = k.get('even', False); self.keep = k.get('keep', 0.0); self.firm = k.get('firm', 1.0); self.wall = k.get('wall'); self.swift = k.get('swift', 12.0); self.flat = k.get('flat', []); self.lie = k.get('lie', lambda u: 0 * u)(u); b = k.get('bend', lambda i: 60.0); self.bend = np.radians([b(i) for i in range(n)])

def run(body, moves, s, things, steps=4, sweeps=2, seed=1, held=None):
    """Lets it hang through all the dances; (pictures, N, C, n+1, 3)."""
    N = len(moves.fits); C, n = s.C, s.n; h = 1 / RATE / steps; m = body.name == 'miku'
    names = [k for k in things if k in s.meets]; bones = np.array([s.bone if held is None else HIPS, HEAD if s.bone == HEAD else HIPS if held is not None else s.bone] + [things[k].bone for k in names] + [THIGH, SHIN, FOOT, THIGH + 1, SHIN + 1, FOOT + 1])
    r0 = s.rest - s.joint; link = s.link; long = s.long
    # What shape its maker gave it is what it comes to rest in: gravity is met by what its make holds.
    way = -unit(link); below = (n - np.arange(n)) * s.g; T0 = below[None, :, None] * way; nxt = np.concatenate([T0[:, 1:], np.zeros((C, 1, 3))], 1); own = (np.array([0, s.g, 0]) - T0 + nxt) * s.pull
    x = v = None; out = np.empty((moves.n, N, C, n + 1, 3), np.float32); rng = np.random.default_rng(seed); ph = rng.uniform(0, 6.28, (N, C, 6))
    head_yaw = np.zeros(N); k_hold = (s.hold * h) ** 2; k_hold = k_hold / (1 + k_hold)
    tie_a = [a for a, b in s.ties]; tie_b = [b for a, b in s.ties]; tie0 = np.linalg.norm(s.rest[tie_a] - s.rest[tie_b], axis=2)[:, 1:] if s.ties else None
    # What lies on something as it was made may go on lying on it.
    thick = {}
    for k in names:
        room = np.full((C, n), 1.0); near = things[k].near(s.rest[:, 1:])
        if near.any(): room[near] = things[k](s.rest[:, 1:][near])[0]
        own_ = np.minimum(s.thick, room - .001) if k in ('head', 'chest', 'waist', 'skirt') else np.broadcast_to(s.thick, (C, n)); thick[k] = np.broadcast_to(own_, (N, C, n))
    legs = [np.array([.1, .096, .092, .055]), np.array([.072, .07, .055, .05])][0 if m else 1]
    for f in range(moves.n):
        for k in range(steps):
            t = f - 1 + (k + 1) / steps
            p, q = moves.when(max(t, 0), bones); P, Q = (p[:, 0], q[:, 0]) if held is None else held(max(t, 0))
            if held is None: roots = P[:, None] + np.einsum('nij,cj->nci', Q, r0[:, 0])
            else: roots = P; 
            if x is None:
                QQ = Q[:, None] if held is None else Q
                x = np.empty((N, C, n + 1, 3)); x[..., 0, :] = roots; x[..., 1:, :] = roots[:, :, None] + np.einsum('ncij,ckj->ncki', np.broadcast_to(QQ, (N, C, 3, 3)), np.cumsum(link, 1)); v = np.zeros((N, C, n, 3))
                z = q[:, 1] @ Z; head_yaw = np.arctan2(z[:, 0], z[:, 2])
            z = q[:, 1] @ Z; y = np.arctan2(z[:, 0], z[:, 2]); head_yaw += ((y - head_yaw + np.pi) % (2 * np.pi) - np.pi) * min(1, h * 7); c_, s_ = np.cos(head_yaw), np.sin(head_yaw)
            tt = (f + k / steps) / RATE
            turnY = np.zeros((N, 3, 3)); turnY[:, 0, 0] = c_; turnY[:, 0, 2] = s_; turnY[:, 1, 1] = 1; turnY[:, 2, 0] = -s_; turnY[:, 2, 2] = c_
            a = np.einsum('nij,ckj->ncki', turnY, own); a[..., 1] -= s.g
            wind = np.zeros((N, C, 1, 3))
            if s.wind:
                g_ = .6 * np.sin(1.1 * tt + ph[..., 0]) + .4 * np.sin(2.3 * tt + ph[..., 1]); d_ = .6 * np.sin(.9 * tt + ph[..., 2]) + .4 * np.sin(1.9 * tt + ph[..., 3])
                wind[..., 0, :] = np.einsum('nij,ncj->nci', turnY, np.stack([.55 * g_, .12 * d_, -.35 + .35 * d_], -1)) * s.wind
            speed = np.linalg.norm(wind - v, axis=-1, keepdims=True); a = a + (wind - v) * (s.drag + s.fast * speed)
            if s.lid is not None:
                # Long hair is heavy: it swings out, and does not take off.
                up_ = np.maximum(x[..., 1:, 1] - (roots[..., None, 1] - s.lid), 0); a[..., 1] -= 45 * up_ / (1 + up_ * 1.5) + 6 * np.maximum(v[..., 1], 0) * np.minimum(up_ * 6, 1)
            if s.part:
                # And it falls to its own side of her face.
                hp, hq = p[:, 1], q[:, 1]; o_ = np.einsum('nji,nckj->ncki', hq, x[..., 1:, :] - hp[:, None, None]); side_ = np.sign(s.rest[:, 0, 0])[None, :, None]
                ahead = sat((o_[..., 2] - .02) / .1) * sat((o_[..., 1] + .55) / .2) * sat((.2 - side_ * o_[..., 0]) / .12); a += np.einsum('nij,j->ni', hq, X)[:, None, None] * (side_ * ahead * s.part)[..., None]
            if s.behind:
                # And behind her shoulders, so that her arms are seen before it.
                bp = p[:, 1]; bz = turnY[:, :, 2]; z_ = np.einsum('nckj,nj->nck', x[..., 1:, :] - bp[:, None, None], bz); a -= bz[:, None, None] * (s.behind * sat((z_ + .16) / .2))[..., None]
            old = x[..., 1:, :].copy(); v = v + a * h; new = np.empty_like(x); new[..., 0, :] = roots; new[..., 1:, :] = old + v * h
            # Each link likes to go on from the one before as it was made to.
            Fs = [] if s.flat else None
            F = np.broadcast_to(Q[:, None] if held is None else Q, (N, C, 3, 3)); lost = np.zeros((N, C, n, 3)); stiff = np.zeros((N, C, n), bool)
            for i in range(n):
                goal = np.einsum('ncij,cj->nci', F, link[:, i]); d = goal - (new[..., i + 1, :] - new[..., i, :])
                # It gives way evenly, and never folds.
                bent = np.arccos(np.clip(dot(unit(goal), unit(goal - d)), -1, 1)); over = np.maximum(1 - s.bend[i] / np.maximum(bent, s.bend[i]) - k_hold[i], 0)
                stiff[..., i] = over > 0
                if s.even and i:
                    # What keeps it from folding is between its own links: it gives back what it takes, and so holds nothing up.
                    e_ = d * over[..., None]; a_ = s.firm / 6 if i > 1 else .2 * s.firm; new[..., i + 1, :] += d * k_hold[i] + e_ * a_; new[..., i, :] -= e_ * 2 * a_; lost[..., i, :] += e_ * a_; lost[..., i - 1, :] -= e_ * 2 * a_
                    if i > 1: new[..., i - 1, :] += e_ * a_; lost[..., i - 2, :] += e_ * a_
                else: new[..., i + 1, :] += d * (k_hold[i] + over)[..., None]; lost[..., i, :] += d * over[..., None]
                if i + 1 < n or s.flat:
                    F = swing(unit(goal), unit(new[..., i + 1, :] - new[..., i, :])) @ F
                    if s.flat: Fs.append(F)
            y_ = new[..., 1:, :]
            if s.ties:
                d = y_[:, tie_b] - y_[:, tie_a]; l = np.linalg.norm(d, axis=-1); c = (d * ((l - tie0) / np.maximum(l, 1e-6) * s.tie * .5)[..., None]); np.add.at(y_, (slice(None), tie_a), c); np.add.at(y_, (slice(None), tie_b), -c)
            for g_ in s.flat:
                # Strands of one tail lie beside each other as they were made, and never swap sides.
                g_ = list(g_); c = y_[:, g_].mean(1); turn_ = np.stack([f_[:, g_[0]] for f_ in Fs], 1); off = s.rest[g_, 1:] - s.rest[g_, 1:].mean(0)
                y_[:, g_] += (c[:, None] + np.einsum('nkij,gkj->ngki', turn_, off) - y_[:, g_]) * s.lie[None, None, :, None]
            hit = np.zeros((N, C, n)); push_ = np.zeros((N, C, n, 3))
            for sweep in range(sweeps):
                for i_, name in enumerate(names):
                    b = i_ + 2; th = things[name]; own_ = np.einsum('nji,nckj->ncki', q[:, b], y_ - p[:, b][:, None, None]) + th.rest; near = th.near(own_)
                    if not near.any(): continue
                    d, g = th(own_[near]); e = thick[name][near] - d; w = e > 0
                    if not w.any(): continue
                    idx = [ii[w] for ii in np.nonzero(near)]; out_ = np.einsum('nij,nj->ni', q[idx[0], b], g[w]); far = e[w]
                    if s.slip and name[:-1] in ('upper', 'fore', 'hand'):
                        # What an arm meets on its way up goes behind it and is not carried along on it.
                        bz = -turnY[idx[0], :, 2]; c = dot(out_, bz); go = unit(out_ + bz * (s.slip * sat((c + .8) / .3))[:, None]); far = far / np.maximum(dot(go, out_), .35); out_ = go
                    mv = out_ * far[:, None]; y_[idx[0], idx[1], idx[2]] += mv; hit[idx[0], idx[1], idx[2]] = 1
                if s.legs:
                    b = len(names) + 2
                    for o in range(2):
                        A, B, C_ = p[:, b + 3 * o], p[:, b + 3 * o + 1], p[:, b + 3 * o + 2]
                        for a0, b0, ra, rb in ((A, B, legs[0], legs[2]), (B, C_, legs[2], legs[3])):
                            ab = (b0 - a0)[:, None, None]; tq = sat(dot(y_ - a0[:, None, None], ab) / dot(ab, ab)); c = y_ - (a0[:, None, None] + ab * tq[..., None]); l = np.linalg.norm(c, axis=-1); e = ra + (rb - ra) * tq + s.near - l; w = e > 0
                            y_[w] += (c[w] / np.maximum(l[w], 1e-6)[:, None]) * e[w][:, None]; hit[w] = 1
                if s.wall:
                    # Tied at the side, it goes round the head with it: never over the crown, the face or the back of it.
                    hp, hq = p[:, 1], q[:, 1]; o_ = np.einsum('nji,nckj->ncki', hq, y_ - hp[:, None, None]); side_ = np.sign(s.rest[:, 0, 0])[None, :, None]
                    e = s.wall * sat((o_[..., 1] + .24) / .14) * sat((.34 - np.abs(o_[..., 2])) / .1) - side_ * o_[..., 0]; w = e > 0
                    if w.any(): y_ += np.einsum('nij,j->ni', hq, X)[:, None, None] * (side_ * np.where(w, e, 0) * .4)[..., None]
                low_ = .012 + s.thick * .5 - y_[..., 1]; w = low_ > 0; y_[..., 1][w] += low_[w]; hit[w] = 1
                chain(new, long, n)
            if s.most is not None:
                # No skirt flies up.
                rest_ = np.einsum('nij,ckj->ncki', Q, s.rest[:, 1:] - s.joint) + P[:, None, None] if held is None else None
                if rest_ is not None:
                    up = np.einsum('nij,j->ni', Q, Y)[:, None, None]; d = y_ - rest_; e = dot(d, up); over = np.maximum(e - s.most * s.u, 0); y_ -= up * over[..., None]
            if s.wall:
                # The end of a whip is quick, but not that quick.
                go = y_ - old; far = np.linalg.norm(go, axis=-1, keepdims=True); y_[...] = old + go * np.minimum(1, s.swift * h / np.maximum(far, 1e-9))
            v = (y_ - old - lost * (1 - s.keep)) / h
            # Where it can bend no further it goes along with what it hangs on.
            if s.even: w_ = .06 * stiff[..., 1:, None] * (v[..., :-1, :] - v[..., 1:, :]) * (1 - s.keep); v[..., 1:, :] += w_; v[..., :-1, :] -= w_
            else: v[..., 1:, :] += .12 * stiff[..., 1:, None] * (v[..., :-1, :] - v[..., 1:, :])
            if s.visc:
                pad = np.concatenate([v[..., :1, :], v, v[..., -1:, :]], -2); v = v + s.visc * (pad[..., 2:, :] + pad[..., :-2, :] - 2 * v)
            if s.calm: v *= 1 - s.calm * h
            v = np.where(hit[..., None] > 0, v * .985, v); fast = np.linalg.norm(v, axis=-1, keepdims=True); v = v * np.minimum(1, 9 / np.maximum(fast, 1e-6)); x = new
        out[f] = x
    return out

def chain(x, long, n):
    """Puts the points of chains back to where every link is as long as it is, all at once."""
    d = np.diff(x, axis=-2); l = np.linalg.norm(d, axis=-1); u = d / np.maximum(l, 1e-9)[..., None]; c = l - long
    # w = 0 for the first point, 1 for all others: a row for each link, solved downward and back.
    cos = -dot(u[..., :-1, :], u[..., 1:, :]); A = np.zeros(c.shape); B = np.zeros(c.shape)
    A[..., 0] = 1.0; B[..., 0] = c[..., 0]
    for i in range(1, n):
        k = cos[..., i - 1] / A[..., i - 1]; A[..., i] = np.maximum(2.0 - k * cos[..., i - 1], .05); B[..., i] = c[..., i] - k * B[..., i - 1]
    lam = np.zeros(c.shape); lam[..., n - 1] = B[..., n - 1] / A[..., n - 1]
    for i in range(n - 2, -1, -1): lam[..., i] = (B[..., i] - cos[..., i] * lam[..., i + 1]) / A[..., i]
    f = u * lam[..., None]; x[..., 1:, :] -= f; x[..., 1:-1, :] += f[..., 1:, :]

def turns(x, link, held):
    """From where the points are: how each link is turned against the one before, (…, C, n, 3, 3)."""
    d = unit(np.diff(x, axis=-2)); F = held; own = []
    for i in range(link.shape[1]):
        r = unit(link[:, i]); local = np.einsum('...cji,...cj->...ci', F, d[..., i, :]); s = swing(np.broadcast_to(r, local.shape), local); own.append(s); F = F @ s
    return np.stack(own, -3)
