# Créditos

O Tecla Certa é © 2026 LarcherTech, com licença [GPL-3.0](LICENSE). Ele existe porque estas pessoas publicaram o trabalho delas.

## Dicionários

| Fonte | Para quê | Licença |
|---|---|---|
| [VERO 3.2](https://github.com/LibreOffice/dictionaries/tree/master/pt_BR), © 2006-2013 Raimundo Santos Moura | Quais palavras existem | LGPLv3 e MPL |
| [FrequencyWords 2018](https://github.com/hermitdave/FrequencyWords), de Hermit Dave, a partir das legendas do [OpenSubtitles](https://www.opensubtitles.org/) | Quais palavras são comuns | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/deed.pt-br) |
| [OpenSubtitles 2018](https://opus.nlpl.eu/OpenSubtitles-v2018.php), do OPUS (Lison e Tiedemann, 2016), a partir do [OpenSubtitles](https://www.opensubtitles.org/) | Quantas vezes uma palavra vem depois da outra. Só as contagens entram, nunca as frases | |

**O que mudou:** as formas de cada verbete do VERO foram geradas e juntadas às contagens da FrequencyWords num arquivo só. O passo a passo está em [`motor/dados/LEIA-ME.md`](motor/dados/LEIA-ME.md).

## Teclado do Android

É o [HeliBoard](https://github.com/HeliBorg/HeliBoard) 4.2, modificado. A licença é a GPL-3.0, com partes em [Apache-2.0](android/LICENSE-Apache-2.0) e arte em [CC BY-SA 4.0](android/LICENSE-CC-BY-SA-4.0). Ele vem do [OpenBoard](https://github.com/openboard-team/openboard) e do [teclado do Android](https://android.googlesource.com/platform/packages/inputmethods/LatinIME/). Os dicionários dos outros idiomas são do teclado do Android, em Apache-2.0. O que mudamos está em [`android/README.md`](android/README.md).

## Bibliotecas

- **Janela de configurações:** [Slint](https://slint.dev), da SixtyFPS GmbH, usado aqui sob a GPL-3.0.
- **IA:** a biblioteca da [Anthropic](https://www.anthropic.com) para Rust, em Apache-2.0.
- **Android:** AndroidX e Compose, do Google, e Kotlin, da JetBrains, em Apache-2.0.
- **As demais, em Rust:** a lista completa, com autores e licenças, vai dentro de cada programa. Para gerar: `python3 ferramentas/licencas.py x86_64-unknown-linux-gnu tecla-certa-motor tecla-certa-ia tecla-certa-configuracoes`.

## Página

As letras são a [Playwrite Brasil](https://github.com/TypeTogether/Playwrite), da TypeTogether, e a [Atkinson Hyperlegible Next](https://github.com/googlefonts/atkinson-hyperlegible-next), do Braille Institute, as duas com a SIL Open Font License 1.1. O texto da licença está em [`docs/fontes`](docs/fontes).
