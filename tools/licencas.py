"""Junta os avisos de licença das bibliotecas que vão dentro do instalador.

Uso na raiz: python tools/licencas.py   (gera app/src-tauri/TERCEIROS.txt; precisa das dependências já baixadas)
"""
import json
import pathlib
import subprocess
import sys

RAIZ = pathlib.Path(__file__).resolve().parent.parent
NOMES = ("license", "licence", "copying", "notice", "unlicense", "ofl")


def textos(pasta):
    achados = [f for f in sorted(pasta.iterdir()) if f.is_file() and f.name.lower().startswith(NOMES)]
    return [f.read_text("utf-8", "replace").strip() for f in achados]


pacotes = []
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"], cwd=RAIZ / "app/src-tauri"))
usados = {n["id"] for n in meta["resolve"]["nodes"]}
for p in meta["packages"]:
    if p["source"] and p["id"] in usados:
        pacotes.append((p["name"], p["version"], p["license"] or "ver texto", textos(pathlib.Path(p["manifest_path"]).parent)))
pacotes.append(("Inter", "fonte", "OFL-1.1", [(RAIZ / "app/ui/OFL-Inter.txt").read_text("utf-8")]))
pacotes.append(("Barlow Condensed", "fonte", "OFL-1.1", [(RAIZ / "app/ui/OFL-BarlowCondensed.txt").read_text("utf-8")]))

# Muitas bibliotecas repetem o mesmo texto: ele aparece uma vez, com a lista de quem usa.
grupos, sem = {}, []
for nome, versao, licenca, lista in sorted(pacotes):
    if not lista:
        sem.append(f"{nome} {versao} ({licenca})")
    for t in lista:
        grupos.setdefault(" ".join(t.split()), (t, []))[1].append(f"{nome} {versao} ({licenca})")
partes = ["Vozen: avisos das bibliotecas de terceiros\n\nCada biblioteca segue a própria licença, reproduzida abaixo."]
partes.append("VB-CABLE (www.vb-cable.com), de VB-Audio Software, V. Burel\n\nO pacote original vai na pasta vb-cable, sem alterações, com a licença em readme.txt.\nVB-CABLE is a donationware, all participations are welcome.")
partes += ["\n".join(quem) + "\n\n" + t for t, quem in grupos.values()]
if sem:
    partes.append("Sem arquivo de licença no pacote; vale a licença declarada:\n" + "\n".join(sem))
destino = RAIZ / "app/src-tauri/TERCEIROS.txt"
destino.write_text(("\n\n" + "=" * 78 + "\n\n").join(partes) + "\n", "utf-8", newline="\n")
print(len(pacotes), "bibliotecas,", len(grupos), "textos,", len(sem), "sem arquivo,", destino.stat().st_size // 1024, "KB")
copyleft = sorted({f"{n} {l}" for n, _, l, _ in pacotes if "GPL" in l and " OR " not in l})
if copyleft:
    sys.exit("Revise antes de distribuir: " + ", ".join(copyleft))
