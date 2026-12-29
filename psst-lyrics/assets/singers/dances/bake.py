"""Fits the dances to the two figures, lets their hair and clothes hang through them and writes what the app plays:
bake.py motions.zip [miku|teto]"""
import sys, os, json, struct, time, pickle, hashlib, numpy as np
from concurrent.futures import ProcessPoolExecutor
if __name__=='__main__': os.environ['MOTIONS']=os.path.abspath(sys.argv[1])
from fit import *
from hang import *
HERE=os.path.dirname(os.path.abspath(__file__))+'/'
OUT=os.path.dirname(HERE[:-1])+'/'
ORDER=[HIPS,SPINE,CHEST,NECK,HEAD,CLAV,CLAV+1,ARM,ARM+1,FORE,FORE+1,HAND,HAND+1,THIGH,THIGH+1,SHIN,SHIN+1,FOOT,FOOT+1,TOE,TOE+1]
UP={SPINE:HIPS,CHEST:SPINE,NECK:CHEST,HEAD:NECK,CLAV:CHEST,CLAV+1:CHEST,ARM:CLAV,ARM+1:CLAV+1,FORE:ARM,FORE+1:ARM+1,HAND:FORE,HAND+1:FORE+1,THIGH:HIPS,THIGH+1:HIPS,SHIN:THIGH,SHIN+1:THIGH+1,FOOT:SHIN,FOOT+1:SHIN+1,TOE:FOOT,TOE+1:FOOT+1}
EASY=np.array([.25,.26,.34,.40,.46]); OPEN=np.array([-.10,.03,.04,.07,.11])

def front(b,chains):
    """Which way is off her head for each of some chains."""
    return unit((np.array([c['tip'] for c in chains])-b.joint[HEAD])*[1,0,1])

