# Tecla Certa para Android

Teclado completo com corretor de português do Brasil. É o [HeliBoard](https://github.com/HeliBorg/HeliBoard) 4.2, de 12/10/2026, modificado em dezembro de 2026 por LarcherTech.

O que muda em relação ao HeliBoard:

- Em português, quem corrige é o motor deste projeto (pasta `motor/`), o mesmo do Windows e do Linux. A troca acontece no espaço, e apagar logo depois desfaz e ensina a palavra.
- A IA, opcional e desligada de fábrica, corrige a frase com a chave da própria pessoa. **Por isso o app pede acesso à internet, que o HeliBoard não pede.** Sem ligar a IA, nada vai para a rede.
- Saíram a coleta de gestos, o acesso aos contatos, a cópia de segurança do Google e o texto digitado que ia para o log.
- Saíram os dicionários de búlgaro, bengali e húngaro, por licença não confirmada. O de português do Brasil é nosso (`motor/dados/LEIA-ME.md`).
- Nome, ícone e identificador são outros: os dois teclados podem ficar no mesmo aparelho.

O nosso código fica em `app/src/main/java/com/larchertech/teclacerta`. O resto é o do HeliBoard, mudado só onde precisa, para a próxima versão dele entrar sem conflito.

## Compilar

Precisa do JDK 21, do Python 3, do Rust e do Android SDK (`ANDROID_HOME`), com o NDK 28.0.13004108.

```
rustup target add armv7-linux-androideabi aarch64-linux-android i686-linux-android x86_64-linux-android
./gradlew assembleNouserlib       # o APK, sem assinatura
./gradlew testRunTestsUnitTest    # os testes do HeliBoard
```

`empacota.sh` gera o pacote da loja, assinado, e `confere_pacote.py` audita o resultado.

## Licença e créditos

GPL-3.0 (`LICENSE`), a mesma do HeliBoard. Partes vêm do teclado do Android, em Apache-2.0 (`LICENSE-Apache-2.0`), e há arte em CC BY-SA 4.0 (`LICENSE-CC-BY-SA-4.0`). O teclado é obra de quem fez o [HeliBoard](https://github.com/HeliBorg/HeliBoard/graphs/contributors), o [OpenBoard](https://github.com/openboard-team/openboard), o [teclado do Android](https://android.googlesource.com/platform/packages/inputmethods/LatinIME/) e os projetos que eles citam: LineageOS, Simple Keyboard, Indic Keyboard e FlorisBoard. Dicionários e bibliotecas: `app/src/main/assets/creditos.txt`.
