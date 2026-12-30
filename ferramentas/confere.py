"""Barra segredo e dado confidencial antes de qualquer envio ao GitHub.

Uso: confere.py arquivos  <confidencial.txt> <mensagens> <pasta ou pacote> ...
     confere.py historico <confidencial.txt> <mensagens> <repositório>

<mensagens> é um arquivo, ou a pasta com todos os mensagens*.txt.
"arquivos" abre também o que está dentro de .apk, .aab, .msix, .zip e .deb. "historico" olha tudo o
que já entrou em algum commit, de qualquer ramo, inclusive o que foi apagado depois.
Achou algo: sai com 1 e diz onde e o tipo, nunca o valor. Sem as listas, ou sem nada para conferir,
também sai com 1.
As listas ficam fora do repositório: dentro dele, elas mesmas vazariam.
"""
import glob
import io
import os
import re
import subprocess
import sys
import tarfile
import zipfile

PADROES = {
    "chave privada": rb"-----BEGIN [A-Z ]*PRIVATE KEY-----",
    "chave da Anthropic": rb"\bsk-ant-[\w-]{20,}",
    "token do GitHub": rb"\b(?:gh[pousr]|github_pat)_\w{20,}",
    "chave do Google": rb"\bAIza[\w-]{35}",
    "senha de assinatura": rb"(?i)\b(?:store|key)Password\s*[=:]\s*[\"']?(?!System\b|providers\b)[\w!@#%^&*.+-]{4,}",
    "pasta de um PC": rb"/home/[a-z_][\w-]*/|[A-Za-z]:\\{1,2}Users\\{1,2}[^\\\s\"<>%$]+\\",
}
PADROES = {tipo: re.compile(p) for tipo, p in PADROES.items()}
# IP que não é de rede local. Só em arquivo de texto: programa compilado tem números que parecem IP.
# "Created-By: 21.0.13.1" é a versão do Java, que o jarsigner escreve no pacote assinado, e Version="1.1.0.0" é a do
# pacote do Windows, no manifesto dele.
_N = rb"(?:25[0-5]|2[0-4]\d|1?\d?\d)"
IP_PUBLICO = re.compile(
    rb"(?<![\d.])(?<!Created-By: )(?<! Version=\")(?!(?:0|10|127|255)\.|192\.168\.|169\.254\.|172\.(?:1[6-9]|2\d|3[01])\.)(?:" + _N + rb"\.){3}" + _N + rb"(?![\d.])"
)
NOMES = re.compile(
    r"(?i)\.(jks|keystore|p12|pfx)$|(^|/)(keystore|local)\.properties$|(^|/)\.env(\.\w+)?$"
    r"|(^|/)docs/spec/|(^|/)(mensagens[\w-]*|confidencial)\.txt$"
)
NOREPLY = (b"@users.noreply.github.com", b"noreply@github.com")


def ler(caminho):
    with open(caminho, encoding="utf-8") as f:
        linhas = [l.strip() for l in f if l.strip() and not l.startswith("#")]
    if not linhas:
        sys.exit(f"lista vazia: {caminho}")
    return linhas


def ler_mensagens(alvo):
    arquivos = glob.glob(os.path.join(glob.escape(alvo), "mensagens*.txt")) if os.path.isdir(alvo) else [alvo]
    if not arquivos:
        sys.exit(f"nenhum mensagens*.txt em {alvo}")
    return [m for a in arquivos for m in ler(a)]


def pedacos(mensagem):
    """De 6 em 6 palavras, para achar também a cópia de só uma parte. Mensagem curta demais não identifica nada."""
    p = mensagem.split()
    if len(p) <= 6:
        return [mensagem] if len(mensagem) >= 20 else []
    return [" ".join(p[i : i + 6]) for i in range(0, len(p) - 5, 6)] + [" ".join(p[-6:])]


def do_ar(dados):
    i = 8
    while i + 60 <= len(dados):
        tamanho = int(dados[i + 48 : i + 58])
        yield dados[i : i + 16].decode().strip(" /"), dados[i + 60 : i + 60 + tamanho]
        i += 60 + tamanho + tamanho % 2


