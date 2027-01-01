//! Motor de correção do Tecla Certa: decide a troca e as sugestões, sem internet, igual nos três sistemas.

pub mod ajustes;
#[cfg(not(target_os = "android"))]
mod c;
mod consertos;
mod contexto;
mod ensinadas;
mod grudadas;
pub mod ia;
#[cfg(target_os = "android")]
mod jni;
mod json;
mod listas;

pub use ensinadas::Ensinadas;

use consertos::Consertos;
use contexto::Contexto;

use fst::raw::{Fst, Node, Output};
use fst::{IntoStreamer, Streamer};
use std::collections::BTreeSet;
use std::io;
use std::path::Path;

/// Valor de cada palavra: quantas vezes aparece em legendas. Com 0, existe, mas nunca é sugerida.
/// No Android ele vem do pacote: embutido, entraria uma vez em cada uma das quatro arquiteturas.
#[cfg(not(target_os = "android"))]
static DICIONARIO: &[u8] = include_bytes!("../dados/palavras.fst");
/// Quantas vezes uma palavra vem depois da outra, nas mesmas legendas.
#[cfg(not(target_os = "android"))]
static PARES: &[u8] = include_bytes!("../dados/pares.fst");
/// Marca somada ao valor do inglês comum que não existe em português.
const INGLES: u64 = 1 << 40;

/// Vantagem que a primeira opção precisa ter para trocar sozinha.
const FOLGA: f64 = 1.5;
/// A mesma, para a separação ganhar de uma palavra parecida.
const FOLGA_PARA_SEPARAR: f64 = 2.0;
/// A mesma, para trocar uma palavra que existe só porque ela não combina com a anterior: "te ano", "muita fone".
const FOLGA_DO_CONTEXTO: f64 = 4.5;
/// Se a palavra é pouco usada, não ter sido vista ali diz pouco: "um bolão".
const FOLGA_DA_RARA: f64 = 7.5;
/// Vezes nas legendas para a falta do par dizer alguma coisa.
const USADA: u64 = 10_000;
/// Se só muda o acento: "ele esta". Em "esta semana" a diferença não chega a isto.
const FOLGA_DO_ACENTO: f64 = 3.0;
const PESO_DO_ERRO: f64 = 4.5;
const SEM_O_R: f64 = 0.4;
const MAIOR_PALAVRA: usize = 30;
/// Letras de várias palavras escritas sem espaço.
const MENOR_GRUDADA: usize = 4;
const MAIOR_GRUDADA: usize = 60;
/// Vezes que uma palavra aparece nas legendas para contar como comum.
const COMUM: u64 = 30;
const ABRE: &[char] = &['(', '[', '{', '"', '\'', '“', '‘', '«', '¿', '¡', '*', '_', '~', '—', '–'];
const FECHA: &[char] = &['.', ',', ';', ':', '!', '?', '…', ')', ']', '}', '"', '\'', '”', '’', '»', '*', '_', '~'];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Avaliacao {
    /// Está no dicionário, foi ensinada ou é algo em que o corretor não mexe: nome próprio, sigla, número, link.
    pub existe: bool,
    /// O que entra sozinho no espaço.
    pub troca: Option<String>,
    /// Até 3, a mais provável primeiro.
    pub sugestoes: Vec<String>,
    /// Ainda pode virar uma palavra comum. No meio da digitação o balão espera, senão piscaria em toda palavra.
    pub incompleta: bool,
    /// A troca veio de um conserto da pessoa, e ela pode excluir.
    pub aprendida: bool,
}

/// A palavra que termina no cursor. `inicio` e `fim` contam letras do texto; a pontuação colada fica de fora.
#[derive(Debug, Clone, PartialEq)]
pub struct Trecho {
    pub inicio: usize,
    pub fim: usize,
    pub avaliacao: Avaliacao,
}

pub struct Motor {
    dicionario: Fst<&'static [u8]>,
    contexto: Contexto,
    pub ensinadas: Ensinadas,
    pub consertos: Consertos,
    /// Trocas que a pessoa desfez uma vez. Só na memória.
    desfeitas: BTreeSet<String>,
}

