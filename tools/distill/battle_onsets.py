"""Teaches the ears of sandbox-game battleground/onsets.rs: of every beginning of a sound what it is, from where, how far.

    battle_sounds SEED PIECES VOICES SOUNDS/NAME   (example of sandbox-game; VOICES 1, the other family of voices, for the name other)
    python battle_onsets.py table NAME             in the folder of the sounds, for every name (side by side): cuts the beginnings out
    python battle_onsets.py teach OUT.safetensors TRAIN...      dev chooses the limits, test and other are only asked
    python battle_onsets.py ask NAME SAID.jsonl    what battle_ears_say of the program said, by the same count

The old ears name one direction for every kind of sound: of two who shoot at once they found 46 %, of four 23 %. A rule that takes the lag of
every beginning finds 78 to 99 % and invents one or two in every second. The net chooses among those beginnings.
Directions are those the sound seems to come from: out of a house it is the door. Since houses have two storeys it also says below, level or above.
Taught on sounds of the field (battle_sounds ... field) it also says of a step what it was on, and how far is then what it is for that floor.
"""
import json,sys,time,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
from safetensors.torch import save_file
SR=32000; HR=.0875/343*SR
def load(n):
    rows=[json.loads(l) for l in open(n+'.jsonl')]; a=np.fromfile(n+'.pcm','<i2'); k=min(len(rows),len(a)//(2*SR)); return a[:k*2*SR].reshape(k,SR,2).astype('f4')/32768,rows[:k]
fold=lambda b:np.arcsin(np.clip(np.sin(b),-1,1))
FLOORS=['soil','wood','steel','concrete','tile','asphalt','grass','leaves','gravel','sand','mud','puddle']
KIND={'shot':0,'run':1,'walk':1,'reload':2,'pin':3}
def sources(row,kind,reach,merge=np.radians(12),least=.012):
    """who made this kind of sound: [folded angle, metres, sounds, level], those from nearly the same side as one"""
    g={}
    for h in row['heard']:
        if not h['own'] and KIND.get(h['kind'])==kind and h['far']<reach and h['level']>least and 0<=h['at']<SR-1600: g.setdefault(h['by'],[]).append(h)
    s=sorted([(fold(hs[0]['seems']),np.median([h['far'] for h in hs]),len(hs),max(h['level'] for h in hs)) for hs in g.values()]); out=[]
    for a in s:
        if out and a[0]-out[-1][0]<merge: out[-1]=max(out[-1],a,key=lambda v:v[3])
        else: out.append(a)
    return out
def score(rows,said,kind=0,reach=150,off=np.radians(15),still=True,name=''):
    """said: for each row [(folded angle, metres)...]"""
    by={}; inv=[0,0]; far=[]
    for r,p in zip(rows,said):
        if still and r['turn']!=0: continue
        t=sources(r,kind,reach); left=list(p); n=min(len(t),4); b=by.setdefault(n,[0,0,0,0]); b[2]+=1
        for a in sorted(t,key=lambda v:-v[3]):
            b[1]+=1; j=[q for q in left if abs(q[0]-a[0])<off]
            if j: q=min(j,key=lambda q:abs(q[0]-a[0])); left.remove(q); b[0]+=1; far.append(abs(np.log(q[1]/a[1]))<np.log(1.5))
        inv[0]+=len(left); inv[1]+=1; b[3]+=len(left)
    print(f"{name:26s} "+' | '.join(f"{n} there: found {b[0]}/{b[1]} ({b[0]/max(b[1],1):.2f}) invented {b[3]/b[2]:.2f} a piece" for n,b in sorted(by.items()))+f" | distance {np.mean(far):.2f}",flush=True)
    h=sum(b[0] for b in by.values()); t=sum(b[1] for b in by.values()); return h/(t+inv[0])
HOP=160; A=512; B=1280; PRE=80; NB=24; LAG=24
def mel(n,nm=NB,lo=100,hi=15000):
    m=lambda f:2595*np.log10(1+f/700); im=lambda z:700*(10**(z/2595)-1); e=im(np.linspace(m(lo),m(hi),nm+2)); f=np.fft.rfftfreq(n,1/SR)
    return np.maximum(0,np.minimum((f[None]-e[:-2,None])/(e[1:-1]-e[:-2])[:,None],(e[2:,None]-f[None])/(e[2:]-e[1:-1])[:,None])).astype('f4')
N1,N2=1024,2048; M1,M2=mel(N1),mel(N2)
def high(x,k=.26):   # x [.., n]: what is above about 1.5 kHz
    from scipy.signal import lfilter
    return x-lfilter([k],[1,k-1],x,axis=0)
def onsets(x,least=.45,floor=-15.5,apart=3):
    """x [n,2] -> samples at which something begins, from the rise of either ear above 1.5 kHz and of the whole"""
    out=np.zeros(len(x)//HOP)
    for sig,w in ((high(x),1.),(x,1.)):
        p=np.log((sig[:len(x)//HOP*HOP]**2).reshape(-1,HOP,2).mean(1)+1e-9); q=np.concatenate([np.full((3,2),-20.),p]); before=np.minimum(np.minimum(q[:-3],q[1:-2]),q[2:-1])[:len(p)]
        rise=np.where(p>floor,p-before,0).max(1)*w; out=np.maximum(out,rise)
    c=[i for i in range(len(out)) if out[i]>least and out[i]>=out[max(0,i-1):i+2].max()]; keep=[]
    for i in sorted(c,key=lambda i:-out[i]):
        if all(abs(i-j)>=apart for j in keep): keep.append(i)
    return sorted(keep)
def gcc(l,r,n):
    s=np.fft.rfft(l,n)*np.conj(np.fft.rfft(r,n)); s=s/(np.abs(s)+1e-9); f=np.fft.rfftfreq(n,1/SR); s[(f<150)|(f>9000)]=0; g=np.fft.irfft(s,n); return np.concatenate([g[-LAG:],g[:LAG+1]])
def feature(x,i):
    """what is heard around hop i: [24 bands x (first 16 ms, 40 ms, before), ears apart x 2, both lags]"""
    t=i*HOP-PRE; pad=np.zeros((A+PRE,2),'f4'); y=np.concatenate([pad,x,np.zeros((B,2),'f4')]); t+=A+PRE; a=y[t:t+A]; b=y[t:t+B]; c=y[t-A:t]
    wa,wb=np.hanning(A)[:,None],np.hanning(B)[:,None]; Pa=np.abs(np.fft.rfft(a*wa,N1,axis=0))**2; Pb=np.abs(np.fft.rfft(b*wb,N2,axis=0))**2; Pc=np.abs(np.fft.rfft(c*wa,N1,axis=0))**2
    La,Lb,Lc=[np.log(m@p+1e-6) for m,p in ((M1,Pa),(M2,Pb),(M1,Pc))]; new=np.log(np.maximum(M1@Pa-M1@Pc,0)+1e-5)
    return np.concatenate([La.mean(1),Lb.mean(1),Lc.mean(1),La[:,0]-La[:,1],new[:,0]-new[:,1],gcc(a[:,0]*wa[:,0],a[:,1]*wa[:,0],N1)*4,gcc(b[:,0],b[:,1],N2)*4]).astype('f4')
def label(row,i,tol=(-3,9)):
    """the loudest sound that begins there: kind (0 none, 1 shot, 2 steps, 3 loading, 4 pin, 5 own or a blast), direction, metres"""
    t=i*HOP/SR*1000; best=None
    for h in row['heard']:
        d=h['at']/SR*1000-t
        if tol[0]-5<d<tol[1] and h['level']>.004 and (best is None or h['level']>best['level']): best=h
    if best is None: return 0,0.,1.,1,-1
    if best['own'] or best['kind'] not in KIND: return 5,0.,max(best['far'],1.),1,-1
    return KIND[best['kind']]+1,best['seems'],max(best['far'],1.),(0 if best['rises']<-.2 else 2 if best['rises']>.2 else 1),FLOORS.index(best['floor']) if KIND[best['kind']]==1 and 'floor' in best else -1
def table(n):
    import os
    if os.path.exists(n+'.npz'): z=np.load(n+'.npz'); return [z[c] for c in 'fphkbdug'] if 'g' in z else [*[z[c] for c in 'fphkbdu'],np.full(len(z['k']),-1)]
    x,rows=load(n); F,P,H,K_,Bb,D,U,G=[],[],[],[],[],[],[],[]
    for j,(s,r) in enumerate(zip(x,rows)):
        for i in onsets(s): k,b,d,u,g=label(r,i); F.append(feature(s,i)); P.append(j); H.append(i); K_.append(k); Bb.append(b); D.append(d); U.append(u); G.append(g)
    out=[np.array(v) for v in (F,P,H,K_,Bb,D,U,G)]; np.savez(n+'.npz',**dict(zip('fphkbdug',out))); return out
torch.manual_seed(0); torch.set_num_threads(5); mid=(np.arange(36)+.5)*2*np.pi/36-np.pi; mt=torch.tensor(mid,dtype=torch.float32); W=5*NB+2*(2*LAG+1)
class Net(nn.Module):
    def __init__(s,h=128): super().__init__(); s.a=nn.Linear(W,h); s.b=nn.Linear(h,h); s.c=nn.Linear(h,6+1+36+3)
    def forward(s,x): h=F.relu(s.a(x)); h=h+F.relu(s.b(h)); return s.c(h)
def mirror(x,b): y=x.clone(); y[:,3*NB:5*NB]*=-1; y[:,5*NB:5*NB+2*LAG+1]=x[:,5*NB:5*NB+2*LAG+1].flip(1); y[:,5*NB+2*LAG+1:]=x[:,5*NB+2*LAG+1:].flip(1); return y,-b
def soft(b): d=(mt[None]-b[:,None]+np.pi)%(2*np.pi)-np.pi; w=torch.exp(-(d/.13)**2/2); return w/w.sum(1,keepdim=True)
def group(items,merge=np.radians(14)):
    """beginnings of one kind -> who made them: angles that lie together, each weighed by how sure it is"""
    out=[]
    for a,d,w in sorted(items,key=lambda v:-v[2]):
        for g in out:
            if abs(g[0]-a)<merge: s=g[2]+w; g[0]+=(a-g[0])*w/s; g[1]=np.exp(np.log(g[1])+(np.log(d)-np.log(g[1]))*w/s); g[2]=s; g[3]+=1; break
        else: out.append([a,d,w,1])
    return out
def pieces(p,r,n,limit,few=0.):
    P=torch.softmax(torch.tensor(r[:,:6]),1).numpy(); out=[{0:[],1:[],2:[],3:[]} for _ in range(n)]
    c=np.exp(r[:,7:43]-r[:,7:43].max(1,keepdims=True)); side=np.sin(mid); ang=np.zeros(len(r)); m=np.abs(np.sin(mid)[None]-np.sin(mid)[c.argmax(1)][:,None])<.3; ang=np.arcsin(np.clip((c*m*side).sum(1)/(c*m).sum(1),-1,1))
    for j,q,a,d in zip(p,P,ang,np.exp(r[:,6]*3)):
        for k in range(4):
            if q[k+1]>limit[k]: out[j][k].append((a,float(d),float(q[k+1])))
    return [{k:[(g[0],g[1]) for g in group(v)] for k,v in o.items()} for o in out]
def under(x,g):
    """what a step was on, from the loudness of the first moment alone: what comes after it says hardly more (.47 and .48 of 12, 2027-01-02)"""
    x,g=x[g>=0][:,:3*NB],g[g>=0].long(); mu,sd=x.mean(0),x.std(0)+1e-3; h=96; net=nn.Sequential(nn.Linear(3*NB,h),nn.ReLU(),nn.Dropout(.2),nn.Linear(h,h),nn.ReLU(),nn.Dropout(.2),nn.Linear(h,len(FLOORS)))
    E_,B_=25,256; opt=torch.optim.AdamW(net.parameters(),2e-3,weight_decay=.05); sch=torch.optim.lr_scheduler.OneCycleLR(opt,4e-3,total_steps=E_*(len(x)//B_+1)); w=1/torch.bincount(g,minlength=len(FLOORS)).clamp(min=50).float().sqrt(); w=w/w.mean()
    for e in range(E_):
        o=torch.randperm(len(x))
        for i in range(0,len(x),B_): j=o[i:i+B_]; l=F.cross_entropy(net((x[j]+torch.randn(len(j),1)*.5-mu)/sd),g[j],weight=w,label_smoothing=.05); opt.zero_grad(); l.backward(); opt.step(); sch.step()
    net.eval(); s=net.state_dict(); return (lambda f:net((torch.tensor(f[:,:3*NB])-mu)/sd).detach().numpy()),{**{f'on.{a}.{k}':s[f'{b}.{k}'].contiguous() for a,b in (('a',0),('b',3),('c',6)) for k in ('weight','bias')},'on.mu':mu.float(),'on.sd':sd.float()}
def teach(out,names):
    t0=time.time(); T=[table(n) for n in names]; x,k,b,d,u,g=[torch.tensor(np.concatenate([t[i] for t in T])) for i in (0,3,4,5,6,7)]; b,d=b.float(),d.float(); mu,sd=x.mean(0),x.std(0)+1e-3
    mu[3*NB:]=0; floors=bool((g>=0).any()); net=Net(192 if floors else 128); E_,B_=14,128; opt=torch.optim.AdamW(net.parameters(),2e-3,weight_decay=.02); sch=torch.optim.lr_scheduler.OneCycleLR(opt,4e-3,total_steps=E_*(len(x)//B_+1)); cw=torch.tensor([1.,1.5,1.5,1.5,1.5,1.])
    for e in range(E_):
        o=torch.randperm(len(x)); net.train()
        for i in range(0,len(x),B_):
            j=o[i:i+B_]; xx,bb=x[j],b[j]; xf,bf=mirror(xx,bb); f=(torch.rand(len(j))<.5); xx=torch.where(f[:,None],xf,xx); bb=torch.where(f,bf,bb); xx=(xx-mu)/sd; xx[:,:3*NB]+=torch.randn(len(j),1)*.08; r=net(F.dropout(xx,.05)); kk=k[j]; y=((kk>0)&(kk<5)).float()
            l=F.cross_entropy(r[:,:6],kk,weight=cw)-((soft(bb)*r[:,7:43].log_softmax(1)).sum(1)*y).mean()+(F.smooth_l1_loss(r[:,6],torch.log(d[j])/3,reduction='none')*y).mean()*2+(F.cross_entropy(r[:,43:46],u[j].long(),weight=torch.tensor([1.5,1.,4.]),reduction='none')*y).mean()*.5
            opt.zero_grad(); l.backward(); opt.step(); sch.step()
    net.eval(); say=lambda f:np.concatenate([net((torch.tensor(f[i:i+4096])-mu)/sd).detach().numpy() for i in range(0,len(f),4096)])
    z=table('dev'); r=say(z[0]); _,rows=load('dev'); lim=[]; import io,contextlib
    for kk,reach in ((0,150),(1,40),(2,40),(3,40)):
        with contextlib.redirect_stdout(io.StringIO()): s=[(score(rows,[q[kk] for q in pieces(z[1],r,len(rows),[c]*4)],kk,reach),c) for c in np.linspace(.2,.9,15)]
        lim.append(float(max(s)[1]))
    onto,more=under(x,g) if floors else (None,{})
    save_file({**more,**{k:v.contiguous() for k,v in net.state_dict().items()},'mu':mu.float(),'sd':sd.float(),'limits':torch.tensor(lim,dtype=torch.float32)},out); print(len(x),'beginnings, limits',np.round(lim,2),'kinds right on dev',round(float((r[:,:6].argmax(1)==z[3]).mean()),3),round(time.time()-t0),'s')
    for n in ('test','other'):
        z=table(n); r=say(z[0]); _,rows=load(n); m=(z[3]>0)&(z[3]<3); a=r[:,43:46].argmax(1); print(n,'below, level, above: found',[round(float((a[m&(z[6]==c)]==c).mean()),2) for c in range(3)],'said rightly',[round(float((z[6][m&(a==c)]==c).mean()),2) for c in range(3)],[int((m&(z[6]==c)).sum()) for c in range(3)]); s=pieces(z[1],r,len(rows),lim)
        if floors:
            s_=(z[7]>=0); said_,true_=onto(z[0][s_]).argmax(1),z[7][s_]; near=z[5][s_]<20; print(n,'floors right',round(float((said_==true_).mean()),3),'within 20 m',round(float((said_==true_)[near].mean()),3),{f:(round(float((said_==i)[true_==i].mean()),2),int((true_==i).sum())) for i,f in enumerate(FLOORS)}); e=np.abs(r[s_][:,6]*3-np.log(z[5][s_])); print('   how far, within half as much again',round(float((e<np.log(1.5)).mean()),3))
            C=np.zeros((12,12),int); np.add.at(C,(true_,said_),1); print(C)
        for kk,kn,reach in ((0,'shots',150),(1,'steps',40),(2,'loading',40),(3,'pins',40)): print('both',round(score(rows,[q[kk] for q in s],kk,reach,name=f'{n} {kn} each beginning'),3))
if __name__=='__main__':
    what,a=sys.argv[1],sys.argv[2:]
    if what=='table': print(a[0],table(a[0])[0].shape)
    elif what=='teach': teach(a[0],a[1:])
    else:
        rows=[json.loads(l) for l in open(a[0]+'.jsonl')]; said=[json.loads(l) for l in open(a[1])]
        for k,kn,reach in ((0,'shots',150),(1,'steps',40)): print('both',round(score(rows[:len(said)],[[(s,m) for kk,s,m in q if kk==k] for q in said],k,reach,name=f'{a[0]} {kn} the program'),3))
