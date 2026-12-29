"""Fits the dances to the two figures, lets their hair and clothes hang through them and writes what the app plays:
bake.py motions.zip [miku|teto]"""
import sys, os, json, struct, time, pickle, hashlib, numpy as np
from concurrent.futures import ProcessPoolExecutor
if __name__=='__main__': os.environ['MOTIONS']=os.path.abspath(sys.argv[1])
from fit import *
from hang import *
from tell import tell, energy
HERE=os.path.dirname(os.path.abspath(__file__))+'/'
OUT=os.path.dirname(HERE[:-1])+'/'
ORDER=[HIPS,SPINE,CHEST,NECK,HEAD,CLAV,CLAV+1,ARM,ARM+1,FORE,FORE+1,HAND,HAND+1,THIGH,THIGH+1,SHIN,SHIN+1,FOOT,FOOT+1,TOE,TOE+1]
UP={SPINE:HIPS,CHEST:SPINE,NECK:CHEST,HEAD:NECK,CLAV:CHEST,CLAV+1:CHEST,ARM:CLAV,ARM+1:CLAV+1,FORE:ARM,FORE+1:ARM+1,HAND:FORE,HAND+1:FORE+1,THIGH:HIPS,THIGH+1:HIPS,SHIN:THIGH,SHIN+1:THIGH+1,FOOT:SHIN,FOOT+1:SHIN+1,TOE:FOOT,TOE+1:FOOT+1}

def sets(b):
    """What hangs on her or him, tie by tie, and how each kind of it moves."""
    kind=lambda k:[c for c in b.chains if c['kind']==k]; arms=['upper0','fore0','hand0','upper1','fore1','hand1']; out=[]
    if kind('tail'):
        out.append(('tail',Set(b,kind('tail'),HEAD,g=7.0,drag=.1,fast=.3,lid=.3,part=26.0,wall=.075,swift=10.0,slip=1.2,behind=3.0,even=True,firm=1.6,keep=1.0,hold=lambda u:2.4+26*np.exp(-u/.10),bend=lambda i:[48,30,24][min(i,2)],thick=lambda u:.03+.022*smooth(u/.5),near=.03,meets=['head','chest','skirt']+arms,ties=[(0,1),(1,2),(2,0),(3,4),(4,5),(5,3)],tie=lambda u:.6-.4*u,flat=[(0,1,2),(3,4,5)],lie=lambda u:.16-.06*u,visc=.01,wind=1.0,legs=True)))
        out.append(('fringe',Set(b,kind('fringe'),HEAD,g=4.0,drag=2.0,hold=lambda u:34-8*u,bend=lambda i:7,thick=lambda u:.012+0*u,meets=[],visc=.02,wind=.6)))
        out.append(('tie',Set(b,kind('tie'),CHEST,g=9.0,drag=2.4,hold=lambda u:12-5*u,bend=lambda i:[20,14,14][i],thick=lambda u:.012+0*u,meets=['chest','waist']+arms,visc=.03,wind=.4)))
    else:
        out.append(('fringe',Set(b,kind('fringe'),HEAD,g=4.0,drag=2.0,hold=lambda u:30-10*u,bend=lambda i:9,thick=lambda u:.012+0*u,meets=[],visc=.02,wind=.6)))
        out.append(('lock',Set(b,kind('lock'),HEAD,g=5.0,drag=1.6,hold=lambda u:26-12*u,bend=lambda i:12,thick=lambda u:.012+0*u,meets=['head','chest'],visc=.02,wind=.6)))
        out.append(('drill',Set(b,kind('drill'),HEAD,g=6.0,drag=1.0,hold=lambda u:20-8*u,bend=lambda i:16,thick=lambda u:.03+0*u,meets=['head','chest'],visc=.02,wind=.5)))
    out.append(('skirt',Set(b,kind('skirt'),HIPS,g=8.0,drag=2.2,hold=lambda u:30-13*u,bend=lambda i:40,thick=lambda u:.012+.02*smooth(u/.5),meets=['waist','thigh0','thigh1','hand0','hand1','fore0','fore1'],ties=[(k,(k+1)%12) for k in range(12)],tie=lambda u:.5+0*u,visc=.05,wind=.3,most=.075)))
    if kind('strap'): out.append(('strap',Set(b,kind('strap'),kind('strap')[0]['parent'],g=9.0,drag=2.4,hold=lambda u:13-5*u,bend=lambda i:18,thick=lambda u:.014+0*u,near=.02,meets=['waist','hand0','hand1'],ties=[(0,1)],tie=lambda u:.5+0*u,visc=.03,wind=.3,legs=True)))
    return out