impl Motor {
    /// `arquivo` guarda as palavras ensinadas, uma por linha. Sem ele, elas valem só até fechar.
    #[cfg(not(target_os = "android"))]
    pub fn abrir(arquivo: Option<&Path>) -> Motor {
        Motor::com_dicionario(DICIONARIO, PARES, arquivo)
    }

    /// O mesmo, com o `palavras.fst` e o `pares.fst` vindo de fora.
    pub fn com_dicionario(dicionario: &'static [u8], pares: &'static [u8], arquivo: Option<&Path>) -> Motor {
        let dicionario = Fst::new(dicionario).expect("dicionário inteiro");
        let (contexto, ensinadas) = (Contexto::novo(pares), Ensinadas::abrir(arquivo));
        let consertos = Consertos::abrir(arquivo.map(|a| a.with_file_name("consertos.txt")));
        Motor { dicionario, contexto, ensinadas, consertos, desfeitas: BTreeSet::new() }
    }

    /// A pessoa apagou uma palavra e fechou outra, a que termina `texto`. Se a apagada não existe e a outra é o conserto
    /// dela, a troca passa a valer sempre. Devolve se aprendeu.
    pub fn aprende(&mut self, apagada: &str, texto: &str) -> bool {
        let Some(trecho) = self.avaliar_texto(texto) else { return false };
        let letras: Vec<char> = texto.chars().collect();
        let digitada: String = letras[trecho.inicio..trecho.fim].iter().collect();
        let mut certa = trecho.avaliacao.troca.unwrap_or(digitada);
        let toda_maiuscula = |p: &str| p.chars().count() > 1 && !p.chars().any(char::is_lowercase);
        let so_a_inicial = !certa.chars().skip(1).any(char::is_uppercase);
        let comeca = comeca_frase(&letras[..trecho.inicio].iter().collect::<String>());
        if comeca && so_a_inicial || toda_maiuscula(apagada) && toda_maiuscula(&certa) {
            certa = certa.to_lowercase();
        }
        let errada = apagada.to_lowercase();
        if !self.e_conserto(&errada, &certa) {
            return false;
        }
        let _ = self.consertos.lembrar(errada, certa); // sem gravar, vale até fechar
        true
    }

    /// `errada` em minúsculas. Quem apaga também muda de ideia: "obrigadao" e "valeu" não é conserto.
    fn e_conserto(&self, errada: &str, certa: &str) -> bool {
        let (e, c) = (ia::simples(errada), ia::simples(certa));
        let conhecida = self.dicionario.get(errada).is_some()
            || self.ensinadas.contem(errada)
            || listas::GIRIAS.contains(&errada)
            || listas::COLOQUIAIS.contains(&errada);
        let sozinho = self.sem_as_ensinadas(errada, None).troca;
        e.len() >= 3
            && errada.chars().all(char::is_alphabetic)
            && certa.chars().all(|c| c.is_alphabetic() || " -'".contains(c))
            && !conhecida
            && errada != certa.to_lowercase()
            && sozinho.is_none_or(|troca| troca != certa && !so_muda_o_acento(errada, &troca))
            && !(e.starts_with(&c) && e.len() - c.len() >= 2) // "minhacasa", "minha": falta a outra metade
            && ia::letras_diferentes(&e, &c) * 2 <= e.len().max(c.len())
    }

    /// A pessoa excluiu na barra a palavra `certa`, que entraria no lugar de `errada`. Se era um conserto.
    pub fn esquece_conserto(&mut self, errada: &str, certa: &str) -> bool {
        let errada = errada.to_lowercase();
        let era = self.consertos.certa(&errada).is_some_and(|c| c.to_lowercase() == certa.to_lowercase());
        if era {
            let _ = self.consertos.esquecer(&errada); // sem gravar, vale até fechar
        }
        era
    }

