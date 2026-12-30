//! Mede o motor em mensagens de verdade, que não podem entrar no repositório.
//! Só roda com TECLA_CERTA_MENSAGENS apontando para a pasta delas:
//! cargo test --release --test mensagens -- --nocapture

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::{env, fs, time::Instant};
use tecla_certa::Motor;

#[derive(Default)]
struct Conta {
    erros: usize,
    certos: usize,
    trocas_erradas: usize,
    ao_alcance: usize,
    limpas: usize,
    estragadas: usize,
    a_toa: usize,
}

fn mede(motor: &Motor, nome: &str, texto: &str, respostas: &Value) -> Conta {
    let texto = texto.to_lowercase();
    let letra = |c: char| c.is_ascii_alphanumeric() || ('à'..='ú').contains(&c);
    let mut vezes = BTreeMap::<&str, usize>::new();
    texto.split(|c| !letra(c)).filter(|p| !p.is_empty()).for_each(|p| *vezes.entry(p).or_default() += 1);
    let frase: HashMap<&str, &str> = respostas["frase"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x[0].as_str().unwrap(), x[1].as_str().unwrap()))
        .collect();

    let ini = Instant::now();
    let avaliadas: Vec<_> = vezes.iter().map(|(p, n)| (*p, *n, motor.avaliar(p, false))).collect();
    let ms = ini.elapsed().as_secs_f64() * 1000.0 / avaliadas.len() as f64;

    let (mut c, mut nota) = (Conta::default(), Vec::new());
    for (p, n, a) in avaliadas {
        if let Some(certa) = respostas["erros"][p].as_str() {
            c.erros += n;
            let sugere = !a.existe && a.sugestoes.iter().any(|s| s == certa);
            match a.troca.as_deref() {
                Some(t) if t == certa => c.certos += n,
                Some(t) => {
                    c.trocas_erradas += n;
                    nota.push(format!("{p} -> {t} (certa: {certa})"));
                }
                None if !sugere => nota.push(format!("{p} fica (certa: {certa}; sugere {:?})", a.sugestoes)),
                None => {}
            }
            c.ao_alcance += if sugere || a.troca.as_deref() == Some(certa) { n } else { 0 };
        } else if let Some(certa) = frase.get(p) {
            nota.push(format!("depende da frase: {p} -> {} (certa: {certa})", a.troca.as_deref().unwrap_or("fica")));
        } else {
            c.limpas += n;
            if let Some(t) = a.troca {
                c.estragadas += n;
                nota.push(format!("estragou {p} -> {t}"));
            } else if !a.existe && !a.sugestoes.is_empty() {
                c.a_toa += n;
                nota.push(format!("balão à toa: {p} {:?}", a.sugestoes));
            }
        }
    }
    println!(
        "{nome}: corrige sozinho {} de {}, troca errada {}, ao alcance {}, estraga {} de {}, balão à toa {}, {ms:.2} ms por palavra",
        c.certos, c.erros, c.trocas_erradas, c.ao_alcance, c.estragadas, c.limpas, c.a_toa
    );
    nota.iter().for_each(|n| println!("   {n}"));
    assert!(ms < 5.0 || cfg!(debug_assertions), "lento: {ms:.2} ms por palavra");
    c
}

#[test]
fn mensagens_de_verdade() {
    let Ok(pasta) = env::var("TECLA_CERTA_MENSAGENS") else {
        println!("sem TECLA_CERTA_MENSAGENS: pulado");
        return;
    };
    let ler = |nome: &str| fs::read_to_string(format!("{pasta}/{nome}")).unwrap();
    let respostas: Value = serde_json::from_str(&ler("respostas.json")).unwrap();
    let motor = Motor::abrir(None);
    let c = mede(&motor, "conjunto do ajuste", &ler("mensagens.txt"), &respostas["mensagens.txt"]);
    // Sem meta: é o que mostra o acerto real.
    mede(&motor, "mensagens novas", &ler("mensagens-novas.txt"), &respostas["mensagens-novas.txt"]);
    assert_eq!((c.erros, c.limpas), (60, 567));
    assert!(c.certos >= 46 && c.trocas_erradas <= 2 && c.estragadas <= 3, "piorou");
    assert!(c.ao_alcance >= 52 && c.a_toa <= 5, "piorou");
}
