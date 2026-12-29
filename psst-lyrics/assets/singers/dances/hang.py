"""What hangs on a figure while it dances. Long tails are chains of points that keep their length, fall, are held back by the air and
pushed aside by whatever they meet. All that is short, from cuffs to skirts, leans on springs, which can neither fold nor fly off.
All dances of a figure are gone through at once."""
import numpy as np
from scipy.ndimage import gaussian_filter1d, maximum_filter1d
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

class Tails:
    """Two long tails of hair. Each is a few strands of points side by side: one body from where it is tied down to where it parts, and
    from there on each strand its own way. `u` runs from 0 at the root to 1 at the tip."""
    def __init__(self, body, **k):
        kind = lambda n: [c for c in body.chains if c['kind'] == n]; line = lambda c: np.array([*body.joint[c['first']:c['first'] + c['count']], c['tip']])
        self.trunks, self.strands = kind('tail'), kind('strand'); self.whole = [line(c) for c in self.trunks]; self.many = m = len(self.strands) // len(self.trunks); self.split = w = self.trunks[0]['count']; rest = []
        for i, c in enumerate(self.strands):
            own, whole = line(c), self.whole[i // m]; off = own[0] - whole[-1]
            rest.append(np.concatenate([whole[:-1] + off * np.linspace(.3, .9, w)[:, None], own]))
        self.rest = np.array(rest); self.link = np.diff(self.rest, axis=1); self.long = np.linalg.norm(self.link, axis=2); self.C, self.n = self.long.shape; self.side = np.sign(self.rest[:, 0, 0])
        self.u = u = np.arange(1, self.n + 1) / self.n; self.group = np.arange(self.C).reshape(-1, m)
        for name, v in k.items(): setattr(self, name, v(u) if callable(v) else v)

def flow(body, moves, s, things, steps=4, sweeps=2, seed=1):
    """Lets the tails fly through all the dances; gives back their points, (pictures, N, C, n+1, 3)."""
    N = len(moves.fits); C, n = s.C, s.n; h = 1 / RATE / steps; names = [k for k in things if k in s.meets]; legs = [np.array([.1, .096, .092, .055]), np.array([.072, .07, .055, .05])][0 if body.name == 'miku' else 1]
    bones = np.array([HEAD, CHEST, HIPS] + [things[k].bone for k in names] + [THIGH, SHIN, FOOT, THIGH + 1, SHIN + 1, FOOT + 1]); r0 = s.rest[:, 0] - body.joint[HEAD]; way = s.link / s.long[..., None]; group = s.group; side = s.side[None, :, None]
    rng = np.random.default_rng(seed); ph = np.repeat(rng.uniform(0, 6.28, (N, len(group), 2, 3)), s.many, 1); own_ph = rng.uniform(-1, 1, (N, C, 2, 3)); pace = 1 + .12 * rng.uniform(-1, 1, (N, C, 2, 3))
    below = (n - np.arange(n)) * s.g; off = s.rest[:, 1:] - s.rest[group].mean(1)[np.repeat(np.arange(len(group)), s.many), 1:]
    # How stiff it is: what it takes to bend it is the same all along, and one sum says at once where all its points go.
    A = np.zeros((C, n, n)); a0 = np.zeros((C, n)); i = np.arange(n); A[:, i, i] = 1 / s.long; A[:, i[1:], i[1:] - 1] = -1 / s.long[:, 1:] - 1 / s.long[:, :-1]; A[:, i[2:], i[2:] - 2] = 1 / s.long[:, 1:-1]; a0[:, 0] = -1 / s.long[:, 0]; a0[:, 1] = 1 / s.long[:, 0]
    k_ = s.g * s.stiff ** 3 / s.long ** 2 * h * h; k_[:, 0] = (s.held * h) ** 2 * s.long[:, 0] ** 2; AT = np.swapaxes(A, 1, 2) * k_[:, None]; M = np.linalg.inv(np.eye(n) + AT @ A); curl = np.concatenate([way[:, :1], np.diff(way, axis=1)], 1)
    down = np.cumsum(s.long, 1); lie = (s.ties * h) ** 2; lie = lie / (1 + lie); thick = np.concatenate([s.thick, (np.concatenate([s.thick[:1], s.thick[:-1]]) + s.thick) / 2])[None, None]
    x = v = None; out = np.empty((moves.n, N, C, n + 1, 3), np.float32); level = lambda y: np.stack([np.stack([np.cos(y), 0 * y, np.sin(y)], -1), np.broadcast_to(Y, y.shape + (3,)), np.stack([-np.sin(y), 0 * y, np.cos(y)], -1)], -2)
    ahead = lambda m: np.arctan2(m[:, 0, 2], m[:, 2, 2]); short = lambda a: (a + np.pi) % (2 * np.pi) - np.pi
    for f in range(moves.n):
        for k in range(steps):
            t = f - 1 + (k + 1) / steps; p, q = moves.when(max(t, 0), bones); roots = p[:, 0][:, None] + np.einsum('nij,cj->nci', q[:, 0], r0); tt = (f + k / steps) / RATE; yh, yc = ahead(q[:, 0]), ahead(q[:, 1])
            if x is None:
                x = roots[:, :, None] + np.einsum('nij,ckj->ncki', q[:, 0], s.rest - s.rest[:, :1]); v = np.zeros((N, C, n, 3)); face = yc.copy(); turn = np.zeros(N); was = yc + short(yh - yc) * .5; head_v = np.zeros(N); high = p[:, 0, 1].copy(); busy = np.zeros(N); last = p[:, :3].copy(); open_ = np.zeros((N, len(group), 1, 1))
            y = yc + short(yh - yc) * .5; face += short(y - face) * min(1, h * s.follows); rate = short(y - was) / h; was = y; more = (rate - turn) * min(1, h * 25); turn = turn + more
            lift = (p[:, 0, 1] - high) / h; high = p[:, 0, 1].copy(); rise = (lift - head_v) * min(1, h * 25); head_v = head_v + rise
            busy += (np.linalg.norm(p[:, :3] - last, axis=2).mean(1) / h - busy) * h * 1.5; last = p[:, :3].copy(); calm = 1 - s.quiet * sat((busy - .25) / 1.1)
            to_world = level(face); before = level(yc)
            # The wind: slow waves of no common measure that run down the hair, each strand a little apart from the next. It is said as the shape
            # the hair would come to rest in, and what holds it there against its weight.
            a = 0
            for w in range(3): a = a + s.waves[w][0] * np.sin(6.283 * (tt * pace[..., w] / s.waves[w][1])[..., None] - 6.283 * s.waves[w][2] * s.u + ph[..., w][..., None] + s.apart * own_ph[..., w][..., None] * s.u)
            d = np.broadcast_to(way, (N, C, n, 3)).copy(); d[..., 0] += a[:, :, 0] * s.wind * calm[:, None, None]; d[..., 2] += a[:, :, 1] * s.wind * calm[:, None, None] * .8; pull = -unit(d) * below[None, None, :, None]; own = np.array([0, s.g, 0]) - pull; own[..., :-1, :] += pull[..., 1:, :]
            force = np.einsum('nij,nckj->ncki', to_world, own); force[..., 1] -= s.g
            # The air: strong across the hair, weak along it, and it goes round and up and down with her a little.
            y_ = x[..., 1:, :]; tau = np.empty_like(y_); tau[..., :-1, :] = x[..., 2:, :] - x[..., :-2, :]; tau[..., -1, :] = x[..., -1, :] - x[..., -2, :]; tau = unit(tau); along = dot(v, tau)[..., None] * tau; across = v - along; speed = np.linalg.norm(across, axis=-1, keepdims=True)
            loose = s.loose[None, :, None, None]; force = force - across * ((s.drag + s.fast * speed[..., 0]) * loose[..., 0])[..., None] - along * .25 * s.drag[None, None, :, None]
            arm = y_ - p[:, 0][:, None, None]; v = v + (more[:, None, None] * s.goes)[..., None] * np.stack([arm[..., 2], 0 * arm[..., 0], -arm[..., 0]], -1); v[..., 1] += (rise * s.rides)[:, None, None]
            # Long hair is heavy: it swings out, and does not take off.
            up = np.maximum(y_[..., 1] - (roots[..., None, 1] - s.lid * down), 0); force[..., 1] -= s.heavy * up / (1 + up) + 5 * np.maximum(v[..., 1], 0) * np.minimum(up * 5, 1)
            back = before[:, :, 2]; force -= back[:, None, None] * (s.behind * sat((np.einsum('nckj,nj->nck', y_ - p[:, 1][:, None, None], back) + .2) / .2))[..., None]
            old = y_.copy(); v = v + force * h; new = np.empty_like(x); new[..., 0, :] = roots; y_ = new[..., 1:, :]; y_[...] = old + v * h
            # The middle of each tail, and how it is turned from its root down.
            mid = new[:, group].mean(2); frames = np.empty((N, len(group), n, 3, 3)); F = np.broadcast_to(q[:, 0][:, None], (N, len(group), 3, 3)); step = np.diff(mid, axis=2); base = s.link[group].mean(1)
            for i in range(n): F = swing(unit(np.einsum('ngij,gj->ngi', F, base[:, i])), unit(step[:, :, i])) @ F; frames[:, :, i] = F
            each = np.repeat(frames, s.many, 1); prior = np.concatenate([np.broadcast_to(q[:, 0][:, None, None], (N, C, 1, 3, 3)), each[:, :, :-1]], 2)
            # It bends evenly, as it was made or as the air has it.
            c = np.einsum('nckij,ckj->ncki', prior, curl) - a0[None, :, :, None] * roots[:, :, None]; y_[...] = np.einsum('cij,ncjk->ncik', M, y_ + np.einsum('cij,ncjk->ncik', AT, c))
            for _ in range(2):
                l = np.diff(new, axis=2) / s.long[..., None]; e = np.diff(l, axis=2) - np.einsum('nckij,ckj->ncki', prior[:, :, 1:], curl[:, 1:]); far = np.linalg.norm(e, axis=-1, keepdims=True); e = e * np.maximum(1 - s.bend[1:, None] / np.maximum(far, 1e-6), 0) * s.long[:, 1:, None] / 6
                y_[..., 1:, :] -= e; y_[..., :-1, :] += 2 * e; y_[..., :-2, :] -= e[..., 1:, :]
                d = new[..., 4:, :] - new[..., :-4, :]; l = np.linalg.norm(d, axis=-1, keepdims=True); e = d * np.maximum(s.floor * 4 * s.long[:, 3:, None] / np.maximum(l, 1e-6) - 1, 0) * .25; new[..., 4:, :] += e; new[..., 1:-4, :] -= e[..., 1:, :]
            # One body at the top; further down the strands of a tail keep together loosely, and open while it flies.
            hot = np.linalg.norm(v[:, group][..., n // 2:, :].mean((2, 3)), axis=-1)[..., None, None]; open_ += (s.opens * sat((hot - .35) / 2.2) - open_) * h * np.where(open_ < s.opens * sat((hot - .35) / 2.2), 5, 1.6)
            mid = y_[:, group].mean(2); goal = np.repeat(mid, s.many, 1) + np.einsum('nckij,ckj->ncki', each, off) * (1 + np.repeat(open_, s.many, 1) * smooth((s.u - s.split / n) / .35)[None, None, :, None]); d = goal - y_; l = np.linalg.norm(d, axis=-1, keepdims=True)
            y_ += d * np.maximum(lie[None, None, :, None], .35 * np.maximum(1 - s.reach[:, None] / np.maximum(l, 1e-6), 0))
            hit = np.zeros((N, C, n))
            for sweep in range(sweeps):
                every = np.concatenate([y_, (new[..., :-1, :] + y_) / 2], 2); push = np.zeros_like(every)
                for i, name in enumerate(names):
                    b = i + 3; th = things[name]; at = np.einsum('nji,nckj->ncki', q[:, b], every - p[:, b][:, None, None]) + th.rest; near = th.near(at)
                    if not near.any(): continue
                    d, g = th(at[near]); e = np.broadcast_to(thick, near.shape)[near] - d; w = e > 0
                    if not w.any(): continue
                    idx = tuple(ii[w] for ii in np.nonzero(near)); go = np.einsum('nij,nj->ni', q[idx[0], b], g[w]); far = e[w]
                    if name[:-1] in ('upper', 'fore', 'hand'):
                        # An arm brushes it back and to its side, and never lifts it.
                        plain = go; go = go * [1, 0, 1] + np.minimum(go, 0) * [0, 1, 0]; b_ = -before[idx[0], :, 2]; o_ = before[idx[0], :, 0] * s.side[idx[1]][:, None]; go = unit(go + (b_ + .35 * o_) * (s.slip * sat((dot(go, b_) + .9) / .3))[:, None]); far = np.minimum(far / np.maximum(dot(go, plain), .4), .014)
                    push[idx] += go * far[:, None]
                y_ += push[:, :, :n]; half = push[:, :, n:] * .7; y_ += half; y_[..., :-1, :] += half[..., 1:, :]; hit = np.maximum(hit, (np.abs(push[:, :, :n]) + np.abs(half)).sum(-1) > 0)
                b = len(names) + 3
                for o in range(2):
                    for a0_, b0_, ra, rb in ((p[:, b + 3 * o], p[:, b + 3 * o + 1], legs[0], legs[2]), (p[:, b + 3 * o + 1], p[:, b + 3 * o + 2], legs[2], legs[3])):
                        ab = (b0_ - a0_)[:, None, None]; tq = sat(dot(y_ - a0_[:, None, None], ab) / dot(ab, ab)); c = y_ - (a0_[:, None, None] + ab * tq[..., None]); l = np.linalg.norm(c, axis=-1); e = ra + (rb - ra) * tq + s.thick - l; w = e > 0
                        y_[w] += (c[w] / np.maximum(l[w], 1e-6)[:, None]) * e[w][:, None]; hit[w] = 1
                # Its own side of her: before her face, her throat and her chest it keeps out, behind her it may go round.
                for b, yaw, top, low, wide in ((1, before, .42, -1.2, s.clear), (0, level(yh), .3, -.2, .135)):
                    o = np.einsum('nji,nckj->ncki', yaw, y_ - p[:, b][:, None, None]); front = smooth((o[..., 2] + .1) / .14); e = -.12 + (wide + .12) * front - side * o[..., 0]; e = np.maximum(e, 0) * sat((o[..., 1] - low) / .15) * sat((top - o[..., 1]) / .1) * .22; y_ += yaw[:, None, None, :, 0] * (side * e)[..., None]
                    if b == 1: tied = np.einsum('nci,ni->nc', roots - p[:, 1][:, None], yaw[:, :, 2])[..., None]; e = np.maximum(o[..., 2] - np.maximum(tied + .1, .04), 0) * sat((o[..., 1] + .42) / .2) * .12; y_ -= yaw[:, None, None, :, 2] * e[..., None]
                # Nor does it come forward between her legs, where it would be caught: it may do so beside them.
                o = np.einsum('nji,nckj->ncki', before, y_ - p[:, 2][:, None, None]); e = np.maximum(o[..., 2] + .06 - 1.6 * np.maximum(side * o[..., 0] - .1, 0), 0) * sat((.1 - o[..., 1]) / .1); y_ -= before[:, None, None, :, 2] * (np.minimum(e, .25) * .3)[..., None]
                # However fast she spins it flies beside her and never over her head.
                y_[..., 1] -= np.maximum(y_[..., 1] - (roots[..., None, 1] + s.roof - s.falls * down), 0) * .35
                low = .012 + s.thick * .5 - y_[..., 1]; w = low > 0; y_[..., 1][w] += low[w]; hit[w] = 1
                chain(new, s.long, n)
            go = y_ - old; far = np.linalg.norm(go, axis=-1, keepdims=True); go = go * np.minimum(1, s.swift * h / np.maximum(far, 1e-9)); y_[...] = old + go; v = go / h
            pad = np.concatenate([v[..., :1, :], v, v[..., -1:, :]], -2); v = v + s.visc * (pad[..., 2:, :] + pad[..., :-2, :] - 2 * v); v = np.where(hit[..., None] > 0, v * .985, v); x = new
        out[f] = x
    return out

def settled(x, s, held):
    """`laid`, and where a strand would have to unfold in a hurry it takes a few pictures over it."""
    own, ends = laid(x, s, held); root = ends[..., :1, :]; y = ends - root; slow = lambda y, times: [y.__setitem__(slice(1, -1), (y[:-2] + 2 * y[1:-1] + y[2:]) / 4) for _ in range(times)] and y
    far = np.linalg.norm(np.diff(y, axis=0, append=y[-1:]), axis=-1).max(-1); hasty = gaussian_filter1d(maximum_filter1d((far > s.hurry).astype(float), 9, axis=0), 2.0, axis=0)[..., None, None]
    return laid(slow(y.copy(), 2) * (1 - hasty) + slow(y, 9) * hasty + root, s, held)

def laid(x, s, held):
    """From where the points of tails are: how each joint of the trunk and of the strands is turned against the one before; a dictionary by bone,
    and the points as they come out. `held` is how her head is turned. No joint but the first is bent by more than `s.fold`: the next ones make up for it."""
    x = x.astype(float); even = x.copy(); even[..., 1:-1, :] = (x[..., :-2, :] + 2 * x[..., 1:-1, :] + x[..., 2:, :]) / 4; own = {}; ends = np.empty_like(even)
    def go(first, F, at, goals, link, folds, root=False):
        for i in range(len(goals)):
            r = link[i]; d = unit(np.einsum('...ji,...j->...i', F, goals[i] - at)); r_ = np.broadcast_to(unit(r), d.shape)
            if i or not root: a = np.arccos(np.clip(dot(r_, d), -1, 1))[..., None]; f_ = folds[i]; b = np.where(a < .7 * f_, a, .7 * f_ + .3 * f_ * np.tanh((a - .7 * f_) / (.3 * f_))); side = d - r_ * np.cos(a); d = unit(r_ * np.cos(b) + side * (np.sin(b) / np.maximum(np.sin(a), 1e-6)))
            t = swing(r_, d); own[first + i] = t; F = F @ t; at = at + np.einsum('...ij,j->...i', F, r); yield at, F
    for g, (c, group) in enumerate(zip(s.trunks, s.group)):
        mid = even[:, :, group].mean(2); w = s.split; link = np.diff(s.whole[g], axis=0); at = mid[:, :, 0]
        for at, F in go(c['first'], held, at, [mid[:, :, i + 1] for i in range(w)], link, s.fold[:w], True): pass
        for k in group:
            a = at + np.einsum('...ij,j->...i', F, s.rest[k, w] - s.whole[g][-1]); ends[:, :, k, :w + 1] = even[:, :, k, :w + 1]
            for i, (b, _) in enumerate(go(s.strands[k]['first'], F, a, [even[:, :, k, w + 1 + i] for i in range(s.n - w)], s.link[k, w:], s.fold[w:])): ends[:, :, k, w + 1 + i] = b
    return own, ends

class Sway:
    """Short things that hang on a spring: a tie, a cuff, a drill, a strap. Each chain leans as one, out of the way it was made toward where its
    weight and what moves it pull it, comes back past its place a few times, and its lower links come a little after the upper ones.
    `firm` is what holds it, in the unit of its weight `g`; `beats` how often it swings in a second, `dies` how soon that ends; `most` how far it
    leans, `least` how far against `out`, the way that is free; `share` how much of it each link has and `late` how many pictures each comes later."""
    def __init__(self, body, chains, bone, **k):
        self.chains = chains; self.bone = bone; self.rest = np.array([[*body.joint[c['first']:c['first'] + c['count']], c['tip']] for c in chains]); self.joint = body.joint[bone]; self.link = np.diff(self.rest, axis=1); self.long = np.linalg.norm(self.link, axis=2); self.C, self.n = self.long.shape
        self.out = None; self.meets = []; self.feels = 1.0; self.__dict__.update(k); u = np.arange(1, self.n + 1) / self.n; self.share = self.share(u); full = self.rest[:, -1] - self.rest[:, 0]; self.tall = np.linalg.norm(full, axis=1); self.way = full / self.tall[:, None]

def leaning(D, way):
    """The turn that leans what goes `way` over by `D`, as a matrix: how far in radians, and whereto."""
    v = np.cross(np.broadcast_to(way, D.shape), D); return R.from_rotvec(v.reshape(-1, 3)).as_matrix().reshape(D.shape + (3,))

def pushed_by(at, w=1.2):
    """How places (pictures, …, 3) are thrown about, in metres a second squared, without the shiver of the recording."""
    a = np.gradient(np.gradient(gaussian_filter1d(at, w, axis=0), axis=0), axis=0) * RATE ** 2; l = np.linalg.norm(a, axis=-1, keepdims=True); return a * 45 * np.tanh(l / 45) / np.maximum(l, 1e-9)

def swaying(body, moves, s, P, Q, steps=3, seed=1):
    """Lets them sway through all the dances. `P` and `Q` say where their roots are and how what they hang on is turned, (pictures, N, C, …); their points, (pictures, N, C, n+1, 3)."""
    T, N = P.shape[:2]; h = 1 / RATE / steps; way = s.way; rng = np.random.default_rng(seed); own = 1 + s.apart * rng.uniform(-1, 1, (N, s.C)) if s.apart else np.ones((N, s.C))
    middle = P + np.einsum('tncij,cj->tnci', Q, .6 * (s.rest[:, -1] - s.rest[:, 0])); a = pushed_by(middle); f = np.einsum('tncji,tncj->tnci', Q, -s.feels * a - [0, s.g, 0]) + np.array([0, s.g, 0]) * s.made
    along = dot(f, way); e = f - along[..., None] * way; l = np.linalg.norm(e, axis=-1, keepdims=True); angle = np.arctan2(l[..., 0], np.maximum(s.firm + along, .25 * s.firm + .5))[..., None]; goal = e / np.maximum(l, 1e-9) * s.most * np.tanh(angle / s.most)
    D = goal[0].copy(); V = np.zeros_like(D); w = 2 * np.pi * s.beats * own[..., None]; far = np.empty((T, N, s.C, 3)); legs = [np.array([.1, .092, .055]), np.array([.072, .055, .05])][0 if body.name == 'miku' else 1] + .012
    for t in range(T):
        for k in range(steps):
            V = V + (w * w * (goal[t] - D) - 2 * s.dies * w * V) * h; D = D + V * h; l = np.linalg.norm(D, axis=-1, keepdims=True); D = D * np.minimum(1, 1.25 * s.most / np.maximum(l, 1e-9))
        if s.out is not None:
            c = dot(D, s.out); over = np.minimum(c + s.least, 0)[..., None]; D = D - over * s.out; V = np.where(over < 0, V - np.minimum(dot(V, s.out), 0)[..., None] * s.out, V)
        if 'legs' in s.meets:
            for _ in range(2):
                tip = P[t] + np.einsum('ncij,ncj->nci', Q[t], unit(way + D)) * s.tall[:, None]
                for o in range(2):
                    for i, j, ra, rb in ((THIGH + o, SHIN + o, legs[0], legs[1]), (SHIN + o, FOOT + o, legs[1], legs[2])):
                        A = moves.at[t][:, i][:, None]; ab = moves.at[t][:, j][:, None] - A; q = sat(dot(tip - A, ab) / dot(ab, ab)); c = tip - A - ab * q[..., None]; l = np.linalg.norm(c, axis=-1); e = np.maximum(ra + (rb - ra) * q - l, 0); g = np.einsum('ncji,ncj->nci', Q[t], c / np.maximum(l, 1e-6)[..., None]); g = g - dot(g, way)[..., None] * way; D = D + g * (e / s.tall)[..., None]
        far[t] = D
    x = np.empty((T, N, s.C, s.n + 1, 3)); x[..., 0, :] = P
    for i in range(s.n):
        at = np.maximum(np.arange(T) - s.late * i, 0); j = at.astype(int); q = (at - j)[:, None, None, None]; d = (far[j] * (1 - q) + far[np.minimum(j + 1, T - 1)] * q) * s.share[i]
        x[..., i + 1, :] = x[..., i, :] + np.einsum('tncij,tncjk,ck->tnci', Q, leaning(d, way), s.link[:, i])
    return x

class Bell:
    """A skirt: a ring of short chains on the hips. It turns a little after them and swings back, leans with what moves it, and is pushed out by legs and hands."""
    def __init__(self, body, chains, **k):
        self.chains = chains; self.bone = HIPS; self.rest = np.array([[*body.joint[c['first']:c['first'] + c['count']], c['tip']] for c in chains]); self.joint = body.joint[HIPS]; self.link = np.diff(self.rest, axis=1); self.C, self.n = self.link.shape[:2]; self.__dict__.update(k)
        full = self.rest[:, -1] - self.rest[:, 0]; self.tall = np.linalg.norm(full, axis=1); self.way = full / self.tall[:, None]; middle = self.rest[:, 0].mean(0) * [1, 0, 1]; out = unit((self.rest[:, -1] - middle) * [1, 0, 1]); self.middle = middle; self.out = unit(out - dot(out, self.way)[:, None] * self.way)
        # How far each chain can lean out before its hem is higher than it may be.
        a = np.linspace(0, 1.5, 151); rise = np.stack([(leaning(self.out * k_, self.way) @ full[:, :, None])[:, 1, 0] - full[:, 1] for k_ in a], 1); self.top = a[np.argmax(np.concatenate([rise, np.full((self.C, 1), 9.0)], 1) > self.most, axis=1).clip(1, 150) - 1]

def ringing(body, moves, s, things, steps=3):
    """Lets a skirt go through all the dances; its points, (pictures, N, C, n+1, 3)."""
    P, Q = moves.at[:, :, HIPS], matrix(moves.q[:, :, HIPS]); T, N = P.shape[:2]; h = 1 / RATE / steps; z = Q @ Z
    yaw = np.unwrap(np.arctan2(z[..., 0], z[..., 2]), axis=0); rate = np.gradient(gaussian_filter1d(yaw, 1.5, axis=0), axis=0) * RATE; more = np.gradient(rate, axis=0) * RATE
    root = P[:, :, None] + np.einsum('tnij,cj->tnci', Q, s.rest[:, 0] - s.joint); QQ = np.broadcast_to(Q[:, :, None], (T, N, s.C, 3, 3)); a = pushed_by(root + np.einsum('tncij,cj->tnci', QQ, .7 * (s.rest[:, -1] - s.rest[:, 0])), 1.5)
    f = dot(np.einsum('tncji,tncj->tnci', QQ, -s.feels * a - [0, s.g, 0]) + [0, s.g, 0], s.out) / s.firm; goal = np.where(f > 0, s.leans * np.tanh(f / s.leans), s.leans_in * np.tanh(f / s.leans_in)); w = 2 * np.pi * s.beats; wt = 2 * np.pi * s.turns
    phi = np.zeros(N); vp = np.zeros(N); lean = goal[0].copy(); V = np.zeros_like(lean); x = np.empty((T, N, s.C, s.n + 1, 3)); names = [k for k in things if k in s.meets]; u = np.arange(1, s.n + 1) / s.n; back = np.zeros_like(lean)
    # What lies close to a leg as it was made may go on doing so.
    thick = {}
    for k in names:
        room = np.ones((s.C, s.n)); near = things[k].near(s.rest[:, 1:])
        if near.any(): room[near] = things[k](s.rest[:, 1:][near])[0]
        thick[k] = np.minimum(s.thick(u), room - .001)
    def points(t, lean, phi):
        # From the waist down it is turned more and more.
        L = np.einsum('ncij,cjk->ncik', leaning(lean[..., None] * s.out, s.way), np.swapaxes(s.link, 1, 2)); y = np.concatenate([np.zeros((N, s.C, 1, 3)), np.cumsum(np.swapaxes(L, 2, 3), 2)], 2) + s.rest[:, :1] - s.middle
        p_ = phi[:, None, None] * np.concatenate([[0], u]) * 1.0; c, k_ = np.cos(p_), np.sin(p_); y = np.stack([c * y[..., 0] + k_ * y[..., 2], y[..., 1], c * y[..., 2] - k_ * y[..., 0]], -1) + s.middle - s.joint
        return P[t][:, None, None] + np.einsum('nij,nckj->ncki', Q[t], y)
    for t in range(T):
        for k in range(steps):
            vp = vp + (-wt * wt * (phi + s.trails * rate[t]) - 2 * s.dies * wt * vp - s.stays * more[t]) * h; phi = phi + vp * h
            V = V + (w * w * (goal[t] - lean) - 2 * s.dies * w * V + 60 * (np.roll(V, 1, 1) + np.roll(V, -1, 1) - 2 * V)) * h; lean = lean + V * h
        turn = s.lag * np.tanh(phi / s.lag); want = lean.copy()
        for _ in range(4):
            y = points(t, want, turn)[:, :, 1:]; need = np.zeros_like(want)
            for name in names:
                th = things[name]; q = matrix(moves.q[t][:, th.bone]); at = np.einsum('nji,nckj->ncki', q, y - moves.at[t][:, th.bone][:, None, None]) + th.rest; near = th.near(at)
                if not near.any(): continue
                d, g = th(at[near]); e = np.zeros(near.shape); idx = np.nonzero(near); e[near] = np.maximum(np.broadcast_to(thick[name], near.shape)[near] - d, 0); go = np.einsum('nij,nj->ni', q[idx[0]], g); o_ = np.einsum('nij,nj->ni', Q[t][idx[0]], s.out[idx[1]]); e[near] /= np.maximum(dot(go, o_), .4); need = np.maximum(need, (e / (s.tall[:, None] * u)).max(-1))
            want = np.minimum(want + .7 * need, s.top)
        # What pushes one fold takes the next ones along, and it falls back in its own time.
        push = np.maximum(want - lean, 0); push = np.maximum(push, s.along * np.maximum(np.roll(push, 1, 1), np.roll(push, -1, 1))); back = np.maximum(push, back - back * s.falls / RATE); back = back + .5 * (np.maximum(push, back) - back)
        now = np.minimum(lean + back, s.top); x[t] = points(t, now, turn)
    return x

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
