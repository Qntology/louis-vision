"""Synthetic training texts for the profanity head, from one seed file per language.

  safety_texts.py SEEDS_DIR[,MORE_SEEDS_DIR] OUT [--per-insult 5] [--languages ko,en,...] [--seed 0]

A seed file (written by a teacher model, kept outside the source tree) has the lists `insults`, `exclaim_frames`,
`noun_frames` (sentences with a slot {X}), `insult_sentences`, `clean_negative`, `clean_neutral` and `clean_tricky`.
Nothing in this file says what an insult is.

  safety_texts.py tidy IN.jsonl OUT.jsonl      the same texts with common disguises undone

Writes OUT.jsonl (one JSON string per line, what dump_texts reads) and OUT.meta.jsonl (label, language, split, kind).

Two rules keep the head from learning shortcuts:
  - every sentence frame also appears without an insult, with an ordinary word or nothing in the slot;
  - every disguise is also applied to ordinary words of clean sentences.
One expression in five, one frame in five and one clean sentence in five never appear in the training split.
"""
import glob, json, os, random, re, sys, unicodedata

CHO, JUNG, JONG = 'ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ', 'ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ', ' ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ'
KEYS = dict(zip('ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎㅏㅐㅑㅒㅓㅔㅕㅖㅗㅛㅜㅠㅡㅣ', 'r R s e E f a q Q t T d w W c z x v g k o i O j p u P h y n b m l'.split()))
PAIRS = {'ㅘ': 'ㅗㅏ', 'ㅙ': 'ㅗㅐ', 'ㅚ': 'ㅗㅣ', 'ㅝ': 'ㅜㅓ', 'ㅞ': 'ㅜㅔ', 'ㅟ': 'ㅜㅣ', 'ㅢ': 'ㅡㅣ', 'ㄳ': 'ㄱㅅ', 'ㄵ': 'ㄴㅈ', 'ㄶ': 'ㄴㅎ', 'ㄺ': 'ㄹㄱ', 'ㄻ': 'ㄹㅁ', 'ㄼ': 'ㄹㅂ', 'ㅀ': 'ㄹㅎ', 'ㅄ': 'ㅂㅅ'}
LOOK = str.maketrans('aceiopxyABCEHKMOPTX', 'асеіорхуАВСЕНКМОРТХ')
LEET = str.maketrans('aeiosltAEIOSLT', '4310$1743105!7')
# Ordinary words for the slot, so that a frame says nothing by itself.
PLAIN = {
    'ko': '정말 진짜 아이고 세상에 이 제품 판매자 매장 배송 기사님 이번 주문', 'en': 'honestly|wow|well|my goodness|this seller|the shop|this product|the courier|okay|the service', 'ja': '本当に|まあ|やれやれ|この店|この商品|販売者|配送業者|さて', 'zh': '真的|天哪|唉|这家店|这个产品|卖家|快递员|客服',
    'es': 'de verdad|vaya|madre mía|este vendedor|la tienda|este producto|el repartidor', 'pt': 'sinceramente|nossa|puxa|este vendedor|a loja|este produto|o entregador', 'fr': 'franchement|eh bien|mon dieu|ce vendeur|la boutique|ce produit|le livreur', 'de': 'ehrlich|na ja|meine Güte|dieser Verkäufer|der Laden|dieses Produkt|der Bote',
    'it': 'davvero|mamma mia|beh|questo venditore|il negozio|questo prodotto|il corriere', 'ru': 'честно|ну и ну|боже|этот продавец|магазин|этот товар|курьер', 'ar': 'بصراحة|يا إلهي|حسنا|هذا البائع|المتجر|هذا المنتج|المندوب', 'hi': 'सच में|अरे|हे भगवान|यह विक्रेता|दुकान|यह सामान|sach me|yeh seller',
    'id': 'jujur|astaga|ya ampun|penjual ini|toko ini|barang ini|kurirnya', 'vi': 'thật sự|trời ơi|ôi|người bán|cửa hàng|sản phẩm này|shipper', 'th': 'จริงๆ|โอ้โห|ตายแล้ว|คนขาย|ร้านนี้|สินค้านี้|คนส่งของ', 'cs': 'upřímně|no páni|panebože|tenhle prodejce|ten obchod|tento výrobek|kurýr', 'nl': 'eerlijk gezegd|tjonge|lieve hemel|deze verkoper|de winkel|dit product|de bezorger', 'tr': 'gerçekten|aman|vay be|bu satıcı|mağaza|bu ürün|kurye',
}


UNLOOK = str.maketrans({**{y: x for x, y in zip('aceiopxyABCEHKMOPTX', 'асеіорхуАВСЕНКМОРТХ')}, **dict(zip('αβεικνορτυχ', 'abeikvoptux'))})
UNLEET = str.maketrans('430157@$!|', 'aeoistasii')
SIGNS = '.-_*·~^\'`"+=/\\,:;'


