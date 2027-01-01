//! Monta o dicionário do motor e a lista do teclado Android.
//!
//! - `monta-dicionario <lista.tsv> <palavras.fst>`: junta a lista do gerar_lexico.py num arquivo só, pronto para consulta.
//! - `monta-dicionario android <palavras.fst> <ofensivas.txt> <main_pt-BR.combined>`: a mesma lista, no formato do
//!   `dicttool` do Android, para completar a palavra.
//! - `monta-dicionario pares <palavras.fst> <pares.fst>`: lê frases na entrada, uma por linha, e conta que palavra vem
//!   depois de qual.
use fst::{Map, MapBuilder, Streamer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::io::{BufRead, Read};
use std::{env, error::Error, fs, io, thread};

/// Marca do inglês comum que não existe em português, a mesma do motor.
const INGLES: u64 = 1 << 40;
/// Marca do que só aparece nas legendas: nome, ou erro de digitação que elas repetem. Também a do motor.
const DE_FORA: u64 = 1 << 41;
/// Vezes que uma palavra aparece nas legendas para contar como comum, também a do motor.
const COMUM: f64 = 30.0;
/// Vezes que a palavra precisa aparecer para entrar nos pares, e que o par precisa aparecer para ficar.
const COMUM_NO_PAR: u64 = 200;
const MENOR_PAR: u32 = 100;
/// Começo de frase, no lugar da palavra anterior. O motor usa a mesma marca.
const COMECO: &str = "^";
/// As vezes ficam em logaritmo, com esta precisão: ocupa bem menos. A mesma do motor.
const PRECISAO: f64 = 8.0;
const NUCLEOS: usize = 10;
/// Bytes que cada núcleo conta por vez.
const BLOCO: u64 = 24 << 20;

/// Vezes de cada par, pelos números das palavras.
type Vezes = HashMap<(u32, u32), u32>;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["android", dicionario, ofensivas, saida] => android(dicionario, ofensivas, saida),
        ["pares", dicionario, saida] => pares(dicionario, saida),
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
    let vezes = |valor: u64| if valor >= DE_FORA { 0.0 } else { (valor & (INGLES - 1)) as f64 };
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

/// Chaves: "anterior palavra", com as vezes do par, e "anterior ", com o total da anterior.
fn pares(dicionario: &str, saida: &str) -> Result<(), Box<dyn Error>> {
    let mapa = Map::new(fs::read(dicionario)?)?;
    let mut palavras = vec![COMECO.to_owned()];
    let mut todas = mapa.stream();
    while let Some((palavra, valor)) = todas.next() {
        if valor < DE_FORA && valor & (INGLES - 1) >= COMUM_NO_PAR {
            palavras.push(String::from_utf8(palavra.to_vec())?);
        }
    }
    let numeros: HashMap<&str, u32> = palavras.iter().map(String::as_str).zip(0..).collect();
    let (mut vezes, mut totais) = (Vezes::new(), vec![0u32; palavras.len()]);
    let mut entrada = io::stdin().lock();
    loop {
        let mut blocos = Vec::new();
        for _ in 0..NUCLEOS {
            let mut bloco = Vec::new();
            entrada.by_ref().take(BLOCO).read_to_end(&mut bloco)?;
            entrada.read_until(b'\n', &mut bloco)?;
            blocos.push(bloco);
        }
        if blocos[0].is_empty() {
            break;
        }
        let contados: Vec<Vezes> = thread::scope(|s| {
            let contas: Vec<_> = blocos.iter().map(|b| s.spawn(|| conta(b, &numeros))).collect();
            contas.into_iter().map(|c| c.join().expect("conta inteira")).collect()
        });
        for (par, n) in contados.into_iter().flatten() {
            *vezes.entry(par).or_default() += n;
            totais[par.0 as usize] += n;
        }
    }
    println!("{} palavras, {} pares diferentes", palavras.len(), vezes.len());
    let valor = |n: u32| (f64::from(n).ln() * PRECISAO).round() as u64;
    let mut ficam = BTreeMap::new();
    for ((a, b), n) in vezes {
        if n >= MENOR_PAR {
            ficam.insert(format!("{} {}", palavras[a as usize], palavras[b as usize]), valor(n));
        }
    }
    for (palavra, total) in palavras.iter().zip(totais).filter(|t| t.1 >= MENOR_PAR) {
        ficam.insert(format!("{palavra} "), valor(total));
    }
    let quantos = ficam.len();
    let bytes = Map::from_iter(ficam)?.into_fst().into_inner();
    println!("{quantos} chaves, {:.2} MB", bytes.len() as f64 / 1e6);
    Ok(fs::write(saida, bytes)?)
}

fn conta(bloco: &[u8], numeros: &HashMap<&str, u32>) -> Vezes {
    let mut vezes = Vezes::new();
    for frase in String::from_utf8_lossy(bloco).to_lowercase().lines() {
        let mut anterior = Some(0);
        for ficha in frase.split_whitespace() {
            let nucleo = ficha.trim_matches(|c: char| !c.is_alphanumeric());
            if nucleo.is_empty() {
                continue; // travessão de diálogo
            }
            let esta = numeros.get(nucleo).copied();
            if !ficha.starts_with(nucleo) && anterior != Some(0) {
                anterior = None; // abriu aspas ou parêntese
            }
            if let (Some(a), Some(b)) = (anterior, esta) {
                *vezes.entry((a, b)).or_default() += 1;
            }
            anterior = match ficha.chars().last() {
                Some('.' | '!' | '?' | '…' | ':') => Some(0),
                Some(c) if c.is_alphanumeric() => esta,
                _ => None,
            };
        }
    }
    vezes
}
