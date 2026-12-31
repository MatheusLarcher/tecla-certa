# Dicionário do motor

`palavras.fst` é a lista pronta, embutida no programa. Para gerar de novo, baixe as fontes numa pasta e rode, na raiz do projeto:

```
python3 -I ferramentas/gerar_lexico.py <pasta das fontes> motor/dados/termos.txt lista.tsv
cargo run --release -p monta-dicionario -- lista.tsv motor/dados/palavras.fst
```

`pares.fst` diz quantas vezes uma palavra vem depois da outra, e é o que faz "te ano" virar "te amo". Ele sai das [legendas em português do Brasil do OPUS](https://object.pouta.csc.fi/OPUS-OpenSubtitles/v2018/mono/pt_br.txt.gz) (2,1 GB) em menos de 1 minuto:

```
zcat pt_br.txt.gz | cargo run --release -p monta-dicionario -- pares motor/dados/palavras.fst motor/dados/pares.fst
```

No Android, o motor também corrige, mas quem completa a palavra é o teclado, com `android/app/src/main/assets/dicts/main_pt-BR.dict`. Ele sai da mesma lista, só com as palavras comuns, pelo [dicttool](https://github.com/remi0s/aosp-dictionary-tools):

```
cargo run --release -p monta-dicionario -- android motor/dados/palavras.fst motor/dados/ofensivas.txt lista.combined
java -jar dicttool_aosp.jar makedict -s lista.combined -d android/app/src/main/assets/dicts/main_pt-BR.dict
```

| Fonte | Para quê | Licença |
|---|---|---|
| [VERO 3.2](https://github.com/LibreOffice/dictionaries/tree/master/pt_BR), de Raimundo Santos Moura (`pt_BR.dic`, `pt_BR.aff`) | Quais palavras existem | LGPLv3 e MPL |
| [FrequencyWords 2018](https://github.com/hermitdave/FrequencyWords/tree/master/content/2018), de Hermit Dave ([pt_br_full.txt](https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018/pt_br/pt_br_full.txt), [en_50k.txt](https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018/en/en_50k.txt)) | Quais são comuns, e o inglês e os nomes que não se corrigem | CC BY-SA 4.0 |
| `termos.txt`, deste projeto | Termos de informática e marcas | GPL-3.0 |
| `ofensivas.txt`, deste projeto | O que o teclado do Android não sugere quando a pessoa bloqueia palavras ofensivas | GPL-3.0 |

O que foi mudado: as formas de cada verbete do VERO foram geradas e juntadas às contagens da FrequencyWords num arquivo só.
