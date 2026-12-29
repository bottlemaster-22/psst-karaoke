"""A model as make.py writes it: joints, chains, corners with their weights, and the finest cut's triangles."""
import json, os, struct, numpy as np
BASE = os.path.dirname(os.path.dirname(os.path.abspath(__file__))) + '/'
class Doll:
    def __init__(self, name):
        b = open(BASE + name + '.bin', 'rb').read(); n = struct.unpack('<I', b[4:8])[0]
        self.head = h = json.loads(b[8:8 + n]); o = 8 + n
        d = np.dtype([('at', '<f4', 3), ('normal', 'i1', 4), ('look', '<u2', 2), ('bones', 'u1', 4), ('weights', 'u1', 4), ('out', 'i1', 4), ('mover', '<u2'), ('spare', '<u2')])
        self.c = np.frombuffer(b, d, h['corners'], o); o += h['corners'] * 36 + len(h['shapes']) * h['movers'] * 8
        self.at = self.c['at'].astype(float); self.bones = self.c['bones'].astype(int); self.w = self.c['weights'] / 255.0
        self.kind = self.c['normal'][:, 3].astype(int); self.normal = self.c['normal'][:, :3] / 127.0
        self.tri = np.frombuffer(b, '<u2', h['cuts'][0]['count'], o).reshape(-1, 3).astype(int)
        self.joint = np.array(h['joints']); self.chains = h['chains']
    def main(self):
        """The bone each corner hangs on most. What swings at the end of a sleeve still is of that arm."""
        m = self.bones[np.arange(len(self.at)), self.w.argmax(1)]
        for c in self.chains:
            if c['kind'] == 'sleeve': m[(m >= c['first']) & (m < c['first'] + c['count'])] = c['parent']
        return m
