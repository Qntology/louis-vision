"""Train, score and export the column reader of `sandbox-game`'s `LearnedView`.

Vectors named `raw*` are the tower's own (dump_patches without --head); a reader trained on them is loaded without a
head. Always compare the two before crediting the distillation.

The chain (all on this machine, synthetic pictures only):

  1. export_looks FROM COUNT DIR [--packs] [--middle|--anywhere] [--fight]     pictures + truth (sandbox-game)
  2. dump_patches tips  TIPS_DIR  DIR/frames.rgb 320 240 40 30 DIR/tips.oN  OPEN --compact        teacher (lv-spatial)
     dump_patches gemma GEMMA_DIR DIR/frames.rgb 320 240 40 30 DIR/tap.oN   OPEN 8 --compact      student input
  3. distill_patch_head HEAD.safetensors 2400 OPEN DIR/tap.oN=DIR/tips.oN ...                     TIPSv2 -> EmbeddingGemma 2
  4. dump_patches gemma GEMMA_DIR DIR/frames.rgb 320 240 40 30 DIR/s8.oN OPEN 8 --head HEAD.safetensors --compact
  5. column_reader.py train  s8 STEPS OUT.pt OPEN DIR [DIR ...]
     column_reader.py score  OUT.pt DIR [DIR ...]          block and mob F1, ground level, by distance
     column_reader.py export OUT.pt READER.safetensors 8   what LearnedView loads (8 = layers of the tower used)

Step 5 only needs the shortened vectors (`s8.k128_*`, a sixth of the size). To make them set by set and delete the long
ones, fix the directions first: `column_reader.py basis s8 BASIS.npz OPEN DIR [DIR ...]`, then
`column_reader.py shorten s8 BASIS.npz OPEN DIR` and `train ... --basis BASIS.npz`.

`OPEN` names the patches of the 30 x 40 grid that are computed (`column_reader.py layout OPEN`): all of them around
the horizon, where a column is two patches wide, fewer where things are large (the ground at the player's feet) or
where there is little to see (the sky).
"""
import glob, hashlib, json, math, os, sys, time

import numpy as np

GRID, KINDS, MOB, RADIUS, FOCAL, EYE, PITCH = (30, 40), 16, 15, 8.5, 134.3, 1.62, -0.45
CELLS = np.array([(dx, dz) for dz in range(-9, 10) for dx in range(-9, 10)])
KEEP, POINTS = 32, 60
VIEW_COS = math.cos(math.radians(50))  # half the field of view


def layout(keep_far=4):
    """Open patches: every one whose ground cell is at most `keep_far` patches wide, one in two or three elsewhere."""
    rows, cols = GRID
    sp, cp = math.sin(PITCH), math.cos(PITCH)
    m = np.zeros(GRID, bool)
    for r in range(rows):
        up = (120 - (r + .5) * 240 / rows) / FOCAL
        down, ahead = sp + up * cp, cp - up * sp
        size = FOCAL / max(EYE * ahead / -down, .8) / (320 / cols) if down < -1e-3 else 0
        step = (1 if size <= keep_far else 2 if size <= 2 * keep_far else 3) if size else (1 if down < .02 else 2)
        for c in range(cols):
            m[r, c] = step == 1 or (r % step == 0 and c % step == 0) or (step == 2 and (r + c) % 2 == 0 and size == 0)
    return m


def read_open(path):
    return np.array([c == '1' for c in open(path).read() if c in '01'])