def cached(tag,make):
    p=HERE+'cache/'+tag+'.pkl'
    if os.path.exists(p): return pickle.load(open(p,'rb'))
    x=make(); os.makedirs(HERE+'cache',exist_ok=True); tmp=p+f'.{os.getpid()}'; pickle.dump(x,open(tmp,'wb'),protocol=5); os.replace(tmp,p); return x
code=lambda *f:hashlib.md5(b''.join(open(HERE+x,'rb').read() for x in f)).hexdigest()[:8]
FLESH_=hashlib.md5((lambda x:x[x.index('def marks('):x.index('def rolls(')])(open(HERE+'fit.py').read()).encode()+open(HERE+'doll.py','rb').read()+(lambda x:x[x.index('def solids('):])(open(HERE+'hang.py').read())[:3000].encode()).hexdigest()[:8]
def body_of(name): return cached(f'body_{name}_{FLESH_}_{int(os.path.getmtime(OUT+name+".bin"))}',lambda:(lambda b:(b,solids(b)))(Body(name)))

def slim(o):
    for k in ('at','g','root'): setattr(o,k,getattr(o,k).astype(np.float32))
    for k in ('arms','detour'): o.__dict__.pop(k,None)
    return o
def framed(o):
    """The beats of a dance that are played, with a little more at the end, in the middle of the stage."""
    n=o.plan['beats']; i=np.flatnonzero((o.t>-1e-6)&(o.t<n+.36)); c=Fit(); c.bpm,c.name,c.plan,c.said=o.bpm,o.name,o.plan,o.said; c.at,c.g,c.root=o.at[i].astype(float),o.g[i].astype(float),o.root[i].astype(float); c.t=o.t[i]; c.grip=[g[i] for g in o.grip]; c.how=o.how; c.rate=o.how['rate'][i]
    m=(c.root[:,[0,2]].min(0)+c.root[:,[0,2]].max(0))/2; c.at[...,0]-=m[0]; c.at[...,2]-=m[1]; c.root[:,0]-=m[0]; c.root[:,2]-=m[1]; c.beats=n; c.from_=o.plan['from']; c.planted=[p[i] for p in o.planted]; return c
def one(job):
    who,p=job; b,_=body_of(who); key=hashlib.md5(json.dumps(p,sort_keys=True).encode()).hexdigest()[:10]
    return framed(cached(f'fit_{who}_{key}_{code("fit.py","smpl.py","aist.py","mend.py","beat.py","shapes.py")}',lambda:slim(fit(b,p['name'],mirror=p.get('mirror',False),plan=p))))

def hung(job):
    who,fits,which=job; b,things=body_of(who); mv=Moves(fits); out={}
    for tag,s in sets(b):
        if which and tag not in which: continue
        if tag=='strap': continue
        x=run(b,mv,s,things); held=np.broadcast_to(mv_turn(mv,s.bone)[:,:,None],x.shape[:3]+(3,3)); out[tag]=(x,turns(x.astype(float),s.link,held))
    for tag,s in sets(b):
        if tag!='strap': continue
        # They are tied to the skirt and not to a bone.
        sk=out['skirt'][0]; ss=[c for c in b.chains if c['kind']=='skirt']; par=s.bone; ci=[i for i,c in enumerate(ss) if c['first']<=par<c['first']+c['count']][0]; li=par-ss[ci]['first']; own=out['skirt'][1][:,:,ci]
        base=mv_turn(mv,HIPS).copy()
        for i in range(li+1): base=base@own[:,:,i]
        roots=sk[:,:,ci,li][:,:,None]+np.einsum('tnij,cj->tnci',base,s.rest[:,0]-s.joint); qq=np.broadcast_to(base[:,:,None],roots.shape[:3]+(3,3))
        def held(t,roots=roots,qq=qq):
            i=min(int(t),len(roots)-2); f=t-i; return roots[i]*(1-f)+roots[i+1]*f, qq[i]*(1-f)+qq[i+1]*f
        x=run(b,mv,s,things,held=held); out[tag]=(x,turns(x.astype(float),s.link,qq))
    res=[]
    for i,o in enumerate(fits):
        T=len(o.at); g=np.tile(np.eye(3),(T,len(b.joint)-CORE,1,1))
        for tag,s in sets(b):
            if tag not in out: continue
            _,own=out[tag]
            for c,ch in enumerate(s.chains):
                bones=[q for x in (ch if isinstance(ch,list) else [ch]) for q in range(x['first'],x['first']+x['count'])]
                for l,q in enumerate(bones):
                    r=own[mv.lead:mv.lead+T,i,c,l]
                    # A drill hangs on the head by itself: what turned the lock above it is its own too.
                    if isinstance(ch,list) and q==ch[1]['first']:
                        for u in reversed(range(l)): r=own[mv.lead:mv.lead+T,i,c,u]@r
                    g[:,q-CORE]=r
        res.append(g)
    return res
