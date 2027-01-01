//! As respostas do motor em JSON, para quem não é Rust.

use crate::Avaliacao;
use crate::ia::{Mudanca, Revisao};
use serde_json::{Value, json};

pub fn avaliacao(a: &Avaliacao) -> Value {
    json!({ "existe": a.existe, "troca": a.troca, "sugestoes": a.sugestoes, "incompleta": a.incompleta, "aprendida": a.aprendida })
}

pub fn revisao(r: &Revisao) -> Value {
    let lista = |mudancas: &[Mudanca]| -> Value {
        mudancas.iter().map(|m| json!({ "inicio": m.inicio, "fim": m.fim, "velho": m.velho, "novo": m.novo })).collect()
    };
    json!({ "texto": r.texto, "trocas": lista(&r.trocas), "sugestoes": lista(&r.sugestoes) })
}
