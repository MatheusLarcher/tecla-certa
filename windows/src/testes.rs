//! Os casos da prova do Linux contra um programa de mentira, com o motor de verdade e o tempo simulado.

use super::*;
use std::collections::VecDeque;
use tecla_certa::Motor;
use tecla_certa::ia;

const CURTA: &str = "eu quero sabe mais n~ao deu";
const CERTA: &str = "eu quero saber mas não deu";
const INTACTA: &str = "eu quero sabe mais não deu";
const LONGA: &str = "eu quero sabe mais n~ao deu certo entao vou fica aqui esperando voce chega em casa hoje";
const LONGA_CERTA: &str = "eu quero saber mas não deu certo então vou ficar aqui esperando você chegar em casa hoje";

/// O que chega à fila de entrada do programa.
#[derive(Clone)]
enum Entrada {
    Tecla(Tecla),
    Digitado { apaga: usize, texto: String },
    Clique(usize),
}

enum Chega {
    Avaliacao(String),
    Leitura(Pedido),
    Ia(PedidoIa),
}

/// O programa de mentira.
#[derive(Clone, Default)]
struct Programa {
    texto: Vec<char>,
    cursor: usize,
    ancora: usize,
    acento: Option<char>,
    /// Completa a palavra e deixa o resto selecionado, como a barra de endereço.
    completa_com: Option<&'static str>,
}

struct Bancada {
    logica: Logica,
    motor: Motor,
    agora: Instant,
    programa: Programa,
    fila: VecDeque<(Instant, Entrada)>,
    /// O que ele demora para tratar uma tecla.
    lentidao: Duration,
    senha: bool,
    mostra: bool,
    diz_se_e_senha: bool,
    // o que está a caminho do corretor
    chegando: Vec<(Instant, Chega)>,
    demora_da_leitura: Duration,
    demora_da_ia: Duration,
    ultimo_evento: Option<Instant>,
    enviado: Vec<String>,
    devolvidos: usize,
    trocas: usize,
}

impl Programa {
    fn escreve(&mut self, texto: &str) {
        let (de, ate) = (self.cursor.min(self.ancora), self.cursor.max(self.ancora));
        self.texto.splice(de..ate, texto.chars());
        self.cursor = de + texto.chars().count();
        self.ancora = self.cursor;
    }

    fn apaga_um(&mut self) {
        if self.cursor == self.ancora && self.cursor > 0 {
            self.cursor -= 1;
        }
        self.escreve("");
    }

