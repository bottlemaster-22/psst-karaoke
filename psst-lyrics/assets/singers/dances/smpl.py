"""Joint positions of an SMPL-format pose (24 joints, turns about the parent), for a body of ordinary build."""
import numpy as np
from scipy.spatial.transform import Rotation as R

PARENT = [-1, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 9, 9, 12, 13, 14, 16, 17, 18, 19, 20, 21]
NAME = 'pelvis hipL hipR spine1 kneeL kneeR spine2 ankleL ankleR spine3 toeL toeR neck collarL collarR head shoulderL shoulderR elbowL elbowR wristL wristR handL handR'.split()
J = {n: i for i, n in enumerate(NAME)}
# A body as it is built on average, the same on both sides (metres).
_half = {'hip': (.0595, -.0864, -.0156), 'knee': (.0434, -.385, .0016), 'ankle': (-.017, -.4235, -.036), 'toe': (.038, -.0612, .1262),
         'collar': (.0774, .1132, -.0213), 'shoulder': (.118, .046, -.0138), 'elbow': (.2577, -.015, -.0271), 'wrist': (.2674, .0098, -.0067), 'hand': (.0878, -.0097, -.0129)}
_mid = {'spine1': (0, .1244, -.0384), 'spine2': (0, .138, .0268), 'spine3': (0, .056, .0029), 'neck': (0, .2116, -.0335), 'head': (0, .0889, .0504), 'pelvis': (0, 0, 0)}
OFF = np.zeros((24, 3))
for n, i in J.items():
    if n in _mid: OFF[i] = _mid[n]
    else:
        o = np.array(_half[n[:-1]]); OFF[i] = o * (1 if n[-1] == 'L' else [-1, 1, 1])

def fk(poses, trans):
    """Turns of every joint in the room (T,24,3,3) and where they are (T,24,3)."""
    T = len(poses)
    own = R.from_rotvec(poses.reshape(-1, 3)).as_matrix().reshape(T, 24, 3, 3)
    G = np.zeros_like(own); P = np.zeros((T, 24, 3))
    for j, p in enumerate(PARENT):
        if p < 0: G[:, j] = own[:, j]; P[:, j] = trans
        else:
            G[:, j] = G[:, p] @ own[:, j]
            P[:, j] = P[:, p] + np.einsum('tij,j->ti', G[:, p], OFF[j])
    return G, P
