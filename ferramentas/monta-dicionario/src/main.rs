//! Monta o dicionário do motor e a lista do teclado Android.
//!
//! - `monta-dicionario <lista.tsv> <palavras.fst>`: junta a lista do gerar_lexico.py num arquivo só, pronto para consulta.
//! - `monta-dicionario android <palavras.fst> <ofensivas.txt> <main_pt-BR.combined>`: a mesma lista, no formato do
//!   `dicttool` do Android, para completar a palavra.
use fst::{Map, MapBuilder, Streamer};
use std::collections::HashSet;
use std::fmt::Write;
use std::{env, error::Error, fs};

/// Marca do inglês comum que não existe em português, a mesma do motor.
const INGLES: u64 = 1 << 40;
/// Vezes que uma palavra aparece nas legendas para contar como comum, também a do motor.
const COMUM: f64 = 30.0;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["android", dicionario, ofensivas, saida] => android(dicionario, ofensivas, saida),
        [lista, saida] => motor(lista, saida),
        _ => Err("uso: monta-dicionario [android] <arquivos>".into()),
    }
}

fn motor(lista: &str, saida: &str) -> Result<(), Box<dyn Error>> {
    let mut mapa = MapBuilder::memory();
    let mut palavras = 0;
    for linha in fs::read_to_string(lista)?.lines() {
        let (palavra, valor) = linha.split_once('\t').ok_or("linha sem valor")?;
        mapa.insert(palavra, valor.parse()?)?;
        palavras += 1;
    }
    let bytes = mapa.into_inner()?;
    println!("{palavras} palavras, {:.2} MB", bytes.len() as f64 / 1e6);
    Ok(fs::write(saida, bytes)?)
}

fn android(dicionario: &str, ofensivas: &str, saida: &str) -> Result<(), Box<dyn Error>> {
    let mapa = Map::new(fs::read(dicionario)?)?;
    let ofensivas = fs::read_to_string(ofensivas)?;
    let ofensivas: HashSet<&str> = ofensivas.lines().collect();
    let vezes = |valor: u64| (valor & (INGLES - 1)) as f64;
    let mut palavras = Vec::new();
    let mut todas = mapa.stream();
    while let Some((palavra, valor)) = todas.next() {
        // Quem diz se uma palavra existe é o motor. Aqui entram só as comuns: com todas, "deu" completava com "déu".
        if vezes(valor) >= COMUM {
            palavras.push((String::from_utf8(palavra.to_vec())?, valor));
        }
    }
    let maior = palavras.iter().map(|p| vezes(p.1)).fold(1.0, f64::max).ln();

    let mut texto =
        String::from("dictionary=main:pt_br,locale=pt_BR,description=Português (Brasil),date=1798600000,version=56\n");
    for (palavra, valor) in &palavras {
        // De 30 a 220, em escala de logaritmo, como no dicionário que vinha no HeliBoard. O inglês fica no fim da fila.
        let faixa = if *valor >= INGLES { 60.0 } else { 190.0 };
        let peso = (30.0 + faixa * vezes(*valor).ln() / maior).round();
        write!(texto, " word={palavra},f={peso}")?;
        texto += if ofensivas.contains(palavra.as_str()) { ",possibly_offensive=true\n" } else { "\n" };
    }
    println!("{} palavras", palavras.len());
    Ok(fs::write(saida, texto)?)
}
