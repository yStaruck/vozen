from pathlib import Path

root = Path(__file__).resolve().parents[1]
out = root / "docs/arte"
out.mkdir(parents=True, exist_ok=True)

import math
import struct
import subprocess
import tempfile
import wave

with tempfile.TemporaryDirectory() as tmp:
    src, dst = [Path(tmp) / f"{x}.wav" for x in ("src", "dst")]
    raw = [int(28000*math.sin(i*math.pi/60)) for i in range(4800)]
    with wave.open(str(src), "wb") as f:
        f.setparams((1, 2, 48000, 0, "NONE", ""))
        f.writeframes(struct.pack("<4800h", *raw))
    subprocess.run(["cargo", "run", "--locked", "--release", "--bin", "vozen", "--",
                    "render", str(src), str(dst), "--gain", "6"], cwd=root, check=True)
    with wave.open(str(dst)) as f:
        result = struct.unpack("<4800h", f.readframes(4800))


def paint(dark):
    bg, ink, amber, green = (("#191d20", "#faf4db", "#ffbd57", "#72edb0") if dark else
                             ("#f6f1e5", "#202626", "#a85400", "#006f50"))
    panel = f'<text x="45" y="83" font-size="73" font-weight="bold">Vozen</text>'
    panel += f'<text x="910" y="74" text-anchor="end" font-size="30">48 kHz  /  +6 dB</text>'
    for x, samples, tint in [(46, raw, amber), (510, result, green)]:
        points = " ".join(f"{x+i*1.12:.1f},{190-74*s/32768:.1f}" for i,s in enumerate(samples[:361]))
        panel += f'<path d="M{x} 190h404" stroke="{ink}" opacity=".3"/>'
        panel += f'<polyline points="{points}" stroke="{tint}" stroke-width="5" fill="none"/>'
    panel += f'<path d="M510 124H914" stroke="{green}" stroke-width="3" stroke-dasharray="9 8"/>'
    for i in range(36):
        pulse = 'class="move"' if i > 27 else ""
        panel += f'<rect {pulse} x="{48+i*24}" y="292" width="18" height="19" rx="3" fill="{green if i<28 else amber}"/>'
    return bg, ink, panel


for mode in ("light", "dark"):
    background, foreground, art = paint(mode == "dark")
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 350" font-family="Segoe UI, sans-serif" fill="{foreground}">
    <style>@media (prefers-reduced-motion:no-preference){{.move{{animation:p 2.4s ease-in-out infinite alternate}}@keyframes p{{to{{opacity:.16}}}}}}</style>
    <rect width="960" height="350" rx="25" fill="{background}"/>{art}
</svg>"""
    assert len(svg.encode()) < 150000
    (out / f"{mode}.svg").write_text(svg, encoding="utf8")
