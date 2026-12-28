"""The AIST++ recordings (Google LLC, CC BY 4.0), read without running anything they hold."""
import io, os, pickle, zipfile
import numpy as np

ZIP = os.environ.get('MOTIONS', 'motions.zip')

class Safe(pickle.Unpickler):
    OK = {('numpy.core.multiarray', '_reconstruct'), ('numpy._core.multiarray', '_reconstruct'), ('numpy', 'ndarray'), ('numpy', 'dtype'),
          ('numpy.core.multiarray', 'scalar'), ('numpy._core.multiarray', 'scalar'), ('_codecs', 'encode')}
    def find_class(self, module, name):
        if (module, name) not in self.OK:
            raise pickle.UnpicklingError(f'not allowed: {module}.{name}')
        return super().find_class(module, name)

_open = {}
def _zip():
    # Every process has the file open for itself.
    pid = os.getpid()
    if pid not in _open: _open[pid] = zipfile.ZipFile(ZIP)
    return _open[pid]
def names():
    return sorted(n[len('motions/'):-4] for n in _zip().namelist() if n.startswith('motions/') and n.endswith('.pkl'))

def load(name):
    d = Safe(io.BytesIO(_zip().read(f'motions/{name}.pkl')), encoding='latin1').load()
    poses = np.asarray(d['smpl_poses'], float).reshape(-1, 24, 3)
    trans = np.asarray(d['smpl_trans'], float)
    scale = float(np.asarray(d['smpl_scaling']).reshape(-1)[0])
    return poses, trans / scale, scale, {k: np.shape(v) for k, v in d.items()}

def bpm(name):
    music = name.split('_')[4]            # mBR0
    n = int(music[3])
    return (110 + 5 * n) if music[1:3] == 'HO' else 80 + 10 * n