def sets(b):
    """What hangs on her or him, tie by tie, and how each kind of it moves."""
    kind=lambda k:[c for c in b.chains if c['kind']==k]; arms=['upper0','fore0','hand0','upper1','fore1','hand1']; out=[]
    if kind('tail'):
        out.append(('tail',Tails(b,g=7.5,drag=lambda u:.06+.25*u**2,fast=lambda u:.04+.25*u**2,stiff=lambda u:.17+.16*np.exp(-u/.15),held=14.0,bend=lambda u:np.radians(18-7*smooth((u-.5)/.4)),floor=.86,ties=lambda u:3.5+70*np.exp(-np.maximum(u-.28,0)/.09),opens=2.2,reach=lambda u:.012+.17*smooth((u-.3)/.7),
            thick=lambda u:.036-.012*smooth((u-.6)/.4),wind=lambda u:.72*smooth(u/.45),waves=[(.55,3.1,.9),(.45,4.7,.55),(.3,1.9,1.3)],apart=1.3,quiet=.6,goes=lambda u:.6-.1*u,rides=.5,lid=.45,heavy=50.0,behind=2.0,follows=4.0,swift=8.5,roof=.05,hurry=.15,falls=.22,visc=.012,clear=.19,slip=1.2,fold=lambda u:np.radians(25-4*smooth((u-.55)/.35)),loose=np.array([.75,1.25,.9,1.15,1.2,.8,1.1,.9]),meets=['head','chest','skirt','boot0','boot1']+arms)))
        out.append(('fringe',Sway(b,kind('fringe'),HEAD,g=5.0,made=1.0,firm=26.0,feels=.7,beats=2.2,dies=.2,most=np.radians(9),out=front(b,kind('fringe')),least=.01,share=lambda u:.4+.8*u,late=1.0,apart=.15)))
        out.append(('tie',Sway(b,kind('tie'),CHEST,g=9.0,made=1.0,firm=14.0,feels=.7,beats=1.5,dies=.22,most=np.radians(24),out=Z,least=.02,share=lambda u:.15+1.15*u,late=2.2,apart=0)))
        for s in range(2):
            out.append((f'sleeve{s}',Sway(b,[c for c in kind('sleeve') if c['parent']==FORE+s],FORE+s,g=6.0,made=.4,firm=20.0,feels=.45,beats=2.3,dies=.28,most=np.radians(17),share=lambda u:.2+u,late=1.5,apart=.12)))
    else:
        out.append(('fringe',Sway(b,kind('fringe'),HEAD,g=5.0,made=1.0,firm=26.0,feels=.7,beats=2.2,dies=.2,most=np.radians(9),out=front(b,kind('fringe')),least=.01,share=lambda u:.4+.8*u,late=1.0,apart=.15)))
        for s in range(2):
            out.append((f'lock{s}',Sway(b,kind('lock')[s:s+1],HEAD,g=6.0,made=1.0,firm=22.0,feels=.6,beats=1.9,dies=.2,most=np.radians(17),out=X*(1-2*s),least=.05,share=lambda u:.3+.85*u,late=1.5,apart=.1)))
            out.append((f'drill{s}',Sway(b,kind('drill')[s:s+1],HEAD,g=6.0,made=1.0,firm=16.0,feels=1.0,beats=2.0,dies=.11,most=np.radians(34),out=X*(1-2*s),least=.14,share=lambda u:.4+.8*u,late=.9,apart=.1)))
            out.append((f'sleeve{s}',Sway(b,[c for c in kind('sleeve') if c['parent']==FORE+s],FORE+s,g=6.0,made=.4,firm=20.0,feels=.45,beats=2.5,dies=.28,most=np.radians(13),share=lambda u:.35+.75*u,late=1.5,apart=0)))
    out.append(('skirt',Bell(b,kind('skirt'),g=6.0,firm=34.0,feels=.8,leans=np.radians(10),leans_in=np.radians(3),beats=1.7,dies=.24,turns=1.5,trails=.022,stays=.45,lag=np.radians(15),falls=9.0,along=.35,most=.075,thick=lambda u:.012+.02*smooth(u/.5),meets=['thigh0','thigh1','hand0','hand1','fore0','fore1'])))
    if kind('strap'): out.append(('strap',Sway(b,kind('strap'),kind('strap')[0]['parent'],g=9.8,made=0.0,firm=3.0,feels=.5,beats=1.5,dies=.28,most=np.radians(70),share=lambda u:.5+.6*u,late=1.2,apart=.1,meets=['legs'])))
    return out

def fingers(b,o,s):
    """How far each finger is bent: open where the arm throws them out, easy where it rests, one a little after the other."""
    S,E,W=[o.at[:,x+s] for x in (ARM,FORE,HAND)]; far=np.linalg.norm(W-S,axis=1)/sum(b.arm); v=np.linalg.norm(np.gradient(W-o.at[:,CHEST],axis=0),axis=1)*60
    k=sat(.12+.88*smooth((far-.74)/.2)+.25*smooth((v-1.5)/2.5)); k=soft(k,3.0); out=[]
    for i in range(5): q=np.concatenate([np.full(i,k[0]),k])[:len(k)]; out.append(EASY[i]*1.1+(OPEN[i]-EASY[i]*1.1)*q)
    return np.stack(out,1)

def cached(tag,make):
    p=HERE+'cache/'+tag+'.pkl'
    if os.path.exists(p): return pickle.load(open(p,'rb'))
    x=make(); os.makedirs(HERE+'cache',exist_ok=True); tmp=p+f'.{os.getpid()}'; pickle.dump(x,open(tmp,'wb'),protocol=5); os.replace(tmp,p); return x
code=lambda *f:hashlib.md5(b''.join(open(HERE+x,'rb').read() for x in f)).hexdigest()[:8]
def body_of(name): return cached(f'body_{name}_{code("doll.py","fit.py")+'_t'}_{int(os.path.getmtime(OUT+name+".bin"))}',lambda:(lambda b:(b,solids(b)))(Body(name)))

