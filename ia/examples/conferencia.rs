//! Repete na API de verdade as 88 frases gravadas, todas inventadas, e mostra só os totais. Custa menos de 1 centavo de
//! dólar. A chave vem no próprio comando: ANTHROPIC_API_KEY=… cargo run --release -p tecla-certa-ia --example conferencia

use serde_json::Value;
use std::time::{Duration, Instant};
use tecla_certa::Motor;
use tecla_certa_ia::{Falha, Ia};

/// Dólares por milhão de tokens enviados e recebidos.
const PRECO: (f64, f64) = (0.10, 0.50);

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let gravado: Value = serde_json::from_str(include_str!("../../motor/tests/ia.json")).unwrap();
    let frases: Vec<&Value> =
        gravado["respostas"].as_array().unwrap().iter().filter(|r| r["origem"] == "api").collect();
    let ia = Ia::nova(&std::env::var("ANTHROPIC_API_KEY").expect("falta ANTHROPIC_API_KEY")).expect("chave inválida");
    let motor = Motor::abrir(None);
    let (mut certas, mut erradas, mut mexidas, mut com_erro, mut sem_erro) = (0, 0, 0, 0, 0);
    let (mut tempos, mut custo, mut falhas) = (Vec::new(), 0.0, Vec::new());
    for quatro in frases.chunks(4) {
        let mut em_curso = tokio::task::JoinSet::new();
        for r in quatro {
            let (ia, frase) = (ia.clone(), r["frase"].as_str().unwrap().to_owned());
            em_curso.spawn(async move {
                let mut comeco = Instant::now();
                let mut resposta = ia.corrige(&frase).await;
                while resposta == Err(Falha::Limite) {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    comeco = Instant::now();
                    resposta = ia.corrige(&frase).await;
                }
                (frase, resposta, comeco.elapsed())
            });
        }
        while let Some(pronta) = em_curso.join_next().await {
            let (frase, resposta, tempo) = pronta.unwrap();
            let resposta = match resposta {
                Ok(resposta) => resposta,
                Err(falha) => {
                    falhas.push(falha.nome());
                    continue;
                }
            };
            tempos.push(tempo);
            custo += (resposta.uso.0 as f64 * PRECO.0 + resposta.uso.1 as f64 * PRECO.1) / 1e6;
            let saiu = motor.filtrar(&frase, &resposta.texto, &[]).texto;
            let conjunto = frases.iter().find(|r| r["frase"] == frase.as_str()).unwrap()["conjunto"].as_str();
            match gravado["aceitas"].get(&frase) {
                _ if conjunto != Some("conferencia") => {}
                Some(aceitas) => {
                    let certa = aceitas.as_array().unwrap().contains(&saiu.as_str().into());
                    com_erro += 1;
                    certas += usize::from(certa);
                    erradas += usize::from(!certa && saiu != frase);
                }
                None => {
                    sem_erro += 1;
                    mexidas += usize::from(saiu != frase);
                }
            }
        }
    }
    tempos.sort();
    println!("{} respostas, falhas: {falhas:?}", tempos.len());
    println!("com erro: {certas} de {com_erro} corrigidas, {erradas} trocas erradas");
    println!("certas: {mexidas} de {sem_erro} mexidas");
    if let (Some(metade), Some(maior)) = (tempos.get(tempos.len() / 2), tempos.last()) {
        println!("tempo: metade até {} ms, a maior {} ms", metade.as_millis(), maior.as_millis());
    }
    println!("custo: US$ {custo:.4}");
}
