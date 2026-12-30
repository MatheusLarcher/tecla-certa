#!/usr/bin/env python3
"""Audita o pacote da loja e o APK: o que ele pede, o que abre a outros apps, a rede, as bibliotecas e a assinatura.
Precisa de ANDROID_HOME (build-tools 36.0.0 e o NDK do projeto) e de BUNDLETOOL, o caminho do bundletool.jar."""
import os
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

SDK = Path(os.environ["ANDROID_HOME"])
ANDROID = "{http://schemas.android.com/apk/res/android}"
APP = "com.larchertech.teclacerta"
PERMISSOES = {
    "android.permission.READ_USER_DICTIONARY", "android.permission.WRITE_USER_DICTIONARY",  # dicionário pessoal
    "android.permission.RECEIVE_BOOT_COMPLETED", "android.permission.VIBRATE",
    "android.permission.INTERNET",  # só a IA
    f"{APP}.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION",  # do próprio app, posta pela biblioteca do Android
}
# Os que o HeliBoard já abre, e o da biblioteca do Android que só o sistema chama.
ABERTOS = {
    "helium314.keyboard.latin.LatinIME", "helium314.keyboard.latin.spellcheck.AndroidSpellCheckerService",
    "helium314.keyboard.settings.SettingsActivity", "helium314.keyboard.settings.SettingsActivity2",
    "helium314.keyboard.latin.spellcheck.SpellCheckerSettingsActivity", "helium314.keyboard.latin.SystemBroadcastReceiver",
    "androidx.profileinstaller.ProfileInstallReceiver",
}
ARQUITETURAS = {"armeabi-v7a", "arm64-v8a", "x86", "x86_64"}
erros = []


def confere(certo, o_que):
    if not certo:
        erros.append(o_que)


def roda(*comando):
    return subprocess.run([str(c) for c in comando], capture_output=True, text=True, check=True).stdout


def manifesto(raiz, onde):
    app = raiz.find("application")
    confere(raiz.get("package") == APP, f"{onde}: identificador {raiz.get('package')}")
    confere(app.get(ANDROID + "debuggable") in (None, "false"), f"{onde}: debuggable")
    confere(app.get(ANDROID + "allowBackup") == "false", f"{onde}: allowBackup")
    confere(app.get(ANDROID + "usesCleartextTraffic") == "false", f"{onde}: tráfego sem criptografia")
    confere(app.get(ANDROID + "networkSecurityConfig") is None, f"{onde}: networkSecurityConfig")
    pede = {p.get(ANDROID + "name") for p in raiz if p.tag.startswith("uses-permission")}
    confere(pede == PERMISSOES, f"{onde}: permissões {sorted(pede ^ PERMISSOES)}")
    pecas = [p for p in app if p.tag in ("activity", "activity-alias", "service", "receiver", "provider")]
    abertos = {p.get(ANDROID + "name") for p in pecas if p.get(ANDROID + "exported") == "true"}
    confere(abertos == ABERTOS, f"{onde}: abertos a outros apps {sorted(abertos ^ ABERTOS)}")
    print(f"{onde}: versão {raiz.get(ANDROID + 'versionName')} ({raiz.get(ANDROID + 'versionCode')}), "
          f"{len(pede)} permissões, {len(abertos)} de {len(pecas)} componentes abertos")


def bibliotecas(pacote, onde):
    objdump = next(SDK.glob("ndk/28.0.13004108/toolchains/llvm/prebuilt/*/bin/llvm-objdump"))
    por_arquitetura = {}
    with zipfile.ZipFile(pacote) as z, tempfile.TemporaryDirectory() as pasta:
        for nome in z.namelist():
            if achado := re.search(r"(?:^|/)lib/([^/]+)/([^/]+\.so)$", nome):
                arquitetura, so = achado.groups()
                por_arquitetura.setdefault(arquitetura, set()).add(so)
                if arquitetura in ("arm64-v8a", "x86_64"):
                    linhas = [li for li in roda(objdump, "-p", z.extract(nome, pasta)).splitlines() if " LOAD " in f" {li} "]
                    confere(linhas and all(li.endswith("align 2**14") for li in linhas), f"{onde}: {nome} fora dos 16 KB")
    confere(set(por_arquitetura) == ARQUITETURAS, f"{onde}: arquiteturas {sorted(por_arquitetura)}")
    confere(len({frozenset(s) for s in por_arquitetura.values()}) == 1, f"{onde}: bibliotecas diferentes por arquitetura")
    confere(all("libtecla_certa.so" in s for s in por_arquitetura.values()), f"{onde}: falta o motor")
    print(f"{onde}: {sorted(next(iter(por_arquitetura.values())))} em {len(por_arquitetura)} arquiteturas")


def do_apk(texto):
    """A saída do `aapt2 dump xmltree`, com o recuo dizendo quem está dentro de quem."""
    raiz, pilha = None, []
    for linha in texto.splitlines():
        recuo = len(linha) - len(linha.lstrip())
        if achado := re.match(r"\s*E: ([\w.-]+)", linha):
            while pilha and pilha[-1][0] >= recuo:
                pilha.pop()
            no = ET.Element(achado[1]) if not pilha else ET.SubElement(pilha[-1][1], achado[1])
            raiz = no if raiz is None else raiz
            pilha.append((recuo, no))
        elif achado := re.match(r'\s*A: (?:http://schemas\.android\.com/apk/res/android:)?([\w.]+)(\(0x\w+\))?=(?:"([^"]*)"|(\S+))', linha):
            nome, do_android, texto_do_valor, valor = achado.groups()
            pilha[-1][1].set((ANDROID if do_android else "") + nome, texto_do_valor if texto_do_valor is not None else valor)
    return raiz


aab, apk = map(Path, sys.argv[1:3])
bt = SDK / "build-tools/36.0.0"
manifesto(ET.fromstring(roda("java", "-jar", os.environ["BUNDLETOOL"], "dump", "manifest", f"--bundle={aab}")), "loja")
manifesto(do_apk(roda(bt / "aapt2", "dump", "xmltree", "--file", "AndroidManifest.xml", apk)), "apk")
for pacote, onde in ((aab, "loja"), (apk, "apk")):
    bibliotecas(pacote, onde)
confere("jar verified" in roda("jarsigner", "-verify", aab), "loja: assinatura")
certificado = re.search(r"SHA-256 digest: (\w+)", roda(bt / "apksigner", "verify", "--print-certs", apk))[1]
print(f"apk: assinado por {certificado}")
print(f"tamanho: loja {aab.stat().st_size / 1e6:.1f} MB, apk {apk.stat().st_size / 1e6:.1f} MB")
if erros:
    sys.exit("RECUSADO\n" + "\n".join(erros))
print("pacotes conferidos")
