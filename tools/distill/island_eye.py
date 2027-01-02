"""Teaches the quick eye of sandbox-game battleground/quick_eye.rs.

    battle_looks FIRST_SEED MATCHES LEVEL MOST NAME      (example of sandbox-game; names train_low, train_low2, dev_low, test_low … for low, middle, high)
    python island_eye.py EYE.pt MINUTES [THREADS] [FIRST.pt]     in the folder of the looks; then island_eye_export.py EYE.pt OUT.safetensors

Since 2026-12-28 evening the looks are made with SHOULDER=1 POSED=1: half of them from behind the shoulder, some of the people crouched or lying, and
somebody is there when points of him are drawn, not when his chest can be seen. Before that heads over walls were taught as nobody (0 of 17 found),
and of people who lie 2 of 38 were found. Looks with such people come four times as often.

Every picture and every answer comes from matches on our own island. The eye of 2026-12-28: 40 minutes on the first half of the looks with a
smaller part for the ways, then 30 minutes on all 10,809 (seeds 961001 to 963025, 971001 to 973030); limits chosen on 964001 to 964206, asked
on 965001 to 965208.

The eye of 2026-12-29 goes on from it for 40 minutes with looks as a stream leaves them (LIKE=1 STREAMED=1, names that end in _stream; ONLY=_stream, so
that half of what it sees are those and the limits are chosen on them): taught on 985001 to 985026 and 986001 to 986026, limits on 987001 to 987007,
asked on 988001 to 988010.

The eye for the closer look goes on from that one: LIKE=1 OFFICIAL=1 CLOSE=1 GREEN=1 STREAMED=alone SHOULDER=1 POSED=1, with ALONE=1 here, so that it sees
only the looks of its folder (train_*, dev_*). Test looks whose names have _strange were drawn with STRANGE=1: a light and colours that no lesson has.

LIFTS=1: every other picture is lifted as lifts.rs does it before the player's eye gets a dark one. LIES=4: looks with things come at least so often. PEAK: how
fast it learns.

Looks named *_own_stream are of matches the player played with this very eye (BATTLE_KEEPS=OUT). The teacher is told where everybody is, so in its looks
the marks in the middle of the picture lie on somebody, and the eye learned to take whatever lies under them for a person: 9 of 100 were one in its own
matches (2026-12-30). Looks in which it named somebody who is not there come four times as often; a look that stands for fifteen counts as fifteen for the limits.
"""
import json,os,sys,time,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
R,C,W=28,64,32
def data(names):
    x=[];rows=[]
    for n in names:
        r=[json.loads(l) for l in open(n+'.jsonl')]; a=np.memmap(n+'.rgb','u1','r').reshape(-1,448,1024,3); k=min(len(r),len(a)); x+=[(a,i) for i in range(k)]; rows+=r[:k]
    n=len(rows); y=torch.zeros(n,2,R*C); off=torch.zeros(n,2,R*C); near=torch.zeros(n,2,R*C,dtype=torch.bool); spots=[]
    for i,q in enumerate(rows):
        sp=[]
        for k,kind in enumerate(['people','things']):
            for px,py,far in q[kind]:
                c,r=px/16,py/16-8
                if not(0<=r<R and 0<=c<C): continue
                j=int(r)*C+int(c); y[i,k,j]=1; off[i,0,j]=c-int(c)-.5; off[i,1,j]=r-int(r)-.5; sp.append((k,px,py,far))
                for a in(-1,0,1):
                    for b in(-1,0,1):
                        if 0<=int(r)+a<R and 0<=int(c)+b<C: near[i,k,(int(r)+a)*C+int(c)+b]=True
        for px,py,far in q.get('faint',()):   # somebody is there and nobody can see him: that place says nothing, neither yes nor no
            c,r=int(px/16),int(py/16-8)
            for a in(-1,0,1):
                for b in(-1,0,1):
                    if 0<=r+a<R and 0<=c+b<C: near[i,0,(r+a)*C+c+b]=True
        spots.append(sp)
    return dict(x=x,y=y,off=off,near=near,ways=torch.tensor([q['ways'] for q in rows]),spots=spots,third=np.array([bool(q.get('third')) for q in rows]),each=np.array([q.get('each',1) for q in rows]),
        hard=np.array([any(s[4]<.5 or s[5]>0 for s in q.get('shown',())) or q.get('invented',max(0,q.get('said',0)-len(q['people'])))>0 for q in rows]))
