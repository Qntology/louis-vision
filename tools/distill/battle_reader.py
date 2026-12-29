"""Teaches the reader of sandbox-game battleground/island_eyes.rs.

    battle_sights EMBEDDINGGEMMA_FOLDER 8 SEED PICTURES LIGHT LOOKS/NAME   (example of sandbox-game; LIGHT 1 for the names other*)
    python battle_reader.py LOOKS OUT.safetensors [ROUNDS]

Names in LOOKS: all train* are taught from, all dev* choose the limits, test*, other* are only asked at the end.
The names that end in _g are of the island with bushes and grass, those in _p have more people who crouch and lie (battle_sights ... green,low).
Every picture and every answer comes from our own island. The reader of 2026-12-27: train 51, 52 (330 each), 61 (1500), dev 53, 63, test 54, 64, other 55, 65.
"""
import json,time,sys,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
from safetensors.torch import save_file
S=sys.argv[1].rstrip('/')+'/'; OUT=sys.argv[2]; R,C,W=28,64,32; torch.set_num_threads(6); torch.manual_seed(0); t0=time.time()
K=160; P0=None
def load(names):
    v,rows=[],[]
    for n in names:
        r=[json.loads(l) for l in open(S+n+'.jsonl') if l.endswith('\n')]; a=np.memmap(S+n+'.vec','<f2',mode='r'); k=min(len(r),len(a)//(R*C*768)); v.append((a,k)); rows+=r[:k]
    global P0
    one=lambda a,i:torch.from_numpy(np.array(a[i*R*C*768:(i+1)*R*C*768])).view(R,C,768).float()
    if P0 is None:
        z=torch.cat([one(a,i).reshape(-1,768)[::11] for a,k in v for i in range(0,k,6)]); P0=torch.linalg.eigh(z.T@z)[1][:,-K:].contiguous()
    v=torch.stack([(one(a,i)@P0).permute(2,0,1).half() for a,k in v for i in range(k)]); n=len(rows)
    y=torch.zeros(n,2,R*C); off=torch.zeros(n,2,R*C); near=torch.zeros(n,2,R*C,dtype=torch.bool); spots=[]
    for i,x in enumerate(rows):
        sp=[]
        for k,kind in enumerate(['people','things']):
            for px,py,far in x[kind]:
                c,r=px/16,py/16-8
                if not (0<=r<R and 0<=c<C): continue
                j=int(r)*C+int(c); y[i,k,j]=1; off[i,0,j]=c-int(c)-.5; off[i,1,j]=r-int(r)-.5; sp.append((k,px,py,far))
                for a in (-1,0,1):
                    for b in (-1,0,1):
                        if 0<=int(r)+a<R and 0<=int(c)+b<C: near[i,k,(int(r)+a)*C+int(c)+b]=True
        spots.append(sp)
    return dict(v=v,y=y,off=off,near=near,ways=torch.tensor([x['ways'] for x in rows]),spots=spots)
class Reader(nn.Module):
    def __init__(s,w=96,t=8,h=64):
        super().__init__(); s.narrow=nn.Conv2d(K,w,1); s.around=nn.Conv2d(w,w,3,1,1); s.out=nn.Conv2d(w,4,1); s.column=nn.Conv2d(w,t,1); s.way0=nn.Linear(t*R*2*3,h); s.way1=nn.Linear(h,1); s.d=nn.Dropout(.15)
    def forward(s,x):
        h=F.gelu(s.narrow(s.d(x.float()*768**.5))); h=h+F.gelu(s.around(h)); o=s.out(h).flatten(2)
        c=F.pad(F.gelu(s.column(h)),(2,2)); c=torch.stack([c[:,:,:,2*i:2*i+6] for i in range(W)],1).flatten(2)
        return o,s.way1(s.d(F.gelu(s.way0(c)))).squeeze(-1)
def out(net,D):
    net.eval()
    with torch.no_grad(): r=[net(D['v'][i:i+16]) for i in range(0,len(D['v']),16)]
    return torch.cat([a for a,_ in r]),10*torch.sigmoid(torch.cat([b for _,b in r]))
def found(o,D,k,lim):       # peaks as in Rust, set beside what is there
    s=o[:,k].view(-1,1,R,C); top=(s==F.max_pool2d(s,3,1,1))&(s>lim); hit=tot=inv=0; by={}
    for i in range(len(s)):
        p=[((c+.5+o[i,2,r*C+c].item())*16,(r+8.5+o[i,3,r*C+c].item())*16) for r,c in top[i,0].nonzero().tolist()]
        for kk,x,y,far in D['spots'][i]:
            if kk!=k: continue
            tot+=1; j=[q for q in p if np.hypot(q[0]-x,q[1]-y)<27]; b=by.setdefault(min(int(far//20),4) if k==0 else int(far//9),[0,0]); b[1]+=1
            if j: hit+=1; b[0]+=1; p.remove(j[0])
        inv+=len(p)
    return hit,tot,inv,by
import glob,os
names=lambda k:sorted(os.path.basename(f)[:-6] for f in glob.glob(S+k+'*.jsonl'))
T=load(names('train')); Dv=load(names('dev')); print('looks',len(T['v']),'people',int(T['y'][:,0].sum()),'things',int(T['y'][:,1].sum()),round(time.time()-t0),'s',flush=True)
net=Reader(); E=int(sys.argv[3]) if len(sys.argv)>3 else 14; B=16; n=len(T['v']); opt=torch.optim.AdamW(net.parameters(),1.5e-3,weight_decay=.03); sch=torch.optim.lr_scheduler.OneCycleLR(opt,2e-3,total_steps=E*(n//B)); print('weights',sum(p.numel() for p in net.parameters()))
for e in range(E):
    net.train(); P=torch.randperm(n)
    for i in range(0,n//B*B,B):
        j=P[i:i+B]; o,w=net(T['v'][j]); y=T['y'][j]; keep=(~T['near'][j])|(y>0)
        l=F.binary_cross_entropy_with_logits(o[:,:2],y,pos_weight=torch.tensor(25.),reduction='none'); l=(l*keep).sum()/keep.sum()*6
        m=(y.sum(1)>0)[:,None]; l=l+((o[:,2:]-T['off'][j]).abs()*m).sum()/m.sum().clamp(min=1)*.5
        l=l+F.smooth_l1_loss(10*torch.sigmoid(w),T['ways'][j],beta=1.)*.5; opt.zero_grad(); l.backward(); opt.step(); sch.step()
o,w=out(net,Dv); lim=[]
for k in range(2):
    best=max(((lambda h,t,i,b:(h/(t+i),l))(*found(o,Dv,k,l)) for l in np.linspace(-2,7,28)),key=lambda t:t[0]); lim.append(float(best[1]))
def say(n,D):
    o,w=out(net,D)
    for k,kn in enumerate(['people','things']):
        h,t,i,by=found(o,D,k,lim[k]); print(f"{n:6s} {kn}: {h}/{t} there, {i} invented in {len(D['v'])} looks |",' '.join(f"{a*(20 if k==0 else 9)}m+ {b[0]}/{b[1]}" for a,b in sorted(by.items())))
    a=D['ways']; ok=(a-w).abs()<.8+.2*torch.minimum(a,w); shut=a<5; print(f"{n:6s} ways right {ok.float().mean():.3f}, of the shut ones {ok[shut].float().mean():.3f} ({shut.float().mean():.2f} are shut)",flush=True)
say('dev',Dv)
for x in names('test')+names('other'): say(x,load([x]))
sd=dict(net.state_dict()); sd['narrow.weight']=(sd['narrow.weight'][:,:,0,0]@P0.T)[:,:,None,None]; sd={k:v.half().contiguous() for k,v in sd.items()}; sd['limits']=torch.tensor(lim); save_file(sd,OUT); print('limits',lim,round(time.time()-t0),'s')