    fn recebe(&mut self, entrada: Entrada) {
        match entrada {
            Entrada::Digitado { apaga, texto } => {
                (0..apaga).for_each(|_| self.apaga_um());
                self.escreve(&texto);
            }
            Entrada::Clique(onde) => {
                self.cursor = onde.min(self.texto.len());
                self.ancora = self.cursor;
            }
            Entrada::Tecla(tecla) => match (self.acento.take(), tecla) {
                (None, Tecla::Acento(a)) => self.acento = Some(a),
                (Some(a), Tecla::Letra(' ')) => self.escreve(&a.to_string()),
                (Some(a), Tecla::Letra(c)) => {
                    self.escreve(&junta(a, c).map_or_else(|| format!("{a}{c}"), String::from));
                }
                (Some(a), Tecla::Acento(b)) => self.escreve(&format!("{a}{b}")),
                (None, Tecla::Letra(c)) => {
                    self.escreve(&c.to_string());
                    if let Some(fim) = self.completa_com.filter(|_| c != ' ') {
                        self.escreve(fim);
                        self.ancora -= fim.chars().count();
                        mem::swap(&mut self.cursor, &mut self.ancora);
                    }
                }
                (_, Tecla::Apaga) => self.apaga_um(),
                (_, Tecla::Enter) => self.escreve("\n"),
                (acento, Tecla::Esquerda) => {
                    self.acento = acento;
                    self.cursor = self.cursor.saturating_sub(1);
                    self.ancora = self.cursor;
                }
                _ => {}
            },
        }
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

impl Bancada {
    fn nova(ia: bool, modo: Modo) -> Bancada {
        let agora = Instant::now();
        let escolhas = Escolhas { ligado: true, ia, modo, atalho_ia: "F9".into() };
        let mut logica = Logica::nova(escolhas, agora);
        logica.janela(true);
        Bancada {
            logica,
            motor: Motor::abrir(None),
            agora,
            programa: Programa::default(),
            fila: VecDeque::new(),
            lentidao: ms(5),
            senha: false,
            mostra: true,
            diz_se_e_senha: true,
            chegando: Vec::new(),
            demora_da_leitura: ms(10),
            demora_da_ia: ms(1000),
            ultimo_evento: None,
            enviado: Vec::new(),
            devolvidos: 0,
            trocas: 0,
        }
    }

    fn le_o_programa(&self) -> Leitura {
        if self.senha {
            return Leitura { senha: Some(true), ..Default::default() };
        }
        let senha = self.diz_se_e_senha.then_some(false);
        if !self.mostra {
            return Leitura { senha, ..Default::default() };
        }
        let p = &self.programa;
        let (de, ate) = (p.cursor.min(p.ancora), p.cursor.max(p.ancora));
        Leitura {
            senha,
            antes: Some(p.texto[..de].iter().collect()),
            selecao: (de != ate).then(|| p.texto[de..ate].iter().collect()),
            no_meio: p.texto.get(ate).is_some_and(|c| c.is_alphanumeric()),
        }
    }

    // ---- o que main.rs faz

    fn executa(&mut self) {
        for acao in self.logica.acoes() {
            match acao {
                Acao::Digita { apaga, texto } => {
                    let silencio = self.ultimo_evento.is_none_or(|u| self.agora - u >= SILENCIO);
                    assert!(silencio, "troca com uma tecla da pessoa a caminho do programa");
                    self.trocas += 1;
                    self.entra(Entrada::Digitado { apaga, texto });
                }
                Acao::Avalia(texto) => self.chegando.push((self.agora + ms(1), Chega::Avaliacao(texto))),
                Acao::Le(pedido) => self.chegando.push((self.agora + self.demora_da_leitura, Chega::Leitura(pedido))),
                Acao::PedeIa(pedido) => {
                    self.enviado.push(ia::envio(&pedido.texto()).texto);
                    self.chegando.push((self.agora + self.demora_da_ia, Chega::Ia(pedido)));
                }
                Acao::Ensina(palavra) => self.motor.ensinadas.ensinar(&palavra).unwrap(),
                Acao::DevolveAtalho => self.devolvidos += 1,
                Acao::Liga(_) | Acao::Balao => {}
            }
        }
    }

    fn entra(&mut self, entrada: Entrada) {
        let teclas = if let Entrada::Digitado { apaga, texto } = &entrada { apaga + texto.chars().count() } else { 1 };
        let livre = self.fila.back().map_or(self.agora, |(q, _)| *q).max(self.agora + self.lentidao);
        self.fila.push_back((livre + ms(3) * teclas as u32, entrada));
    }

    fn chega(&mut self, o_que: Chega) {
        match o_que {
            Chega::Avaliacao(texto) => {
                let trecho = self.motor.avaliar_texto(&texto);
                self.logica.avaliou(&texto, trecho, self.agora);
            }
            Chega::Leitura(pedido) => self.logica.leu(pedido, self.le_o_programa(), self.agora),
            Chega::Ia(pedido) => {
                let texto = pedido.texto();
                let inicio = ia::envio(&texto).inicio;
                let desfeitas: Vec<&str> = pedido.desfeitas.iter().map(String::as_str).collect();
                let original: String = texto.chars().skip(inicio).collect();
                let revisao = self.motor.filtrar(&original, &servidor_falso::corrige_roteiro(&original), &desfeitas);
                self.logica.respondeu(pedido, inicio, revisao, self.agora);
            }
        }
        self.executa();
    }

    /// O tempo anda, e cada coisa acontece na hora dela.
    fn passa(&mut self, quanto: Duration) {
        let fim = self.agora + quanto;
        loop {
            let programa = self.fila.front().map(|(q, _)| *q);
            let chegada = self.chegando.iter().map(|(q, _)| *q).min();
            let relogio = self.logica.proximo();
            let Some(proximo) = [programa, chegada, relogio].into_iter().flatten().min().filter(|q| *q <= fim) else {
                break;
            };
            self.agora = self.agora.max(proximo);
            if programa == Some(proximo) {
                let (_, entrada) = self.fila.pop_front().unwrap();
                self.programa.recebe(entrada);
            } else if chegada == Some(proximo) {
                let i = self.chegando.iter().position(|(q, _)| *q == proximo).unwrap();
                let (_, o_que) = self.chegando.remove(i);
                self.chega(o_que);
            } else {
                self.logica.relogio(self.agora);
                self.executa();
            }
        }
        self.agora = fim;
    }

    /// A tecla desceu ou subiu. As trocas feitas aqui entram antes dela.
    fn evento(&mut self) {
        self.logica.entre_teclas(self.agora);
        self.ultimo_evento = None;
        self.executa();
    }

    fn tecla(&mut self, tecla: Tecla) {
        self.evento();
        if tecla == Tecla::Letra(' ')
            && let Some(texto) = self.logica.falta_avaliar()
        {
            let trecho = self.motor.avaliar_texto(&texto);
            self.logica.avaliou(&texto, trecho, self.agora);
        }
        let come = self.logica.tecla(tecla, self.agora);
        self.executa();
        if !come {
            self.entra(Entrada::Tecla(tecla));
        }
        self.ultimo_evento = Some(self.agora);
        self.confere();
    }

    fn solta(&mut self) {
        self.evento();
        self.ultimo_evento = Some(self.agora);
    }

    fn clica(&mut self, onde: usize) {
        self.logica.saiu_do_lugar();
        self.executa();
        self.entra(Entrada::Clique(onde));
    }

    /// O principal: depois de tratar tudo o que está na fila, o programa tem de ter a frase logo antes do cursor.
    fn confere(&self) {
        if self.programa.completa_com.is_some() {
            return;
        }
        let mut p = self.programa.clone();
        self.fila.iter().for_each(|(_, entrada)| p.recebe(entrada.clone()));
        assert!(
            p.texto[..p.cursor].ends_with(&self.logica.frase),
            "o corretor pensa {:?}, o programa tem {:?}",
            self.logica.frase.iter().collect::<String>(),
            p.texto.iter().collect::<String>()
        );
    }

    /// `~`, `^` e `´` são teclas de acento; `\b` é Backspace.
    fn digita_a(&mut self, texto: &str, pausa: u64) {
        for c in texto.chars() {
            self.tecla(match c {
                '~' | '^' | '´' => Tecla::Acento(c),
                '\n' => Tecla::Enter,
                '\u{8}' => Tecla::Apaga,
                _ => Tecla::Letra(c),
            });
            self.passa(ms(pausa / 2));
            self.solta();
            self.passa(ms(pausa - pausa / 2));
        }
    }

    fn digita(&mut self, texto: &str) {
        self.digita_a(texto, 30);
    }

    fn linhas(&mut self) -> Vec<String> {
        self.passa(ms(100));
        self.programa.texto.iter().collect::<String>().split('\n').map(|l| l.trim_end().to_owned()).collect()
    }

    fn ultima(&mut self) -> String {
        self.linhas().pop().unwrap()
    }

    fn opcoes(&self) -> Vec<&str> {
        self.logica.balao.opcoes.iter().map(|o| o.mostra.as_str()).collect()
    }
}

fn sem_ia() -> Bancada {
    Bancada::nova(false, Modo::Atalho)
}

fn com_ia() -> Bancada {
    Bancada::nova(true, Modo::Sozinha)
}

#[test]
fn troca_no_espaco_e_mostra_o_balao() {
    let mut b = sem_ia();
    b.digita("o celualr");
    b.passa(ms(500));
    assert_eq!(b.opcoes()[0], "celular");
    assert!(b.logica.balao.opcoes[0].entra);
    b.digita(" nao liga ");
    assert_eq!(b.ultima(), "o celular não liga");
    assert!(b.opcoes().is_empty());
}

#[test]
fn acento_e_digitacao_corrida() {
    let mut b = sem_ia();
    b.digita("oi ");
    b.digita("\naç~ao n~ao voc^e l´a ");
    assert_eq!(b.ultima(), "ação não você lá");
    b.digita_a("\nnao entao voce nao entao voce ", 10);
    assert_eq!(b.ultima(), "não então você não então você");
    // O programa pode demorar bem mais que a pessoa.
    b.lentidao = ms(400);
    b.digita_a("\nnao entao voce nao entao voce ", 10);
    b.passa(ms(1000));
    assert_eq!(b.ultima(), "não então você não então você");
}

#[test]
fn backspace_desfaz_e_ensina() {
    let mut b = sem_ia();
    b.digita("oi preguisoso ");
    assert_eq!(b.ultima(), "oi preguiçoso");
    b.digita("\u{8}.");
    assert_eq!(b.ultima(), "oi preguisoso .");
    assert!(b.logica.balao.aviso.as_ref().unwrap().contains("“preguisoso” não será mais trocada"));
    b.digita(" preguisoso ");
    assert_eq!(b.ultima(), "oi preguisoso . preguisoso");
    b.digita("celualr \u{8}\u{8}\u{8}"); // só o primeiro desfaz
    assert_eq!(b.ultima(), "oi preguisoso . preguisoso celual");
}

#[test]
fn balao_por_teclado_e_clique() {
    let mut b = sem_ia();
    b.digita("o celualr");
    b.passa(ms(500));
    let segunda = b.opcoes()[1].to_owned();
    for t in [Tecla::Baixo, Tecla::Direita, Tecla::Enter] {
        b.tecla(t);
    }
    assert_eq!(b.ultima(), format!("o {segunda}"));
    b.digita(" o celualr");
    b.passa(ms(500));
    b.tecla(Tecla::Baixo);
    b.digita(" z");
    assert_eq!(b.ultima(), format!("o {segunda} o celular z"));
    b.digita(" celualr");
    b.passa(ms(500));
    b.logica.clicou_no_balao(0, b.agora);
    b.executa();
    assert_eq!(b.ultima(), format!("o {segunda} o celular z celular"));
    b.digita(" celualr");
    b.passa(ms(500));
    b.tecla(Tecla::Esc);
    b.digita(" ");
    assert_eq!(b.ultima(), format!("o {segunda} o celular z celular celualr"), "Esc recusa a troca");
}

#[test]
fn senha_fica_intacta() {
    let mut b = com_ia();
    b.senha = true;
    b.digita("nao voce ");
    b.digita_a("nao voce eu quero sabe mais nao ", 5);
    b.passa(ms(3000));
    assert_eq!(b.ultima(), "nao voce nao voce eu quero sabe mais nao");
    assert!(b.enviado.is_empty() && b.opcoes().is_empty());
    b.senha = false;
    b.tecla(Tecla::Outra); // Tab
    b.digita("x nao ");
    assert!(b.ultima().ends_with("x não"));
}

#[test]
fn letra_pronta_de_outro_programa_nao_e_corrigida() {
    let mut b = sem_ia();
    b.digita("oi ");
    for c in "nao ".chars() {
        b.logica.tecla(Tecla::Outra, b.agora); // VK_PACKET
        b.entra(Entrada::Digitado { apaga: 0, texto: c.into() });
    }
    assert_eq!(b.ultima(), "oi nao");
    b.digita("nao ");
    assert_eq!(b.ultima(), "oi nao não");
}

#[test]
fn no_meio_de_uma_palavra_nao_troca() {
    let mut b = sem_ia();
    b.digita("situa");
    b.passa(ms(100));
    b.clica(5);
    b.digita("cao "); // "cao" sozinha viraria "cão"
    assert_eq!(b.ultima(), "situacao");
    // Programa que não mostra o texto: depois do clique não se sabe onde a palavra começa.
    let mut b = sem_ia();
    b.mostra = false;
    b.programa.texto = "situa".chars().collect();
    b.clica(5);
    b.digita("cao nao ");
    assert_eq!(b.ultima(), "situacao não");
}

#[test]
fn campo_que_completa_sozinho_fica_de_fora() {
    let mut b = sem_ia();
    b.programa.completa_com = Some("mi");
    b.digita("nao ");
    assert_eq!(b.ultima(), "nao");
}

#[test]
fn ia_corrige_na_pausa_e_o_atalho_desfaz() {
    let mut b = com_ia();
    b.digita(CURTA);
    b.passa(ms(2000));
    assert_eq!(b.ultima(), CERTA);
    assert_eq!(b.logica.balao.aviso.as_deref(), Some("IA: sabe → saber, mais → mas   (F9 desfaz)"));
    b.tecla(Tecla::Ia);
    b.passa(ms(200));
    assert_eq!(b.ultima(), INTACTA);
    b.passa(ms(5000));
    b.digita(" hoje");
    b.passa(ms(3000));
    assert_eq!(b.ultima(), format!("{INTACTA} hoje"), "palavra desfeita não é mexida de novo");
}

#[test]
fn atalho_corrige_a_frase_ou_a_selecao() {
    let mut b = Bancada::nova(true, Modo::Atalho);
    b.digita(CURTA);
    b.passa(ms(3000));
    assert!(b.enviado.is_empty(), "no modo atalho nada sai sozinho");
    b.tecla(Tecla::Ia);
    b.passa(ms(1500));
    assert_eq!(b.ultima(), CERTA);

    let mut b = Bancada::nova(true, Modo::Atalho);
    b.programa.texto = format!("antes {INTACTA} depois").chars().collect();
    b.clica(0);
    b.passa(ms(100));
    (b.programa.cursor, b.programa.ancora) = (6, 6 + INTACTA.chars().count());
    b.tecla(Tecla::Ia);
    b.passa(ms(1500));
    assert_eq!(b.ultima(), format!("antes {CERTA} depois"));
    b.tecla(Tecla::Ia);
    b.passa(ms(200));
    assert_eq!(b.ultima(), format!("antes {INTACTA} depois"));

    let mut b = Bancada::nova(true, Modo::Atalho);
    b.tecla(Tecla::Ia);
    b.passa(ms(100));
    assert_eq!(b.devolvidos, 1, "sem nada para corrigir, a tecla é do programa");
}

#[test]
fn so_sugere() {
    for (modo, mostra, corrige_sozinho) in
        [(Modo::Sugere, true, false), (Modo::Sozinha, false, false), (Modo::Sozinha, true, true)]
    {
        let mut b = Bancada::nova(true, modo);
        b.mostra = mostra;
        b.logica.corrige_sozinho = corrige_sozinho;
        b.digita(CURTA);
        b.passa(ms(2000));
        assert_eq!(b.ultima(), INTACTA);
        assert_eq!(b.opcoes(), ["sabe → saber", "mais → mas"]);
        for t in [Tecla::Baixo, Tecla::Direita, Tecla::Enter] {
            b.tecla(t);
        }
        b.passa(ms(200));
        assert_eq!(b.ultima(), "eu quero sabe mas não deu");
    }
    // O campo não diz se é senha: a IA só trabalha pelo atalho.
    let mut b = com_ia();
    b.diz_se_e_senha = false;
    b.digita(CURTA);
    b.passa(ms(3000));
    assert!(b.enviado.is_empty());
    b.tecla(Tecla::Ia);
    b.passa(ms(1500));
    assert_eq!(b.ultima(), CERTA);
}

#[test]
fn edicao_enquanto_a_ia_responde() {
    let mut b = com_ia();
    b.digita(CURTA);
    b.passa(ms(800));
    b.clica(3);
    b.passa(ms(2000));
    b.digita("z");
    assert_eq!(b.ultima(), INTACTA.replacen("eu ", "eu z", 1), "clicou no meio antes de a resposta chegar");

    let mut b = com_ia();
    b.digita(&format!("{CURTA}\noutra linha"));
    b.passa(ms(2000));
    assert_eq!(b.linhas(), [INTACTA, "outra linha"], "Enter antes de a resposta chegar");

    let mut b = com_ia();
    b.digita(CURTA);
    b.passa(ms(800));
    b.digita("\u{8}\u{8}\u{8}foi");
    b.passa(ms(3000));
    assert_eq!(b.ultima(), "eu quero saber mas não foi", "mudou o fim da frase");

    let mut b = com_ia();
    b.digita(CURTA);
    b.passa(ms(800));
    (0..4).for_each(|_| b.tecla(Tecla::Esquerda));
    b.digita(" bem");
    b.passa(ms(2000));
    assert_eq!(b.ultima(), "eu quero sabe mais não bem deu", "voltou com a seta");

    let mut b = com_ia();
    b.digita("oi\nfica nao");
    b.passa(ms(500));
    b.clica(0);
    b.digita(" ");
    b.passa(ms(1000));
    assert_eq!(b.linhas(), [" oi", "fica nao"], "palavra pela metade, clique longe e espaço");
}

#[test]
fn ia_digitando_sem_parar() {
    for pausa in [120, 60, 30, 10] {
        for lentidao in [1, 40, 300] {
            let mut b = com_ia();
            b.lentidao = ms(lentidao);
            b.digita_a(LONGA, pausa);
            b.passa(ms(5000));
            assert_eq!(b.ultima(), LONGA_CERTA, "{pausa} ms por tecla, programa com {lentidao} ms de atraso");
        }
    }
}

#[test]
fn ctrl_apertado_segura_a_troca() {
    let mut b = com_ia();
    b.digita(CURTA);
    b.logica.segurando = true;
    b.passa(ms(2500));
    assert_eq!(b.ultima(), INTACTA);
    b.logica.segurando = false;
    b.passa(ms(200));
    assert_eq!(b.ultima(), CERTA);
}

#[test]
fn frase_enorme() {
    let mut b = com_ia();
    b.demora_da_ia = ms(200);
    for _ in 0..40 {
        b.digita_a("entao vou fica aqui esperando voce chega em casa ", 40); // sem pausa nenhuma, e a IA precisa caber entre as teclas
    }
    b.passa(ms(3000));
    let certa = "então vou ficar aqui esperando você chegar em casa ".repeat(40);
    assert_eq!(b.ultima(), certa.trim_end());
}

#[test]
fn acentos_vao_e_voltam() {
    for (teclas, de, para) in ACENTOS {
        assert_eq!(de.chars().count(), para.chars().count());
        for (d, p) in de.chars().zip(para.chars()) {
            assert!(teclas.chars().all(|a| junta(a, d) == Some(p)));
            assert_eq!(separa(p), d);
        }
    }
    assert_eq!((junta('~', 't'), separa('t')), (None, 't'));
}

/// Sorteia o que uma pessoa faz e confere, a cada tecla, se o corretor e o programa concordam (ver `confere`).
#[test]
fn sorteio() {
    let mut semente = 20261230u64;
    let mut sorteia = |n: u64| {
        semente = semente.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (semente >> 33) % n
    };
    let pedacos = [
        "nao ",
        "voce ",
        "celualr ",
        "preguisoso ",
        "eu quero sabe mais n~ao deu ",
        "entao vou fica ",
        "n~a",
        "o ",
        "ma",
        "quina ",
        "Joao ",
        ", ",
        ". ",
        "´",
        "\u{8}",
        "\u{8}\u{8}\u{8}",
        "\n",
        "kkk ",
        "x",
    ];
    let mut trocas = 0;
    for rodada in 0..150 {
        let mut b = Bancada::nova(true, [Modo::Sozinha, Modo::Sugere, Modo::Atalho][rodada % 3]);
        b.lentidao = ms([1, 20, 90, 400][sorteia(4) as usize]);
        b.demora_da_leitura = ms([1, 15, 120][sorteia(3) as usize]);
        b.demora_da_ia = ms(100 + sorteia(1500));
        b.mostra = sorteia(5) > 0;
        for _ in 0..60 {
            match sorteia(20) {
                0 => b.clica(sorteia(b.programa.texto.len() as u64 + 1) as usize),
                1 => b.tecla(Tecla::Esquerda),
                2 => b.tecla(Tecla::Ia),
                3 => b.tecla(Tecla::Esc),
                4 => [Tecla::Baixo, Tecla::Direita, Tecla::Enter].into_iter().for_each(|t| b.tecla(t)),
                5 => b.logica.segurando = sorteia(2) == 0,
                _ => b.digita_a(pedacos[sorteia(pedacos.len() as u64) as usize], 5 + sorteia(150)),
            }
            b.passa(ms([0, 0, 30, 450, 700, 1500][sorteia(6) as usize]));
            b.confere();
        }
        trocas += b.trocas;
    }
    assert!(trocas > 700, "o sorteio quase não provocou trocas: {trocas}");
}