    /// A pessoa apagou logo depois da troca. Ensina só na segunda vez, porque na primeira ela pode ter querido apagar o
    /// espaço. "nao" no lugar de "não" nunca se ensina. Devolve se ensinou.
    pub fn desfeita(&mut self, digitada: &str, trocada: &str) -> bool {
        let digitada = digitada.to_lowercase();
        if so_muda_o_acento(&digitada, &trocada.to_lowercase()) || self.desfeitas.insert(digitada.clone()) {
            return false;
        }
        let _ = self.ensinadas.ensinar(&digitada); // sem gravar, vale até fechar
        true
    }

    /// Tira das ensinadas as que não existem e só estão sem o acento: até a 0.1.4 do Android, um apagar as ensinava.
    pub fn esquece_sem_acento(&mut self) -> io::Result<()> {
        let ensinadas: Vec<String> = self.ensinadas.lista().map(str::to_owned).collect();
        for palavra in ensinadas {
            let achada = self.sem_as_ensinadas(&palavra, None);
            if !achada.existe && achada.troca.is_some_and(|troca| so_muda_o_acento(&palavra, &troca)) {
                self.ensinadas.esquecer(&palavra)?;
            }
        }
        Ok(())
    }

    /// Avalia a palavra que termina no cursor, dado o texto antes dele.
    pub fn avaliar_texto(&self, antes: &str) -> Option<Trecho> {
        let ficha = antes.rsplit(char::is_whitespace).next()?.trim_start_matches(ABRE);
        let nucleo = ficha.trim_end_matches(FECHA);
        if nucleo.is_empty() {
            return None;
        }
        let resto = &antes[..antes.len() - ficha.len()];
        let inicio = resto.chars().count();
        let comeca = comeca_frase(resto);
        let anterior = contexto::anterior(resto, comeca);
        Some(Trecho {
            inicio,
            fim: inicio + nucleo.chars().count(),
            avaliacao: self.avaliar_depois_de(anterior.as_deref(), nucleo, comeca),
        })
    }

    /// Sem saber o que veio antes.
    pub fn avaliar(&self, palavra: &str, inicio_de_frase: bool) -> Avaliacao {
        self.avaliar_depois_de(None, palavra, inicio_de_frase)
    }

    fn avaliar_depois_de(&self, anterior: Option<&str>, palavra: &str, inicio_de_frase: bool) -> Avaliacao {
        if let Some(certa) = self.consertada(palavra) {
            return Avaliacao {
                troca: Some(certa.clone()),
                sugestoes: vec![certa],
                aprendida: true,
                ..Default::default()
            };
        }
        if nao_mexe(palavra) {
            return Avaliacao { existe: true, ..Default::default() };
        }
        let mut avaliacao = self.decide(&palavra.to_lowercase(), anterior);
        if palavra.starts_with(char::is_uppercase) {
            avaliacao.troca = avaliacao.troca.as_deref().map(com_maiuscula);
            avaliacao.sugestoes = avaliacao.sugestoes.iter().map(|s| com_maiuscula(s)).collect();
            if !inicio_de_frase {
                avaliacao.existe = true; // nome próprio: nem troca nem balão
                avaliacao.troca = None;
            }
        }
        avaliacao
    }

    fn consertada(&self, palavra: &str) -> Option<String> {
        let p = palavra.to_lowercase();
        let certa = self.consertos.certa(&p).filter(|_| !self.ensinadas.contem(&p))?;
        if palavra.chars().skip(1).any(char::is_uppercase) {
            return None;
        }
        Some(if palavra.starts_with(char::is_uppercase) { com_maiuscula(certa) } else { certa.to_owned() })
    }

    /// `p` em minúsculas.
    fn decide(&self, p: &str, anterior: Option<&str>) -> Avaliacao {
        if self.ensinadas.contem(p) {
            return Avaliacao { existe: true, ..Default::default() };
        }
        self.sem_as_ensinadas(p, anterior)
    }

