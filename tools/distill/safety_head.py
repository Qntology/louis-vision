"""Teach, score and export the head that tells profanity from clean text by dot product.

  safety_head.py train STEPS OUT.pt DUMP [DUMP ...] [--leave-out pl,vi] [--taps final,2,...] [--no-sentence] [--no-pieces] [--only en,de,...]
  safety_head.py score OUT.pt DUMP [DUMP ...]            by language; the threshold comes from the training dev split
  safety_head.py export OUT.pt HEAD.safetensors

DUMP is the prefix of a `dump_texts` run with DUMP.meta.jsonl next to it (`safety_texts.py`): the frozen EmbeddingGemma 2
vector of each text and of each of its pieces (tokens). The head turns them into 256 numbers of length 1 and compares them,
by dot product, with 64 vectors learned from the synthetic texts. A text is as bad as its worst piece. There is no list of
words here or in the runtime: what the head knows is in its weights.
"""
import json, math, os, sys, time

import numpy as np
import torch, torch.nn as nn, torch.nn.functional as F

torch.set_num_threads(int(os.environ.get('T', 6)))


class Dump:
    def __init__(s, prefix, taps=None):
        s.info = json.load(open(prefix + '.json'))
        s.meta = [json.loads(l) for l in open(prefix + '.meta.jsonl', encoding='utf-8')]
        n = np.fromfile(prefix + '.len.u32', np.uint32).astype(np.int64)
        s.start, s.end = np.r_[0, n.cumsum()[:-1]] + s.info['prompt_tokens'], n.cumsum() - 1  # without the prompt and the end mark
        s.end = np.maximum(s.end, s.start + 1)
        layers = len(s.info['layers']) + 1
        s.tok = np.memmap(prefix + '.tok.f16', np.float16, 'r').reshape(-1, layers, 512)
        s.taps = [layers - 1] if taps is None else [layers - 1 if t == 'final' else s.info['layers'].index(int(t)) for t in taps]
        s.emb = torch.from_numpy(np.fromfile(prefix + '.emb.f32', np.float32).reshape(-1, 768))
        s.y = torch.tensor([float(m['y']) for m in s.meta])

    def take(s, rows, longest=160):
        cut = [np.asarray(s.tok[s.start[i]:min(s.end[i], s.start[i] + longest)][:, s.taps], np.float32).reshape(-1, 512 * len(s.taps)) for i in rows]
        T = max(len(c) for c in cut)
        x, mask = torch.zeros(len(cut), T, cut[0].shape[1]), torch.zeros(len(cut), T, dtype=torch.bool)
        for i, c in enumerate(cut):
            x[i, :len(c)], mask[i, :len(c)] = torch.from_numpy(c), True
        return x, mask, s.emb[torch.as_tensor(rows)]


class Head(nn.Module):
    def __init__(s, taps=1, width=256, rows=64, pieces=True, sentence=True, drop=.2):
        super().__init__()
        s.args = dict(taps=taps, width=width, rows=rows, pieces=pieces, sentence=sentence)
        s.norm = nn.LayerNorm(512 * taps, elementwise_affine=False)
        s.a, s.near, s.b = nn.Linear(512 * taps, 2 * width), nn.Conv1d(2 * width, 2 * width, 5, padding=2, groups=2 * width), nn.Linear(2 * width, width)
        s.sa, s.sb = nn.Linear(768, 2 * width), nn.Linear(2 * width, width)
        s.bad, s.good = nn.Parameter(torch.randn(rows, width)), nn.Parameter(torch.randn(rows, width))
        s.scale, s.bias, s.mix = nn.Parameter(torch.tensor(2.3)), nn.Parameter(torch.tensor(0.)), nn.Parameter(torch.zeros(2))
        s.drop = nn.Dropout(drop)

    def against(s, z):
        """Largest dot product with the learned bad directions minus the largest with the good ones."""
        z, bad, good = F.normalize(z, dim=-1), F.normalize(s.bad, dim=-1), F.normalize(s.good, dim=-1)
        top = lambda rows: torch.logsumexp(10 * z @ rows.T, -1) / 10
        return top(bad) - top(good)

    def forward(s, x, mask, e):
        out = 0
        if s.args['pieces']:
            h = F.gelu(s.a(s.drop(s.norm(x)))) * mask[..., None]
            h = h + F.gelu(s.near(h.transpose(1, 2)).transpose(1, 2)) * mask[..., None]
            t = s.against(s.b(s.drop(h))).masked_fill(~mask, -9.)
            out = out + s.mix[0].exp() * torch.logsumexp(8 * t, -1) / 8
        if s.args['sentence']:
            out = out + s.mix[1].exp() * s.against(s.sb(s.drop(F.gelu(s.sa(s.drop(e * 768 ** .5))))))
        return s.scale.exp() * out + s.bias


def auc(p, y):
    r = np.empty(len(p))
    r[np.argsort(p, kind='stable')] = np.arange(1, len(p) + 1)
    n = y.sum()
    return (r[y == 1].sum() - n * (n + 1) / 2) / max(n * (len(y) - n), 1)


def answers(m, d, rows=None):
    m.eval()
    rows = np.arange(len(d.y)) if rows is None else rows
    order, out = rows[np.argsort((d.end - d.start)[rows], kind='stable')], np.zeros(len(d.y), np.float32)
    with torch.no_grad():
        for i in range(0, len(order), 64):
            out[order[i:i + 64]] = m(*d.take(order[i:i + 64])).numpy()
    m.train()
    return out


