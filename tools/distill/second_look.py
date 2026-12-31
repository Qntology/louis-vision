"""Teaches the second look of sandbox-game battleground/second_look.rs: whether somebody is at a place that the quick eye named.

    battle_looks (example of sandbox-game) with NOW=1 CROWD=1 SHOULDER=1 POSED=1 STREAMED=alone, and looks of the player's own matches (BATTLE_KEEPS)
    python second_look.py cut OUT EYE.pt THREADS [all] LOOKS...        places out of LOOKS.rgb and LOOKS.jsonl; all: every place, to ask and not to teach
    python second_look.py teach OUT.pt STEPS THREADS ASKED TAUGHT...  names as they were cut; FIRST=SECOND.pt goes on from that one
    python second_look.py curve PLACES EYE_COUNTS SECOND.pt...           people found and invented at every limit
    python second_look.py export SECOND.pt OUT.safetensors LIMIT EYE_COUNTS MAYBE

A picture of a dark place is lifted first, as lifts.rs does before the player's eyes get it. Of the rows above the 128th nothing is kept, so the light of
their squares is taken from the first row below. Every look counts as often as it stands for ("each")."""
import json,os,sys,time
import numpy as np,torch,torch.nn as nn,torch.nn.functional as F
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import island_eye as E
FOCAL=512.; LOW,MOST=-2.5,8          # OFFICIAL_FOCAL; NAMES and MOST of second_look.rs
ONE=27.                              # nearer than this a place is his
W1=np.array([2.,5.,1.],'f4')/8

