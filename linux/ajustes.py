"""Ajustes e caminhos do Tecla Certa no Linux, para o motor do IBus e para o comando `tecla-certa`."""
import json
from pathlib import Path

from gi.repository import GLib

AQUI = Path(__file__).resolve().parent
ARQUIVO = Path(GLib.get_user_config_dir(), "tecla-certa", "ajustes.json")
PALAVRAS = Path(GLib.get_user_data_dir(), "tecla-certa", "palavras.txt")
NOME = "com.larchertech.teclacerta"  # no D-Bus e no KWin
MOTOR = "tecla-certa"  # no IBus


def _da_pessoa():
    try:
        lido = json.loads(ARQUIVO.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    return lido if isinstance(lido, dict) else {}


def le():
    return json.loads((AQUI / "padrao.json").read_text(encoding="utf-8")) | _da_pessoa()


def grava(**mudou):
    ARQUIVO.parent.mkdir(parents=True, exist_ok=True)
    novo = ARQUIVO.with_suffix(".novo")
    novo.write_text(json.dumps(_da_pessoa() | mudou, ensure_ascii=False, indent=2), encoding="utf-8")
    novo.replace(ARQUIVO)
