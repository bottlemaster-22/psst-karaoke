"""Every stretch of 16 beats the tracking never loses and that suits a stage, and how much goes on in it: pick.py motions.zip"""
import os, sys
if __name__=='__main__': os.environ['MOTIONS']=os.path.abspath(sys.argv[1])
import numpy as np, aist, smpl
from concurrent.futures import ProcessPoolExecutor
from smpl import J
import mend
def one(name):
    poses,trans,s,_,done,bad=mend.load(name); G,P=smpl.fk(poses,trans); bpm=aist.bpm(name); k=3600/bpm; beats=len(P)/k; out=[]
    fw=G[:,0]@np.array([0,0,1.]); yaw=np.degrees(np.unwrap(np.arctan2(fw[:,0],fw[:,2]))); leg=np.linalg.norm(P[0,J['hipL']]-P[0,J['kneeL']])+np.linalg.norm(P[0,J['kneeL']]-P[0,J['ankleL']]); v=np.linalg.norm(np.gradient(P,axis=0),axis=2)*60
    hi=np.percentile(P[:,0,1]-P[:,[J['ankleL'],J['ankleR']],1].min(1),95); a=0
    while a+15.6<=beats:
        i,j=int(round(a*k)),min(int(round((a+16)*k)),len(P)); p=P[i:j]; th=np.concatenate([p[:,J['knee'+s]]-p[:,J['hip'+s]] for s in 'LR']); th/=np.linalg.norm(th,axis=1,keepdims=True); thigh=np.degrees(np.arccos(-th[:,1]))
        up=p[:,J['neck']]-p[:,0]; up/=np.linalg.norm(up,axis=1,keepdims=True); lean=np.degrees(np.arccos(up[:,1])); an=p[:,J['ankleL']]-p[:,J['ankleR']]; w=p[:,[J['wristL'],J['wristR']]]; y=yaw[i:j]; m=np.degrees(np.angle(np.exp(1j*np.radians(y)).mean())); y0=(y-m+180)%360-180
        head=P[i:j,J['head']]; c=P[i:j,9]; near=np.mean([np.linalg.norm(P[i:j,J['wrist'+s]]-head-[0,.08,0],axis=1)<.24 for s in 'LR'])
        out.append(dict(name=name,a=a,bpm=bpm,bad=float(bad[i:j].sum()/60),mended=float(done[i:j].sum()/60),thigh=float(np.percentile(thigh,99)),lean=float(np.percentile(lean,98)),yaw=float(np.percentile(np.abs(y0),90)),spin=float(np.ptp(y)),low=float(((p[:,0,1]-p[:,[J['ankleL'],J['ankleR']],1].min(1))/hi).min()),wide=float(np.percentile(np.linalg.norm(an[:,[0,2]],axis=1),99)/leg),
            travel=float(np.linalg.norm(np.ptp(p[:,0,[0,2]],axis=0))),hands=float(v[i:j,[J['wristL'],J['wristR']]].mean()),feet=float(v[i:j,[J['ankleL'],J['ankleR']]].mean()),hips=float(v[i:j,0].mean()),up=float((w[...,1]>p[:,None,J['neck'],1]).mean()),near=float(near)))
        a+=4
    return out
if __name__=='__main__':
    with ProcessPoolExecutor(4) as ex: l=[x for o in ex.map(one,aist.names(),chunksize=6) for x in o]
    print(len(l),'stretches,',sum(x['bad']<.04 for x in l),'without a fault')
    ok=[x for x in l if x['bad']<.04 and x['mended']<.7 and x['thigh']<56 and x['lean']<27 and x['low']>.84 and x['wide']<1.05 and x['travel']<2.2 and x['yaw']<75]
    from collections import Counter; print(len(ok),'of them for a stage',Counter(x['name'][:3] for x in ok))
    ok.sort(key=lambda x:(x['name'][:3],-(x['hands']+1.5*x['feet']+1.5*x['hips'])))
    for x in ok: print(x['name'].replace('_cAll',''),x['a'],x['bpm'],'thigh %.0f lean %.0f yaw %.0f spin %.0f low %.2f wide %.2f travel %.1f hands %.1f feet %.1f hips %.2f up %.2f near %.2f mended %.2f'%tuple(x[k] for k in ('thigh','lean','yaw','spin','low','wide','travel','hands','feet','hips','up','near','mended')))