def lifted(im,below=80.,day=100.,pale=1.4,most=10.):
    """im: 448x1024x3, from line 128 on. lifts.rs lifted_by"""
    pick=im[np.arange(132,480,12)-128][:,np.arange(30,860,20)].astype('f4')@W1   # the rust begins at line 120, which is not kept
    light=max(float(np.sort(pick.ravel())[pick.size//2]),1.)
    if light>=below: return im
    times=min(day/light,most); q=im[::4,::4].astype('f4')@W1; m=q.reshape(14,8,32,8).mean((1,3)); m=np.concatenate([np.repeat(m[:1],4,0),m],0)
    p=np.pad(m,1); n=np.pad(np.ones_like(m),1); add=lambda a:sum(a[1+i:a.shape[0]-1+i,1+j:a.shape[1]-1+j] for i in(-1,0,1) for j in(-1,0,1))
    g=np.maximum(times*np.minimum(pale*light/np.maximum(add(p)/add(n),1.),1.),1.)
    def at(v,k): v=np.clip((v+.5)/32-.5,0,k-1); i=np.minimum(v.astype(int),k-2); return i,(v-i)[:,None]
    r,d=at(np.arange(128,576),18); c,s=at(np.arange(1024),32); rows=g[r]*(1-d)+g[r+1]*d; G=rows[:,c]*(1-s[:,0])+rows[:,c+1]*s[:,0]
    return np.minimum(im*G[:,:,None],255).astype('u1')

def cut(im,x,y):
    """The place as it is, 64 points on a side, and three times as wide; beyond the picture its edge goes on. im: from line 128 on; x, y: of the whole picture"""
    x,y=int(np.floor(x+.5)),int(np.floor(y+.5))-128; H,W,_=im.shape
    near=im[np.clip(np.arange(y-32,y+32),0,H-1)[:,None],np.clip(np.arange(x-32,x+32),0,W-1)[None]]
    far=im[np.clip(np.arange(y-96,y+96),0,H-1)[:,None],np.clip(np.arange(x-96,x+96),0,W-1)[None]].reshape(64,3,64,3,3).astype('f4').mean((1,3)).round().astype('u1')
    return np.concatenate([near,far],2).transpose(2,0,1)

def places(o):
    s=o[:,0].view(-1,1,E.R,E.C); top=(s==F.max_pool2d(s,3,1,1))&(s>LOW); out=[]
    for i in range(len(s)):
        p=[(s[i,0,r,c].item(),(c+.5+o[i,2,r*E.C+c].item())*16,(r+8.5+o[i,3,r*E.C+c].item())*16) for r,c in top[i,0].nonzero().tolist()]
        out.append(sorted(p,reverse=True)[:MOST])
    return out

def own_back(q,x,y):
    """The player's own back, always in the same place of a picture from behind his shoulder (view level): somebody, but nobody to shoot at. second_look.rs OWN"""
    return bool(q.get('third')) and 430<x<520 and y>350

def in_his_back(q,x,far):
    """Somebody put where the player himself stands: the camera is 2.7 m behind him and 0.3 m to his right"""
    a=np.arctan((x-512)/FOCAL); return bool(q.get('third')) and np.hypot(far*np.cos(a)-2.7,far*np.sin(a)+.3)<.9

def cuts(out,eye,threads,names,every):
    torch.set_num_threads(threads); rng=np.random.default_rng(3); K=torch.load(eye); n=E.Eye(); n.load_state_dict(K['sd']); n.eval(); X=[];M=[];people=looks=0
    for name in names:
        rows=[json.loads(l) for l in open(name+'.jsonl') if l.endswith('\n')]; a=np.memmap(name+'.rgb','u1','r'); a=a[:len(a)//(448*1024*3)*448*1024*3].reshape(-1,448,1024,3); k=min(len(rows),len(a)); once=set(); use=[]
        for i in range(k):   # the first match of a run is played twice
            if (rows[i]['seed'],rows[i]['step'],rows[i].get('third')) not in once: once.add((rows[i]['seed'],rows[i]['step'],rows[i].get('third'))); use.append(i)
        looks+=len(use)
        for at in range(0,len(use),16):
            j=use[at:at+16]; ims=[lifted(np.asarray(a[i])) for i in j]
            with torch.no_grad(): o,_=n(E.norm(torch.from_numpy(np.stack(ims)).permute(0,3,1,2).float()))
            for i,im,sp in zip(j,ims,places(o)):
                q=rows[i]; who=q['people']; people+=len(who); got=set()
                for v,x,y in sp:
                    lab,t=0,-1
                    if own_back(q,x,y): continue
                    if who:
                        m,t=min((np.hypot(x-px,y-py),t) for t,(px,py,_) in enumerate(who)); tall=1.7*FOCAL/max(who[t][2],1)
                        if m<ONE: lab=1
                        elif abs(x-who[t][0])<max(ONE,.35*tall) and abs(y-who[t][1])<max(ONE,1.2*tall): lab=-1   # his legs or his arm: neither
                        if lab==1 and not every and in_his_back(q,*who[t][::2]): lab=-1
                    if lab==1: got.add(t)
                    if not every and lab==0 and v<-1.5 and rng.random()>.35: continue
                    X.append(cut(im,x,y)); M.append([name,i,x,y,v,lab,who[t][2] if lab else 0,t,q.get('each',1)])
                for t,(px,py,far) in enumerate(who):   # whom it did not name is taught as well
                    if every or t in got or not 128<py<576 or in_his_back(q,px,far): continue
                    x,y=px+rng.uniform(-14,14),py+rng.uniform(-14,14); X.append(cut(im,x,y)); M.append([name,i,x,y,-9,1,far,t,1])
        print(name,len(X),flush=True)
    np.save(out+'.npy',np.stack(X)); json.dump(dict(places=M,people=people,looks=looks),open(out+'.json','w'))

class Twice(nn.Module):
    """HALVES of second_look.rs"""
    def __init__(s,a=24,b=48,c=80,d=112,h=64):
        super().__init__(); cv=lambda i,o,k,st:nn.Sequential(nn.Conv2d(i,o,k,st,1,bias=False),nn.BatchNorm2d(o),nn.ReLU(True))
        s.net=nn.ModuleList([cv(6,a,4,2),cv(a,b,4,2),cv(b,b,3,1),cv(b,c,4,2),cv(c,c,3,1),cv(c,d,4,2),cv(d,d,3,1)]); s.a=nn.Linear(d*16,h); s.b=nn.Linear(h,1)
    def forward(s,x,drop=0.):
        for l in s.net:
            y=l(x); x=x+y if y.shape==x.shape else y
        return s.b(F.dropout(F.relu(s.a(F.dropout(x.flatten(1),drop))),drop)).squeeze(1)

def load(names):
    D=[json.load(open(n+'.json')) for n in names]; X=[np.load(n+'.npy',mmap_mode='r') for n in names]
    return X,[m for d in D for m in d['places']],np.concatenate([np.stack([np.full(len(x),k),np.arange(len(x))],1) for k,x in enumerate(X)]),sum(d['people'] for d in D),sum(d['looks'] for d in D)
def says(f,X,at):
    with torch.no_grad(): return torch.cat([f(torch.from_numpy(np.stack([X[a][b] for a,b in at[i:i+256]])).float()/127.5-1) for i in range(0,len(at),256)]).numpy()
def curve(v,M,people,limits):
    """limit, people found, invented (as often as the look stands for), found over there and invented, found by twenty metres"""
    by={}
    for s,m in zip(v,M): by.setdefault((m[0],m[1]),[]).append((s,m))
    rows=[]
    for l in limits:
        hit=inv=0; far={}
        for sp in by.values():
            kept=[]
            for s,m in sorted(sp,key=lambda q:-q[0]):
                if s>l and all(np.hypot(m[2]-k[2],m[3]-k[3])>=ONE for k in kept): kept.append(m)
            got={m[7]:m[6] for m in kept if m[5]==1}; hit+=len(got); inv+=sum(m[8] for m in kept if m[5]==0)
            for d in got.values(): k=min(4,int(d//20)); far[k]=far.get(k,0)+1
        rows.append((round(float(l),2),hit,inv,round(hit/(people+inv),3),dict(sorted(far.items()))))
    return rows
LIMITS=np.arange(-2,9,.5)

def teach(out,most,threads,asked,taught):
    torch.set_num_threads(threads); torch.manual_seed(1); rng=np.random.default_rng(1)
    X,M,at,_,_=load(taught); y=np.array([m[5] for m in M]); v0=np.array([m[4] for m in M]); own=np.array(['_own_' in m[0] or 'keeps/' in m[0] for m in M]); pos,neg=y==1,y==0; p=np.zeros(len(M))
    p[pos]=1.; p[pos]*=.4/p[pos].sum(); p[neg]=np.where(own[neg],2.,1.)*np.where(v0[neg]>-1.5,2.,1.)*np.where(v0[neg]>-.5,2.,1.); p[neg]*=.6/p[neg].sum()
    print('places',len(M),'somebody',pos.sum(),'nobody',neg.sum(),flush=True); net=Twice(); goes_on='FIRST' in os.environ and net.load_state_dict(torch.load(os.environ['FIRST'])['sd']); peak=1e-3 if goes_on else 2e-3; net=net.to(memory_format=torch.channels_last); print('weights',sum(q.numel() for q in net.parameters()))
    opt=torch.optim.AdamW(net.parameters(),peak,weight_decay=.05); step=run=0; B=128; cdf=np.cumsum(p); AX,AM,Aat,people,_=load([asked]); f=lambda x:net(x.to(memory_format=torch.channels_last)); t0=time.time(); first=np.array([m[4] for m in AM])
    while step<most:
        for g in opt.param_groups: g['lr']=peak*min(1,(step+1)/200)*max(.01,.5*(1+np.cos(np.pi*step/most)))
        j=np.searchsorted(cdf,rng.random(B)*cdf[-1]); x=torch.from_numpy(np.stack([X[a][b] for a,b in at[j]])).float(); Y=torch.from_numpy(y[j]).float()
        if rng.random()<.5: x=x.flip(3)
        dx,dy=(int(i) for i in rng.integers(-4,5,2)); x=torch.cat([torch.roll(x[:,:3],(dy,dx),(2,3)),x[:,3:]],1)   # the quick eye is not sure of the place either
        # another light, other colours and more grain
        g=torch.from_numpy(rng.uniform(.6,1.35,(B,3,1,1))).float().repeat(1,2,1,1); l=torch.from_numpy(rng.uniform(-25,25,(B,1,1,1))).float(); m=torch.from_numpy(rng.random((B,1,1,1))<.6).float()
        x=x*(1-m)+m*((x*g+l+(torch.rand_like(x)-.5)*20).clamp(0,255)); net.train(); z=net((x/127.5-1).to(memory_format=torch.channels_last),.2)
        loss=F.binary_cross_entropy_with_logits(z,Y*.96+.02); opt.zero_grad(); loss.backward(); nn.utils.clip_grad_norm_(net.parameters(),5); opt.step(); step+=1; run=.99*run+.01*loss.item()
        if step%(most//6)==0: t=time.time()-t0; net.eval(); v=says(f,AX,Aat); print(step,round(t),'s loss',round(run,3),'best',max(curve(v+first,AM,people,LIMITS),key=lambda r:r[3]),flush=True)
    torch.save(dict(sd=net.state_dict()),out)

def curves(asked,first,files):
    X,M,at,people,looks=load([asked]); v0=np.array([m[4] for m in M]); print(asked,people,'people in',looks,'looks'); print('quick eye alone'); [print('  ',r) for r in curve(v0,M,people,(-.5,0,.33,.6667,1))]
    for p in files:
        n=Twice(); n.load_state_dict(torch.load(p)['sd']); n.eval(); v=says(n,X,at); print(p)
        for r in curve(v+first*v0,M,people,LIMITS): print('  ',r)

def export(file,out,limit,first,maybe):
    from safetensors.torch import save_file
    net=Twice(); net.load_state_dict(torch.load(file)['sd']); net.eval(); sd={}
    for i,l in enumerate(net.net): g=l[1].weight/torch.sqrt(l[1].running_var+l[1].eps); sd[f'net.{i}.weight']=l[0].weight*g[:,None,None,None]; sd[f'net.{i}.bias']=l[1].bias-l[1].running_mean*g
    for n in 'ab': m=getattr(net,n); sd[n+'.weight']=m.weight; sd[n+'.bias']=m.bias
    sd={k:v.detach().half().contiguous() for k,v in sd.items()}; sd['limit']=torch.tensor([limit,first,maybe]); save_file(sd,out); said=[]
    for seed in range(3):   # the made pictures of the test in second_look.rs
        y,x=np.mgrid[0:448,0:1024]; p=np.stack([(x*(seed+1)+y*3+c*40)%251 for c in range(3)],-1).astype('u1')
        with torch.no_grad(): said.append([round(float(net(torch.from_numpy(cut(p,a,b).copy())[None].float()/127.5-1)),6) for a,b in ((512.,300.),(10.,140.),(1015.,570.))])
    print(json.dumps(said))

if __name__=='__main__':
    what,*a=sys.argv[1:]
    if what=='cut': every=a[3]=='all'; cuts(a[0],a[1],int(a[2]),a[4:] if every else a[3:],every)
    elif what=='teach': teach(a[0],int(a[1]),int(a[2]),a[3],a[4:])
    elif what=='curve': curves(a[0],float(a[1]),a[2:])
    else: export(a[0],a[1],*map(float,a[2:5]))
