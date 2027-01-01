//! A palavra anterior ajuda a escolher: depois de "te", "amo" é comum e "ano" quase não existe.

use crate::{ABRE, grudadas::TOTAL};
use fst::raw::{Fst, Output};

/// Começo de frase, no lugar da palavra anterior. A mesma marca do `monta-dicionario`.
const COMECO: &str = "^";
/// Precisão do logaritmo das vezes, também a do `monta-dicionario`.
const PRECISAO: f64 = 8.0;
/// Quanto o par vale contra a frequência da palavra sozinha, e quantas vezes a anterior precisa ter aparecido para isso.
const CONFIANCA: f64 = 0.9;
const POUCAS_VEZES: f64 = 200.0;
/// As legendas são escritas por extenso.
#[rustfmt::skip]
const POR_EXTENSO: &[(&str, &str)] = &[
    ("vc", "você"), ("vcs", "vocês"), ("cê", "você"), ("q", "que"), ("oq", "que"), ("pq", "porque"), ("tbm", "também"),
    ("tb", "também"), ("n", "não"), ("nao", "não"), ("ta", "está"), ("tá", "está"), ("to", "estou"), ("tô", "estou"),
    ("mt", "muito"), ("mto", "muito"), ("hj", "hoje"), ("eh", "é"), ("td", "tudo"), ("qnd", "quando"), ("qdo", "quando"),
    ("pra", "para"),
];

pub struct Contexto {
    pares: Fst<&'static [u8]>,
}

impl Contexto {
    pub fn novo(pares: &'static [u8]) -> Contexto {
        Contexto { pares: Fst::new(pares).expect("pares inteiros") }
    }

    fn vezes(&self, chave: &str) -> Option<f64> {
        self.pares.get(chave).map(|v: Output| (v.value() as f64 / PRECISAO).exp())
    }

    /// `peso`: o logaritmo das vezes que `palavra` aparece sozinha. Devolve na mesma escala, já com a anterior.
    pub fn peso(&self, anterior: &str, palavra: &str, peso: f64) -> f64 {
        let anterior = por_extenso(anterior);
        let Some(total) = self.vezes(&format!("{anterior} ")) else { return peso };
        let confianca = CONFIANCA * total / (total + POUCAS_VEZES);
        let par = self.vezes(&format!("{anterior} {}", por_extenso(palavra))).unwrap_or(0.0) / total;
        TOTAL + (confianca * par + (1.0 - confianca) * (peso - TOTAL).exp()).ln()
    }
}

/// A palavra logo antes, se só um espaço as separa. No começo da frase, a marca de começo.
pub fn anterior(antes: &str, comeca_frase: bool) -> Option<String> {
    if comeca_frase {
        return Some(COMECO.into());
    }
    let ficha = antes.trim_end().rsplit(char::is_whitespace).next()?.trim_start_matches(ABRE).to_lowercase();
    if !ficha.ends_with(char::is_alphanumeric) {
        return None;
    }
    Some(ficha)
}

fn por_extenso(palavra: &str) -> &str {
    POR_EXTENSO.iter().find(|(curta, _)| *curta == palavra).map_or(palavra, |(_, inteira)| inteira)
}