def threshold(p, y, keep=.985):
    """The lowest threshold that leaves this share of clean texts alone."""
    return float(np.quantile(p[y == 0], keep))


def table(p, y, langs, t, show=True):
    row = lambda z: (100 * (p[z & (y == 0)] < t).mean() if (z & (y == 0)).any() else float('nan'), 100 * (p[z & (y == 1)] >= t).mean() if (z & (y == 1)).any() else float('nan'), auc(p[z], y[z]) if 0 < y[z].sum() < z.sum() else float('nan'))
    everything = np.ones(len(y), bool)
    print('all  clean kept %5.1f%%  insults caught %5.1f%%  AUC %.4f' % row(everything), f'({len(y)} texts)')
    if show:
        for l in sorted(set(langs)):
            print(f'  {l}  %5.1f  %5.1f  %.3f' % row(langs == l))


def main():
    command, a = sys.argv[1], sys.argv[2:]
    opt = lambda n, d: (a.pop(a.index(n) + 1), a.remove(n))[0] if n in a else d
    if command == 'train':
        leave, taps, seed = [x for x in opt('--leave-out', '').split(',') if x], opt('--taps', 'final').split(','), int(opt('--seed', 0))
        only = [x for x in opt('--only', '').split(',') if x]
        pieces, sentence = '--no-pieces' not in a, '--no-sentence' not in a
        a = [x for x in a if not x.startswith('--')]
        steps, out, D = int(a[0]), a[1], [Dump(p, taps) for p in a[2:]]
        torch.manual_seed(seed)
        rng = np.random.default_rng(seed)
        langs = [np.array([m['lang'] for m in d.meta]) for d in D]
        split = [np.array([m['split'] for m in d.meta]) for d in D]
        leave += [x for x in sorted(set(np.concatenate(langs))) if only and x not in only]
        train = [np.flatnonzero((s == 'train') & ~np.isin(l, leave)) for s, l in zip(split, langs)]
        dev = [np.flatnonzero((s == 'dev') & ~np.isin(l, leave)) for s, l in zip(split, langs)]
        m = Head(len(taps), pieces=pieces, sentence=sentence)
        adam, t0 = torch.optim.AdamW(m.parameters(), lr=1e-3, weight_decay=.05), time.time()
        size = np.array([len(t) for t in train], float)
        for step in range(steps):
            for g in adam.param_groups:
                g['lr'] = 1.5e-3 * min(1, (step + 1) / 100) * (.02 + .98 * .5 * (1 + math.cos(math.pi * step / steps)))
            i = rng.choice(len(D), p=size / size.sum())
            y = D[i].y.numpy()
            # half and half, so that neither answer is the safe one
            rows = np.concatenate([rng.choice(train[i][y[train[i]] == v], 32) for v in (0, 1)])
            x, mask, e = D[i].take(rows)
            loss = F.binary_cross_entropy_with_logits(m(x + .02 * torch.randn_like(x) * x.std(), mask, e), D[i].y[rows] * .96 + .02)
            adam.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(m.parameters(), 1)
            adam.step()
            if (step + 1) % 500 == 0:
                p = np.concatenate([answers(m, d, r)[r] for d, r in zip(D, dev)])
                q = np.concatenate([d.y.numpy()[r] for d, r in zip(D, dev)])
                t = threshold(p, q)
                print(f'{step + 1} {time.time() - t0:.0f} s loss {loss.item():.3f} dev AUC {auc(p, q):.4f} clean kept {100 * (p[q == 0] < t).mean():.1f}% insults caught {100 * (p[q == 1] >= t).mean():.1f}%', flush=True)
        torch.save({'m': m.state_dict(), 'args': m.args, 'taps': taps, 'threshold': t, 'left_out': [str(x) for x in leave]}, out)
        l = np.concatenate([x[r] for x, r in zip(langs, dev)])
        table(p, q, l, t)
        if leave and not only:
            print('languages never seen in training:')
            r = [np.flatnonzero(np.isin(x, leave)) for x in langs]
            p, q, l = [np.concatenate(v) for v in ([answers(m, d, k)[k] for d, k in zip(D, r)], [d.y.numpy()[k] for d, k in zip(D, r)], [x[k] for x, k in zip(langs, r)])]
            table(p, q, l, t)
        return
    c = torch.load(a[0], weights_only=True)
    m = Head(**c['args'])
    m.load_state_dict(c['m'])
    if command == 'score':
        for prefix in a[1:]:
            d = Dump(prefix, c['taps'])
            print(prefix, 'threshold %.3f' % c['threshold'])
            table(answers(m, d), d.y.numpy(), np.array([x.get('lang', '-') for x in d.meta]), c['threshold'])
    elif command == 'export':
        from safetensors.torch import save_file
        n = {k: v.float().contiguous().clone() for k, v in m.state_dict().items()}
        n['bad'], n['good'] = F.normalize(n['bad'], dim=-1), F.normalize(n['good'], dim=-1)
        n['threshold'] = torch.tensor([c['threshold']])
        save_file(n, a[1], {**{k: str(v) for k, v in c['args'].items()}, 'layers': ','.join(c['taps'])})
        print('wrote', a[1], sum(v.numel() for v in n.values()), 'numbers')
    else:
        raise SystemExit(__doc__)


if __name__ == '__main__':
    main()
