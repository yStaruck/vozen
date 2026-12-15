"""Gera a arte do README do Vozen (docs/arte/*.svg).

A forma de onda sai do próprio motor: o script cria uma voz sintética (WAV
PCM16, 48 kHz), passa o arquivo por `vozen render --gain 12` e desenha o
resultado. A linha fina mostra o mesmo sinal com +12 dB sem limitador; o âmbar
é o que o limitador segurou abaixo do teto de -1 dBFS (DEFAULT_CEILING_DB).

Texto vira contorno (fontes OFL em docs/arte/fontes); o SVG não carrega fonte
nem depende de serviço externo.

Uso: python tools/arte.py   (Python 3.12, Rust estável, `pip install fonttools brotli`)
"""
from pathlib import Path
import math
import random
import re
import struct
import subprocess
import tempfile
import wave

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/arte"
FONTS = OUT / "fontes"

# ---------------------------------------------------------------- tipografia
def _num(v):
    s = f"{v:.1f}"
    return s[:-2] if s.endswith(".0") else s


class Face:
    """Fonte OFL convertida em contorno, com kerning de pares (GPOS)."""

    def __init__(self, file):
        self.font = TTFont(FONTS / file)
        self.glyphs = self.font.getGlyphSet()
        self.cmap = self.font.getBestCmap()
        self.upm = self.font["head"].unitsPerEm
        self.kern = {}
        if "GPOS" in self.font:
            for lookup in self.font["GPOS"].table.LookupList.Lookup:
                for st in lookup.SubTable:
                    if lookup.LookupType == 9:
                        st = st.ExtSubTable
                    if getattr(st, "LookupType", 2) != 2 or not hasattr(st, "Format"):
                        continue
                    cov = st.Coverage.glyphs
                    if st.Format == 1:
                        for i, first in enumerate(cov):
                            for rec in st.PairSet[i].PairValueRecord:
                                v = getattr(rec.Value1, "XAdvance", 0) or 0
                                self.kern.setdefault((first, rec.SecondGlyph), v)
                    elif st.Format == 2:
                        c1, c2 = st.ClassDef1.classDefs, st.ClassDef2.classDefs
                        seconds = {}
                        for g, c in c2.items():
                            seconds.setdefault(c, []).append(g)
                        for first in cov:
                            row = st.Class1Record[c1.get(first, 0)]
                            for c, rec in enumerate(row.Class2Record):
                                v = getattr(rec.Value1, "XAdvance", 0) or 0
                                if v:
                                    for g in seconds.get(c, []):
                                        self.kern.setdefault((first, g), v)

    def _names(self, text):
        return [self.cmap[ord(ch)] for ch in text]

    def width(self, text, size, track=0.0):
        names, s, w = self._names(text), size / self.upm, 0.0
        for i, g in enumerate(names):
            w += self.glyphs[g].width * s + track
            if i + 1 < len(names):
                w += self.kern.get((g, names[i + 1]), 0) * s
        return w - track if names else 0.0

    def path(self, text, x, y, size, track=0.0, anchor="start"):
        if anchor != "start":
            x -= self.width(text, size, track) / (2 if anchor == "middle" else 1)
        names, s, parts = self._names(text), size / self.upm, []
        for i, g in enumerate(names):
            pen = SVGPathPen(self.glyphs, ntos=_num)
            self.glyphs[g].draw(TransformPen(pen, (s, 0, 0, -s, x, y)))
            parts.append(pen.getCommands())
            x += self.glyphs[g].width * s + track
            if i + 1 < len(names):
                x += self.kern.get((g, names[i + 1]), 0) * s
        return "".join(parts)


INTER = Face("inter-latin-500-normal.woff2")
COND = Face("barlow-condensed-latin-500-normal.woff2")
COND_B = Face("barlow-condensed-latin-600-normal.woff2")


def text(face, s, x, y, size, fill, anchor="start", track=0.0, extra=""):
    return f'<path{extra} fill="{fill}" d="{face.path(s, x, y, size, track, anchor)}"/>'


# ------------------------------------------------------------ sinal e motor
RATE, GAIN_DB = 48_000, 12.0
params = (ROOT / "crates/core/src/params.rs").read_text(encoding="utf8")
CEILING_DB = float(re.search(r"DEFAULT_CEILING_DB: f32 = (-?[\d.]+);", params)[1])
CEILING = 10 ** (CEILING_DB / 20)


