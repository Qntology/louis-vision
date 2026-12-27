"""Teaches the advice for fights (sandbox-game battleground/advice.rs) from what the teacher from above found.

    battle_teach FIRST TIMES FUTURES LOOKED.jsonl [ADVICE.json]        (example of sandbox-game)
    python battle_advice.py ADVICE.json LOOKED.jsonl...

The pupil gets only what the player sensed. It foretells how much better or worse than the rules every order ends (the
worth of an order less the worth of the rules at the same choice), so that what is good about the place itself does not
count. Whole fights are kept apart: a fifth of the seeds chooses the margin and says what the advice would have brought.
"""
import json,sys,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
torch.manual_seed(0); torch.set_num_threads(3)
import os; HID,DROP,STEPS=int(os.environ.get('HID',24)),float(os.environ.get('DROP',.3)),int(os.environ.get('STEPS',1000))
rows=[json.loads(l) for p in sys.argv[2:] for l in open(p) if l.endswith('\n')]; x=np.array([r['knew'] for r in rows],'f4'); w=np.array([r['worth'] for r in rows],'f4'); seed=np.array([r['seed'] for r in rows]); level=np.array([r['level'] for r in rows])
NAMES=['usual','left','right','back','on','step_left','step_right','watch','down']; better=w-w[:,:1]; fold=seed%5; out=np.zeros_like(better)
print(len(rows),'choices of',len(set(seed)),'fights; mean worth beside the rules:',{n:round(float(v),3) for n,v in zip(NAMES,better.mean(0))}); print('the best order known afterwards (too good, chance is in it):',round(float(better.max(1).mean()),3))
# The world in a mirror is as good a teacher: what lies right lies left, and the orders change sides.
flip=np.ones(39,'f4'); flip[[5,7,20,26,32]]=-1; turn=np.arange(39); turn[34:38]=[37,36,35,34]; swap=[0,2,1,3,4,6,5,7,8]; mirror=lambda v:(v*flip)[:,turn]
def last(v): v=v.copy(); k=np.round(v[:,38]*9).astype(int); v[:,38]=np.array(swap)[k]/9; return v
def teach(on,seeds=3):
    all_=np.concatenate([x[on],last(mirror(x[on]))]); mu,sd=all_.mean(0),all_.std(0)+1e-2; X=torch.tensor((all_-mu)/sd); Y=torch.tensor(np.concatenate([better[on],better[on][:,swap]])); nets=[]; ids=np.arange(len(all_))
    for s in range(seeds):
        torch.manual_seed(s); net=nn.Sequential(nn.Linear(x.shape[1],HID),nn.Tanh(),nn.Dropout(DROP),nn.Linear(HID,9)); nn.init.zeros_(net[-1].weight); opt=torch.optim.AdamW(net.parameters(),3e-3,weight_decay=.3); steps=STEPS; sch=torch.optim.lr_scheduler.OneCycleLR(opt,3e-3,total_steps=steps)
        for _ in range(steps): j=torch.tensor(np.random.default_rng(s*steps+_).choice(ids,256)); l=F.mse_loss(net(X[j]+torch.randn(256,x.shape[1])*.05)[:,1:],Y[j][:,1:]); opt.zero_grad(); l.backward(); opt.step(); sch.step()
        nets.append(net.eval())
    return mu,sd,nets
def say(mu,sd,nets,xx):
    f=lambda v:torch.stack([n(torch.tensor((v-mu)/sd)) for n in nets]).mean(0).numpy()
    with torch.no_grad(): return f(xx)
for k in range(5): out[fold==k]=say(*teach(fold!=k,1),x[fold==k])
out[:,0]=0; best=out[:,1:].argmax(1)+1; gain=out[np.arange(len(out)),best]; got=better[np.arange(len(out)),best]
print('on fights not learned from: part of the difference foretold',round(float(1-((better-out)[:,1:]**2).sum()/(better[:,1:]**2).sum()),3)); table=[]
for m in [0,.02,.04,.06,.08,.1,.15,.2,.3]:
    use=gain>m; per=np.array([ (got*use)[seed==s].sum() for s in sorted(set(seed))]); table.append((float((got*use).mean()),m)); print(f"margin {m:.2f}: advises at {use.mean():.2f} of the choices, brings {(got*use).mean():+.4f} a choice (off by {per.std()/len(per)**.5*len(per)/len(seed):.4f})",{l:round(float((got*use)[level==l].mean()),3) for l in ('low','middle','high')},{n:int((best[use]==i).sum()) for i,n in enumerate(NAMES) if i})
margin=max(table)[1]; mu,sd,nets=teach(np.ones(len(x),bool)); W1=np.concatenate([np.concatenate([n[0].weight.detach().numpy(),n[0].bias.detach().numpy()[:,None]],1) for n in nets]); W2=np.concatenate([n[-1].weight.detach().numpy() for n in nets],1)/len(nets); b2=sum(n[-1].bias.detach().numpy() for n in nets)/len(nets); W2[0]=0; b2[0]=0
r=lambda a:np.round(np.asarray(a,'f8'),4).tolist(); json.dump(dict(mean=r(mu),spread=r(sd),first=r(W1),second=r(np.concatenate([W2,b2[:,None]],1)),margin=margin),open(sys.argv[1],'w')); print('margin',margin)