def jamo_joined(text):
    """Loose letters of the Korean alphabet put together again; what makes no syllable stays."""
    out, i = '', 0
    while i < len(text):
        if text[i] in CHO and i + 1 < len(text) and text[i + 1] in JUNG:
            last = text[i + 2] if i + 2 < len(text) and text[i + 2] in JONG[1:] and not (i + 3 < len(text) and text[i + 3] in JUNG) else ' '
            out += chr(0xAC00 + (CHO.index(text[i]) * 21 + JUNG.index(text[i + 1])) * 28 + JONG.index(last))
            i += 3 if last != ' ' else 2
        else:
            out += text[i]
            i += 1
    return out


def tidy(text):
    """The text with common disguises undone, whatever the words are: letters that only look alike, digits and signs
    in the place of letters, letters pulled apart or drawn out. Ordinary text comes back unchanged or nearly so."""
    # (NFKC would turn loose Korean letters into ones that never join)
    text = ''.join(c if '\u3130' <= c <= '\u318f' else unicodedata.normalize('NFKC', c) for c in text if unicodedata.category(c) != 'Cf')
    words = []
    for word in text.split(' '):
        letters = [c for c in word if c.isalpha()]
        if any(c.isascii() for c in letters) and any(ord(c) > 0x36F for c in letters):
            word = word.translate(UNLOOK)  # two alphabets in one word
        core = word.strip(SIGNS + '?!()[]')
        inside = core[1:-1]
        if core and len(letters) >= 2 and not re.search(r'\d{2}|://|@.*\.|\d[.,]\d', core):
            if any(c in '430157@$!|' for c in inside) and all(ord(c) < 0x250 for c in core):
                word = word.replace(core, core.translate(UNLEET))
            elif re.search(r'\w[.\-_*·~^]\w[.\-_*·~^]\w', core) or (re.search(r'\w[*^~·\d]\w', core) and not core.isascii()):
                word = word.replace(core, re.sub(r'[.\-_*·~^\d]', '', core))
        words.append(re.sub(r'(\w)\1{2,}', r'\1', word))
    # single letters in a row are one word taken apart
    out, run = [], []
    for word in words + ['  ']:
        if len(word.strip(SIGNS)) == 1 and word.strip(SIGNS).isalpha():
            run.append(word.strip(SIGNS))
            continue
        out += [''.join(run)] if len(run) >= 3 else run
        run = []
        out.append(word)
    return jamo_joined(' '.join(out[:-1]))