def voice(seconds=2.4, seed=7):
    """Voz sintética: fundamental com vibrato, harmônicos, sílabas e um 'p' forte."""
    rnd = random.Random(seed)
    n = int(RATE * seconds)
    syllables = [(0.05, 0.22, .26), (0.31, 0.16, .20), (0.52, 0.30, .34), (0.90, 0.18, .17),
                 (1.30, 0.20, .30), (1.55, 0.26, .22), (1.86, 0.34, .28)]
    out, phase = [], 0.0
    for i in range(n):
        t = i / RATE
        f0 = 128 + 22 * math.sin(2 * math.pi * 1.3 * t) + 4 * math.sin(2 * math.pi * 5.5 * t)
        phase += 2 * math.pi * f0 / RATE
        tone = sum(math.sin(k * phase + k * .7) / k ** 1.1 * (1.4 if k in (3, 4) else 1) for k in range(1, 11))
        env = 0.0
        shimmer = 1 + .12 * math.sin(2 * math.pi * 23 * t + 1.3) * math.sin(2 * math.pi * 7 * t)
        for start, dur, amp in syllables:
            if start <= t < start + dur:
                x = (t - start) / dur
                env = max(env, amp * shimmer * min(1, x / .08) * (1 - x) ** .6)
        burst = 0.0
        if 0.515 <= t < 0.53:                      # plosiva no início da 3ª sílaba
            burst = .40 * (1 - (t - .515) / .015) * rnd.uniform(-1, 1)
        if 1.18 <= t < 1.29:                     # sibilante curta
            burst += .05 * math.sin(math.pi * (t - 1.18) / .11) ** 2 * rnd.uniform(-1, 1)
        out.append(max(-1.0, min(1.0, env * tone * .55 + burst)))
    return out


def render(samples):
    with tempfile.TemporaryDirectory() as tmp:
        src, dst = Path(tmp) / "voz.wav", Path(tmp) / "saida.wav"
        with wave.open(str(src), "wb") as f:
            f.setparams((1, 2, RATE, 0, "NONE", ""))
            f.writeframes(struct.pack(f"<{len(samples)}h", *(int(s * 32767) for s in samples)))
        subprocess.run(["cargo", "run", "--quiet", "--locked", "--release", "--bin", "vozen", "--",
                        "render", str(src), str(dst), "--gain", str(int(GAIN_DB))], cwd=ROOT, check=True)
        with wave.open(str(dst)) as f:
            raw = f.readframes(f.getnframes())
    return [v / 32768 for v in struct.unpack(f"<{len(raw) // 2}h", raw)]


DRY = voice()
WET = render(DRY)
GHOST = [s * 10 ** (GAIN_DB / 20) for s in DRY]
assert max(abs(s) for s in WET) <= CEILING + 1e-3, "o limitador deixou passar acima do teto"
assert max(abs(s) for s in GHOST) > 1.2, "o sinal sintético precisa passar do teto para a arte fazer sentido"


def envelope(samples, cols, reach=420):
    """Mínimo e máximo por coluna, com janela de pelo menos ~2 períodos (sem pente de aliasing)."""
    step, n, out = len(samples) / cols, len(samples), []
    for c in range(cols):
        a = max(0, int(c * step + step / 2 - reach))
        b = min(n, int(c * step + step / 2 + reach))
        chunk = samples[a:b]
        out.append((min(chunk), max(chunk)))
    return out


def dbfs(x):
    return 20 * math.log10(max(abs(x), 1e-9))


PEAK_IN, PEAK_OUT = dbfs(max(abs(s) for s in GHOST)), dbfs(max(abs(s) for s in WET))

# ---------------------------------------------------------------- desenho
PALETTE = {
    "light": dict(bg="#ECEEF1", well="#F7F8FA", edge="#0F111518", ink="#0F1115", soft="#565C67",
                  grid="#0F1115", wave="#0F766E", ghost="#0F1115", warn="#B45309", hot="#B91C1C",
                  led_off="#0F111512"),
    "dark": dict(bg="#0F1115", well="#15181D", edge="#E5E7EB14", ink="#E5E7EB", soft="#9AA1AC",
                 grid="#E5E7EB", wave="#2DD4BF", ghost="#E5E7EB", warn="#F5A524", hot="#FF6B6B",
                 led_off="#E5E7EB10"),
}
_id = [0]


def uid(p):
    _id[0] += 1
    return f"{p}{_id[0]}"


