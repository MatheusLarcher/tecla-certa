"""A chave da IA ou o token da conta Claude, guardados no cofre de senhas do sistema.

Toda chamada espera o cofre: trancado, ele pede a senha à pessoa. O motor chama daqui fora da linha principal.
"""
import gi
from gi.repository import Gio, GLib

import ajustes

PROGRAMA = "Tecla Certa"  # também é a pasta na carteira do KDE
CHAVE = "Chave da IA (Anthropic)"
CONTA = "Token do Claude Code (1 ano)"


class Carteira:
    """KWallet, sem passar pelo Secret Service: no KDE ele pode ser de outro cofre, trancado com outra senha."""

    def __init__(self, bus, nome):
        self.bus, self.nome = bus, nome

    def chama(self, metodo, tipos="()", *valores):
        return self.bus.call_sync("org.kde.kwalletd6", "/modules/kwalletd6", "org.kde.KWallet", metodo,
                                  GLib.Variant(tipos, valores), None, 0, GLib.MAXINT).unpack()[0]

    def __enter__(self):
        self.carteira = self.chama("networkWallet")
        self.numero = self.chama("open", "(sxs)", self.carteira, 0, PROGRAMA)
        if self.numero < 0:
            raise OSError("a carteira do KDE não foi aberta")
        self.chave = (self.numero, PROGRAMA, self.nome)
        return self

    def __exit__(self, *_):
        # `close` deixa o nosso nome na lista de quem usa a carteira, e ela não fecharia sozinha por nossa causa.
        self.chama("disconnectApplication", "(ss)", self.carteira, PROGRAMA)

    def le(self):
        return self.chama("readPassword", "(isss)", *self.chave, PROGRAMA)

    def grava(self, chave):
        self.chama("createFolder", "(iss)", self.numero, PROGRAMA, PROGRAMA)
        if self.chama("writePassword", "(issss)", *self.chave, chave, PROGRAMA):
            raise OSError("a carteira do KDE não gravou")

    def apaga(self):
        self.chama("removeEntry", "(isss)", *self.chave, PROGRAMA)


class SecretService:
    """GNOME e os outros."""

    def __init__(self, nome):
        self.nome = nome

    def __enter__(self):
        gi.require_version("Secret", "1")
        from gi.repository import Secret
        self.s = Secret
        texto = Secret.SchemaAttributeType.STRING
        self.qual = Secret.Schema.new(ajustes.NOME, Secret.SchemaFlags.NONE, {"uso": texto}), {"uso": "conta" if self.nome == CONTA else "ia"}
        return self

    def __exit__(self, *_):
        pass

    def le(self):
        return self.s.password_lookup_sync(*self.qual) or ""

    def grava(self, chave):
        self.s.password_store_sync(*self.qual, self.s.COLLECTION_DEFAULT, f"{PROGRAMA}: {self.nome}", chave)

    def apaga(self):
        self.s.password_clear_sync(*self.qual)


def abre(nome=CHAVE):
    """Use com `with`. Se o cofre não abrir, sai GLib.Error ou OSError."""
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    kde = bus.call_sync("org.freedesktop.DBus", "/", "org.freedesktop.DBus", "NameHasOwner",
                        GLib.Variant("(s)", ("org.kde.KWin",)), None, 0, -1).unpack()[0]
    carteira = Carteira(bus, nome)
    try:
        if kde and carteira.chama("isEnabled"):
            return carteira
    except GLib.Error:
        pass  # KDE sem a carteira instalada
    return SecretService(nome)