class Eye(nn.Module):
    def __init__(s,c=(16,32,64,96),t=24,h=96):
        super().__init__(); a,b,d,e=c
        cv=lambda i,o,k,st:nn.Sequential(nn.Conv2d(i,o,k,st,(k-1)//2,bias=False),nn.BatchNorm2d(o),nn.ReLU(True))
        s.net=nn.ModuleList([cv(3,a,4,2),cv(a,b,3,2),cv(b,b,3,1),cv(b,d,3,2),cv(d,d,3,1),cv(d,e,3,2),cv(e,e,3,1),cv(e,e,3,1)])
        s.out=nn.Conv2d(e,4,1); s.wide=nn.ModuleList([cv(e,128,3,2),cv(128,128,3,1)]); s.column=nn.Conv2d(128,t,1); s.way0=nn.Linear(t*(R//2)*3,h); s.way1=nn.Linear(h,1); nn.init.constant_(s.out.bias,-2.)
    def forward(s,x):
        for i,l in enumerate(s.net): 
            y=l(x); x=x+y if y.shape==x.shape else y
        o=s.out(x).flatten(2); x=s.wide[0](x); x=x+s.wide[1](x); c=F.pad(F.relu(s.column(x)),(1,1)); c=torch.stack([c[:,:,:,i:i+3] for i in range(W)],1).flatten(2)
        return o,s.way1(F.relu(s.way0(c))).squeeze(-1)
def pic(D,j): return torch.from_numpy(np.stack([D['x'][i][0][D['x'][i][1]] for i in j])).permute(0,3,1,2).float()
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
def norm(x): return x/127.5-1
def out(f,D):
    with torch.no_grad(): r=[f(range(i,min(i+16,len(D['x'])))) for i in range(0,len(D['x']),16)]
    return torch.cat([a for a,_ in r]),10*torch.sigmoid(torch.cat([b for _,b in r]))
def found(o,D,k,lim):
    s=o[:,k].view(-1,1,R,C); top=(s==F.max_pool2d(s,3,1,1))&(s>lim); hit=tot=inv=0; by={}
    for i in range(len(s)):
        e=int(D['each'][i])
        p=[((c+.5+o[i,2,r*C+c].item())*16,(r+8.5+o[i,3,r*C+c].item())*16) for r,c in top[i,0].nonzero().tolist()]
        for kk,x,y,far in D['spots'][i]:
            if kk!=k: continue
            tot+=e; j=[q for q in p if np.hypot(q[0]-x,q[1]-y)<27]; b=by.setdefault(min(int(far//20),4) if k==0 else int(far//9),[0,0]); b[1]+=e
            if j: hit+=e; b[0]+=e; p.remove(j[0])
        inv+=len(p)*e
    return hit,tot,inv,by
def limits(o,D): return [float(max((lambda h,t,i,b:(h/(t+i),l))(*found(o,D,k,l)) for l in np.linspace(-3,7,31))[1]) for k in range(2)]
def say(n,o,w,D,lim):
    for k,kn in enumerate(['people','things']):
        h,t,i,by=found(o,D,k,lim[k]); print(f"{n:6s} {kn}: {h}/{t} there, {i} invented in {len(D['x'])} looks; both {h/max(1,t+i):.3f} |",' '.join(f"{a*(20 if k==0 else 9)}m+ {b[0]}/{b[1]}" for a,b in sorted(by.items())))
    a=D['ways']; ok=(a-w).abs()<.8+.2*torch.minimum(a,w); shut=a<5; print(f"{n:6s} ways right {ok.float().mean():.3f}, of the shut ones {ok[shut].float().mean():.3f} ({shut.float().mean():.2f} are shut)",flush=True)
L=['low','middle','high']
if __name__=='__main__':
    torch.set_num_threads(int(sys.argv[3]) if len(sys.argv)>3 else 6); torch.manual_seed(0); rng=np.random.default_rng(0); t0=time.time(); most=float(sys.argv[2])*60
    # Looks of the island with bushes and grass (GREEN=1) have names that end in _green, those of matches like the official ones as a stream
    # leaves them (LIKE=1 STREAMED=1) in _stream. Matches are played with streamed pictures: ONLY=_stream chooses the limits on those.
    import glob
    green=lambda k:sorted(f[:-6] for e in ('_green','_stream') for f in glob.glob(k+'_*'+e+'.jsonl') if os.path.exists(f[:-6]+'.rgb'))
    left=[f for e in ('_green','_stream') for k in ('train','dev') for f in glob.glob(k+'_*'+e+'.jsonl') if not os.path.exists(f[:-6]+'.rgb')]; left and print('without pictures, left out:',*sorted(left),flush=True)
    streamed=lambda k:[n for n in green(k) if n.endswith(os.environ.get('ONLY','_stream'))]
    alone='ALONE' in os.environ
    use=([] if alone else ['train_'+l+k for l in L for k in ('','2')])+green('train'); T=data(use); NAMES=[n for n in use for _ in range(min(len(open(n+'.jsonl').readlines()),os.path.getsize(n+'.rgb')//(448*1024*3)))]; Dv=data(streamed('dev') if 'ONLY' in os.environ else ([] if alone else ['dev_'+l for l in L])+green('dev')); assert len(Dv['x']),'no looks to choose the limits on'; net=Eye(); old=torch.load(sys.argv[4])['sd'] if len(sys.argv)>4 else {}; net.load_state_dict({**net.state_dict(),**{k:v for k,v in old.items() if k.startswith(('net.','out.','wide.','column.','way'))}}); net=net.to(memory_format=torch.channels_last); print('looks',len(T['x']),'weights',sum(p.numel() for p in net.parameters()),flush=True)
    n=len(T['x']); B=8; some=T['y'].sum((1,2)).numpy()>0; p=np.where(T['hard'],4.,np.where(some,2.,1.)); p=np.where(T['y'][:,1].sum(1).numpy()>0,np.maximum(p,float(os.environ.get('LIES',1))),p)
    if 'ONLY' in os.environ and not alone: s=np.array([n.endswith(os.environ['ONLY']) for n in NAMES]); p=np.where(s,p/p[s].sum(),p/p[~s].sum())
    p/=p.sum(); peak=2e-3; peak=float(os.environ.get('PEAK',peak)); ways_only='WAYS_ONLY' in os.environ
    if ways_only:  # what sees people stays as it is, its norms too; only the part that sees the ways learns
        for q in (*net.net.parameters(),*net.out.parameters()): q.requires_grad_(False)
        p=np.where(T['third'],.3,1.)*np.where((T['ways']<5).float().mean(1).numpy()>.2,2.,1.); p/=p.sum()
    opt=torch.optim.AdamW([q for q in net.parameters() if q.requires_grad],peak,weight_decay=.03); step=0; run=0
    while (t:=time.time()-t0)<most:
        for g in opt.param_groups: g['lr']=peak*min(1,(step+1)/200)*max(.01,.5*(1+np.cos(np.pi*t/most)))
        j=rng.choice(n,B,p=p,replace=False); x=pic(T,j) if 'LIFTS' not in os.environ else torch.from_numpy(np.stack([lifted(np.asarray(T['x'][i][0][T['x'][i][1]])) if rng.random()<.5 else T['x'][i][0][T['x'][i][1]] for i in j])).permute(0,3,1,2).float(); y,off,near,ways=T['y'][j],T['off'][j].clone(),T['near'][j],T['ways'][j]
        if rng.random()<.5:
            x=x.flip(3); f=lambda v:v.view(B,-1,R,C).flip(3).flatten(2); y,off,near=f(y),f(off),f(near); off[:,0]*=-1; ways=ways.flip(1)
        g=torch.from_numpy(rng.uniform(.55,1.35,(B,3,1,1))).float(); l=torch.from_numpy(rng.uniform(-25,25,(B,1,1,1))).float(); m=torch.from_numpy(rng.random((B,1,1,1))<.6).float()
        x=x*(1-m)+m*((x*g+l+(torch.rand_like(x)-.5)*28).clamp(0,255)); net.train(); ways_only and net.net.eval(); o,w=net(norm(x).to(memory_format=torch.channels_last)); keep=(~near)|(y>0)
        z=o[:,:2]; pr=torch.sigmoid(z); fo=F.binary_cross_entropy_with_logits(z,y,reduction='none')*torch.where(y>0,1-pr,pr)**2*torch.where(y>0,4.,1.)
        a=(y.sum(1)>0)[:,None]; loss=(fo*keep).sum()/y.sum().clamp(min=4)+((o[:,2:]-off).abs()*a).sum()/a.sum().clamp(min=1)*.5+F.smooth_l1_loss(10*torch.sigmoid(w),ways)*2.
        if ways_only: loss=F.smooth_l1_loss(10*torch.sigmoid(w),ways)*2.
        opt.zero_grad(); loss.backward(); nn.utils.clip_grad_norm_(net.parameters(),5); opt.step(); step+=1; run=.98*run+.02*loss.item()
        if step%200==0: print(step,round(t),'s loss',round(run,3),flush=True)
    net.eval(); f=lambda j:net(norm(pic(Dv,j)).to(memory_format=torch.channels_last)); o,w=out(f,Dv); lim=limits(o,Dv); torch.save(dict(sd=net.state_dict(),lim=lim),sys.argv[1]); say('dev',o,w,Dv,lim)
    for g in green('test'):
        Tg=data([g]); o,w=out(lambda j:net(norm(pic(Tg,j)).to(memory_format=torch.channels_last)),Tg); say(g,o,w,Tg,lim)
    if alone: sys.exit()
    Te=data(['test_'+l for l in L]); o,w=out(lambda j:net(norm(pic(Te,j)).to(memory_format=torch.channels_last)),Te); say('test',o,w,Te,lim)
    gen=torch.Generator().manual_seed(5)
    def lit(j): x=pic(Te,j); k=len(x); g=torch.rand(k,3,1,1,generator=gen)*.8+.55; l=torch.rand(k,1,1,1,generator=gen)*50-25; return net(norm((x*g+l+(torch.rand(x.shape,generator=gen)-.5)*28).clamp(0,255)))
    o,w=out(lit,Te); say('light',o,w,Te,lim); b=time.time(); 
    with torch.no_grad(): [net(norm(pic(Te,[0]))) for _ in range(10)]
    print('ms a look here',round((time.time()-b)*100,1),'steps',step)
