//! Palavras grudadas por falta do espaço: "vocevai" vira "você vai".

use crate::{DE_FORA, INGLES, Parecida, sem_acento};
use fst::raw::{Fst, Node, Output};

/// Logaritmo do total de palavras contadas nas legendas.
pub const TOTAL: f64 = 19.87;
const PESO_DO_ERRO: f64 = 4.5;
/// Custo de cada espaço que faltou. Alto, para não partir palavra que já está certa: "parada" em "para da".
const FALTA_ESPACO: f64 = 0.4;
/// Teclas logo acima da barra: o dedo que ia no espaço pega uma delas. "minhabluz" é "minha luz".
/// As da ponta custam mais, porque o dedo raramente cai nelas.
const ACIMA_DO_ESPACO: &[(char, f64)] = &[('v', 0.7), ('b', 0.7), ('n', 0.7), ('c', 1.1), ('m', 1.1)];
/// O que a separação ganha por explicar todas as letras, na disputa com as palavras parecidas: "vaiser" não é "vai".
const EXPLICA_TUDO: f64 = 4.5;
/// Em palavra de até 5 letras a separação casa por acaso ("noso", "nos o") e ganha menos.
const EXPLICA_TUDO_CURTA: f64 = 2.5;
const FALTA_ACENTO: f64 = 0.3;
/// Abaixo disto é nome ou palavra de fora partida em pedaços. Quanto mais letras explicadas, menor a exigência.
const PISO: f64 = 16.5;
const PISO_POR_LETRA: f64 = 2.5;
/// Vezes que o pedaço precisa aparecer nas legendas: de 4 letras, e maior.
const COMUM: u64 = 300;
const COMUM_LONGA: u64 = 200;
/// Teto do inglês, contado em legendas em inglês.
const VEZES_DO_INGLES: u64 = 3000;
const MELHORES: usize = 3;
/// Quase não aparecem em legenda, mas em mensagem são comuns.
#[rustfmt::skip]
const DE_MENSAGEM: &[(&str, u64)] = &[
    ("q", 5_000_000), ("vc", 3_000_000), ("vcs", 300_000), ("oq", 300_000), ("tbm", 300_000), ("pq", 300_000),
    ("ta", 300_000), ("to", 300_000), ("tô", 100_000), ("tava", 100_000), ("hj", 100_000), ("app", 100_000), ("pc", 100_000),
];
/// Separar daqui quase sempre erra: "supergênio", "provocantemente", "agente vai" (a gente vai).
#[rustfmt::skip]
const NUNCA: &[&str] = &[
    "agente", "oque", "oquê", "mente", "micro", "mini", "neuro", "semi", "anti", "auto", "trans", "mega", "ultra", "proto", "meta",
    "tele", "super", "extra", "hiper", "zinho", "zinha", "zinhos", "zinhas",
];
/// Com menos de 4 letras quase tudo casa com alguma sigla ou nome: só estes pedaços contam. O "te" fica de fora:
/// "teclaro" é "teclado", não "te claro".
#[rustfmt::skip]
const CURTAS: &[&str] = &[
    "a", "e", "o", "é", "à", "má", "fé", "de", "eu", "um", "se", "em", "do", "me", "da", "no", "os", "na", "as", "ou",
    "ao", "às", "ir", "vi", "ia", "ai", "si", "la", "tu", "to", "ti", "oi", "só", "já", "há", "lá", "aí", "vá", "tá",
    "tô", "dê", "vê", "cá", "pé", "voz", "for", "tal", "teu", "rei", "dor", "tom", "dez", "bar", "sul", "rio", "ora",
    "dou", "lua", "par", "num", "aos", "que", "uma", "com", "por", "ele", "mas", "bem", "ela", "sim", "tem", "meu",
    "seu", "foi", "vai", "sua", "vou", "ser", "sei", "era", "nos", "bom", "ter", "sou", "mim", "ver", "pra", "dos",
    "sem", "dia", "pai", "vez", "nem", "boa", "faz", "fez", "das", "dar", "lhe", "diz", "fui", "vem", "fiz", "nas",
    "mal", "deu", "ano", "ali", "vir", "fim", "uns", "mil", "luz", "rua", "pro", "sai", "lei", "dei", "ler", "tua",
    "tia", "tio", "sol", "mar", "som", "cor", "uso", "usa", "nós", "mãe", "pôr", "pôs", "são", "não", "vão", "dão",
    "até", "mês",
];

