#!/bin/bash
# Monta o pacote do Linux em target/tecla-certa_<versão>_amd64.deb
# Com --pessoal, sai também target/tecla-certa_<versão>_amd64_pessoal.deb, que entra com a conta Claude. Esse nunca se
# publica: a Anthropic não permite oferecer o login do Claude num aplicativo distribuído.
set -eu
umask 022
cd "$(dirname "$0")/.."
cd "$(pwd -P)"
versao=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
raiz=target/deb
lib=$raiz/usr/lib/tecla-certa
nome=com.larchertech.teclacerta
programas="tecla-certa-motor tecla-certa-ia tecla-certa-configuracoes"

# Um programa compilado num sistema novo não abre nos mais antigos. Com o docker, compila no Ubuntu 22.04.
if command -v docker > /dev/null; then
    docker build --quiet --tag tecla-certa-compila - < linux/Dockerfile > /dev/null
    cargo_antigo() {
        docker run --rm --user "$(id -u):$(id -g)" --env HOME --env RUSTFLAGS --env PATH="$HOME/.cargo/bin:/usr/bin:/bin" \
            --volume "$PWD:$PWD" --volume "$HOME/.cargo:$HOME/.cargo" --volume "$HOME/.rustup:$HOME/.rustup" \
            --workdir "$PWD" tecla-certa-compila cargo "$@"
    }
else
    echo "Sem docker: o pacote só vai abrir em sistemas tão novos quanto este." >&2
    cargo_antigo() { cargo "$@"; }
fi
# Sem isto, o programa pronto carregaria o caminho da pasta de quem compilou.
export RUSTFLAGS="--remap-path-prefix=$HOME=/x ${RUSTFLAGS:-}"
cargo_antigo build --release --quiet --target-dir target/pacote -p tecla-certa-motor
# Estes dois rodam pouco e não têm pressa: compilados para ocupar menos espaço.
cargo_antigo build --release --quiet --target-dir target/pacote --config 'profile.release.opt-level="s"' \
    -p tecla-certa-ia -p tecla-certa-configuracoes
if [ "${1:-}" = --pessoal ]; then
    cargo_antigo build --release --quiet --target-dir target/pacote --manifest-path pessoal/conta-claude/Cargo.toml
fi
prontos=target/pacote/release
if grep -q TECLA_CERTA_ENDERECO $prontos/tecla-certa-ia; then
    echo "O auxiliar da IA foi compilado para teste e aceitaria outro endereço no lugar do da Anthropic." >&2
    exit 1
fi

rm -rf "$raiz"
install -Dm644 -t "$lib" linux/*.py linux/janela.js motor/dados/padrao.json $prontos/libtecla_certa.so
install -Dm755 -t "$lib" linux/tecla-certa $prontos/tecla-certa-ia $prontos/tecla-certa-configuracoes
install -Dm644 -t "$raiz/usr/share/ibus/component" linux/tecla-certa.xml
install -Dm644 -t "$raiz/usr/share/applications" linux/$nome.desktop
install -Dm644 configuracoes/ui/tecla-certa.svg "$raiz/usr/share/icons/hicolor/scalable/apps/$nome.svg"
install -Dm644 motor/dados/LEIA-ME.md "$raiz/usr/share/doc/tecla-certa/dicionario.md"
install -Dm644 linux/copyright "$raiz/usr/share/doc/tecla-certa/copyright"
# shellcheck disable=SC2086
python3 ferramentas/licencas.py x86_64-unknown-linux-gnu $programas | gzip -9n > "$raiz/usr/share/doc/tecla-certa/bibliotecas.txt.gz"
mkdir -p "$raiz/usr/bin" "$raiz/DEBIAN"
ln -s ../lib/tecla-certa/tecla-certa "$raiz/usr/bin/tecla-certa"
install -m755 -t "$raiz/DEBIAN" linux/pacote/*
glibc=$(objdump -T "$lib"/{libtecla_certa.so,tecla-certa-ia,tecla-certa-configuracoes} | grep -oP 'GLIBC_\K[0-9.]+' | sort -V | tail -1)
cat > "$raiz/DEBIAN/control" <<FIM_DO_CONTROLE
Package: tecla-certa
Version: $versao
Architecture: amd64
Maintainer: LarcherTech <MatheusLarcher@users.noreply.github.com>
Depends: ibus, python3, python3-gi, gir1.2-ibus-1.0, gir1.2-secret-1, libxkbcommon0, libx11-data, libfontconfig1, libc6 (>= $glibc)
Section: utils
Priority: optional
Installed-Size: $(du -sk "$raiz/usr" | cut -f1)
Homepage: https://github.com/MatheusLarcher/tecla-certa
Description: Corretor de português do Brasil para qualquer programa
 Corrige o que se digita no teclado e mostra a sugestão ao lado da palavra.
 Funciona sem internet. Instalar não liga nada: para ligar, abra o Tecla Certa no menu de programas.
FIM_DO_CONTROLE
dpkg-deb --root-owner-group --build "$raiz" "target/tecla-certa_${versao}_amd64.deb"
if [ "${1:-}" = --pessoal ]; then
    rm -rf "$raiz-pessoal"
    cp -a "$raiz" "$raiz-pessoal"
    install -Dm755 -t "$raiz-pessoal/usr/lib/tecla-certa" $prontos/tecla-certa-claude
    dpkg-deb --root-owner-group --build "$raiz-pessoal" "target/tecla-certa_${versao}_amd64_pessoal.deb"
fi
