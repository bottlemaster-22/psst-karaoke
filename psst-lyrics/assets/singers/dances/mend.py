"""Bridges the moments the tracking lost somebody: from just before it to just after it, joint by joint, the way a body goes."""
import functools, numpy as np
from scipy.spatial.transform import Rotation as R
from scipy.ndimage import binary_dilation, binary_closing
import aist, smpl
from smpl import J
MOST=15                         # sixtieths: anything longer is not mended but left out
unit=lambda v:v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1e-9)
turn=lambda m,v:np.einsum('...ij,...j->...i',m,v)
def faults(G,P):
    """For each sixtieth how far beyond what a body can do each part of it is."""
    out={}; C=np.swapaxes(G[:,9],1,2); H=np.swapaxes(G[:,0],1,2)
    for s,S in enumerate('LR'):
        k=1-2*s; u=unit(P[:,J['elbow'+S]]-P[:,J['shoulder'+S]]); f=unit(P[:,J['wrist'+S]]-P[:,J['elbow'+S]]); c=turn(C,u); o=c[:,0]*k
        # An upper arm comes across the chest only in front of it, and across the back hardly at all.
        a=np.maximum(-o-.12-np.maximum(c[:,2]-.05,0)*1.35,0); b=np.maximum(np.degrees(np.arccos(np.clip((u*f).sum(-1),-1,1)))-152,0)/60
        # Nor does it get from one side to the other in no time.
        v=np.r_[0,np.linalg.norm(np.diff(c,axis=0),axis=1)*60]; out['arm'+S]=np.maximum.reduce([a,b,np.maximum(v-22,0)/20])
        t=turn(H,unit(P[:,J['knee'+S]]-P[:,J['hip'+S]])); w=np.r_[0,np.linalg.norm(np.diff(t,axis=0),axis=1)*60]; out['leg'+S]=np.maximum(np.maximum(-t[:,2]-.75,0),np.maximum(w-16,0)/15)
    d=R.from_matrix(H@G[:,9]).as_euler('YXZ'); e=R.from_matrix(C@G[:,15]).as_euler('YXZ'); x=np.maximum(np.maximum(np.abs(d[:,0])-1.05,0),0)
    for i in (0,9): w=np.linalg.norm(R.from_matrix(np.swapaxes(G[:-1,i],1,2)@G[1:,i]).as_rotvec(),axis=1)*60; w=np.maximum(w-19,0)/10; x=np.maximum(x,np.maximum(np.r_[w,0],np.r_[0,w]))
    w=np.linalg.norm(R.from_matrix(np.swapaxes(G[:-1,15],1,2)@G[1:,15]).as_rotvec(),axis=1)*60; w=np.maximum(w-24,0)/10; out['trunk']=x; out['head']=np.maximum(np.maximum(np.abs(e[:,0])-1.6,0),np.maximum(np.r_[w,0],np.r_[0,w])); return out
UPTO=lambda S:[J[n+S] for n in ('collar','shoulder','elbow','wrist') if n+S in J]
OWN={'armL':UPTO('L'),'armR':UPTO('R'),'legL':[J['hipL'],J['kneeL'],J['ankleL']],'legR':[J['hipR'],J['kneeR'],J['ankleR']],'head':[J['neck'],J['head']],'trunk':list(range(24))}
def spans(on):
    e=np.flatnonzero(np.diff(np.concatenate([[0],on.astype(int),[0]]))); return list(zip(e[::2],e[1::2]))
@functools.lru_cache(maxsize=4)
def load(name):
    """As aist.load, mended; with it which sixtieths were bridged and which are still not right."""
    poses,trans,scale,x=aist.load(name); poses=np.array(poses,float); trans=np.array(trans,float); T=len(poses); done=np.zeros(T,bool)
    for turn_ in range(4):
        G,P=smpl.fk(poses,trans); f=faults(G,P); any_=False
        for part,v in f.items():
            on=binary_closing(np.pad(v>.04,6),iterations=3)[6:-6]
            for a,b in spans(on):
                a,b=max(a-2,0),min(b+2,T)
                if b-a>MOST or a==0 or b>=T: continue
                k=(np.arange(a,b)-a+1)/(b-a+1); k=k*k*(3-2*k); any_=True; done[a:b]=True
                for j in OWN[part]:
                    q=R.from_rotvec(poses[[a-1,b],j]); d=(q[0].inv()*q[1]).as_rotvec(); poses[a:b,j]=(q[0]*R.from_rotvec(d*k[:,None])).as_rotvec()
                if part=='trunk': trans[a:b]=trans[a-1]+(trans[b]-trans[a-1])*k[:,None]
        if not any_: break
    G,P=smpl.fk(poses,trans); bad=np.max(list(faults(G,P).values()),0)>.06
    return poses,trans,scale,x,done,bad
