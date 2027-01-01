"""Gera a lista de palavras do motor só com fontes que podem ser publicadas junto de um programa GPL-3.0.

VERO (LGPLv3/MPL) diz quais palavras existem; FrequencyWords (CC BY-SA 4.0) diz quais são comuns, em português e em inglês.
Links e licenças em motor/dados/LEIA-ME.md.
Uso: python3 -I gerar_lexico.py <pasta com pt_BR.dic, pt_BR.aff, pt_br_full.txt e en_50k.txt> <termos.txt> <lista.tsv>
"""
import re
import sys
import unicodedata
from collections import defaultdict
from multiprocessing import Pool

FONTES, TERMOS, SAIDA = sys.argv[1:4]
INGLES, DE_FORA = 1 << 40, 1 << 41  # os mesmos valores de motor/src/lib.rs
PISO_DO_TERMO = 3000  # legenda de filme fala pouco de informática
LETRAS = re.compile(r"[a-zªµºàáâãåçèéêëíîïñóôõöøúü]+")


def ler_afixos():
    sufixos, prefixos = defaultdict(list), defaultdict(list)
    with open(f"{FONTES}/pt_BR.aff", encoding="utf-8-sig") as arq:
        for linha in arq:
            p = linha.split()
            if len(p) >= 5 and p[0] in ("SFX", "PFX"):
                tira, poe = ("" if x == "0" else x for x in (p[2], p[3].split("/")[0]))
                if p[0] == "SFX":
                    sufixos[p[1]].append((tira, poe, re.compile(f"(?:{p[4]})$")))
                else:
                    prefixos[p[1]].append((tira, poe, re.compile(p[4])))
    return sufixos, prefixos


def ler_vezes(nome):
    with open(f"{FONTES}/{nome}", encoding="utf-8") as arq:
        return {p: int(n) for p, n in map(str.split, arq)}


SUFIXOS, PREFIXOS = ler_afixos()
VEZES = ler_vezes("pt_br_full.txt")


def formas(entrada):
    """Formas da palavra, sem hífen. Com prefixo, só as que alguém usa: o VERO monta "relação" como re + lação."""
    base, _, marcas = entrada.partition("/")
    saida = {base}
    for m in marcas:
        for tira, poe, cond in SUFIXOS.get(m, ()):
            if "-" not in poe and base.endswith(tira) and cond.search(base):
                saida.add((base[:-len(tira)] if tira else base) + poe)
    com_prefixo = {poe + f[len(tira):] for m in marcas for tira, poe, cond in PREFIXOS.get(m, ())
                   for f in saida if f.startswith(tira) and cond.match(f)}
    saida |= {f for f in com_prefixo if f in VEZES}
    return {f for f in saida if f.isalpha() and f == f.lower()}


def lote(entradas):
    return set().union(*map(formas, entradas))


def conjuga(verbo):
    raiz = verbo.removesuffix("ar")
    com_e = {"c": raiz[:-1] + "qu", "g": raiz + "u"}.get(raiz[-1], raiz)
    return [raiz + f for f in "ar o a as amos am ou aram ava avam ando ado ada ados adas aria".split()] + [
        com_e + f for f in ("ei", "e", "em")]


def ler_termos():
    with open(TERMOS, encoding="utf-8") as arq:
        for t in (t for linha in arq if not linha.startswith("#") for t in linha.split()):
            yield from conjuga(t[:-1]) if t.endswith("*") else [t]


def som(p):
    """Palavras que se escrevem diferente e soam igual: quizer e quiser."""
    p = "".join(c for c in unicodedata.normalize("NFD", p.replace("ç", "s")) if not unicodedata.combining(c))
    for de, para in ("ph", "f"), ("sc", "s"), ("z", "s"), ("x", "s"), ("k", "c"), ("w", "v"), ("y", "i"), ("j", "g"), ("h", ""):
        p = p.replace(de, para)
    return re.sub(r"(.)\1+", r"\1", p)


if __name__ == "__main__":
    with open(f"{FONTES}/pt_BR.dic", encoding="utf-8-sig") as arq:
        next(arq)
        entradas = [linha.split()[0] for linha in arq if linha.strip()]
    with Pool() as pool:
        validas = set().union(*pool.imap_unordered(lote, [entradas[i::64] for i in range(64)]))
    lista = {p: VEZES.get(p, 0) for p in validas}
    print(f"VERO: {len(entradas)} entradas -> {len(lista)} formas, {sum(1 for n in lista.values() if n)} com frequência")
    for t in ler_termos():
        lista[t] = max(lista.get(t, 0), VEZES.get(t, 0), PISO_DO_TERMO) if len(t) >= 5 else lista.get(t, 0)
    portugues = frozenset(lista)

    # Daqui em diante, só para reconhecer a palavra e não mexer nela.
    de_fora = {}
    for i, (p, n) in enumerate(ler_vezes("en_50k.txt").items()):
        if p not in validas and LETRAS.fullmatch(p) and i < 20000:
            if len(p) >= 4 and n >= 1500:
                lista[p] = lista.get(p, 0) + INGLES
            elif p not in lista:
                de_fora[p] = n if len(p) >= 4 else 0  # em mensagem, "con" e "nap" são erro de digitação
    nomes = {b.lower() for b in (e.partition("/")[0] for e in entradas) if b.isalpha() and b != b.lower()}
    comuns = {som(p) for p in portugues if lista[p] >= 1000}
    # Comum nas legendas e fora dos dicionários: quase sempre nome. Se soa como palavra comum, é erro de digitação.
    nomes |= {p for p, n in VEZES.items() if n >= 50 and som(p) not in comuns}
    de_fora |= {p: de_fora.get(p, 0) for p in nomes if LETRAS.fullmatch(p) and p not in lista}
    # Muitos são erro de digitação que a legenda repetiu ("iso", "tudi"): com as vezes, o motor sabe quando desconfiar.
    lista |= {p: DE_FORA + max(1, n + VEZES.get(p, 0)) for p, n in de_fora.items()}
    print(f"termos, inglês e {len(de_fora)} de fora: {len(lista)} no total")

    with open(SAIDA, "w", encoding="utf-8") as arq:
        arq.writelines(f"{p}\t{lista[p]}\n" for p in sorted(lista))
    for p in ("relação", "acesso", "prefiro", "procura", "remoto", "desconectando", "selecionei", "resetamos", "printei"):
        assert p in lista, f"faltou {p}"
    for p in ("nao", "celualr", "relaçao", "quizer"):
        assert p not in lista, f"{p} não devia existir"