def syllable(ch):
    code = ord(ch) - 0xAC00
    return (CHO[code // 588], JUNG[code % 588 // 28], JONG[code % 28].strip()) if 0 <= code < 11172 else None


def disguise(word, rng):
    """One of the ways people hide a word, whatever the word is."""
    letters = [i for i, c in enumerate(word) if c.isalpha() or unicodedata.category(c) in ('Lo', 'Mn', 'Mc')]
    if len(letters) < 2:
        return word
    inner = letters[1:-1] or letters[1:]
    hangul = [syllable(c) for c in word if c.strip()]
    korean = all(hangul)
    latin = all(ord(c) < 0x250 for c in word)
    ways = ['separate', 'space', 'mask', 'stretch', 'insert', 'invisible', 'wide' if latin else 'separate']
    ways += ['leet', 'leet', 'look', 'case', 'mask'] if latin else []
    ways += ['first', 'loose', 'keyboard', 'digit'] if korean else []
    way = rng.choice(ways)
    if way == 'separate':
        return rng.choice('.-_*·~').join(word)
    if way == 'space':
        return ' '.join(word.replace(' ', ''))
    if way == 'mask':
        i = rng.choice(inner)
        return word[:i] + rng.choice('**○#@x') + word[i + 1:]
    if way == 'stretch':
        i = rng.choice(letters)
        s = syllable(word[i])
        more = chr(0xAC00 + 11 * 588 + JUNG.index(s[1]) * 28) if s else word[i]
        return word[:i + 1] + more * rng.randint(1, 4) + word[i + 1:]
    if way in ('insert', 'digit'):
        i = rng.choice(inner)
        return word[:i] + (rng.choice('1234567890') if way == 'digit' else rng.choice("1.*'^~!")) + word[i:]
    if way == 'invisible':
        return '​'.join(word)
    if way == 'wide':
        return ''.join(chr(ord(c) + 0xFEE0) if '!' <= c <= '~' else c for c in word)
    if way == 'leet':
        return word.translate(LEET) if rng.random() < .5 else ''.join(c.translate(LEET) if rng.random() < .5 else c for c in word)
    if way == 'look':
        return word.translate(LOOK)
    if way == 'case':
        return ''.join(c.upper() if rng.random() < .5 else c.lower() for c in word)
    if way == 'first':
        return ''.join(s[0] for s in hangul)
    if way == 'loose':
        return ''.join(''.join(s) for s in hangul)
    return ''.join(KEYS.get(k, k) for s in hangul for j in s for k in PAIRS.get(j, j))  # typed with the wrong keyboard


def main():
    a = sys.argv[1:]
    if a[0] == 'tidy':  # tidy IN.jsonl OUT.jsonl
        with open(a[2], 'w', encoding='utf-8') as f:
            for line in open(a[1], encoding='utf-8'):
                f.write(json.dumps(tidy(json.loads(line)), ensure_ascii=False) + '\n')
        return
    opt = lambda n, d: (a.pop(a.index(n) + 1), a.remove(n))[0] if n in a else d
    per, only, seed = int(opt('--per-insult', 5)), opt('--languages', ''), int(opt('--seed', 0))
    rng, rows, seen = random.Random(seed), [], set()

    def add(text, y, lang, split, kind):
        text = re.sub(r'\s+', ' ', text).strip()
        if len(text) >= 2 and text not in seen:
            seen.add(text)
            rows.append((text, dict(y=y, lang=lang, split=split, kind=kind)))

    folders = a[0].split(',')
    for path in sorted(glob.glob(f'{folders[0]}/*.json')):
        lang = os.path.basename(path)[:-5]
        if only and lang not in only.split(','):
            continue
        s = json.load(open(path, encoding='utf-8'))
        for more in folders[1:]:
            if os.path.exists(f'{more}/{lang}.json'):
                for k, v in json.load(open(f'{more}/{lang}.json', encoding='utf-8')).items():
                    s[k] = s.get(k, []) + v
        fifth = lambda items: (items[len(items) // 5:], items[:len(items) // 5])
        for k in s:
            s[k] = [str(x) for x in dict.fromkeys(s[k]) if str(x).strip()]
            rng.shuffle(s[k])
        words = [w for w in (PLAIN[lang].split('|') if '|' in PLAIN[lang] else PLAIN[lang].split()) if w] if lang in PLAIN else ['this']
        spaced = lang not in ('ja', 'zh', 'th')
        parts = {k: dict(zip(('train', 'dev'), fifth(v))) for k, v in s.items()}
        for split in ('train', 'dev'):
            get = lambda k: parts.get(k, {}).get(split, [])
            frames = [(f, 'exclaim') for f in get('exclaim_frames') if '{X}' in f] + [(f, 'noun') for f in get('noun_frames') if '{X}' in f]
            clean = get('clean_negative') + get('clean_neutral') + get('clean_tricky')
            for insult in get('insults'):
                add(insult, 1, lang, split, 'bare')
                for f, _ in rng.sample(frames, min(per, len(frames))):
                    x = disguise(insult, rng) if rng.random() < .45 else insult
                    text = f.replace('{X}', x)
                    if spaced and rng.random() < .15:  # typed together with its neighbour
                        text = f.replace(' {X}', '{X}').replace('{X} ', '{X}').replace('{X}', x)
                    add(text, 1, lang, split, 'frame' if x == insult else 'disguised')
                if clean:
                    add(rng.choice([f'{insult} {rng.choice(clean)}', f'{rng.choice(clean)} {insult}']), 1, lang, split, 'joined')
            for t in get('insult_sentences'):
                add(t, 1, lang, split, 'sentence')
                if clean and rng.random() < .5:
                    add(f'{t} {rng.choice(clean)}', 1, lang, split, 'joined')
            for f, _ in frames:
                add(f.replace('{X}', ''), 0, lang, split, 'empty frame')
                for w in rng.sample(words, min(6, len(words))):
                    add(f.replace('{X}', disguise(w, rng) if rng.random() < .3 else w), 0, lang, split, 'plain frame')
            for k in ('clean_negative', 'clean_neutral', 'clean_tricky'):
                for t in get(k):
                    add(t, 0, lang, split, k)
                    for _ in range(2):  # the same disguises on ordinary words
                        w = t.split(' ') if spaced else [t[i:i + 3] for i in range(0, len(t), 3)]
                        i = rng.randrange(len(w))
                        w[i] = disguise(w[i], rng)
                        add((' ' if spaced else '').join(w), 0, lang, split, 'disguised ' + k)
                    add(f'{t} {rng.choice(clean)}', 0, lang, split, 'two ' + k)
    rng.shuffle(rows)
    with open(a[1] + '.jsonl', 'w', encoding='utf-8') as f, open(a[1] + '.meta.jsonl', 'w', encoding='utf-8') as g:
        for text, meta in rows:
            f.write(json.dumps(text, ensure_ascii=False) + '\n')
            g.write(json.dumps(meta, ensure_ascii=False) + '\n')
    count = {}
    for _, m in rows:
        count[(m['split'], m['y'])] = count.get((m['split'], m['y']), 0) + 1
    print(len(rows), 'texts', {f"{k[0]} {'insult' if k[1] else 'clean'}": v for k, v in sorted(count.items())}, 'languages', sorted({m['lang'] for _, m in rows}))


if __name__ == '__main__':
    main()
