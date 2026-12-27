"""Teaches the ears of sandbox-game battleground/ears.rs, and sets rules without learning beside them.

    battle_sounds SEED PIECES VOICES SOUNDS/NAME   (example of sandbox-game; VOICES 1, the other family of voices, for the name other)
    python battle_ears.py SOUNDS OUT.safetensors

Names in SOUNDS: train, dev (chooses the limits), test and other (only asked). Every sound is made by our own mixer.
The ears of 2026-12-27: train 131 and 132 (1,500 pieces each), dev 232, test 333, other 434 (600 each).
"""
import json, sys, time
import numpy as np, torch, torch.nn as nn, torch.nn.functional as F
torch.manual_seed(0); np.random.seed(0); torch.set_num_threads(6)
S=sys.argv[1].rstrip('/')+'/'; OUT=sys.argv[2]; SR=32000; HOP=640; NF=1024; KINDS=[('shot',),('run','walk')]
def load(n):
    rows=[json.loads(l) for l in open(S+n+'.jsonl') if l.endswith('\n')]
    a=np.fromfile(S+n+'.pcm','<i2'); k=min(len(rows),len(a)//(2*SR)); rows=rows[:k]; x=a[:k*SR*2].reshape(k,SR,2).astype('f4')/32768
    y=np.zeros((len(rows),2),'f4'); b=np.zeros((len(rows),2),'f4'); own=np.zeros((len(rows),2),bool); far=np.zeros((len(rows),2),'f4')
    for i,r in enumerate(rows):
        for k,ks in enumerate(KINDS):
            hs=[h for h in r['heard'] if h['kind'] in ks]
            own[i,k]=any(h['own'] for h in hs); hs=[h for h in hs if not h['own']]
            if hs: h=max(hs,key=lambda h:h['level']); y[i,k]=1; b[i,k]=h['bearing']; far[i,k]=h['far']
    return x,y,b,own,far
def mel(nm=48,lo=60,hi=15000):
    m=lambda f:2595*np.log10(1+f/700); im=lambda z:700*(10**(z/2595)-1)
    e=im(np.linspace(m(lo),m(hi),nm+2)); f=np.fft.rfftfreq(NF,1/SR)
    return np.maximum(0,np.minimum((f[None]-e[:-2,None])/(e[1:-1]-e[:-2])[:,None],(e[2:,None]-f[None])/(e[2:]-e[1:-1])[:,None])).astype('f4')
M=torch.tensor(mel()); LAG=24
def feats(x):
    out=[]
    for i in range(0,len(x),200):
        w=torch.tensor(x[i:i+200]).permute(0,2,1); n=len(w)
        s=torch.stft(w.reshape(-1,SR),NF,HOP,window=torch.hann_window(NF),return_complex=True).reshape(n,2,NF//2+1,-1)
        p=(s.abs()**2); m=torch.einsum('mf,ncft->ncmt',M,p)
        l=torch.log(m+1e-7); c=s[:,0]*s[:,1].conj(); c=c/(c.abs()+1e-9)
        g=torch.fft.irfft(c,dim=1); g=torch.cat([g[:,-LAG:],g[:,:LAG]],1)      # 48 lags of the phase correlation
        out.append(torch.stack([l.mean(1),l[:,0]-l[:,1],g*4],1))
    return torch.cat(out)
class Ear(nn.Module):
    def __init__(s,c=24):
        super().__init__()
        def b(i,o,st): return nn.Sequential(nn.Conv2d(i,o,3,st,1,bias=False),nn.BatchNorm2d(o),nn.ReLU())
        s.net=nn.Sequential(b(3,c,1),b(c,c,2),b(c,2*c,2),b(2*c,2*c,(2,1)))
        s.pos=nn.Parameter(torch.zeros(1,2*c,6,1)); s.att=nn.Conv1d(12*c,2,1); s.out=nn.Conv1d(12*c,6,1)
    def forward(s,x):
        h=(s.net(x)+s.pos).flatten(1,2); o=s.out(h).reshape(len(x),2,3,-1); a=s.att(h).softmax(-1)
        return (o*a[:,:,None]).sum(-1)      # per kind: is it there, sine and cosine of where
def auc(p,y):
    r=np.argsort(np.argsort(p)); n=y.sum(); return (r[y>0].sum()-n*(n-1)/2)/(n*(len(y)-n))
def err(a,b): return np.abs((a-b+np.pi)%(2*np.pi)-np.pi)*180/np.pi
def say(name,p,ang,d,thr):
    _,y,b,own,_=d; t=[]
    for k,kn in enumerate(['shot','steps']):
        yes=p[:,k]>thr[k]; tp=(yes&(y[:,k]>0)).sum(); pr=tp/max(yes.sum(),1); rc=tp/y[:,k].sum(); m=y[:,k]>0
        e=err(ang[m,k],b[m,k]); lr=(np.sign(np.sin(ang[m,k]))==np.sign(np.sin(b[m,k])))[np.abs(np.sin(b[m,k]))>.26].mean()
        t.append(f"{kn}: auc {auc(p[:,k],y[:,k]):.3f} found {rc:.2f} right {pr:.2f} | off {np.median(e):.0f}deg, side {lr:.2f}, front/back {(np.cos(ang[m,k])*np.cos(b[m,k])>0).mean():.2f}")
    print(f"{name:12s}", ' || '.join(t),flush=True)
def best(p,y):
    o=[]
    for k in range(2):
        c=np.quantile(p[:,k],np.linspace(.02,.98,97)); f=[2*((p[:,k]>t)&(y[:,k]>0)).sum()/((p[:,k]>t).sum()+y[:,k].sum()) for t in c]; o.append(c[int(np.argmax(f))])
    return o
t0=time.time(); D={n:load(n) for n in ['train','dev','test','other']}; X={n:feats(D[n][0]) for n in D}; print('features',round(time.time()-t0),'s')
# Rules: how much the loudness jumps, in low bands for steps and all bands for shots; side from the lag of that moment.
def rule(f):
    l=f[:,0]; rise=(l[:,:,1:]-l[:,:,:-1]); a=rise.mean(1); s=rise[:,:14].mean(1)-0.6*rise[:,24:].mean(1)
    p=torch.stack([a.max(1)[0]+.15*l.mean(1).max(1)[0],s.max(1)[0]],1).numpy(); ang=[]
    for z in (a,s):
        t=z.argmax(1)+1; g=f[torch.arange(len(f)),2][torch.arange(len(f)),:,t]; lag=(g.argmax(1)-LAG).numpy()
        ang.append(np.arcsin(np.clip(lag/(0.0875/343*SR*2.57),-1,1)))
    return p,np.stack(ang,1)
pd,_=rule(X['dev']); th=best(pd,D['dev'][1])
sg=1
p,a=rule(X['dev']); m=D['dev'][1][:,0]>0; sg=np.sign((np.sin(a[m,0])*np.sin(D['dev'][2][m,0])).sum()) or 1
for n in ['test','other']: p,a=rule(X[n]); say('rules '+n,p,a*sg,D[n],th)
mu,sd=X['train'].mean((0,2,3),keepdim=True),X['train'].std((0,2,3),keepdim=True); N={n:(X[n]-mu)/sd for n in X}
y,b=torch.tensor(D['train'][1]),torch.tensor(D['train'][2]); net=Ear(); E=14; opt=torch.optim.AdamW(net.parameters(),2e-3,weight_decay=.02); B=48
sch=torch.optim.lr_scheduler.OneCycleLR(opt,4e-3,total_steps=E*(len(y)//B)); print('weights',sum(q.numel() for q in net.parameters()))
for e in range(E):
    net.train(); o=torch.randperm(len(y))
    for i in range(0,len(y)//B*B,B):
        j=o[i:i+B]; x=N['train'][j].clone(); yy,bb=y[j],b[j].clone(); fl=torch.rand(len(j))<.5     # ears exchanged: everything mirrored
        x[fl,1]*=-1; x[fl,2]=torch.roll(torch.flip(x[fl,2],[1]),1,1); bb[fl]*=-1
        x[:,0]+=torch.randn(len(j),1,1)*.3+torch.randn(len(j),48,1)*.25; q=torch.roll(x,int(torch.randint(-10,10,(1,))),3)
        r=net(q); ang=1-F.cosine_similarity(r[:,:,1:],torch.stack([bb.sin(),bb.cos()],2),dim=2)
        loss=F.binary_cross_entropy_with_logits(r[:,:,0],yy)+(ang*yy).sum()/yy.sum(); opt.zero_grad(); loss.backward(); opt.step(); sch.step()
net.eval()
def run(n):
    with torch.no_grad(): r=torch.cat([net(N[n][i:i+200]) for i in range(0,len(N[n]),200)]).numpy()
    return r[:,:,0],np.arctan2(r[:,:,1],r[:,:,2])
th=best(run('dev')[0],D['dev'][1])
for n in ['test','other']: p,a=run(n); say('net '+n,p,a,D[n],th)
p,a=run('test'); _,y1,_,own,far=D['test']
for w,s in [('own steps too',own[:,1]),('player still',~own[:,1])]: print(w,int(s.sum()),'pieces, foreign steps auc',round(auc(p[s,1],y1[s,1]),3))
from safetensors.torch import save_file; sd_={k:v.contiguous().float() for k,v in net.state_dict().items() if 'num_batches' not in k}; sd_.update(mu=mu,sd=sd,limits=torch.tensor(np.array(th),dtype=torch.float32)); save_file(sd_,OUT); print('all',round(time.time()-t0),'s')