def mv_turn(mv,bone): return matrix(mv.q[:,:,bone])

def small(m):
    q=R.from_matrix(m.reshape(-1,3,3)).as_quat().reshape(m.shape[:-2]+(4,)); q*=np.where(q[...,3:]<0,-1,1); return np.round(q[...,:3]*32767).astype(np.int16)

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
        turn_=small(np.stack(own,1)).reshape(len(i),-1); root=np.round(o.root[i]*8000).astype(np.int16); f=np.concatenate([o.grip[s][i] for s in range(2)],1); f=np.round((f+.5)*160).clip(0,255).astype(np.uint8)
        q=R.from_matrix(g[i].reshape(-1,3,3)).as_quat().reshape(len(i),-1,4); q*=np.where(q[...,3:]<0,-1,1); two=np.round(np.stack([(q[...,:3]*a).sum(-1),(q[...,:3]*c).sum(-1)],-1)*2048).astype(np.int16); lost=np.abs((q[...,:3]*unit(r)).sum(-1)).max(); assert lost<.02,lost
        x=np.concatenate([root,turn_,f.view(np.int16).reshape(len(i),5),two.reshape(len(i),-1)],1).astype(np.int64); out.append(np.diff(x,axis=0,prepend=0).astype(np.int16).T.ravel())
        roams=float(np.linalg.norm(o.root[:,[0,2]],axis=1).max()); pieces.append({'name':o.name,'bpm':o.bpm,'beats':o.beats,'first':first,'frames':len(i),'roams':round(roams,2),**e}); first+=len(i)
    head=json.dumps({'rate':rate,'ways':r.round(5).tolist(),'pieces':pieces},separators=(',',':')).encode(); head+=b' '*(-(len(head)+8)%16)
    u=np.concatenate(out).astype('<i2').view(np.uint8).reshape(-1,2)
    with open(OUT+who+'.moves','wb') as f: f.write(b'STEP'+struct.pack('<I',len(head))+head+u[:,0].tobytes()+u[:,1].tobytes())
    print(who,len(pieces),'dances',first,'pictures',os.path.getsize(OUT+who+'.moves')//1024,'KB, packed',len(__import__('zlib').compress(open(OUT+who+'.moves','rb').read(),9))//1024)

def about(plan,fits,who):
    """What stands beside each dance for whoever picks one; the same for both figures."""
    b,_=body_of(who); return [{'from':p['from'],'kind':p['kind'],'lively':round(float(np.clip((energy(o)-.35)/3.6,.03,1)),2),'mirror':p.get('mirrored',True),**tell(b,o)} for p,o in zip(plan,fits)]

def bake(plan,which=None,parts=2,who=('miku','teto')):
    t0=time.time()
    with ProcessPoolExecutor(4) as ex:
        list(ex.map(body_of,who)); jobs=[(w,p) for w in who for p in plan]; fits=list(ex.map(one,jobs)); print('fitted %.0f s'%(time.time()-t0),flush=True)
        by={w:fits[i*len(plan):(i+1)*len(plan)] for i,w in enumerate(who)}
        split=[(w,by[w][k::parts],which) for w in who for k in range(parts)]; done=list(ex.map(hung,split)); print('hung %.0f s'%(time.time()-t0),flush=True)
    said=about(plan,by[who[0]],who[0])
    for i,w in enumerate(who):
        loose=[None]*len(plan)
        for k in range(parts):
            for a,x in zip(range(k,len(plan),parts),done[i*parts+k]): loose[a]=x
        pickle.dump((by[w],[l.astype(np.float32) for l in loose]),open(HERE+f'cache/last_{w}.pkl','wb'),protocol=5); write(w,body_of(w)[0],by[w],loose,said)
if __name__=='__main__':
    from plan import PLAN
    bake(PLAN,who=sys.argv[2:] or ('miku','teto'))