def scope(p, x, y, w, h, small):
    """Janela de osciloscópio: envelope min/máx por coluna, como num editor de áudio."""
    cols = int(w / 2)
    mid, amp = y + h / 2, h / 2 / 1.55
    Y = lambda a: mid - a * amp
    X = lambda c: x + c * w / cols
    wet, ghost = envelope(WET, cols), envelope(GHOST, cols)

    def band(env):
        top = " ".join(f"{_num(X(c))},{_num(Y(hi))}" for c, (lo, hi) in enumerate(env))
        bot = " ".join(f"{_num(X(c))},{_num(Y(lo))}" for c, (lo, hi) in reversed(list(enumerate(env))))
        return f"M{top} {bot}Z"

    def edge(env, k):
        return "M" + " ".join(f"{_num(X(c))},{_num(Y(v[k]))}" for c, v in enumerate(env))

    clip = uid("over")
    g = [f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8" fill="{p["well"]}"/>']
    grid = "".join(f"M{x} {_num(Y(a))}H{x + w}" for a in (1, -1))
    g.append(f'<path d="{grid}" stroke="{p["grid"]}" stroke-opacity=".14"/>')
    g.append(f'<path d="M{x} {_num(mid)}H{x + w}" stroke="{p["grid"]}" stroke-opacity=".22"/>')
    g.append(f'<clipPath id="{clip}"><rect x="{x}" y="{y}" width="{w}" height="{_num(Y(CEILING) - y)}"/>'
             f'<rect x="{x}" y="{_num(Y(-CEILING))}" width="{w}" height="{_num(y + h - Y(-CEILING))}"/></clipPath>')
    g.append(f'<path clip-path="url(#{clip})" d="{band(ghost)}" fill="{p["warn"]}" fill-opacity=".85"/>')
    g.append(f'<path class="wave" d="{band(wet)}" fill="{p["wave"]}" fill-opacity=".3" stroke="{p["wave"]}" stroke-width="1.3" stroke-linejoin="round"/>')
    g.append(f'<path d="{edge(ghost, 1)}{edge(ghost, 0)}" fill="none" stroke="{p["ghost"]}" stroke-opacity=".45" stroke-width="1"/>')
    cl = "".join(f"M{x} {_num(Y(a))}H{x + w}" for a in (CEILING, -CEILING))
    g.append(f'<path d="{cl}" stroke="{p["warn"]}" stroke-width="1.4" stroke-dasharray="5 4"/>')
    size = 24 if small else 15
    g.append(text(COND_B, f"teto {CEILING_DB:g} dBFS".replace("-", "−"), x + w - 12, Y(CEILING) - 8, size, p["warn"], "end"))
    g.append(text(COND, "0 dBFS", x + 12, Y(1) - 7, size, p["soft"]))
    return "".join(g)


def meter(p, x, y, length, thick, vertical, label, peak_db, size, cls):
    """Medidor de pico em LED: teal até -18, âmbar até -1, quente acima."""
    n, lo, hi = 24, -45.0, 3.0
    seg, gap = length / n, 2.6
    lit, off = [], []
    for k in range(n):
        db = lo + (hi - lo) * (k + .5) / n
        color = p["wave"] if db < -18 else p["warn"] if db < -1 else p["hot"]
        if vertical:
            r = (x, y + length - (k + 1) * seg + gap / 2, thick, seg - gap)
        else:
            r = (x + k * seg + gap / 2, y, seg - gap, thick)
        rect = f'<rect x="{_num(r[0])}" y="{_num(r[1])}" width="{_num(r[2])}" height="{_num(r[3])}" rx="1.5"'
        off.append(f'{rect} fill="{p["led_off"]}"/>')
        if db <= peak_db:
            lit.append(f'{rect} fill="{color}"/>')
    g = "".join(off) + f'<g class="{cls}">{"".join(lit)}</g>'
    if vertical:
        g += text(COND, label, x + thick / 2, y + length + size + 8, size, p["soft"], "middle")
    else:
        g += text(COND, label, x - 14, y + thick / 2 + size * .34, size, p["soft"], "end")
    return g


def key(p, x, y, size, rows):
    """Legenda: amostra + texto, em linhas ou colunas."""
    g = []
    for (dx, dy), kind, label in rows:
        cx, cy = x + dx, y + dy
        sw = size * 1.2
        if kind == "wave":
            g.append(f'<rect x="{_num(cx)}" y="{_num(cy - size * .55)}" width="{_num(sw)}" height="{_num(size * .5)}" rx="2" fill="{p["wave"]}" fill-opacity=".3" stroke="{p["wave"]}" stroke-width="1.3"/>')
        elif kind == "ghost":
            g.append(f'<path d="M{_num(cx)} {_num(cy - size * .3)}h{_num(sw)}" stroke="{p["ghost"]}" stroke-opacity=".6" stroke-width="1.4"/>')
        else:
            g.append(f'<rect x="{_num(cx)}" y="{_num(cy - size * .55)}" width="{_num(sw)}" height="{_num(size * .5)}" rx="2" fill="{p["warn"]}"/>')
        g.append(text(COND, label, cx + sw + size * .45, cy, size, p["ink"]))
    return "".join(g)


STYLE = """<style>
@media (prefers-reduced-motion:no-preference){
.m-in{animation:vu 1.9s steps(1) infinite}.m-out{animation:vu 1.9s steps(1) infinite}
@keyframes vu{0%{clip-path:inset(0 0 0 0)}18%{clip-path:inset(22% 0 0 0)}34%{clip-path:inset(9% 0 0 0)}
52%{clip-path:inset(38% 0 0 0)}70%{clip-path:inset(4% 0 0 0)}86%{clip-path:inset(28% 0 0 0)}}
.h .m-in,.h .m-out{animation-name:vuh}
@keyframes vuh{0%{clip-path:inset(0 0 0 0)}18%{clip-path:inset(0 22% 0 0)}34%{clip-path:inset(0 9% 0 0)}
52%{clip-path:inset(0 38% 0 0)}70%{clip-path:inset(0 4% 0 0)}86%{clip-path:inset(0 28% 0 0)}}}
</style>"""

TITLE = (f"Vozen: forma de onda de uma voz sintética processada pelo próprio motor com +{GAIN_DB:g} dB. "
         f"O limitador segura os picos no teto de {CEILING_DB:g} dBFS; o medidor de entrada chega ao vermelho e o de saída para antes.")


def svg(w, h, p, body, extra_class=""):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" aria-label="{TITLE}"{extra_class}>'
            f'<title>{TITLE}</title>{STYLE}<rect x=".5" y=".5" width="{w - 1}" height="{h - 1}" rx="14" fill="{p["bg"]}" stroke="{p["edge"]}"/>'
            f"{body}</svg>")