def early(o,a,n):
    """How many beats too late (or too early, below 0) the hits of a stretch come: where in the beat its hands come to rest, and its feet have landed."""
    k=3600/o.bpm; i,j_=int(a*k)-o.skip,min(int((a+n)*k)-o.skip,len(o.at)-1); f=((np.arange(i,j_)+o.skip+.5)/k)%1; z=0
    for bones,at in (((HAND,HAND+1),.04),((FOOT,FOOT+1),.2)):
        p=o.at[:,bones]-(0 if bones[0]==FOOT else o.at[:,[CHEST]]); v=np.linalg.norm(np.diff(p,axis=0),axis=2).mean(1)[i:j_]; h=np.array([v[(f>=q/20)&(f<(q+1)/20)].mean() for q in range(20)])
        y=(h*np.exp(2j*np.pi*(np.arange(20)+.5)/20)).sum()/h.sum(); z=z-2*y*np.exp(-2j*np.pi*at)
    return float(np.clip(np.angle(z)/2/np.pi,-.2,.2)*sat(abs(z)/.2)), float(abs(z))

def cut(o,a,n,shift=None):
    """`n` beats of a dance from beat `a` on, so that its hits come with the beat, in the middle of the stage, with a little more at the end.
    Where the recording is too short for that it takes its time over the last of it, or the first."""
    k=3600/o.bpm; late,sure=early(o,a,n) if shift is None else (shift,1); last=(len(o.at)-1+o.skip)/k; want=np.arange(0,int(round((n+.35)*k)))/k; at=a+late+want
    e=max(0,-(a+late)); w=max(4*e,1e-6); u=sat(want/w); at=at+e*(1-(3*u*u-2*u**3))
    e=max(0,at[-1]-last); w=max(4*e,1e-6); u=sat((want-(want[-1]-w))/w); at=at-e*(3*u*u-2*u**3)
    x=np.clip(at*k-o.skip,0,len(o.at)-1.001); i=x.astype(int); f=(x-i); c=Fit(); c.bpm,c.name=o.bpm,o.name
    mix=lambda v:v[i].astype(float)*(1-f).reshape((-1,)+(1,)*(v.ndim-1))+v[i+1].astype(float)*f.reshape((-1,)+(1,)*(v.ndim-1))
    c.at,c.root=mix(o.at),mix(o.root); q=R.from_matrix(o.g.reshape(-1,3,3)).as_quat().reshape(len(o.g),-1,4); p,r=q[i],q[i+1]; r=r*np.where((p*r).sum(-1,keepdims=True)<0,-1,1); c.g=matrix(unit(p*(1-f)[:,None,None]+r*f[:,None,None]))
    m=(c.root[:,[0,2]].min(0)+c.root[:,[0,2]].max(0))/2; c.at[...,0]-=m[0]; c.at[...,2]-=m[1]; c.root[:,0]-=m[0]; c.root[:,2]-=m[1]; c.beats=n; c.from_=a; c.late=late; c.sure=sure; c.planted=[p[i] for p in o.planted]; return c

def slim(o):
    for k in ('at','g','root'): setattr(o,k,getattr(o,k).astype(np.float32))
    for k in ('arms','detour'): o.__dict__.pop(k,None)
    return o
def one(job):
    who,name,a,n,flip=job; b,_=body_of(who); k=3600/__import__('aist').bpm(name); o=cached(f'fit_{who}_{name}_{int(flip)}_{a}_{n}_{code("fit.py","smpl.py","aist.py","mend.py")}',lambda:slim(fit(b,name,mirror=flip,span=((a-2)*k,(a+n+2)*k)))); return cut(o,a,n)