/// `peso`: o de uma palavra, dados o dela sozinha e a que vem antes, vazia no começo.
pub fn separa(dicionario: &Fst<&'static [u8]>, digitada: &str, peso: impl Fn(&str, f64, &str) -> f64) -> Vec<Parecida> {
    let letras: Vec<char> = digitada.chars().collect();
    let n = letras.len();
    let mut ate: Vec<Vec<Parecida>> = vec![Vec::new(); n + 1];
    ate[0].push(Parecida { palavra: String::new(), peso: 0.0, pontos: TOTAL });
    for inicio in 0..n {
        if ate[inicio].is_empty() {
            continue;
        }
        let mut pedacos = Vec::new();
        casa(dicionario, dicionario.root(), Output::zero(), &letras[inicio..], &mut String::new(), 0.0, &mut pedacos);
        // Do mesmo tamanho só muda o acento: fica a mais provável.
        pedacos.sort_by(|a, b| (a.0.chars().count(), b.1).partial_cmp(&(b.0.chars().count(), a.1)).unwrap());
        pedacos.dedup_by_key(|p| p.0.chars().count());
        for (palavra, sozinha) in pedacos {
            let fim = inicio + palavra.chars().count();
            let escorregou = ACIMA_DO_ESPACO.iter().find(|(tecla, _)| fim + 1 < n && *tecla == letras[fim]);
            if inicio == 0 && fim == n {
                continue; // a palavra inteira não é separação
            }
            for antes in ate[inicio].clone() {
                let ultima = antes.palavra.rsplit(' ').next().unwrap_or_default();
                if ultima == palavra {
                    continue; // "hahahaha"
                }
                let pontos = peso(&palavra, sozinha, ultima);
                let (texto, espaco) = if inicio == 0 {
                    (palavra.clone(), 0.0)
                } else {
                    (format!("{} {palavra}", antes.palavra), PESO_DO_ERRO * FALTA_ESPACO)
                };
                let junta = Parecida { palavra: texto, peso: 0.0, pontos: antes.pontos + pontos - TOTAL - espaco };
                if let Some((_, custo)) = escorregou {
                    let pontos = junta.pontos - PESO_DO_ERRO * (custo - FALTA_ESPACO);
                    ate[fim + 1].push(Parecida { pontos, ..junta.clone() });
                }
                ate[fim].push(junta);
            }
            for ate in &mut ate[fim..=(fim + usize::from(escorregou.is_some()))] {
                ate.sort_by(|a, b| b.pontos.total_cmp(&a.pontos));
                ate.truncate(MELHORES);
            }
        }
    }
    let mut inteiras = ate.swap_remove(n);
    inteiras.iter_mut().for_each(|p| p.pontos += explica_tudo(n));
    inteiras
}

fn explica_tudo(letras: usize) -> f64 {
    if letras <= 5 { EXPLICA_TUDO_CURTA } else { EXPLICA_TUDO }
}

/// Se a separação pode entrar sozinha.
pub fn convence(pontos: f64, letras: usize) -> bool {
    pontos - explica_tudo(letras) + PISO_POR_LETRA * letras as f64 >= PISO
}

/// Palavras do dicionário que começam `letras`, com ou sem o acento que faltou.
fn casa(
    dicionario: &Fst<&'static [u8]>,
    no: Node,
    soma: Output,
    letras: &[char],
    palavra: &mut String,
    custo: f64,
    achadas: &mut Vec<(String, f64)>,
) {
    if no.is_final() && !palavra.is_empty() {
        let tamanho = palavra.chars().count();
        let giria = DE_MENSAGEM.iter().find(|(g, _)| custo == 0.0 && g == palavra);
        let vezes = Some(soma.cat(no.final_output()).value()).filter(|v| *v < DE_FORA).unwrap_or_default();
        let vezes = giria.map_or(vezes, |g| g.1);
        let curta = tamanho < 4 && giria.is_none() && !CURTAS.contains(&palavra.as_str());
        let vezes = if vezes >= INGLES && tamanho >= 5 { (vezes - INGLES).min(VEZES_DO_INGLES) } else { vezes };
        let minimo = if tamanho < 5 { COMUM } else { COMUM_LONGA };
        if (minimo..INGLES).contains(&vezes) && !curta && !NUNCA.contains(&palavra.as_str()) {
            achadas.push((palavra.clone(), (vezes as f64).ln() - PESO_DO_ERRO * custo));
        }
    }
    let Some((digitada, resto)) = letras.split_first() else { return };
    let mut segue = |letra: char, no: Node, soma: Output| {
        let custo_da_letra = match () {
            () if letra == *digitada => 0.0,
            () if sem_acento(letra) == *digitada => FALTA_ACENTO,
            () => return,
        };
        palavra.push(letra);
        casa(dicionario, no, soma, resto, palavra, custo + custo_da_letra, achadas);
        palavra.pop();
    };
    for t in no.transitions() {
        let (filho, soma) = (dicionario.node(t.addr), soma.cat(t.out));
        if t.inp.is_ascii() {
            segue(t.inp.into(), filho, soma);
            continue;
        }
        for t2 in filho.transitions() {
            let letra = char::from((t.inp & 0b11) << 6 | t2.inp & 0b11_1111);
            segue(letra, dicionario.node(t2.addr), soma.cat(t2.out));
        }
    }
}