def wide(p):
    W, H = 960, 440
    b = [text(INTER, "Vozen", 50, 92, 64, p["ink"], track=1.3)]
    b.append(text(COND, "Ganho e limitador de pico para o microfone, no Windows.", 52, 128, 22, p["soft"]))
    b.append(text(COND_B, f"ganho +{GAIN_DB:g} dB", 906, 78, 18, p["ink"], "end"))
    b.append(text(COND, "vozen render, 48 kHz", 906, 102, 18, p["soft"], "end"))
    b.append(scope(p, 50, 150, 724, 216, False))
    b.append(meter(p, 812, 150, 216, 26, True, "entrada", PEAK_IN, 15, "m-in"))
    b.append(meter(p, 866, 150, 216, 26, True, "saída", PEAK_OUT, 15, "m-out"))
    b.append(key(p, 52, 412, 16, [((0, 0), "wave", "saída do motor"), ((170, 0), "ghost", "mesmo sinal sem limitador"),
                                  ((410, 0), "warn", "pico contido pelo limitador")]))
    return svg(W, H, p, "".join(b))


def narrow(p):
    W, H = 720, 900
    b = [text(INTER, "Vozen", 44, 120, 96, p["ink"], track=2)]
    b.append(text(COND, "Ganho e limitador de pico", 46, 176, 34, p["soft"]))
    b.append(text(COND, "para o microfone, no Windows.", 46, 216, 34, p["soft"]))
    b.append(text(COND_B, f"ganho +{GAIN_DB:g} dB", 46, 280, 26, p["ink"]))
    b.append(text(COND, "vozen render, 48 kHz", 200, 280, 26, p["soft"]))
    b.append(scope(p, 44, 306, 632, 300, True))
    b.append(f'<g class="h">{meter(p, 168, 640, 508, 26, False, "entrada", PEAK_IN, 24, "m-in")}'
             f'{meter(p, 168, 684, 508, 26, False, "saída", PEAK_OUT, 24, "m-out")}</g>')
    b.append(key(p, 46, 770, 26, [((0, 0), "wave", "saída do motor"), ((0, 46), "ghost", "mesmo sinal sem limitador"),
                                  ((0, 92), "warn", "pico contido pelo limitador")]))
    return svg(W, H, p, "".join(b))


for mode, p in PALETTE.items():
    for name, art in ((mode, wide(p)), (f"{mode}-mobile", narrow(p))):
        data = art.encode()
        assert len(data) < 150_000, (name, len(data))
        (OUT / f"{name}.svg").write_bytes(data)
        print(f"docs/arte/{name}.svg  {len(data) / 1024:.1f} KB")
print(f"pico sem limitador {PEAK_IN:+.1f} dBFS, saída {PEAK_OUT:+.1f} dBFS")