def hung(job):
    who,fits,which=job; b,things=body_of(who); mv=Moves(fits); out={}
    for tag,s in sets(b):
        if which and tag not in which: continue
        if tag=='strap': continue
        if tag=='tail': out[tag]=settled(flow(b,mv,s,things),s,mv_turn(mv,HEAD)); continue
        held=np.broadcast_to(mv_turn(mv,s.bone)[:,:,None],(mv.n,len(fits),s.C,3,3))
        if isinstance(s,Bell): x=ringing(b,mv,s,things)
        else: x=swaying(b,mv,s,mv.at[:,:,s.bone][:,:,None]+np.einsum('tnij,cj->tnci',held[:,:,0],s.rest[:,0]-s.joint),held)
        out[tag]=(x,turns(x.astype(float),s.link,held))
    for tag,s in sets(b):
        if tag!='strap': continue
        # They are tied to the skirt and not to a bone.
        sk=out['skirt'][0]; ss=[c for c in b.chains if c['kind']=='skirt']; par=s.bone; ci=[i for i,c in enumerate(ss) if c['first']<=par<c['first']+c['count']][0]; li=par-ss[ci]['first']; own=out['skirt'][1][:,:,ci]
        base=mv_turn(mv,HIPS).copy()
        for i in range(li+1): base=base@own[:,:,i]
        roots=sk[:,:,ci,li][:,:,None]+np.einsum('tnij,cj->tnci',base,s.rest[:,0]-s.joint); qq=np.broadcast_to(base[:,:,None],roots.shape[:3]+(3,3))
        x=swaying(b,mv,s,roots,qq); out[tag]=(x,turns(x.astype(float),s.link,qq))
    res=[]
    for i,o in enumerate(fits):
        T=len(o.at); g=np.tile(np.eye(3),(T,len(b.joint)-CORE,1,1))
        for tag,s in sets(b):
            if tag not in out: continue
            if tag=='tail':
                for q,own in out[tag][0].items(): g[:,q-CORE]=own[mv.lead:mv.lead+T,i]
                continue
            _,own=out[tag]
            for c,ch in enumerate(s.chains):
                g[:,ch['first']-CORE:ch['first']+ch['count']-CORE]=own[mv.lead:mv.lead+T,i,c]
        res.append(g)
    return res
def mv_turn(mv,bone): return matrix(mv.q[:,:,bone])

def small(m):
    q=R.from_matrix(m.reshape(-1,3,3)).as_quat().reshape(m.shape[:-2]+(4,)); q*=np.where(q[...,3:]<0,-1,1); return np.round(q[...,:3]*32767).astype(np.int16)

def pose(b,o):
    """The beat of the pose a dance is remembered by: arms out, held for a moment, face to the front."""
    k=3600/o.bpm; W=o.at[:,[HAND,HAND+1]]; v=np.linalg.norm(np.gradient(W,axis=0),axis=2).mean(1)*60; wide=np.linalg.norm(W-o.at[:,[CHEST]],axis=2).mean(1)+.6*np.maximum(W[...,1]-o.at[:,[CHEST],1],0).mean(1)
    ahead=(o.g[:,HEAD]@Z)[:,2]*.5+(o.g[:,CHEST]@Z)[:,2]*.5; n=int(o.beats*k); return round(float(np.argmax((soft(wide,2)*1.6-soft(v,2)*.12+ahead*.5)[:n])/k),2)

def ways(b):
    """Which way each loose bone goes on as it was made, and the two directions it can turn to from there."""
    r=np.zeros((len(b.joint)-CORE,3))
    for c in b.chains:
        p=[*b.joint[c['first']:c['first']+c['count']],np.array(c['tip'])]
        for i in range(c['count']): r[c['first']+i-CORE]=unit(p[i+1]-p[i])
    r=np.round(r,5); n=unit(r); a=unit(np.cross(n,np.where(np.abs(n[:,1:2])<.9,Y,X))); return r,a,np.cross(n,a)