    fn sem_as_ensinadas(&self, p: &str, anterior: Option<&str>) -> Avaliacao {
        if listas::GIRIAS.contains(&p) || listas::COLOQUIAIS.contains(&p) {
            return Avaliacao { existe: true, ..Default::default() };
        }
        if let Some((_, certa)) = listas::EMENDAS.iter().find(|(junta, _)| *junta == p) {
            let certa = certa.to_string();
            return Avaliacao { troca: Some(certa.clone()), sugestoes: vec![certa], ..Default::default() };
        }
        let letras = p.chars().count();
        let mut achadas = if letras <= MAIOR_PALAVRA { self.parecidas(p, anterior) } else { Vec::new() };
        let valor = self.dicionario.get(p).map(Output::value);
        if valor.is_none() && letras >= MENOR_GRUDADA {
            achadas.extend(grudadas::separa(&self.dicionario, p, |palavra, peso, antes| {
                self.peso_depois_de(if antes.is_empty() { anterior } else { Some(antes) }, palavra, peso)
            }));
            achadas.sort_by(|a, b| b.pontos.total_cmp(&a.pontos));
            achadas.truncate(3);
        }
        let peso = valor.and_then(peso_de).map(|peso| self.peso_depois_de(anterior, p, peso));
        // Só falta o acento e a versão com acento é bem mais comum: troca mesmo que a digitada exista (maquina -> máquina).
        let acentuada = achadas.iter().find(|a| a.palavra != p && a.palavra.chars().map(sem_acento).eq(p.chars()));
        let troca = match acentuada {
            Some(a) if !listas::COM_E_SEM_ACENTO.contains(&p) && peso.is_none_or(|p| a.peso - p >= FOLGA) => Some(a),
            _ if valor.is_some() => anterior.and(peso).and_then(|peso| {
                let outra = achadas.iter().find(|a| a.palavra != p)?;
                let so_acento = outra.palavra.chars().map(sem_acento).eq(p.chars().map(sem_acento));
                let folga = match valor {
                    _ if so_acento => FOLGA_DO_ACENTO,
                    Some(vezes) if vezes < USADA => FOLGA_DA_RARA,
                    _ => FOLGA_DO_CONTEXTO,
                };
                (valor < Some(INGLES) && outra.pontos - peso >= folga).then_some(outra)
            }),
            _ if letras < 3 => None,
            _ => match &achadas[..] {
                // Entre dois jeitos de separar, vale o mais provável: deixar grudado seria pior.
                [separada, outras @ ..] if separada.palavra.contains(' ') => {
                    let parecida = outras.iter().find(|a| !a.palavra.contains(' '));
                    let ganha = parecida.is_none_or(|a| separada.pontos - a.pontos >= FOLGA_PARA_SEPARAR);
                    (ganha && grudadas::convence(separada.pontos, letras)).then_some(separada)
                }
                [primeira, segunda, ..] if primeira.pontos - segunda.pontos < FOLGA => None,
                todas => todas.first(),
            },
        };
        Avaliacao {
            existe: valor.is_some(),
            troca: troca.map(|a| a.palavra.clone()),
            sugestoes: achadas.iter().map(|a| a.palavra.clone()).collect(),
            incompleta: valor.is_none() && self.comeca_comum(p),
            aprendida: false,
        }
    }

    fn peso_depois_de(&self, anterior: Option<&str>, palavra: &str, peso: f64) -> f64 {
        anterior.map_or(peso, |anterior| self.contexto.peso(anterior, palavra, peso))
    }

    fn comeca_comum(&self, p: &str) -> bool {
        let mut seguintes = self.dicionario.range().ge(p).into_stream();
        while let Some((palavra, valor)) = seguintes.next() {
            if !palavra.starts_with(p.as_bytes()) {
                break;
            }
            if valor.value() & (INGLES - 1) >= COMUM {
                return true;
            }
        }
        false
    }

    fn parecidas(&self, p: &str, anterior: Option<&str>) -> Vec<Parecida> {
        let mut busca = Busca::nova(&self.dicionario, p.chars().collect());
        busca.desce(self.dicionario.root(), Output::zero(), 0, '\0');
        let mut achadas = busca.achadas;
        for a in &mut achadas {
            let peso = self.peso_depois_de(anterior, &a.palavra, a.peso);
            a.pontos += peso - a.peso;
            a.peso = peso;
        }
        achadas.sort_by(|a, b| b.pontos.total_cmp(&a.pontos));
        achadas.truncate(3);
        achadas
    }
}

