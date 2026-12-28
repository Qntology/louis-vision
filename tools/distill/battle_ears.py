"""Teaches the ears of sandbox-game battleground/ears.rs: shots, steps, loading, pins; how likely every direction is; how far.

    battle_sounds SEED PIECES VOICES SOUNDS/NAME   (example of sandbox-game; VOICES 1, the other family of voices, for the name other)
    python battle_ears.py SOUNDS OUT.safetensors

Names in SOUNDS: train, dev (chooses the limits), test and other (only asked). Every sound is made by our own mixer.
A still head cannot tell front from back; hearing.rs puts together what several turns of the head say.
"""
import json,sys,time,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
from safetensors.torch import save_file
torch.manual_seed(0); np.random.seed(0); torch.set_num_threads(4)
S=sys.argv[1].rstrip('/')+'/'; OUT=sys.argv[2]; SR=32000; HOP=640; NF=1024; NAMES=['shots','steps','loading','pins']; KINDS=[('shot',),('run','walk'),('reload',),('pin',)]; K=len(KINDS); NB=36; LAG=24
mid=(np.arange(NB)+.5)*2*np.pi/NB-np.pi; t0=time.time(); wrap=lambda a:(a+np.pi)%(2*np.pi)-np.pi
def labels(rows,start,end):        # the loudest foreign sound of every kind that arrives between the two samples
    k=len(rows); y=np.zeros((k,K),'f4'); b=np.zeros((k,K),'f4'); far=np.ones((k,K),'f4')
    for i,r in enumerate(rows):
        for j,ks in enumerate(KINDS):
            hs=[h for h in r['heard'] if h['kind'] in ks and not h['own'] and start[i]<=h['at']<=end[i]]
            if hs: h=max(hs,key=lambda h:h['level']); y[i,j]=1; b[i,j]=h.get('seems',h['bearing']); far[i,j]=h['far']
    return y,b,far