def write(who,b,fits,loose,extra):
    """`STEP`, how long the head is, the head, and the numbers of all pictures: column after column of each dance, each as what it
    differs from the one before by, all the low bytes first and then all the high ones. That packs to half of it."""
    rate=30; pieces=[]; out=[]; first=0; r,a,c=ways(b)
    for o,g,e in zip(fits,loose,extra):
        i=np.arange(0,len(o.at),60//rate); own=[]
        for q in ORDER: own.append(o.g[i,q] if q==HIPS else np.swapaxes(o.g[i,UP[q]],1,2)@o.g[i,q])
        turn_=small(np.stack(own,1)).reshape(len(i),-1); root=np.round(o.root[i]*8000).astype(np.int16); f=np.concatenate([fingers(b,o,s)[i] for s in range(2)],1); f=np.round((f+.5)*160).clip(0,255).astype(np.uint8)
        q=R.from_matrix(g[i].reshape(-1,3,3)).as_quat().reshape(len(i),-1,4); q*=np.where(q[...,3:]<0,-1,1); two=np.round(np.stack([(q[...,:3]*a).sum(-1),(q[...,:3]*c).sum(-1)],-1)*2048).astype(np.int16); lost=np.abs((q[...,:3]*unit(r)).sum(-1)).max(); assert lost<.02,lost
        x=np.concatenate([root,turn_,f.view(np.int16).reshape(len(i),5),two.reshape(len(i),-1)],1).astype(np.int64); out.append(np.diff(x,axis=0,prepend=0).astype(np.int16).T.ravel())
        roams=float(np.linalg.norm(o.root[:,[0,2]],axis=1).max()); pieces.append({'name':o.name,'bpm':o.bpm,'beats':o.beats,'first':first,'frames':len(i),'pose':pose(b,o),'roams':round(roams,2),**e}); first+=len(i)
    head=json.dumps({'rate':rate,'ways':r.round(5).tolist(),'pieces':pieces},separators=(',',':')).encode(); head+=b' '*(-(len(head)+8)%16)
    u=np.concatenate(out).astype('<i2').view(np.uint8).reshape(-1,2)
    with open(OUT+who+'.moves','wb') as f: f.write(b'STEP'+struct.pack('<I',len(head))+head+u[:,0].tobytes()+u[:,1].tobytes())
    print(who,len(pieces),'dances',first,'pictures',os.path.getsize(OUT+who+'.moves')//1024,'KB, packed',len(__import__('zlib').compress(open(OUT+who+'.moves','rb').read(),9))//1024)

def bake(plan,which=None,parts=2,who=('miku','teto')):
    t0=time.time()
    with ProcessPoolExecutor(4) as ex:
        list(ex.map(body_of,who)); jobs=[(w,*p[:4]) for w in who for p in plan]; fits=list(ex.map(one,jobs)); print('fitted %.0f s'%(time.time()-t0),flush=True); [print('  ',f.name.replace('_cAll',''),f.from_,'late %.2f sure %.2f'%(f.late,f.sure)) for f in fits[:len(plan)]]
        by={w:fits[i*len(plan):(i+1)*len(plan)] for i,w in enumerate(who)}
        split=[(w,by[w][k::parts],which) for w in who for k in range(parts)]; done=list(ex.map(hung,split)); print('hung %.0f s'%(time.time()-t0),flush=True)
    for i,w in enumerate(who):
        loose=[None]*len(plan)
        for k in range(parts):
            for a,x in zip(range(k,len(plan),parts),done[i*parts+k]): loose[a]=x
        pickle.dump((by[w],[l.astype(np.float32) for l in loose]),open(HERE+f'cache/last_{w}.pkl','wb'),protocol=5); write(w,body_of(w)[0],by[w],loose,[p[4] if len(p)>4 else {'lively':.6} for p in plan])
if __name__=='__main__':
    from plan import PLAN
    bake(PLAN,who=sys.argv[2:] or ('miku','teto'))