/// Peso de uma palavra que pode ser sugerida.
fn peso_de(valor: u64) -> Option<f64> {
    let vezes = valor & (INGLES - 1);
    (vezes > 0).then(|| (vezes as f64).ln())
}

fn comeca_frase(antes: &str) -> bool {
    let texto = antes.trim_end_matches(|c: char| c.is_whitespace() || ABRE.contains(&c));
    antes[texto.len()..].contains('\n') || texto.is_empty() || texto.ends_with(['.', '!', '?', '…', ':'])
}

/// Número, sigla, link, e-mail, WhatsApp, "kkkk", "vdd" e "siiim" ficam como a pessoa escreveu.
fn nao_mexe(palavra: &str) -> bool {
    let letras: Vec<char> = palavra.chars().collect();
    !(2..=MAIOR_GRUDADA).contains(&letras.len())
        || !letras.iter().all(|c| c.is_alphabetic())
        || letras[1..].iter().any(|c| c.is_uppercase())
        || !palavra.to_lowercase().chars().any(|c| "aeiouy".contains(sem_acento(c)))
        || letras.windows(3).any(|t| t[0] == t[1] && t[1] == t[2])
}

fn com_maiuscula(palavra: &str) -> String {
    let mut letras = palavra.chars();
    letras.next().map(|c| c.to_uppercase().chain(letras).collect()).unwrap_or_default()
}

/// As duas em minúsculas.
fn so_muda_o_acento(uma: &str, outra: &str) -> bool {
    uma != outra && uma.chars().map(sem_acento).eq(outra.chars().map(sem_acento))
}

pub(crate) fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' | 'ü' => 'u',
        'ç' => 'c',
        _ => c,
    }
}

/// Lugar da letra no teclado ABNT: fileira e coluna.
fn lugar(c: char) -> Option<(f64, f64)> {
    [("qwertyuiop", 0.0), ("asdfghjklç", 0.25), ("zxcvbnm", 0.75)].iter().zip(0u8..).find_map(
        |((fileira, desvio), y)| fileira.chars().position(|x| x == c).map(|x| (f64::from(y), x as f64 + desvio)),
    )
}

fn vizinhas(a: char, b: char) -> bool {
    let (a, b) = (sem_acento(a), sem_acento(b));
    match (lugar(a), lugar(b)) {
        (Some(p), Some(q)) => a != b && (p.0 - q.0).hypot(p.1 - q.1) < 1.5,
        _ => false,
    }
}

/// Custo de ter digitado uma letra no lugar de outra: acento é barato, som parecido e tecla vizinha é médio.
fn custo_da_troca(certa: char, digitada: char) -> f64 {
    const SONS: [&str; 11] = ["sz", "sç", "cs", "gj", "ie", "ou", "lu", "mn", "xs", "kc", "vw"];
    if certa == digitada {
        0.0
    } else if sem_acento(certa) == sem_acento(digitada) {
        if digitada == sem_acento(digitada) { 0.15 } else { 0.4 }
    } else if SONS.iter().any(|s| s.contains(certa) && s.contains(digitada)) {
        0.6
    } else if vizinhas(certa, digitada) {
        0.7
    } else {
        1.1
    }
}

/// Custo de ter digitado a letra `j` a mais: repetida ou vizinha da do lado é o dedo que escorregou.
fn custo_da_sobra(digitada: &[char], j: usize) -> f64 {
    let lados = [j.checked_sub(1), Some(j + 1)].into_iter().flatten().filter_map(|k| digitada.get(k));
    if lados.clone().any(|c| *c == digitada[j]) {
        0.35
    } else if lados.clone().any(|c| vizinhas(digitada[j], *c)) {
        0.5
    } else {
        0.9
    }
}

#[derive(Clone)]
struct Parecida {
    palavra: String,
    peso: f64,
    pontos: f64,
}