def load(n):
    rows=[json.loads(l) for l in open(S+n+'.jsonl') if l.endswith('\n')]; a=np.fromfile(S+n+'.pcm','<i2'); k=min(len(rows),len(a)//(2*SR)); rows=rows[:k]
    x=a[:k*SR*2].reshape(k,SR,2).astype('f4')/32768; y,b,far=labels(rows,np.full(k,-SR),np.full(k,SR)); return x,y,b,far,rows
def cut(x,rows,rng):               # an act holds the head still for a third of a second to a second: the piece stands at the end, with silence before it
    out=np.zeros_like(x); n=(rng.uniform(.3,1,len(x))*SR).astype(int); a=(rng.random(len(x))*(SR-n)).astype(int)
    for i in range(len(x)): out[i,SR-n[i]:]=x[i,a[i]:a[i]+n[i]]
    return (out,*labels(rows,a-SR//50,a+n-SR//25))
def mel(nm=48,lo=60,hi=15000):
    m=lambda f:2595*np.log10(1+f/700); im=lambda z:700*(10**(z/2595)-1); e=im(np.linspace(m(lo),m(hi),nm+2)); f=np.fft.rfftfreq(NF,1/SR)
    return np.maximum(0,np.minimum((f[None]-e[:-2,None])/(e[1:-1]-e[:-2])[:,None],(e[2:,None]-f[None])/(e[2:]-e[1:-1])[:,None])).astype('f4')
M=torch.tensor(mel())
def feats(x):
    out=[]
    for i in range(0,len(x),200):
        w=torch.tensor(x[i:i+200]).permute(0,2,1); n=len(w); s=torch.stft(w.reshape(-1,SR),NF,HOP,window=torch.hann_window(NF),return_complex=True).reshape(n,2,NF//2+1,-1)
        l=torch.log(torch.einsum('mf,ncft->ncmt',M,s.abs()**2)+1e-7); c=s[:,0]*s[:,1].conj(); c=c/(c.abs()+1e-9); g=torch.fft.irfft(c,dim=1); g=torch.cat([g[:,-LAG:],g[:,:LAG]],1)
        out.append(torch.stack([l.mean(1),l[:,0]-l[:,1],g*4],1))
    return torch.cat(out)
class Ear(nn.Module):
    def __init__(s,c=24):
        super().__init__(); b=lambda i,o,st:nn.Sequential(nn.Conv2d(i,o,3,st,1,bias=False),nn.BatchNorm2d(o),nn.ReLU())
        s.net=nn.Sequential(b(3,c,1),b(c,c,2),b(c,2*c,2),b(2*c,2*c,(2,1))); s.pos=nn.Parameter(torch.zeros(1,2*c,6,1)); s.att=nn.Conv1d(12*c,K,1); s.out=nn.Conv1d(12*c,K*(2+NB),1)
    def forward(s,x):
        h=(s.net(x)+s.pos).flatten(1,2); return (s.out(h).reshape(len(x),K,2+NB,-1)*s.att(h).softmax(-1)[:,:,None]).sum(-1)
def soft(b): d=(torch.tensor(mid,dtype=torch.float32)[None,None]-b[:,:,None]+np.pi)%(2*np.pi)-np.pi; w=torch.exp(-(d/.2)**2/2); return w/w.sum(-1,keepdim=True)
def auc(p,y): r=np.argsort(np.argsort(p)); n=y.sum(); return (r[y>0].sum()-n*(n-1)/2)/(n*(len(y)-n))
if __name__=='__main__':
    D={n:load(n) for n in ['train','dev','test','other']}; rng=np.random.default_rng(0); x,y,b,far,rows=D['train']; sets=[(x,y,b,far)]+[cut(x,rows,rng) for _ in range(4)]
    C={n:cut(D[n][0],D[n][4],np.random.default_rng(1)) for n in ('dev','test','other')}
    T=[(feats(t[0]),*(torch.tensor(v) for v in t[1:])) for t in sets]; mu=torch.stack([t[0].mean((0,2,3),keepdim=True) for t in T]).mean(0); sd=torch.stack([t[0].std((0,2,3),keepdim=True) for t in T]).mean(0); T=[((t[0]-mu)/sd,*t[1:]) for t in T]
    N={n:(feats(D[n][0])-mu)/sd for n in C}; NC={n:(feats(C[n][0])-mu)/sd for n in C}; print('sounds ready',round(time.time()-t0),'s',{k:int(v) for k,v in zip(NAMES,y.sum(0))},flush=True); y=torch.tensor(y)
    net=Ear(); E,B=20,48; opt=torch.optim.AdamW(net.parameters(),2e-3,weight_decay=.02); sch=torch.optim.lr_scheduler.OneCycleLR(opt,4e-3,total_steps=E*(len(y)//B)); per=y.sum(0).clamp(min=1)/len(y)
    for e in range(E):
        net.train(); o=torch.randperm(len(y)); src,yt,bt,ft=T[e%5]
        for i in range(0,len(y)//B*B,B):
            j=o[i:i+B]; x=src[j].clone(); yy,bb,far=yt[j],bt[j].clone(),ft[j]; fl=torch.rand(len(j))<.5; x[fl,1]*=-1; x[fl,2]=torch.roll(torch.flip(x[fl,2],[1]),1,1); bb[fl]*=-1
            x[:,0]+=torch.randn(len(j),1,1)*.1+torch.randn(len(j),48,1)*.2; r=net(x); w=1/per.sqrt()/3
            l=(F.binary_cross_entropy_with_logits(r[:,:,0],yy,reduction='none').mean(0)*2).sum()-(((soft(bb)*r[:,:,2:].log_softmax(-1)).sum(-1)*yy).sum(0)/B*w).sum()+((F.smooth_l1_loss(r[:,:,1],torch.log(far.clamp(min=1))/3,reduction='none')*yy).sum(0)/B*w).sum()
            opt.zero_grad(); l.backward(); opt.step(); sch.step()
    net.eval()
    def run(x):
        with torch.no_grad(): return torch.cat([net(x[i:i+200]) for i in range(0,len(x),200)]).numpy()
    r=np.concatenate([run(N['dev']),run(NC['dev'])]); yd=np.concatenate([D['dev'][1],C['dev'][1]]); lim=[]
    for k in range(K): c=np.quantile(r[:,k,0],np.linspace(.02,.995,99)); f=[2*((r[:,k,0]>t)&(yd[:,k]>0)).sum()/((r[:,k,0]>t).sum()+yd[:,k].sum()) for t in c]; lim.append(float(c[int(np.argmax(f))]))
    for n,data,said in [('test',D['test'],N['test']),('short',C['test'],NC['test']),('other',D['other'],N['other'])]:
        r=run(said); yy,bb,ff=data[1:4]
        for k,kn in enumerate(NAMES):
            m=yy[:,k]>0; yes=r[:,k,0]>lim[k]; a=mid[r[m,k,2:].argmax(-1)]; e=np.minimum(np.abs(wrap(a-bb[m,k])),np.abs(wrap(np.pi-a-bb[m,k])))*57.3; d=np.exp(r[m,k,1]*3)
            print(f"{n:6s}{kn:8s} {int(m.sum()):4d}: auc {auc(r[:,k,0],yy[:,k]):.3f} found {(yes&m).sum()/m.sum():.2f} right {(yes&m).sum()/max(yes.sum(),1):.2f} | direction, front and back folded: off {np.median(e):.0f} deg | front/back {(np.cos(a)*np.cos(bb[m,k])>0).mean():.2f} | distance within 1.5 times {(np.abs(np.log(d/ff[m,k]))<np.log(1.5)).mean():.2f}",flush=True)
    sd_={k:v.contiguous().float() for k,v in net.state_dict().items() if 'num_batches' not in k}; sd_.update(mu=mu,sd=sd,limits=torch.tensor(lim)); save_file(sd_,OUT); print('all',round(time.time()-t0),'s')
