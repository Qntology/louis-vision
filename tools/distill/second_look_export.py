"""python second_look_export.py SECOND.pt OUT.safetensors LIMIT FIRST : folds every norm into its layer; prints what the net says of three made pictures.
FIRST: how much the first eye's own certainty counts beside it."""
import sys,json,numpy as np,torch
from safetensors.torch import save_file
from second_look import Twice,cut
d=torch.load(sys.argv[1]); net=Twice(); net.load_state_dict(d['sd']); net.eval(); sd={}
for i,l in enumerate(net.net):
    g=l[1].weight/torch.sqrt(l[1].running_var+l[1].eps); sd[f'net.{i}.weight']=l[0].weight*g[:,None,None,None]; sd[f'net.{i}.bias']=l[1].bias-l[1].running_mean*g
for n in ('a','b'): m=getattr(net,n); sd[n+'.weight']=m.weight; sd[n+'.bias']=m.bias
sd={k:v.detach().half().contiguous() for k,v in sd.items()}; sd['limit']=torch.tensor([float(sys.argv[3]),float(sys.argv[4])]); save_file(sd,sys.argv[2])
out=[]
for seed in range(3):  # the made pictures of the test in second_look.rs
    y,x=np.mgrid[0:448,0:1024]; p=np.stack([(x*(seed+1)+y*3+c*40)%251 for c in range(3)],-1).astype('u1')
    with torch.no_grad(): out.append([float(net(torch.from_numpy(cut(p,a,b).copy())[None].float()/127.5-1)) for a,b in ((512.,300.),(10.,140.),(1015.,570.))])
print(json.dumps(out))
