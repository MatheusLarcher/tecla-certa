# Tecla Certa

Corretor de português do Brasil para **Linux, Windows e Android**. Grátis, de código aberto e sem anúncio.

Você escreve `o celualr nao liga` e, ao apertar espaço, vira `o celular não liga`. No computador ele corrige o que você digita no teclado físico, dentro dos programas que você já usa, e mostra a sugestão ao lado da palavra. No Android é um teclado completo, com as sugestões em cima.

**[Página do app](https://matheuslarcher.github.io/tecla-certa/)** · **[Baixar](https://github.com/MatheusLarcher/tecla-certa/releases)** · **[Política de privacidade](https://matheuslarcher.github.io/tecla-certa/privacidade/)**

## O que ele faz

- Corrige no espaço, e só quando tem certeza. Na dúvida, mostra a sugestão e espera você escolher.
- Separa palavras grudadas: `euquero uma pizza` vira `eu quero uma pizza`. Vale também quando o dedo pega uma letra no lugar do espaço: `minhabluz` vira `minha luz`.
- Olha a palavra anterior: `te ano` vira `te amo`, mas `o ano` fica.
- Backspace logo depois da troca desfaz e ensina a palavra.
- Funciona sem internet. Em campo de senha, não faz nada.
- **IA, opcional e desligada de fábrica:** lê a frase inteira e acerta o que o dicionário não vê (`eu quero sabe mais não deu` vira `eu quero saber mas não deu`). Usa a chave da Anthropic de cada pessoa. **Com ela ligada, quase tudo o que se digita vai para a Anthropic.** O app avisa isso antes de ligar, e a [política de privacidade](https://matheuslarcher.github.io/tecla-certa/privacidade/) explica.

## Em que foi testado

| Sistema | Testado | Não testado, ou não funciona |
|---|---|---|
| Linux | Kubuntu 26.04, KDE no Wayland: Kate, Chrome, programas GTK, Qt e Electron | GNOME, X11 e Firefox. No LibreOffice Writer ele sugere, mas não troca |
| Windows | Windows 11: Chrome e Bloco de Notas | Word, Windows 10. Não corrige em programa aberto como administrador |
| Android | Android 16, no emulador | Celular de verdade, tablet, versões anteriores |

## As pastas

| Pasta | O que é |
|---|---|
| `motor/` | A correção, em Rust, a mesma nos três sistemas, com o dicionário dentro |
| `linux/` | O corretor do Linux, pelo IBus, e a montagem do `.deb` |
| `windows/` | O corretor do Windows e a montagem do pacote da Microsoft Store |
| `android/` | O teclado, feito a partir do [HeliBoard](https://github.com/HeliBorg/HeliBoard) |
| `ia/` e `servidor-falso/` | A chamada da IA no computador, e o servidor de mentira dos testes dela |
| `configuracoes/` | A janela de configurações do Linux e do Windows |
| `ferramentas/` | O gerador do dicionário, a lista de licenças e a conferência que roda antes de publicar |

## Compilar

Precisa do [Rust](https://rustup.rs) e do Python 3.

```
cargo test --workspace         # os testes
linux/empacota.sh              # target/tecla-certa_<versão>_amd64.deb (com o docker, abre do Ubuntu 22.04 em diante)
windows/pacote/monta.ps1       # target\tecla-certa_<versão>_x64.msix, no Windows com o SDK
android/README.md              # o teclado tem as instruções dele
```

## Licença

[GPL-3.0](LICENSE). Os dicionários, o teclado e as bibliotecas têm autores e licenças próprios, em [CREDITOS.md](CREDITOS.md).