def abrir(nome, dados):
    """O arquivo e, se for pacote, tudo o que há dentro. Pacote que não abre derruba a conferência."""
    yield nome, dados
    if dados[:4] == b"PK\x03\x04":
        with zipfile.ZipFile(io.BytesIO(dados)) as z:
            for i in z.infolist():
                if not i.is_dir():
                    yield from abrir(f"{nome}!{i.filename}", z.read(i))
    elif dados[:8] == b"!<arch>\n":
        for parte, conteudo in do_ar(dados):
            yield from abrir(f"{nome}!{parte}", conteudo)
    elif re.search(r"\.tar(\.\w+)?$|\.tgz$", nome):
        with tarfile.open(fileobj=io.BytesIO(dados), mode="r:*") as t:
            for m in t:
                conteudo = t.extractfile(m).read() if m.isfile() else m.linkname.encode()
                yield from abrir(f"{nome}!{m.name}", conteudo)


def de_arquivos(alvos):
    for alvo in alvos:
        if os.path.isfile(alvo):
            with open(alvo, "rb") as f:
                yield os.path.basename(alvo), f.read()
        for pasta, subpastas, arquivos in os.walk(alvo):
            subpastas[:] = [s for s in subpastas if s != ".git"]
            for a in arquivos:
                caminho = os.path.join(pasta, a)
                if not os.path.islink(caminho):
                    with open(caminho, "rb") as f:
                        yield os.path.relpath(caminho, alvo), f.read()


def do_historico(repo):
    def git(*args, entrada=None):
        return subprocess.run(["git", "-C", repo, *args], input=entrada, capture_output=True, check=True).stdout

    nomes = {}
    for linha in git("rev-list", "--objects", "--all").splitlines():
        sha, _, caminho = linha.partition(b" ")
        nomes[sha] = caminho.decode(errors="replace")
    saida = git("cat-file", "--batch", entrada=b"\n".join(nomes) + b"\n") if nomes else b""
    i = 0
    while i < len(saida):
        fim = saida.index(b"\n", i)
        sha, tipo, tamanho = saida[i:fim].split()
        corpo = saida[fim + 1 : fim + 1 + int(tamanho)]
        i = fim + 2 + int(tamanho)
        if tipo == b"blob":
            yield nomes[sha], corpo
        elif tipo == b"commit":
            yield f"commit {sha[:8].decode()}", corpo


def problemas(nome, dados, termos, mensagens):
    if NOMES.search(nome):
        yield "arquivo que não pode ir"
    if nome.startswith("commit "):
        emails = re.findall(rb"^(?:author|committer) .*<([^>]*)>", dados, re.M)
        if not all(e.endswith(NOREPLY) for e in emails):
            yield "commit sem o e-mail noreply do GitHub"
    versoes = [nome.encode() + b"\n" + dados]
    if b"\0" not in dados and IP_PUBLICO.search(dados):
        yield "IP de servidor"
    if b"\0" in dados:
        versoes.append(dados.replace(b"\0", b""))  # o Windows guarda texto com um zero entre as letras
    for v in versoes:
        for tipo, padrao in PADROES.items():
            if padrao.search(v):
                yield tipo
        minusculo = v.lower()
        if any(t.search(v) if isinstance(t, re.Pattern) else t in minusculo for t in termos):
            yield "dado confidencial"
        if any(m in minusculo for m in mensagens):
            yield "mensagem do usuário"


def main():
    if len(sys.argv) < 5 or sys.argv[1] not in ("arquivos", "historico"):
        sys.exit(__doc__)
    modo, lista, caminho_mensagens, *alvos = sys.argv[1:]
    termos = [re.compile(l[3:].encode()) if l.startswith("re:") else l.encode().lower() for l in ler(lista)]
    mensagens = {p.encode().lower() for m in ler_mensagens(caminho_mensagens) for p in pedacos(m)}
    fonte = de_arquivos(alvos) if modo == "arquivos" else do_historico(alvos[0])
    vistos, achados = 0, set()
    for nome, dados in fonte:
        for n, d in abrir(nome, dados):
            vistos += 1
            achados.update(f"{n}: {tipo}" for tipo in problemas(n, d, termos, mensagens))
    if not vistos:
        sys.exit("nada para conferir")
    for a in sorted(achados):
        print("BARRADO", a)
    print(f"{vistos} itens conferidos, {len(achados)} problemas")
    sys.exit(1 if achados else 0)


if __name__ == "__main__":
    main()
