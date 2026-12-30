"""As bibliotecas que vão dentro dos programas prontos, com a licença de cada uma, como elas pedem.

Uso: licencas.py <alvo do Rust> <pacote>...
"""
import json
import subprocess
import sys
from pathlib import Path


def cargo(*argumentos):
    return subprocess.run(["cargo", *argumentos], check=True, stdout=subprocess.PIPE, text=True).stdout


alvo, *programas = sys.argv[1:]
arvore = cargo("tree", "--edges", "normal", "--prefix", "none", "--format", "{p}", "--target", alvo,
               *(f"--package={p}" for p in programas))
usadas = {tuple(linha.split()[:2]) for linha in arvore.splitlines() if linha}
todas = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", alvo))["packages"]
textos = {}  # muitas bibliotecas repetem o mesmo arquivo
for p in sorted(todas, key=lambda p: p["name"]):
    if (p["name"], "v" + p["version"]) not in usadas or not p["source"]:
        continue
    print(f"{p['name']} {p['version']}\n  Licença: {p['license']}\n  Autores: {', '.join(p['authors']) or 'ver o endereço'}\n"
          f"  Endereço: {p['repository']}")
    for arquivo in sorted(Path(p["manifest_path"]).parent.iterdir()):
        if arquivo.is_file() and arquivo.name.upper().startswith(("LICEN", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")):
            texto = arquivo.read_text(encoding="utf-8", errors="replace").strip()
            textos.setdefault(texto, []).append(p["name"])
for texto, nomes in textos.items():
    print(f"\n{'=' * 100}\n{', '.join(dict.fromkeys(nomes))}\n\n{texto}")
