"""Puts a recorded dance on the beat: what the dancer stops on comes to lie on the beats, the way there is quick and the
beat itself is held for a moment, and the picture at the end of a phrase is held longer."""
import functools, numpy as np
from scipy.ndimage import gaussian_filter1d, maximum_filter1d
import aist, smpl, mend
from smpl import J
LEAD=2.0                        # beats before the first one, and after the last
FPS=60
FAST=6.0                        # metres a second
sat=lambda x:np.clip(x,0,1)
def ease(x): x=sat(x); return x*x*(3-2*x)

@functools.lru_cache(maxsize=4)
def paces(name):
    """How much goes on in each sixtieth of a recording, how fast it turns, how firmly it stands and where it looks."""
    poses,trans=mend.load(name)[:2]; G,P=smpl.fk(poses,trans); P=gaussian_filter1d(P,1.2,axis=0,mode='nearest'); v=lambda x:np.linalg.norm(np.gradient(x,axis=0),axis=-1)*FPS
    hands=v(P[:,[J['wristL'],J['wristR']]]-P[:,[J['spine3']]]).mean(1); elbows=v(P[:,[J['elbowL'],J['elbowR']]]-P[:,[J['spine3']]]).mean(1); feet=v(P[:,[J['ankleL'],J['ankleR']]])
    go=hands+.6*elbows+1.4*v(P[:,0])+.9*v(P[:,J['head']]-P[:,0])+.45*feet.mean(1); f=G[:,9]@np.array([0,0,1.]); y=np.unwrap(np.arctan2(f[:,0],f[:,2])); return go,np.degrees(np.abs(np.gradient(gaussian_filter1d(y,3))))*FPS,feet.max(1),y

@functools.lru_cache(maxsize=4)
def fastest(name):
    """How fast the fastest hand or foot goes at each sixtieth of a recording, in metres a second."""
    P=smpl.fk(*mend.load(name)[:2])[1]; P=gaussian_filter1d(P,1.2,axis=0,mode='nearest'); v=np.linalg.norm(np.gradient(P[:,[J[n+S] for n in ('wrist','ankle') for S in 'LR']],axis=0),axis=2).max(1)*FPS
    return gaussian_filter1d(maximum_filter1d(v,5),2)

def stops(name,at):
    """How much each moment (in beats) of a recording is one to stop at: much before it, little on it."""
    go,_,feet,_=paces(name); k=FPS*60/aist.bpm(name); near=gaussian_filter1d(go,2.0*k,mode='nearest')+.25; e=go/near; c=np.concatenate([[0],np.cumsum(e)])
    def mean(a,b):
        i=np.clip((at+a)*k,0,len(e)); j=np.clip((at+b)*k,0,len(e)); return (np.interp(j,np.arange(len(c)),c)-np.interp(i,np.arange(len(c)),c))/np.maximum(j-i,1e-6)
    return mean(-.42,-.1)-1.25*mean(-.05,.17)+.15*mean(.25,.5)

def anchors(name,a,n,half=False,held=(),stray=.4,stiff=1.0):
    """For each beat of the dance (or each half one) the moment of the recording that belongs on it. A beat that is held wants somebody who stands."""
    k=FPS*60/aist.bpm(name); last=(len(paces(name)[0])-1)/k; step=.5 if half else 1.0; at=np.arange(0,n+step*.5,step); d=np.arange(-stray*(.6 if half else 1),stray*(.6 if half else 1)+.001,.02); go,spin,feet,y=paces(name); i=lambda b:np.clip((b*k).astype(int),0,len(go)-1); front=np.mean(y[i(np.arange(a,a+n,.1))])
    S=[]
    for b in at:
        x=a+b+d; s=stops(name,x)*1.0-.9*(d/.3)**2; s=np.where((x<0)|(x>last+.02),-9,s)
        if any(abs(b-h)<.01 for h in held): s=s-.35*np.minimum(feet[i(x)],2)-.25*np.minimum(np.abs(np.angle(np.exp(1j*(y[i(x)]-front)))),1.5)
        if b%1: s=s*.5
        S.append(s)
    S=np.array(S); D=stiff*2.2*((d[None]-d[:,None])/.3)**2; best=S[0]; back=[]
    for s in S[1:]: x=best[None]-D; j=x.argmax(1); back.append(j); best=x.max(1)+s
    j=int(best.argmax()); out=[j]
    for b in reversed(back): j=int(b[j]); out.append(j)
    j=np.array(out[::-1]); return at,a+at+d[j],S[np.arange(len(at)),j]

