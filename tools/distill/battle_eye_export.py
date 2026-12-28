"""python battle_eye_export.py EYE.pt OUT.safetensors : folds every norm into its layer, writes halves, and what the net says of three made pictures"""
import sys,torch,json,numpy as np
from safetensors.torch import save_file
from battle_eye import Eye,norm
d=torch.load(sys.argv[1]); net=Eye(); net.load_state_dict(d['sd']); net.eval(); sd={}
for name,l in [(f'net.{i}',l) for i,l in enumerate(net.net)]+[(f'wide.{i}',l) for i,l in enumerate(net.wide)]:
    g=l[1].weight/torch.sqrt(l[1].running_var+l[1].eps); sd[name+'.weight']=l[0].weight*g[:,None,None,None]; sd[name+'.bias']=l[1].bias-l[1].running_mean*g
for n in ('out','column','way0','way1'): m=getattr(net,n); sd[n+'.weight']=m.weight; sd[n+'.bias']=m.bias
sd={k:v.detach().half().contiguous() for k,v in sd.items()}; sd['limits']=torch.tensor(d['lim']); save_file(sd,sys.argv[2])
# the same made pictures as in the test of quick_eye.rs
out=[]
for seed in range(3):
    y,x=np.mgrid[0:448,0:1024]; p=np.stack([(x*(seed+1)+y*3+c*40)%251 for c in range(3)],-1).astype('u1')
    with torch.no_grad(): o,w=net(norm(torch.from_numpy(p.copy()).permute(2,0,1)[None].float()))
    out.append([float(o[0,0].mean()),float(o[0,1].max()),float(o[0,2,900]),float(o[0,3,900]),float((10*torch.sigmoid(w)).mean()),float(10*torch.sigmoid(w)[0,7])])
print(json.dumps(out)); print(d['lim'])