/// Anda pelo dicionário letra a letra e abandona o ramo assim que o custo passa do teto.
struct Busca<'a> {
    dicionario: &'a Fst<&'static [u8]>,
    digitada: Vec<char>,
    /// Custo de cada letra Latin-1 no lugar de cada letra digitada.
    trocas: Vec<f64>,
    sobras: Vec<f64>,
    teto: f64,
    /// Uma linha da matriz de distância por letra andada.
    linhas: Vec<f64>,
    palavra: String,
    achadas: Vec<Parecida>,
}

impl<'a> Busca<'a> {
    fn nova(dicionario: &'a Fst<&'static [u8]>, digitada: Vec<char>) -> Self {
        let n = digitada.len();
        let teto = if n <= 3 {
            0.75
        } else if n <= 5 {
            1.2
        } else {
            1.9
        };
        let sobras: Vec<f64> = (0..n).map(|j| custo_da_sobra(&digitada, j)).collect();
        let trocas = (0..=255u8).flat_map(|c| digitada.iter().map(move |d| custo_da_troca(c.into(), *d))).collect();
        // Cada letra que falta custa no mínimo 0,4: com 5 a mais o ramo já passou do maior teto.
        let mut linhas = vec![0.0; (n + 6) * (n + 1)];
        for j in 0..n {
            linhas[j + 1] = linhas[j] + sobras[j];
        }
        Busca { dicionario, digitada, trocas, sobras, teto, linhas, palavra: String::new(), achadas: Vec::new() }
    }

    fn desce(&mut self, no: Node, soma: Output, andadas: usize, anterior: char) {
        for t in no.transitions() {
            let (filho, soma) = (self.dicionario.node(t.addr), soma.cat(t.out));
            if t.inp.is_ascii() {
                self.letra(t.inp.into(), filho, soma, andadas, anterior);
                continue;
            }
            // Letra acentuada ocupa dois bytes.
            for t2 in filho.transitions() {
                let letra = char::from((t.inp & 0b11) << 6 | t2.inp & 0b11_1111);
                self.letra(letra, self.dicionario.node(t2.addr), soma.cat(t2.out), andadas, anterior);
            }
        }
    }

    fn letra(&mut self, c: char, no: Node, soma: Output, andadas: usize, anterior: char) {
        let n = self.digitada.len();
        let falta = if c == anterior { 0.4 } else { 0.9 };
        let (feitas, novas) = self.linhas.split_at_mut((andadas + 1) * (n + 1));
        let (acima, linha) = (&feitas[andadas * (n + 1)..], &mut novas[..=n]);
        linha[0] = acima[0] + falta;
        let mut menor = linha[0];
        for j in 1..=n {
            let mut troca = self.trocas[c as usize * n + j - 1];
            if andadas == 0 && j == 1 && troca > 0.4 {
                troca += 0.4; // a primeira letra raramente sai errada
            }
            let mut custo = (acima[j - 1] + troca).min(acima[j] + falta).min(linha[j - 1] + self.sobras[j - 1]);
            let invertidas = andadas > 0 && j > 1 && c != anterior;
            if invertidas && sem_acento(c) == self.digitada[j - 2] && sem_acento(anterior) == self.digitada[j - 1] {
                custo = custo.min(feitas[(andadas - 1) * (n + 1) + j - 2] + 0.6);
            }
            linha[j] = custo;
            menor = menor.min(custo);
        }
        // "vou compra": na fala o r do infinitivo some.
        let sem_o_r = c == 'r' && n >= 3 && "aeiê".contains(anterior) && andadas == n && acima[n] == 0.0;
        let custo = if sem_o_r { linha[n].min(acima[n] + SEM_O_R) } else { linha[n] };
        self.palavra.push(c);
        if no.is_final()
            && custo <= self.teto
            && let Some(peso) = peso_de(soma.cat(no.final_output()).value())
        {
            self.achadas.push(Parecida { palavra: self.palavra.clone(), peso, pontos: peso - PESO_DO_ERRO * custo });
        }
        if menor <= self.teto {
            self.desce(no, soma, andadas + 1, c);
        }
        self.palavra.pop();
    }
}