def clock(name,a,n,bend=.62,half=False,held=None,rest=.5,stray=.4,stiff=1.0,flow=1.0,tempo=None):
    """Which moment of the recording (in sixtieths) is danced at each sixtieth from LEAD beats before the first beat to LEAD after the last.
    `bend`: how much slower it goes on the beat; `held`: beats whose picture is held, `rest` how long; `flow`: below 1 for what should not stop; `tempo`: another speed than it was danced at."""
    k=FPS*60/aist.bpm(name); held=(n/2-1,n-1) if held is None else held; at,src,sure=anchors(name,a,n,half,held,stray,stiff); go,spin,feet,y=paces(name); last=(len(go)-1)/k; own=FPS*60/(tempo or aist.bpm(name)); t=np.arange(int(round((n+2*LEAD)*own)))/own-LEAD
    ix=np.clip((src*k).astype(int),0,len(go)-1)
    # No stop in the middle of a turn, and less of one where the dancer had none.
    much=bend*flow*(.55+.45*sat((sure+.1)/.7))*(1-.8*sat((spin[ix]-140)/200)); much=np.where(np.isclose(at%4,0),np.minimum(much*1.15,.78),much); much=np.where(at%1>0,much*.75,much)
    long=np.where(at%1==0,.15,.05); stay=np.full(len(at),False)
    for h in held:
        i=np.flatnonzero(np.isclose(at,h))
        if len(i): stay[i]=True; long[i]=rest
    end=n-1 in [round(h) for h in held]; rate=np.zeros(len(t)); step=at[1]-at[0]; need=[]
    slow=np.where(stay,.05,1-much); c=np.concatenate([[0],np.cumsum(go)]); usual=c[-1]/len(go); part=lambda x,y:np.diff(np.interp([x*k,y*k],np.arange(len(c)),c))[0]/max((y-x)*k,1e-6)
    # A picture is held only as long as there is time left to get to the next one.
    for i in np.flatnonzero(stay[:-1]):
        if end and at[i]>n-1.01: continue
        D=src[i+1]-src[i]; m=part(src[i],src[i+1])/usual; q=.24*step
        while long[i]>.1 and D/max(step-long[i]-.15-q/2,.05)*m>2.5: long[i]-=.03
    for i in range(len(at)-1):
        if end and at[i]>n-1.01: break
        D=src[i+1]-src[i]; q=.24*step; h=long[i]; r=min(.34*step,step-q-h-.05); ri,rj=slow[i],slow[i+1]; A=(D-ri*(h+r/2)-rj*q/2)/max(step-h-r/2-q/2,.05)
        if A<max(ri,rj):  # Hardly anything goes on: evenly then.
            A=max(D/step,.02); ri=min(ri,A); rj=min(rj,A); A=(D-ri*(h+r/2)-rj*q/2)/(step-h-r/2-q/2)
        need.append(A); x=t-at[i]; on=(x>=0)&(x<step); u=x[on]; rate[on]=np.where(u<h,ri,np.where(u<h+r,ri+(A-ri)*ease((u-h)/r),np.where(u<step-q,A,A+(rj-A)*ease((u-(step-q))/q))))
    # Nothing goes faster than an eye can follow: it sets out earlier then, and arrives later.
    for _ in range(2):
        most=FAST/np.maximum(np.interp(along(t,rate,at,src,own)*k,np.arange(len(go)),fastest(name))*(tempo or aist.bpm(name))/aist.bpm(name),.1)
        for i in range(len(at)-1):
            on=np.flatnonzero((t>=at[i])&(t<at[i+1])); D=src[i+1]-src[i]
            if end and at[i]>n-1.01 or not (rate[on]>most[on]).any(): continue
            lo,hi=1.0,6.0
            for _ in range(20): m=(lo+hi)/2; lo,hi=(m,hi) if np.minimum(rate[on]*m+.05*(m-1),most[on]).sum()/own<D else (lo,m)
            rate[on]=np.minimum(rate[on]*lo+.05*(lo-1),most[on])
        rate=gaussian_filter1d(rate,1.5,mode='nearest')
    # Before the first beat it comes in as it was danced; after the last one it is held as long as there is somebody to see it.
    z=t<at[0]; rate[z]=1+(slow[0]-1)*ease(1+t[z]/.3)
    e=t>=(n-1 if end else at[-1]); rate[e]=.05 if end else slow[-1]+(1-slow[-1])*ease((t[e]-at[-1]-.12)/.3)
    pos=np.concatenate([[0],np.cumsum((rate[1:]+rate[:-1])/2)])/own; zero=np.interp(0,t,pos); pos=pos-zero+src[0]
    # What adding up in steps leaves over.
    pos+=np.interp(t,at if not end else at[at<=n-1+.01],(src-np.interp(at,t,pos))[at<=(n-1+.01 if end else 99)])
    return t,np.clip(pos*k,0,len(go)-1.001),dict(at=at,src=src-a-at,sure=sure,need=np.array(need),much=much,rate=rate,long=long)

