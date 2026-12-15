"""Generates crates/lumen-core/data/emoji/ from unicode-emoji-json + CLDR annotations."""
import json, sys, zlib, os
src, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)
LANGS = "bg cs da de el en es et fi fr ga hr hu it lt lv mt nl pl pt ro sk sl sv".split()
GROUPS = ["Smileys & Emotion","People & Body","Animals & Nature","Food & Drink","Travel & Places","Activities","Objects","Symbols","Flags"]
TONES = ["\U0001F3FB","\U0001F3FC","\U0001F3FD","\U0001F3FE","\U0001F3FF"]
data = json.load(open(f"{src}/unicode-emoji-json-0.9.0/package/data-by-emoji.json"))
strip = lambda s: s.replace("️", "")
def load(lang):
    a = json.load(open(f"{src}/cldr-annotations-full-49.0.0/package/annotations/{lang}/annotations.json"))["annotations"]["annotations"]
    b = json.load(open(f"{src}/cldr-annotations-derived-full-49.0.0/package/annotationsDerived/{lang}/annotations.json"))["annotationsDerived"]["annotations"]
    m = {}
    for d in (b, a):
        for k, v in d.items():
            m[strip(k)] = v
    return m
en = load("en")
derived_keys = list(json.load(open(f"{src}/cldr-annotations-derived-full-49.0.0/package/annotationsDerived/en/annotations.json"))["annotationsDerived"]["annotations"])
# toned variants: same sequence once the tones are taken out, one tone only
by_base = {}
for k in derived_keys:
    tones = [t for t in TONES if t in k]
    if len(tones) != 1:
        continue
    base = strip("".join(c for c in k if c not in TONES))
    by_base.setdefault(base, {})[tones[0]] = k
base_lines, order = [], []
for e, v in data.items():
    g = GROUPS.index(v["group"])
    variants = ""
    if v["skin_tone_support"]:
        m = by_base.get(strip(e), {})
        if len(m) == 5:
            variants = " ".join(m[t] for t in TONES)
        else:
            print("no tones for", e, v["name"], len(m), file=sys.stderr)
    base_lines.append(f"{e}\t{g}\t{v['emoji_version']}\t{variants}".rstrip("\t"))
    order.append(e)
open(f"{out}/emoji.txt", "w", encoding="utf-8", newline="\n").write("\n".join(base_lines) + "\n")
total = 0
for lang in LANGS:
    m = load(lang)
    lines, missing = [], 0
    for e in order:
        a = m.get(strip(e))
        if not a or not a.get("tts"):
            missing += 1
            lines.append("")
            continue
        name = a["tts"][0]
        kws = []
        for k in a.get("default", []):
            k = k.strip().lower()
            if k and k != name.lower() and k not in kws:
                kws.append(k)
        lines.append("\t".join([name] + kws))
    # tone names, after the emoji
    for t in TONES:
        a = m.get(t) or en[t]
        lines.append(a["tts"][0])
    raw = ("\n".join(lines) + "\n").encode()
    c = zlib.compressobj(9, zlib.DEFLATED, -15)
    blob = c.compress(raw) + c.flush()
    open(f"{out}/{lang}.deflate", "wb").write(blob)
    total += len(blob)
    print(lang, "missing", missing, "raw", len(raw), "deflate", len(blob))
print("total", total, "base", len("\n".join(base_lines).encode()))
