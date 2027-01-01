//! Imita a API da Anthropic nos testes, sem internet. A chave de mentira escolhe o que acontece: "vencida",
//! "organizacao", "sem-credito", "limite", "recusa" e "demora" dão problema; qualquer outra responde.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tecla_certa::ia;

/// Respostas de verdade, gravadas, a frases inventadas.
const GRAVADAS: &str = include_str!("../../motor/tests/ia.json");
/// Para as frases dos roteiros de digitação, que chegam cortadas em qualquer ponto.
const TROCAS: &[(&str, &str)] = &[
    ("quero sabe ", "quero saber "),
    ("mais não", "mas não"),
    ("vou fica ", "vou ficar "),
    ("você chega em", "você chegar em"),
    ("eles foi ", "eles foram "),
    ("xilofrego", "xilofone"),
    ("as menina ", "as meninas "),
    ("com migo ", "comigo "),
];

/// Atende para sempre, com `atraso` antes de cada resposta.
pub fn atende(escuta: TcpListener, atraso: Duration) {
    let gravadas: Value = serde_json::from_str(GRAVADAS).expect("ia.json");
    let gravadas = gravadas["respostas"].as_array().expect("respostas").iter();
    let gravadas: HashMap<String, String> = gravadas
        .filter(|r| r["origem"] == "api")
        .filter_map(|r| Some((ia::envio(r["frase"].as_str()?).texto, r["resposta"].as_str()?.to_owned())))
        .collect();
    let gravadas = Arc::new(gravadas);
    for conexao in escuta.incoming().flatten() {
        let gravadas = gravadas.clone();
        thread::spawn(move || responde(conexao, &gravadas, atraso));
    }
}

fn responde(mut conexao: TcpStream, gravadas: &HashMap<String, String>, atraso: Duration) -> io::Result<()> {
    let (chave, pedido) = le(&conexao)?;
    println!("{}", pedido["messages"][0]["content"]); // para a prova conferir o que saiu do computador
    thread::sleep(if chave == "demora" { Duration::from_secs(10) } else { atraso });
    let erro = |tipo: &str| json!({ "type": "error", "error": { "type": tipo, "message": "simulado" } });
    let (situacao, corpo) = match chave.as_str() {
        "vencida" => (401, erro("authentication_error")),
        "organizacao" => (400, erro("invalid_request_error")),
        "sem-credito" => (402, erro("billing_error")),
        "limite" => (429, erro("rate_limit_error")),
        _ => {
            let texto = pedido["messages"][0]["content"].as_str().unwrap_or_default();
            let recusa = chave == "recusa";
            let corpo = json!({
                "id": "msg_falsa", "type": "message", "role": "assistant", "model": pedido["model"],
                "content": if recusa { json!([]) } else { json!([{ "type": "text", "text": corrige(texto, gravadas) }]) },
                "stop_reason": if recusa { "refusal" } else { "end_turn" }, "stop_sequence": null,
                "usage": { "input_tokens": 500, "output_tokens": 20 },
            });
            (200, corpo)
        }
    };
    let corpo = corpo.to_string();
    write!(
        conexao,
        "HTTP/1.1 {situacao} -\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{corpo}",
        corpo.len()
    )
}

fn le(conexao: &TcpStream) -> io::Result<(String, Value)> {
    let mut entrada = BufReader::new(conexao);
    let (mut chave, mut tamanho, mut linha) = (String::new(), 0, String::new());
    while entrada.read_line(&mut linha)? > 2 {
        if let Some((nome, valor)) = linha.trim().split_once(": ") {
            match nome.to_lowercase().as_str() {
                "x-api-key" | "authorization" => chave = valor.trim_start_matches("Bearer ").to_owned(),
                "content-length" => tamanho = valor.parse().unwrap_or(0),
                _ => {}
            }
        }
        linha.clear();
    }
    let mut corpo = vec![0; tamanho];
    entrada.read_exact(&mut corpo)?;
    Ok((chave, serde_json::from_slice(&corpo)?))
}

fn corrige(enviado: &str, gravadas: &HashMap<String, String>) -> String {
    let frase = enviado.trim_start_matches("<texto>").trim_end_matches("</texto>");
    gravadas.get(enviado).cloned().unwrap_or_else(|| corrige_roteiro(frase))
}

/// O que a IA responderia às frases dos roteiros.
pub fn corrige_roteiro(frase: &str) -> String {
    TROCAS.iter().fold(frase.to_owned() + " ", |f, (de, para)| f.replace(de, para)).trim_end().to_owned()
}
