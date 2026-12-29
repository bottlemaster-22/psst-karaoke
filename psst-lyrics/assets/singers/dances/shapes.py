"""Clear pictures for arms and hands: a set of them, how an arm that was danced leans toward the one it nearly makes, how
arms that are set beat by beat go from one to the next, and what the hands do meanwhile."""
import numpy as np
from scipy.ndimage import gaussian_filter1d
from scipy.spatial.transform import Rotation as R
HIPS,CHEST,HEAD=0,2,4
SIGN=(1.0,-1.0)
unit=lambda v:v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1e-9)
sat=lambda x:np.clip(x,0,1)
def ease(x): x=sat(x); return x*x*(3-2*x)
def quick(x): x=sat(x); return x*x*x*(10-15*x+6*x*x)
dot=lambda a,b:(a*b).sum(-1)

# How far the fingers are bent, thumb first.
GRIPS={'easy':(.28,.24,.32,.38,.44),'soft':(.20,.10,.20,.28,.34),'open':(-.10,-.05,-.01,.00,-.03),'fist':(.92,.98,1.0,1.0,1.0),'point':(.80,-.02,.98,1.0,1.0),'two':(.85,-.05,-.03,1.0,1.0),'thumb':(-.12,.98,1.0,1.0,1.0),'cup':(.22,.30,.32,.34,.36)}

# An arm to the left as (outward, up, to the front): the upper half and the lower one, or a place its wrist goes to and the way
# its elbow points; where the palm looks; what the hand does if nothing else is said; what the picture is called to the show.
def _d(*v): return np.array(v,float)/np.linalg.norm(v)
WAYS={
 'up':   (_d(.36,.93,-.05),_d(.13,.99,.00),(0,0,1),'open','up'),
 'high': (_d(.64,.77,-.03),_d(.58,.81,.03),(0,0,1),'open','up'),
 'diag': (_d(.82,.56,.06),_d(.80,.59,.10),(0,-.1,1),'open','wide'),
 'side': (_d(.985,.03,.14),_d(.98,.07,.18),(0,-.45,.9),'open','wide'),
 'low':  (_d(.74,-.66,.10),_d(.76,-.62,.20),(0,.1,1),'open',''),
 'front':(_d(.20,-.22,.95),_d(.05,.00,1.0),(0,-1,0),'point','point'),
 'reach':(_d(.30,-.30,.90),_d(.16,.04,.98),(-.1,.95,-.2),'soft','reach'),
 'out':  (_d(.66,-.16,.73),_d(.62,.04,.78),(-.1,.9,.1),'soft','reach'),
 'cross':(_d(-.30,-.10,.95),_d(-.86,.02,.52),(0,-.6,.7),'open',''),
 'ring': (_d(.76,.65,.00),_d(-.46,.88,.05),(0,-.7,.6),'soft','up'),
 'flex': (_d(.96,.12,.24),_d(.16,.97,.18),(0,0,1),'open',''),
 'pump': (_d(.70,.55,.42),_d(.12,.98,.10),(-.3,0,1),'fist','up'),
 'in':   (_d(.80,.55,.06),_d(-.10,.99,.04),(0,0,1),'open','up'),
 'off':  (_d(.80,.55,.06),_d(.62,.78,.06),(0,0,1),'open','up'),
 'frame':(_d(.90,.02,.42),_d(-.66,.02,.75),(0,-1,.1),'fist',''),
 'back': (_d(.50,-.82,-.30),_d(.46,-.88,-.10),(-.4,0,.9),'open',''),
 'hang': (_d(.36,-.93,.02),_d(.30,-.93,.20),None,'easy',''),
}
PLACES={
 'hip':  (HIPS,(.170,.080,.015),(.86,.05,-.50),(-.8,-.3,-.5),'soft',''),
 'bent': (HIPS,(.250,.120,.165),(.42,-.35,-.84),(-.8,-.5,.2),'fist',''),
 'heart':(CHEST,(.062,.030,.172),(.72,-.68,.10),(-.1,.0,-1),'soft','heart'),
 'clasp':(CHEST,(.046,.004,.205),(.66,-.74,.10),(-.85,.1,-.5),'soft','heart'),
 'guard':(CHEST,(.150,.020,.205),(.52,-.84,-.15),(-.7,0,-.3),'fist',''),
 'v':    (HEAD,(.215,-.010,.120),(.66,-.74,.05),(0,0,1),'two','point'),
 'ear':  (HEAD,(.205,.030,.020),(.92,-.30,.20),(-1,0,0),'cup',''),
}
NAMES=list(WAYS)+list(PLACES)
# What an arm that was danced may lean toward, and how glad it is to.
LEAN={'up':.16,'high':.16,'diag':.12,'side':.14,'low':.06,'front':.04,'out':.02,'flex':.06,'pump':.02,'ring':.04,'frame':.04,'back':.0,'hang':.0,'hip':.10,'bent':.06,'guard':.04,'cross':-.10}

def rot(a,b):
    """The turn, as a vector, that takes one direction to another."""
    c=np.cross(a,b); s=np.linalg.norm(c,axis=-1,keepdims=True); return c/np.maximum(s,1e-9)*np.arctan2(s,dot(a,b)[...,None])
def spun(r,v): return R.from_rotvec(r).apply(v)
def slide(a,b,k):
    """From one direction to another along the ball."""
    return spun(rot(a,b)*k[:,None],a)

def bend_to(S,W,long,pole):
    l,m=long; far=W-S; way=unit(far); d=np.clip(np.linalg.norm(far,axis=-1),abs(l-m)+.02,(l+m)*.998); x=(l*l-m*m+d*d)/(2*d); y=np.sqrt(np.maximum(l*l-x*x,0)); side=unit(pole-way*dot(pole,way)[:,None]); E=S+way*x[:,None]+side*y[:,None]; return unit(E-S),unit(S+way*d[:,None]-E)