def views(looks, only=None):
    """Every (look, picture, column) where the picture shows the column, and where 4 upright lines x 15 heights fall in it.

    A column between two pictures is seen, half cut off, by both: both views count. `only` names, per look, the one
    picture that was taken (-1 for all four). Points are in grid_sample coordinates.
    """
    x, z = looks[:, 0] % 1, looks[:, 1] % 1
    wx, wz = CELLS[None, :, 0] + .5 - x[:, None], CELLS[None, :, 1] + .5 - z[:, None]
    dist = np.hypot(wx, wz)
    reach = (dist <= RADIUS) & ~((CELLS[None, :, 0] == 0) & (CELLS[None, :, 1] == 0))
    out = []
    for cam in range(4):
        cy, sy = [(1, 0), (0, 1), (-1, 0), (0, -1)][cam]
        along, side = wx * cy + wz * sy, wz * cy - wx * sy
        show = reach & (along >= dist * VIEW_COS) & (np.ones(len(looks), bool) if only is None else (only < 0) | (only == cam))[:, None]
        look, cell = np.nonzero(show)
        a, s, d = along[show], side[show], dist[show]
        ux, us = a / np.maximum(d, .3), s / np.maximum(d, .3)
        lines = np.stack([np.stack([a - .55 * ux, s - .55 * us], -1), np.stack([a + .42 * us, s - .42 * ux], -1), np.stack([a - .42 * us, s + .42 * ux], -1), np.stack([a + .5 * ux, s + .5 * us], -1)], 1)
        up, sp, cp = np.arange(-3, 4.01, .5) - EYE, math.sin(PITCH), math.cos(PITCH)
        depth = lines[..., :1] * cp + up * sp
        ok = depth > .15
        q = np.where(ok, depth, 1)
        pts = np.stack([np.where(ok, 2 * (.5 + lines[..., 1:] / q * FOCAL / 320) - 1, 9), np.where(ok, 2 * (.5 - (up * cp - lines[..., :1] * sp) / q * FOCAL / 240) - 1, 9)], -1).clip(-9, 9)
        extra = np.concatenate([np.stack([d / 8, us, a / 8, s / 8, 1 / np.maximum(d, .5)], -1), (np.abs(pts) < 1).all(-1).reshape(len(d), POINTS)], -1)
        out.append((look, np.full(len(look), cam), cell, pts, extra, d))
    look, cam, cell, pts, extra, d = [np.concatenate(v) for v in zip(*out)]
    return look, cam, cell, pts.astype(np.float32), extra.astype(np.float32), d


def unit(v):
    return v / np.sqrt((v ** 2).mean(-1, keepdims=True) + 1e-9)


def vectors(source, folder, n_open):
    return np.memmap(f'{folder}/{source}.o{n_open}', np.float16, 'r').reshape(-1, n_open, 768)


class Short:
    """x -> (unit(x) - mean) @ P: the main directions, each scaled to unit size."""

    def __init__(s, source, folders, n_open, k, saved=None):
        if saved:
            s.mean, s.P = np.load(saved)['mean'], np.load(saved)['P']
            return
        rng, X = np.random.default_rng(0), []
        for d in folders:
            f = vectors(source, d, n_open)
            X += [unit(f[int(i)].astype(np.float32))[rng.choice(n_open, 150, replace=False)] for i in rng.choice(len(f), min(150, len(f)), replace=False)]
        X = np.concatenate(X)
        s.mean = X.mean(0)
        w, V = np.linalg.eigh(np.cov((X - s.mean).T))
        s.P = (V[:, ::-1][:, :k] / np.sqrt(w[::-1][:k] + w[-1] * 1e-3)).astype(np.float32)


