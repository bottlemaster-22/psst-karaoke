"""What a dance shows and when, so that whoever picks one for a line of a song can choose."""
import numpy as np
from fit import *
def seen(b,o):
    """What there is to see at every moment: for both arms where they point, how far up the hands are; where she looks, and whether her face is free."""
    s=Fit(); r=60; at,g=o.at.astype(float),o.g.astype(float); s.front=np.degrees(np.arctan2(*turn(g[:,CHEST],Z)[:,[0,2]].T)); look=turn(g[:,HEAD],Z); s.look=np.degrees(np.abs(np.arctan2(look[:,0],look[:,2])))
    W=at[:,[HAND,HAND+1]]; S_=at[:,[ARM,ARM+1]]; s.d=(W-S_)/sum(b.arm); s.top=W[...,1]-(at[:,HEAD,1]+.13)[:,None]; tip=np.stack([W[:,k]+turn(g[:,HAND+k],b.hand[k][0])*.15 for k in range(2)],1)

    s.speed=np.linalg.norm(np.gradient(W-at[:,[CHEST]],axis=0),axis=2).max(1)*r; s.high=at[:,HIPS,1]; h=at[:,HEAD]+turn(g[:,HEAD],np.array([0,.06,.06])); hidden=np.zeros(len(h),bool)
    for k in range(2):
        E=at[:,FORE+k]; line=np.concatenate([E[:,None]+(W[:,k]-E)[:,None]*np.linspace(0,1,12)[None,:,None],W[:,k][:,None]+(tip[:,k]-W[:,k])[:,None]*np.linspace(.2,1,6)[None,:,None],(S_[:,k]+E)[:,None]/2],1)-h[:,None]
        for a in np.radians((-25,0,25)): z=line@np.array([np.sin(a),0,np.cos(a)]); x=line@np.array([np.cos(a),0,-np.sin(a)]); hidden|=((z>0)&(np.abs(x)<.075)&(np.abs(line[...,1])<.085)).any(1)
    s.free=~hidden; return s

def tell(b,o):
    """`cues`: the beats on which a picture of each kind arrives; `face`: for every half beat whether the face is free and looks ahead; `opens`: how
    good the first beat is to begin on, 0..1; `pose`: the beat of the picture it is remembered by."""
    s=seen(b,o); t=o.t; n=o.beats; ix=lambda x:int(np.abs(t-x).argmin()); half=np.arange(0,n,.5); grip=lambda x,k:[h for a,_,h in o.said[k] if a<=x+.01][-1:]; name=lambda x,k:[w for a,w,_ in o.said[k] if a<=x+.01][-1:]; up=s.top>.05; ahead=np.abs(np.angle(np.exp(1j*np.radians(s.front)))); cues={k:[] for k in ('up','both','point','wide','spin','low','still','reach','heart')}
    def shown(x):
        """Which pictures there are a moment after `x`, when she has arrived."""
        i=ix(x+.1); d=s.d[i]; out=set()
        if up[i].any(): out.add('up')
        if up[i].all(): out.add('both')
        if (np.abs(d[:,0])>.72).all() and (d[:,1]>-.3).all(): out.add('wide')
        for k in range(2):
            if grip(x,k)==['point'] and np.linalg.norm(d[k])>.8: out.add('point')
            if d[k,2]>.62 and np.linalg.norm(d[k])>.82 and -.5<d[k,1]<.4 and ahead[i]<1: out.add('reach')
            if name(x,k)[0] in ('heart','clasp'): out.add('heart')
        return out if s.speed[i]<1.6 else set()
    before=set()
    for x in half:
        now=shown(x)
        for k in now-before: cues[k].append(float(x))
        before=now if x%1==0 or now else before
    y=np.degrees(np.unwrap(np.radians(s.front))); k=3600/o.bpm; far=int(2.6*k); i=0
    while i<len(y)-far//2:
        w=y[i:i+far]-y[i]; hit=np.flatnonzero(np.abs(w)>290)
        if len(hit): j=i+int(np.flatnonzero(np.abs(w)>25)[0]); cues['spin'].append(round(float(t[j]),1)); i+=int(hit[0])
        else: i+=2
    mid=np.median(s.high); hip=np.array([s.high[ix(x+.1)] for x in range(n)])
    for x in range(1,n-1):
        if mid-hip[x]>.055 and hip[x]<min(hip[x-1],hip[x+1])-.02: cues['low'].append(float(x))
    cues['still']=[float(a) for a,l in zip(o.how['at'],o.how['long']) if l>.25 and a<n]
    good=s.free&(s.look<50); face=''.join(str(int(good[(t>=x-.25)&(t<x+.25)].mean()>.7)) for x in half)
    def clear(x):
        i=ix(x+.1); d=np.abs(s.d[i]); big=.45*min(1,max(np.maximum(s.top[i],0).max()/.2,0))+.4*np.clip((d[:,0].max()-.45)/.45,0,1)+.15*up[i].all(); return big*.5+.2*face.startswith('1',int(x*2))+.15*max(np.cos(ahead[i]),0)+.15*max(0,1-s.speed[i]/2)
    c=[clear(x)+(.12 if float(x) in cues['still'] else 0) for x in range(n)]
    return {'cues':{k:v for k,v in cues.items() if v},'face':face,'opens':round(float(min(clear(0)/.85,1)),2),'pose':float(np.argmax(c))+.2}

def energy(o):
    """How much goes on in a second of it: hands, feet and the weight."""
    v=lambda p:np.linalg.norm(np.gradient(p.astype(float),axis=0),axis=-1).mean()*60; return v(o.at[:,[HAND,HAND+1]])+.8*v(o.at[:,[FOOT,FOOT+1]])+1.5*v(o.at[:,HIPS])