class Room:
    """What a picture means for one arm of a figure that moves: at every moment where each half of it points."""
    def __init__(self,body,o,s,S,F):
        self.body,self.o,self.s,self.S,self.F=body,o,s,S,F; self.k=np.array([SIGN[s],1,1]); self.memo={}
    def __call__(self,name):
        if name in self.memo: return self.memo[name]
        o,k=self.o,self.k; turn=lambda m,v:np.einsum('tij,j->ti',m,np.asarray(v,float)*k)
        if name in WAYS: u,f=[turn(self.F,v) for v in WAYS[name][:2]]
        else:
            bone,at,pole=PLACES[name][:3]; m=o.g[:,bone]
            if bone==HEAD: a=np.arctan2(m[:,0,2],m[:,2,2]); m=R.from_euler('y',a[:,None]).as_matrix()
            scale=sum(self.body.arm)/.446; at=np.array(at)*[1,1,.6+.4*scale]; u,f=bend_to(self.S,o.at[:,bone]+turn(m,at),self.body.arm,turn(self.F,pole))
        self.memo[name]=(u,f); return u,f
    def palm(self,name):
        p=(WAYS[name][2] if name in WAYS else PLACES[name][3]); return None if p is None else np.einsum('tij,j->ti',self.F,np.array(p,float)*self.k)
def own_grip(name): return (WAYS[name][3] if name in WAYS else PLACES[name][4])
def called(name): return (WAYS[name][4] if name in WAYS else PLACES[name][5])

def script(text):
    """'0 high:point hip | 2 = front': at which beat which picture each arm makes and with what hand; '=' goes on with what it does, '-' as it was danced, '~' takes all the time there is."""
    out=[[],[]]
    for part in filter(None,(x.strip() for x in text.split('|'))):
        b,*two=part.split(); assert len(two)==2,part
        for s,w in enumerate(two):
            if w=='=': continue
            slow=w.endswith('~'); w=w.rstrip('~'); name,_,hand=w.partition(':'); assert name=='-' or name in NAMES,name; assert not hand or hand in GRIPS,hand; out[s].append((float(b),name,hand,slow))
    return out

def lean(room,u,f,t,beats,limit=.80):
    """Turns that take an arm as it was danced to the clear picture it nearly makes on each beat, and away from there again."""
    said=[]; du,df=np.zeros((len(beats),3)),np.zeros((len(beats),3)); ix=[int(np.abs(t-b-.05).argmin()) for b in beats]
    for n,(b,i) in enumerate(zip(beats,ix)):
        best=None
        for name,glad in LEAN.items():
            a,c=room(name); d=.45*np.arccos(np.clip(u[i]@a[i],-1,1))+.75*np.arccos(np.clip(f[i]@c[i],-1,1))-glad
            if best is None or d<best[0]: best=(d,name,a[i],c[i])
        d,name,a,c=best; w=1-ease((d-.42)/(limit-.42)); du[n]=rot(u[i],a)*w; df[n]=rot(f[i],c)*w; said.append((b,name if w>.5 else '',w))
    def between_(d):
        # What it is on one beat it stays for a moment, and is on its way to the next.
        x=np.clip(t,beats[0],beats[-1]-1e-6); n=np.clip(np.searchsorted(beats,x,'right')-1,0,len(beats)-2); step=beats[n+1]-beats[n]; k=ease(((x-beats[n])/step-.2)/.75)[:,None]; return d[n]*(1-k)+d[n+1]*k
    return spun(between_(du),u),spun(between_(df),f),said

def set_(room,t,l,u,f,quickly=.62,swing=.22):
    """An arm that goes from picture to picture: it stays for most of the time and goes the last part of it, the elbow a little ahead of the hand.
    What it was danced like shines through a little. Where `-` is said it is danced as it was."""
    T=len(t); U,F_=u.copy(),f.copy(); own=np.zeros(T); marks=[]; cu,cf=None,None
    l=[(b,n,h,s) for b,n,h,s in l]
    for i,(b,name,hand,slow) in enumerate(l):
        a=(u,f) if name=='-' else room(name); before=l[i-1] if i else None
        if before is None: U,F_=a[0].copy(),a[1].copy(); own[:]=0 if name=='-' else 1; continue
        gap=b-before[0]; long=gap if slow else min(gap,quickly if gap<=1.01 else quickly*1.25); x=(t-(b-long))/long; ku,kf=quick(x/.92),quick((x-.05)/.95); on=x>0
        if slow: ku,kf=ease(x/.95),ease((x-.04)/.96)
        # Down past the body or up past it an arm goes outside, not through the face.
        A,B=U,F_; U=np.where(on[:,None],slide(A,a[0],ku),A); F_=np.where(on[:,None],slide(B,a[1],kf),B); own=np.where(on,own+((0 if name=='-' else 1)-own)*ku,own)
    return U,F_,own

def say(l,t,o_said=()):
    return [(b,n,h or (own_grip(n) if n!='-' else 'easy')) for b,n,h,_ in l]

def grips(said,t,bpm):
    """How far each finger is bent at every moment, for (beat, what the hand does): it changes just before the beat, one finger a little after the other."""
    out=np.tile(np.array(GRIPS[said[0][1]] if said else GRIPS['easy'],float),(len(t),1)); long=.13*bpm/60
    for (b,name),(_,last) in zip(said[1:],said[:-1]):
        for i in range(5): k=ease((t-(b-long*1.05)-.012*i*bpm/60)/long); out[:,i]+=(GRIPS[name][i]-out[:,i])*k
    return out