def main():
    import torch, torch.nn as nn, torch.nn.functional as F
    torch.set_num_threads(int(os.environ.get('T', 6)))

    class Looks:
        """One folder of `export_looks` with its patch vectors, shortened once and kept on disk."""

        def __init__(s, source, folder, mean, P, opened):
            M, K = int(opened.sum()), P.shape[1]
            truth = np.fromfile(f'{folder}/cells.i8', np.int8).reshape(-1, 361, 4)
            path = f'{folder}/{source}.k{K}_{hashlib.md5(P.tobytes() + mean.tobytes()).hexdigest()[:8]}'
            if os.path.exists(f'{folder}/{source}.o{M}'):  # otherwise only the shortened ones were kept
                f = vectors(source, folder, M)
                if not os.path.exists(path) or os.path.getsize(path) != len(f) * M * K * 2:
                    for old in glob.glob(f'{folder}/{source}.k*'):
                        os.remove(old)
                    with open(path, 'wb') as w:
                        for i in range(0, len(f), 10):
                            w.write(((unit(f[i:i + 10].astype(np.float32)) - mean) @ P).astype(np.float16).tobytes())
            s.f = np.memmap(path, np.float16, 'r').reshape(-1, M, K)
            s.n = min(len(truth), len(s.f) // 4)
            s.looks = np.fromfile(f'{folder}/looks.f32', np.float32).reshape(-1, 4)
            k = truth[..., 0].astype(int)
            s.kind, s.level, s.seen = np.where(k == 100, MOB, np.maximum(k, 0)), np.clip(truth[..., 1], -3, 3).astype(np.int64) + 3, truth[..., 2] >= 3

        def take(s, looks, only=None):
            look, cam, cell, pts, extra, d = views(s.looks[looks], only)
            ix = np.concatenate([np.arange(4) + 4 * l for l in looks])
            x = (torch.from_numpy(s.f[ix].astype(np.float32)), torch.tensor(cam + 4 * look), torch.from_numpy(pts), torch.from_numpy(extra), torch.tensor(look * 361 + cell), len(looks))
            at = np.unique(look * 361 + cell)  # the columns some picture shows, once each
            l, c = at // 361, at % 361
            dist = np.hypot(CELLS[c, 0] + .5 - s.looks[looks][l, 0] % 1, CELLS[c, 1] + .5 - s.looks[looks][l, 1] % 1)
            pick = lambda a: torch.tensor(a[looks][l, c])
            return x, torch.tensor(at), (pick(s.kind), pick(s.level), pick(s.seen), torch.tensor(dist))

    class Net(nn.Module):
        def __init__(s, opened, wide, mid, plan, k):
            super().__init__()
            s.o = torch.tensor(np.flatnonzero(opened))
            s.down = nn.Linear(k, KEEP)
            s.net = nn.Sequential(nn.Linear(KEEP * POINTS + 65, wide), nn.GELU(), nn.Dropout(.1), nn.Linear(wide, mid), nn.GELU())
            s.p1, s.p2, s.p3 = nn.Conv2d(mid + 1, plan, 3, padding=1), nn.Conv2d(plan, plan, 3, padding=1), nn.Conv2d(plan, plan, 3, padding=1)
            s.kind, s.level, s.seen = nn.Linear(mid + plan, KINDS), nn.Linear(mid + plan, 7), nn.Linear(mid + plan, 1)

        def forward(s, f, cam, pts, extra, place, looks, at):
            B = len(f)
            g = torch.zeros(B, GRID[0] * GRID[1], KEEP).index_copy(1, s.o, s.down(f)).transpose(1, 2).reshape(B, KEEP, *GRID)
            order = cam.argsort(stable=True)
            n = torch.bincount(cam, minlength=B)
            slot = torch.cat([torch.arange(int(k)) for k in n])
            p = torch.full((B, int(n.max()), POINTS, 2), 9.)
            p[cam[order], slot] = pts[order].reshape(-1, POINTS, 2)
            q = F.grid_sample(g, p, align_corners=False).permute(0, 2, 3, 1)[cam[order], slot].reshape(len(cam), -1)
            h = s.net(torch.cat([q[order.argsort()], extra], -1))
            # Two views of a column are averaged. Then the ground plan: what the columns next to it look like.
            n = torch.zeros(looks * 361).index_add(0, place, torch.ones(len(place)))
            h = torch.zeros(looks * 361, h.shape[1]).index_add(0, place, h) / n.clamp(min=1)[:, None]
            plan = torch.cat([h, n[:, None] / 2], 1).reshape(looks, 361, -1)
            a = F.gelu(s.p1(plan.transpose(1, 2).reshape(looks, -1, 19, 19)))
            a = a + F.gelu(s.p2(a))
            a = a + F.gelu(s.p3(a))
            h = torch.cat([h, a.reshape(looks, a.shape[1], 361).transpose(1, 2).reshape(looks * 361, -1)], 1)[at]
            return s.kind(h), s.level(h), s.seen(h)[:, 0]

    def score(m, d, single=False):
        m.eval()
        out = []
        with torch.no_grad():
            for a in range(0, d.n, 10):
                L = np.arange(a, min(a + 10, d.n))
                x, at, (k, l, s, far) = d.take(L, L % 4 if single else None)
                pk, pl, ps = m(*x, at)
                out.append(torch.stack([pk.argmax(1), pl.argmax(1), (ps > 0).long(), k, l, s.long(), (far * 1000).long()], 1))
        m.train()
        q, pl, ps, k, l, s, dist = torch.cat(out).numpy().T
        f1, r = (lambda p, c: 200 * p * c / max(p + c, 1e-9)), {}
        for name, far in (('8 m', 8000), ('4 m', 4000)):
            z = (dist > 0) & (dist <= far)
            claim, block, mob_claim, mob = (q > 0) & (q < MOB) & (ps > 0) & z, (k > 0) & (k < MOB) & (s > 0) & z, (q == MOB) & (ps > 0) & z, (k == MOB) & (s > 0) & z
            share = lambda a, b: a.sum() / max(b.sum(), 1)
            r[name] = dict(block=round(f1(share(claim & (q == k), claim), share(block & (q == k) & (ps > 0), block)), 1), mob=round(f1(share(mob_claim & (k == MOB), mob_claim), share(mob & (q == MOB) & (ps > 0), mob)), 1),
                           mobs_off_level=round(100 * share(mob & (l != 3) & (q == MOB) & (ps > 0), mob & (l != 3)), 1), level=round(100 * share((pl == l) & (s > 0) & z, (s > 0) & z), 1), blocks=int(block.sum()), mobs=int(mob.sum()))
        return r

    def load(path):
        c = torch.load(path, weights_only=True)
        m = Net(c['open'].numpy() > 0, *c['sizes'])
        m.load_state_dict({k: v for k, v in c['m'].items() if k != 'o'})
        return c, m

    command, a = sys.argv[1], sys.argv[2:]
    if command == 'layout':
        open(a[0], 'w').write('\n'.join(''.join('1' if v else '0' for v in row) for row in layout()))
    elif command == 'basis':
        opt = lambda n, d: (a.pop(a.index(n) + 1), a.remove(n))[0] if n in a else d
        dims = int(opt('--dims', 128))
        short = Short(a[0], a[3:], int(read_open(a[2]).sum()), dims)
        np.savez(a[1], mean=short.mean, P=short.P)
    elif command == 'shorten':
        short, opened = Short(None, None, None, None, a[1]), read_open(a[2])
        for folder in a[3:]:
            Looks(a[0], folder, short.mean, short.P, opened)
            os.remove(f'{folder}/{a[0]}.o{int(opened.sum())}')
    elif command == 'train':
        opt = lambda n, d: (a.pop(a.index(n) + 1), a.remove(n))[0] if n in a else d
        wide, mid, plan, dims, batch, near, seed = (int(opt('--wide', 768)), int(opt('--mid', 160)), int(opt('--plan', 96)), int(opt('--dims', 128)), int(opt('--batch', 8)), float(opt('--near', 1.5)), int(opt('--seed', 0)))
        # Folders given with a trailing `+` hold pictures taken on the way somewhere: read mostly one at a time.
        basis = opt('--basis', None)
        source, steps, out, opened, folders = a[0], int(a[1]), a[2], read_open(a[3]), a[4:]
        way, folders = [f.endswith('+') for f in folders], [f.rstrip('+') for f in folders]
        short = Short(source, folders, int(opened.sum()), dims, basis)
        dims = short.P.shape[1]
        D = [Looks(source, f, short.mean, short.P, opened) for f in folders]
        torch.manual_seed(seed)
        rng, m, w, t0 = np.random.default_rng(seed), Net(opened, wide, mid, plan, dims), np.array([d.n for d in D], float), time.time()
        adam = torch.optim.AdamW(m.parameters(), lr=1e-3, weight_decay=.03)
        for step in range(steps):
            for g in adam.param_groups:
                g['lr'] = 2e-3 * min(1, (step + 1) / 100) * (.01 + .99 * .5 * (1 + math.cos(math.pi * step / steps)))
            i = rng.choice(len(D), p=w / w.sum())
            L = rng.choice(D[i].n, batch, replace=False)
            x, at, (k, l, s, far) = D[i].take(L, np.where(rng.random(batch) < (.8 if way[i] else .3), rng.integers(0, 4, batch), -1))
            pk, pl, ps = m(x[0] + .05 * torch.randn_like(x[0]), *x[1:], at)
            # What is close by matters more, and so do mobs and things that stand above or below the player: rare, and
            # from above only a coloured square level with the grass.
            weight = (1 + near * (far < 5).float()) * (1 + (k == MOB).float()) * (1 + 2 * ((k > 0) & (l != 3)).float())
            loss = (F.cross_entropy(pk[s], k[s], label_smoothing=.01, reduction='none') * weight[s] / weight[s].mean()).mean() + .5 * F.cross_entropy(pl[s], l[s]) + .3 * F.binary_cross_entropy_with_logits(ps, s.float())
            adam.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(m.parameters(), 1)
            adam.step()
            if (step + 1) % 500 == 0:
                print(step + 1, f'{time.time() - t0:.0f} s loss {loss.item():.3f}', flush=True)
        torch.save({'m': m.state_dict(), 'mean': torch.tensor(short.mean), 'P': torch.tensor(short.P), 'open': torch.tensor(opened).float(), 'src': source, 'sizes': [wide, mid, plan, dims]}, out)
    elif command == 'score':
        c, m = load(a[0])
        for folder in a[1:]:
            d = Looks(c['src'], folder, c['mean'].numpy(), c['P'].numpy(), c['open'].numpy() > 0)
            print(json.dumps({'looks': folder, 'n': d.n, **score(m, d), 'one picture': score(m, d, True)['4 m']}))
    elif command == 'export':
        from safetensors.torch import save_file
        c, m = load(a[0])
        n = m.state_dict()
        # The first layer takes the head's vectors (length 1) as they are: scaling, mean and directions are folded in.
        t = {'grid': torch.tensor([float(v) for v in GRID]), 'views': torch.tensor([2.]), 'with_head': torch.tensor([0. if c['src'].startswith('raw') else 1.]), 'open': c['open'], 'down.weight': (n['down.weight'] @ c['P'].T) * 768 ** .5, 'down.bias': n['down.bias'] - n['down.weight'] @ (c['P'].T @ c['mean'])}
        if len(a) > 2:
            t['layers'] = torch.tensor([float(a[2])])
        for ours, theirs in (('net.0', 'net.0'), ('net.3', 'net.1'), ('p1', 'p1'), ('p2', 'p2'), ('p3', 'p3'), ('kind', 'kind'), ('level', 'level'), ('seen', 'seen')):
            t[f'{theirs}.weight'], t[f'{theirs}.bias'] = n[f'{ours}.weight'].flatten(1), n[f'{ours}.bias']
        save_file({k: v.float().contiguous().clone() for k, v in t.items()}, a[1])
    else:
        raise SystemExit(__doc__)


if __name__ == '__main__':
    if len(sys.argv) < 3:
        raise SystemExit(__doc__)
    main()