def along(t,rate,at,src,own):
    """Where it has got to (in beats of the recording) going at that rate, right on every beat."""
    p=np.concatenate([[0],np.cumsum((rate[1:]+rate[:-1])/2)])/own; return p+np.interp(t,at,src-np.interp(at,t,p))

def pick(v,x):
    """Values between two sixtieths."""
    i=np.minimum(x.astype(int),len(v)-2); f=(x-i).reshape((-1,)+(1,)*(v.ndim-1)); return v[i]*(1-f)+v[i+1]*f
if __name__=='__main__':
    import sys; from plan import PLAN
    l=[(p[0],p[1],p[2]) for p in PLAN] if len(sys.argv)<2 else [(x.split('@')[0],int(x.split('@')[1]),16) for x in sys.argv[1].split(',')]
    def hit(name,x,t,n):
        G,P=smpl.fk(*mend.load(name)[:2]); q=pick(P,x); v=lambda z:np.linalg.norm(np.gradient(z,axis=0),axis=-1)*FPS; e=v(q[:,[J['wristL'],J['wristR']]]-q[:,[J['spine3']]]).mean(1)+1.4*v(q[:,0])+v(q[:,J['head']]-q[:,0]); on=(t>0)&(t<n-1); ph=t%1; a=np.abs((ph+.5)%1-.5-.05)<.13; b=np.abs(ph-.55)<.2; return e[on&b].mean()/e[on&a].mean()
    for name,a,n in l:
        k=FPS*60/aist.bpm(name); t,x,i=clock(name,a,n); raw=np.clip((a+t)*k,0,len(paces(name)[0])-1.001); _,s,j=clock(name,a,n,bend=0,held=())
        print('%-30s %3d hit %.2f -> lined up %.2f -> bent %.2f | %s | most %.1f'%(name.replace('_cAll','')+'@%d'%a,aist.bpm(name),hit(name,raw,t,n),hit(name,s,t,n),hit(name,x,t,n),' '.join('%+.2f'%v for v in i['src']),i['need'].max()),'held %.2f'%i['long'][n//2-1])
