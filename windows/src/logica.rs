//! O corretor do Windows, sem o Windows: recebe tecla, clique, leitura do campo e relógio, e devolve o que fazer.
//!
//! A troca no espaço sai antes dele: o gancho segura o espaço, e o que a pessoa fizer depois, até ela ser digitada. A da
//! IA chega mais tarde, e só entra se o programa confirmar que o texto antes do cursor é o que foi digitado.

use std::collections::BTreeSet;
use std::mem;
use std::time::{Duration, Instant};
use tecla_certa::Trecho;
use tecla_certa::ia::{Mudanca, Revisao};

/// Sem tecla, para mostrar o balão de uma palavra que ainda pode crescer e para mexer perto do cursor.
const PARADO: Duration = Duration::from_millis(400);
/// Sem tecla, para a IA ler a frase.
const PAUSA: Duration = Duration::from_millis(600);
/// Ou a cada tantas palavras, para quem não faz pausa.
const PALAVRAS: usize = 6;
/// Depois disso a resposta da IA não entra mais.
const VALIDADE: Duration = Duration::from_secs(6);
const AVISO: Duration = Duration::from_secs(3);
/// Da última tecla até o programa já mostrar o que ela fez. Perguntar antes traria o texto pela metade.
const ASSENTA: Duration = Duration::from_millis(20);
/// O que o cursor leva, com folga, para andar a cada tecla de uma correção.
const POR_TECLA: Duration = Duration::from_millis(5);
/// Até ler outra vez um programa que ainda não mostrou a última tecla, dobrando a cada vez, e por quanto tempo insistir.
const DE_NOVO: Duration = Duration::from_millis(30);
/// Sem tecla descendo nem subindo: a última que passou pelo gancho com certeza já chegou ao programa.
const SILENCIO: Duration = Duration::from_millis(100);
const PACIENCIA: Duration = Duration::from_secs(1);
const MAIOR_FRASE: usize = 600;
/// Letras antes da frase: bastam para saber se ela começa no meio de uma palavra ou depois de um ponto.
const CONTEXTO: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tecla {
    Letra(char),
    /// Espera a letra seguinte.
    Acento(char),
    Apaga,
    Enter,
    Esc,
    Cima,
    Baixo,
    Esquerda,
    Direita,
    Pausa,
    Ia,
    /// Tira o cursor do lugar, é atalho do programa ou é letra pronta de outro programa.
    Outra,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Modo {
    Sozinha,
    Sugere,
    Atalho,
}

/// Das configurações.
#[derive(Debug, Clone, PartialEq)]
pub struct Escolhas {
    pub ligado: bool,
    pub ia: bool,
    pub modo: Modo,
    pub atalho_ia: String,
}

#[derive(Debug, PartialEq)]
pub enum Acao {
    /// Num envio só, antes de a tecla que veio agora passar.
    Digita {
        apaga: usize,
        texto: String,
    },
    /// A resposta volta por `avaliou`.
    Avalia(String),
    /// A resposta volta por `leu`.
    Le(Pedido),
    /// A resposta volta por `respondeu`.
    PedeIa(PedidoIa),
    Ensina(String),
    Liga(bool),
    /// Não havia o que corrigir: o atalho da IA é do programa.
    DevolveAtalho,
    /// Mostrar `balao` ao lado do cursor, ou esconder, se ele está vazio.
    Balao,
}

/// Quando a leitura foi pedida, para saber se ela ainda vale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pedido {
    pub letras: usize,
    lugar: u64,
    mexidas: u64,
    vez: u64,
}

/// O que o programa mostra do campo em foco.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Leitura {
    /// `None`: o campo não diz.
    pub senha: Option<bool>,
    /// O texto antes do cursor, ou da seleção. `None`: o programa não mostra.
    pub antes: Option<String>,
    pub selecao: Option<String>,
    /// Há letra colada depois do cursor.
    pub no_meio: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Quem {
    Sozinha,
    Atalho,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PedidoIa {
    quem: Quem,
    frase: Vec<char>,
    comeco: usize,
    /// O programa mostrou a frase. Sem isso a IA só sugere.
    confirmado: bool,
    da_selecao: bool,
    /// Palavras em que a IA não mexe mais.
    pub desfeitas: Vec<String>,
}

impl PedidoIa {
    pub fn texto(&self) -> String {
        self.frase[self.comeco..].iter().collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Opcao {
    inicio: usize,
    fim: usize,
    novo: String,
    pub mostra: String,
    /// Entra sozinha no espaço.
    pub entra: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Balao {
    pub aviso: Option<String>,
    pub opcoes: Vec<Opcao>,
    pub escolhida: Option<usize>,
    pub ia: bool,
}

impl Balao {
    pub fn vazio(&self) -> bool {
        self.aviso.is_none() && self.opcoes.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Campo {
    NaoSei,
    Perguntei,
    Senha,
    /// Se mostra o texto, e se diz que não é senha. Sem isso a IA só trabalha pelo atalho.
    Comum {
        mostra: bool,
        diz: bool,
    },
}

struct Desfaz {
    nova: Vec<char>,
    original: Vec<char>,
    velhas: BTreeSet<String>,
}

/// Troca o começo da frase, `de`, por `para`, assim que der.
struct Mudar {
    de: Vec<char>,
    para: Vec<char>,
    desde: Instant,
    /// A pessoa pediu: não espera ela terminar a palavra.
    ja: bool,
    aviso: Option<(String, Option<Desfaz>)>,
    opcoes: Vec<Opcao>,
}

struct Selecao {
    texto: Vec<char>,
    /// A frase nova, o aviso e as palavras velhas, quando a IA já respondeu.
    troca: Option<(Vec<char>, String, BTreeSet<String>)>,
}

pub struct Logica {
    escolhas: Escolhas,
    /// Ctrl, Alt ou Windows apertado: um Backspace nosso apagaria a palavra inteira.
    pub segurando: bool,
    /// O campo tem corretor próprio (Bloco de Notas do Windows 11) e às vezes perde uma tecla numa troca comprida: a da IA
    /// só entra se a pessoa pedir.
    pub corrige_sozinho: bool,
    pub balao: Balao,
    /// O corretor trabalha no programa da frente.
    programa: bool,
    agora: Instant,
    ultima_tecla: Instant,
    /// A última tecla que desceu ou subiu. `None`: não há nenhuma a caminho do programa.
    a_caminho: Option<Instant>,
    /// Quando o cursor já deve ter parado: antes, o balão sairia no lugar errado.
    cursor_para: Instant,
    acoes: Vec<Acao>,

    campo: Campo,
    /// O que foi digitado desde o último Enter, clique, seta ou troca de campo.
    frase: Vec<char>,
    /// O que havia antes dela. `None`: não se sabe se ela começa no meio de uma palavra.
    contexto: Option<Vec<char>>,
    acento: Option<char>,
    avaliada: Option<Trecho>,
    avaliando: bool,
    /// Esc no balão: esta palavra fica como está.
    recusada: bool,
    /// Como a frase volta, e a palavra que a pessoa queria.
    desfazer: Option<(Vec<char>, String)>,
    /// O campo completa sozinho, com a parte dele selecionada: um Backspace nosso apagaria só ela.
    completa: bool,

    /// Mudam quando o cursor vai para outro lugar, quando algo é apagado e a cada tecla.
    lugar: u64,
    mexidas: u64,
    vez: u64,

    enviada: Vec<char>,
    pedir: Option<(Quem, Instant)>,
    /// O atalho da IA foi apertado, e falta ler o campo.
    atalho: bool,
    mudar: Option<Mudar>,
    /// A `vez` em que o programa mostrou a frase inteira.
    confirmada: Option<u64>,
    desfazer_ia: Option<Desfaz>,
    desfeitas: BTreeSet<String>,
    selecao: Option<Selecao>,

    mostra_em: Option<Instant>,
    pausa_em: Option<Instant>,
    cala_em: Option<Instant>,
    balao_em: Option<Instant>,
    le_em: Option<Instant>,
    tenta_em: Option<Instant>,
    /// Leituras seguidas em que o programa ainda não mostrava a frase.
    insistiu: u32,
}

impl Logica {
    pub fn nova(escolhas: Escolhas, agora: Instant) -> Logica {
        Logica {
            escolhas,
            segurando: false,
            corrige_sozinho: false,
            balao: Balao::default(),
            programa: false,
            agora,
            ultima_tecla: agora,
            a_caminho: None,
            cursor_para: agora,
            acoes: Vec::new(),
            campo: Campo::NaoSei,
            frase: Vec::new(),
            contexto: None,
            acento: None,
            avaliada: None,
            avaliando: false,
            recusada: false,
            desfazer: None,
            completa: false,
            lugar: 0,
            mexidas: 0,
            vez: 0,
            enviada: Vec::new(),
            pedir: None,
            atalho: false,
            mudar: None,
            confirmada: None,
            desfazer_ia: None,
            desfeitas: BTreeSet::new(),
            selecao: None,
            mostra_em: None,
            pausa_em: None,
            cala_em: None,
            balao_em: None,
            le_em: None,
            tenta_em: None,
            insistiu: 0,
        }
    }

    /// O que fazer, na ordem.
    pub fn acoes(&mut self) -> Vec<Acao> {
        mem::take(&mut self.acoes)
    }

    /// Quando chamar `relogio`.
    pub fn proximo(&self) -> Option<Instant> {
        let todos = [self.mostra_em, self.pausa_em, self.cala_em, self.balao_em, self.le_em, self.tenta_em];
        todos.into_iter().flatten().min()
    }

    pub fn relogio(&mut self, agora: Instant) {
        self.agora = agora;
        let venceu = |quando: &mut Option<Instant>| quando.take_if(|q| *q <= agora).is_some();
        if venceu(&mut self.mostra_em) {
            self.mostra(true);
        }
        if venceu(&mut self.cala_em) {
            self.balao.aviso = None;
            self.desfazer_ia = None;
            self.mudou_o_balao();
        }
        if venceu(&mut self.pausa_em) {
            self.pede(Quem::Sozinha);
        }
        if venceu(&mut self.tenta_em) {
            self.tenta(None);
        }
        // A pessoa pode ter digitado mais enquanto isto esperava.
        if venceu(&mut self.balao_em) {
            self.mudou_o_balao();
        }
        if venceu(&mut self.le_em) {
            self.le();
        }
    }

    pub fn escolhas(&self) -> &Escolhas {
        &self.escolhas
    }

    pub fn mudaram(&mut self, escolhas: Escolhas) {
        if escolhas != self.escolhas {
            self.escolhas = escolhas;
            self.esquece();
        }
    }

    /// Outra janela veio para a frente. `aceita`: o corretor trabalha nela.
    pub fn janela(&mut self, aceita: bool) {
        self.programa = aceita;
        self.acento = None;
        self.esquece();
        if self.balao.aviso.take().is_some() {
            self.mudou_o_balao();
        }
    }

    /// Clique, ou o foco foi para outro campo.
    pub fn saiu_do_lugar(&mut self) {
        self.esquece();
    }

    pub fn clicou_no_balao(&mut self, i: usize, agora: Instant) {
        self.agora = agora;
        self.escolhe(i);
    }

    pub fn tira_o_balao(&mut self) {
        self.fecha();
    }

    /// No gancho, antes de tratar a tecla que desceu ou subiu: as anteriores já chegaram ao programa, e esta espera. É a
    /// hora segura para a troca da IA de quem não para de digitar.
    pub fn entre_teclas(&mut self, agora: Instant) {
        self.agora = agora;
        self.a_caminho = None;
        if self.confirmada == Some(self.vez) {
            self.tenta(None);
        }
        self.a_caminho = Some(agora);
    }

    /// `true`: a tecla não deve chegar ao programa.
    pub fn tecla(&mut self, tecla: Tecla, agora: Instant) -> bool {
        self.agora = agora;
        if tecla == Tecla::Pausa {
            self.acoes.push(Acao::Liga(!self.escolhas.ligado));
            return true;
        }
        if tecla == Tecla::Ia && self.escolhas.ia && self.ativo() {
            self.atalho_ia();
            return true;
        }
        self.vez += 1;
        self.insistiu = 0;
        self.ultima_tecla = agora;
        self.cursor_para = self.cursor_para.max(agora + ASSENTA);
        self.selecao = None;
        if !self.ativo() {
            if !matches!(tecla, Tecla::Letra(_) | Tecla::Acento(_) | Tecla::Apaga) {
                self.esquece(); // Tab ou Enter na senha: o próximo campo pode ser comum
            }
            return false;
        }
        if self.acento.is_none()
            && let Some(come) = self.no_balao(tecla)
        {
            return come;
        }
        let desfazer = self.desfazer.take();
        let texto = match (self.acento.take(), tecla) {
            (None, Tecla::Acento(a)) => {
                self.acento = Some(a);
                self.desfazer = desfazer;
                return false;
            }
            (None, Tecla::Letra(c)) => c.to_string(),
            (Some(a), Tecla::Letra(' ')) => a.to_string(),
            (Some(a), Tecla::Letra(c)) => junta(a, c).map_or_else(|| format!("{a}{c}"), String::from),
            (Some(a), Tecla::Acento(b)) => format!("{a}{b}"),
            (None, Tecla::Apaga) => return self.apaga(desfazer),
            (None, Tecla::Enter) => {
                self.outra_linha();
                return false;
            }
            (acento, _) => {
                self.esquece();
                if matches!(tecla, Tecla::Cima | Tecla::Baixo | Tecla::Esquerda | Tecla::Direita) {
                    self.acento = acento; // para o Windows, seta e clique não encerram o acento
                }
                return false;
            }
        };
        if self.campo == Campo::NaoSei {
            self.campo = Campo::Perguntei;
            self.le();
        }
        if texto == " " {
            self.espaco();
        } else {
            self.frase.extend(texto.chars());
            self.mudou();
            self.digitou(false);
        }
        false
    }

    fn ativo(&self) -> bool {
        self.escolhas.ligado && self.programa && self.campo != Campo::Senha
    }

    /// A IA trabalha sem ninguém pedir.
    fn sozinha(&self) -> bool {
        self.escolhas.ia && self.escolhas.modo != Modo::Atalho && matches!(self.campo, Campo::Comum { diz: true, .. })
    }

    // ---- a frase

    fn esquece(&mut self) {
        self.lugar += 1;
        self.campo = Campo::NaoSei;
        self.frase.clear();
        self.contexto = None;
        self.recusada = false;
        self.desfazer = None;
        self.completa = false;
        self.enviada.clear();
        self.pedir = None;
        self.atalho = false;
        self.mudar = None;
        self.desfeitas.clear();
        self.selecao = None;
        self.pausa_em = None;
        self.le_em = None;
        self.tenta_em = None;
        self.insistiu = 0;
        if self.desfazer_ia.take().is_some() {
            self.balao.aviso = None; // ele oferecia desfazer
        }
        self.fecha();
    }

    /// Depois do Enter o campo é o mesmo, e a frase começa numa linha nova.
    fn outra_linha(&mut self) {
        let campo = self.campo;
        self.esquece();
        if matches!(campo, Campo::Comum { .. }) {
            self.campo = campo;
            self.contexto = Some(vec!['\n']);
        }
    }

    fn texto(&self) -> String {
        self.contexto.iter().flatten().chain(&self.frase).collect()
    }

    /// Texto que falta avaliar: no espaço, o resultado precisa estar pronto.
    pub fn falta_avaliar(&self) -> Option<String> {
        self.avaliando.then(|| self.texto())
    }

    pub fn avaliou(&mut self, texto: &str, trecho: Option<Trecho>, agora: Instant) {
        if self.avaliando && texto == self.texto() {
            self.agora = agora;
            self.avaliando = false;
            self.avaliada = trecho;
            self.mostra(false);
        }
    }

    /// A palavra no cursor mudou. O balão antigo só some da tela quando a nova for avaliada: fechar e abrir piscaria.
    fn mudou(&mut self) {
        self.avaliada = None;
        self.avaliando = true;
        self.mostra_em = None;
        self.balao.opcoes.clear();
        self.balao.escolhida = None;
        self.acoes.push(Acao::Avalia(self.texto()));
    }

    /// Onde a palavra avaliada começa e termina na frase. `None`: ela começou antes da frase.
    fn palavra(&self) -> Option<(usize, usize, &Trecho)> {
        let trecho = self.avaliada.as_ref()?;
        let contexto = self.contexto.as_ref().map_or(0, Vec::len);
        Some((trecho.inicio.checked_sub(contexto)?, trecho.fim - contexto, trecho))
    }

    /// O que entra sozinho no espaço.
    fn troca(&self) -> Option<(usize, usize, String)> {
        let (inicio, fim, trecho) = self.palavra()?;
        let certa = trecho.avaliacao.troca.clone()?;
        let inteira = inicio > 0 || self.contexto.is_some();
        let pode = matches!(self.campo, Campo::Comum { .. }) && inteira && !self.recusada && !self.completa;
        pode.then_some((inicio, fim, certa))
    }

    fn espaco(&mut self) {
        if let Some((inicio, fim, certa)) = self.troca() {
            let digitada = self.frase[inicio..fim].iter().collect();
            let (mut volta, mut nova) = (self.frase.clone(), self.frase.clone());
            volta.push(' ');
            nova.splice(inicio..fim, certa.chars());
            self.reescreve(nova);
            self.desfazer = Some((volta, digitada));
        }
        self.frase.push(' ');
        self.recusada = false;
        self.fecha();
        if self.frase.len() > MAIOR_FRASE {
            let metade = self.frase.len() - MAIOR_FRASE / 2;
            let corte = metade + self.frase[metade..].iter().position(|c| *c == ' ').map_or(0, |i| i + 1);
            self.contexto = Some(self.frase[corte - CONTEXTO..corte].to_vec());
            self.frase.drain(..corte);
            self.enviada.clear();
        }
        self.digitou(true);
    }

    fn apaga(&mut self, desfazer: Option<(Vec<char>, String)>) -> bool {
        if let Some((volta, digitada)) = desfazer {
            self.reescreve(volta);
            self.avisa(format!("“{digitada}” não será mais trocada"), None);
            self.acoes.push(Acao::Ensina(digitada));
            return true;
        }
        if self.frase.pop().is_none()
            && let Some(contexto) = &mut self.contexto
        {
            contexto.pop();
        }
        self.mexidas += 1;
        self.mudou();
        self.digitou(false);
        false
    }

    /// Troca o que já está no programa. Só mexe do primeiro ponto diferente em diante.
    fn reescreve(&mut self, nova: Vec<char>) {
        let igual = self.frase.iter().zip(&nova).take_while(|(a, b)| a == b).count();
        let (apaga, texto) = (self.frase.len() - igual, nova[igual..].iter().collect());
        self.cursor_para = self.agora + ASSENTA + POR_TECLA * (apaga + nova.len() - igual) as u32;
        self.acoes.push(Acao::Digita { apaga, texto });
        self.frase = nova;
        self.mexidas += 1;
        self.vez += 1;
        self.fecha();
    }

    // ---- o balão

    fn fecha(&mut self) {
        self.avaliada = None;
        self.avaliando = false;
        self.mostra_em = None;
        self.abre(Vec::new(), false);
    }

    fn abre(&mut self, opcoes: Vec<Opcao>, ia: bool) {
        self.balao.opcoes = opcoes;
        self.balao.escolhida = None;
        self.balao.ia = ia;
        self.mudou_o_balao();
    }

    /// Mostrar é perguntar ao programa onde está o cursor; esconder pode ser na hora.
    fn mudou_o_balao(&mut self) {
        self.balao_em = Some(self.cursor_para).filter(|quando| *quando > self.agora && !self.balao.vazio());
        if self.balao_em.is_none() {
            self.acoes.push(Acao::Balao);
        }
    }

    fn mostra(&mut self, parou: bool) {
        let entra = self.troca().map(|(_, _, certa)| certa);
        let conhecido = matches!(self.campo, Campo::Comum { .. }); // antes disso pode ser senha
        let mut opcoes = Vec::new();
        let mut espera = false;
        if let Some((inicio, fim, t)) = self.palavra()
            && conhecido
            && !self.recusada
            && !t.avaliacao.existe
        {
            espera = t.avaliacao.incompleta && !parou;
            if !espera {
                opcoes.extend(t.avaliacao.sugestoes.iter().map(|s| Opcao {
                    inicio,
                    fim,
                    novo: s.clone(),
                    mostra: s.clone(),
                    entra: entra.as_ref() == Some(s),
                }));
            }
        }
        self.mostra_em = espera.then(|| self.ultima_tecla + PARADO);
        self.abre(opcoes, false);
    }

    /// Tab fica de fora: ele vai ao próximo campo.
    fn no_balao(&mut self, tecla: Tecla) -> Option<bool> {
        let n = self.balao.opcoes.len();
        if n == 0 {
            return None;
        }
        match (tecla, self.balao.escolhida) {
            (Tecla::Esc, _) => {
                for o in &self.balao.opcoes {
                    self.desfeitas.extend(minusculas(&self.frase[o.inicio..o.fim]));
                }
                self.recusada = true;
                self.fecha();
            }
            (Tecla::Baixo, None) => self.balao.escolhida = Some(0),
            (Tecla::Baixo | Tecla::Direita, Some(i)) => self.balao.escolhida = Some((i + 1) % n),
            (Tecla::Cima | Tecla::Esquerda, Some(i)) => self.balao.escolhida = Some((i + n - 1) % n),
            (Tecla::Enter, Some(i)) => self.escolhe(i),
            (Tecla::Letra(' '), Some(i)) => {
                self.escolhe(i);
                return None; // e o espaço segue
            }
            _ => return None,
        }
        self.mudou_o_balao();
        Some(true)
    }

    fn escolhe(&mut self, i: usize) {
        let Some(opcao) = self.balao.opcoes.get(i).cloned() else { return };
        let mut nova = self.frase.clone();
        nova.splice(opcao.inicio..opcao.fim, opcao.novo.chars());
        if self.balao.ia && matches!(self.campo, Campo::Comum { mostra: true, .. }) {
            self.fecha();
            let de = self.frase.clone();
            self.quando_der(Mudar { de, para: nova, desde: self.agora, ja: true, aviso: None, opcoes: Vec::new() });
        } else {
            self.reescreve(nova);
        }
        self.digitou(false);
    }

    /// Mostra por 3 s. Nesse tempo o atalho da IA desfaz a troca.
    fn avisa(&mut self, mut texto: String, desfaz: Option<Desfaz>) {
        if desfaz.is_some() {
            texto += &format!("   ({} desfaz)", self.escolhas.atalho_ia);
        }
        self.balao.aviso = Some(texto);
        self.desfazer_ia = desfaz;
        self.cala_em = Some(self.agora + AVISO);
        self.mudou_o_balao();
    }

    pub fn avisa_que_ligou(&mut self, agora: Instant) {
        self.agora = agora;
        let como = if self.escolhas.ligado { "ligado" } else { "em pausa" };
        self.avisa(format!("Tecla Certa {como}"), None);
    }

    // ---- o que o programa mostra

    fn le(&mut self) {
        // A primeira pergunta num campo não espera quem digita sem parar: até ela, nada é corrigido.
        let quando = if self.campo == Campo::Perguntei { self.agora } else { self.ultima_tecla + ASSENTA };
        self.le_em = Some(quando).filter(|quando| *quando > self.agora);
        if self.le_em.is_some() {
            return;
        }
        let Logica { lugar, mexidas, vez, .. } = *self;
        let letras = self.frase.len() + CONTEXTO;
        self.acoes.push(Acao::Le(Pedido { letras, lugar, mexidas, vez }));
    }

    /// O programa ainda não mostrou a frase: quanto esperar para olhar de novo.
    fn recuo(&mut self) -> Option<Instant> {
        self.insistiu += 1;
        Some(self.agora + DE_NOVO * 2u32.pow(self.insistiu.min(5) - 1))
    }

    pub fn leu(&mut self, pedido: Pedido, mut l: Leitura, agora: Instant) {
        self.agora = agora;
        if pedido.lugar != self.lugar {
            return;
        }
        let atalho = mem::take(&mut self.atalho);
        if l.senha == Some(true) {
            self.esquece();
            self.campo = Campo::Senha;
            if atalho {
                self.acoes.push(Acao::DevolveAtalho);
            }
            return;
        }
        for t in [&mut l.antes, &mut l.selecao].into_iter().flatten() {
            *t = t.replace('\u{a0}', " "); // o Chrome guarda assim o espaço do fim da linha
        }
        let novidade = !matches!(self.campo, Campo::Comum { .. });
        self.campo = Campo::Comum { mostra: l.antes.is_some(), diz: l.senha.is_some() };
        self.completa |= l.selecao.is_some() && !self.frase.is_empty();
        let antes: Option<Vec<char>> = l.antes.map(|a| a.chars().collect());
        if let Some(antes) = &antes
            && self.contexto.is_none()
        {
            if pedido.mexidas == self.mexidas {
                // O programa pode ainda não ter mostrado as últimas teclas.
                let vistas = (0..=self.frase.len()).rev().find(|n| antes.ends_with(&self.frase[..*n])).unwrap_or(0);
                let fim = antes.len() - vistas;
                self.contexto = Some(antes[fim.saturating_sub(CONTEXTO)..fim].to_vec());
                if !self.frase.is_empty() && self.frase.last() != Some(&' ') {
                    self.mudou();
                }
            } else {
                self.le();
            }
        } else if novidade {
            self.mostra(false);
        }
        if novidade && !self.frase.is_empty() {
            self.digitou(false);
        }

        let atual = pedido.vez == self.vez;
        let sem_selecao = l.selecao.is_none();
        let a_vista = atual && sem_selecao && antes.as_ref().is_some_and(|a| a.ends_with(&self.frase));
        if a_vista {
            self.insistiu = 0;
        }
        let selecionado: Option<Vec<char>> = l.selecao.map(|s| s.chars().collect());
        if atalho {
            self.atalho_leu(&selecionado);
        }
        if atual {
            self.troca_selecao(&selecionado);
        }
        if let Some((quem, desde)) = self.pedir.take() {
            // A primeira palavra já tinha letras antes do clique: vai só o que vem depois dela.
            let pela_metade = antes.as_ref().is_some_and(|a| {
                a_vista && a[..a.len() - self.frase.len()].last().is_some_and(|c| c.is_alphanumeric())
            });
            self.envia(quem, desde, a_vista, pela_metade, l.no_meio);
        }
        self.tenta(Some(a_vista));
    }

    // ---- a IA

    /// A frase mudou. A IA lê numa pausa ou a cada 6 palavras.
    fn digitou(&mut self, espaco: bool) {
        self.pausa_em = self.sozinha().then(|| self.agora + PAUSA);
        if self.pausa_em.is_some() && espaco && palavras(&self.frase) >= palavras(&self.enviada) + PALAVRAS {
            self.pede(Quem::Sozinha);
        }
    }

    fn pede(&mut self, quem: Quem) {
        if quem == Quem::Sozinha && (palavras(&self.frase) < 3 || self.frase == self.enviada) {
            return;
        }
        self.pedir = Some((quem, self.agora));
        self.le();
    }

    /// Manda a frase, mas só a que o programa mostra. O que não mostra texto nenhum recebe só sugestão.
    fn envia(&mut self, quem: Quem, desde: Instant, a_vista: bool, pela_metade: bool, no_meio: bool) {
        let Campo::Comum { mostra, diz } = self.campo else { return };
        if quem == Quem::Sozinha && !diz {
            return;
        }
        if mostra && !a_vista {
            if self.agora - desde < PACIENCIA {
                self.pedir = Some((quem, desde));
                self.le_em = self.recuo();
            } else if quem == Quem::Atalho {
                self.avisa(format!("IA: selecione a frase e aperte {} de novo", self.escolhas.atalho_ia), None);
            }
            return;
        }
        if no_meio && self.frase.last().is_some_and(|c| c.is_alphanumeric()) {
            return; // escrevendo no meio de uma palavra
        }
        let primeiro_espaco = self.frase.iter().position(|c| *c == ' ');
        let comeco = if pela_metade { primeiro_espaco.map_or(0, |i| i + 1) } else { 0 };
        self.enviada = self.frase.clone();
        let desfeitas = self.desfeitas.iter().cloned().collect();
        let frase = self.frase.clone();
        self.acoes.push(Acao::PedeIa(PedidoIa {
            quem,
            frase,
            comeco,
            confirmado: mostra,
            da_selecao: false,
            desfeitas,
        }));
    }

    pub fn respondeu(&mut self, pedido: PedidoIa, inicio: usize, revisao: Revisao, agora: Instant) {
        self.agora = agora;
        let Revisao { mut trocas, mut sugestoes, .. } = revisao;
        for m in trocas.iter_mut().chain(&mut sugestoes) {
            m.inicio += pedido.comeco + inicio;
            m.fim += pedido.comeco + inicio;
        }
        if pedido.da_selecao {
            self.respondeu_selecao(pedido.frase, trocas);
            return;
        }
        let so_sugere = self.escolhas.modo == Modo::Sugere || self.corrige_sozinho;
        if !pedido.confirmado || pedido.quem == Quem::Sozinha && so_sugere {
            sugestoes.append(&mut trocas);
            sugestoes.sort_by_key(|m| m.inicio);
        }
        let nova = aplica(&pedido.frase, &trocas, &mut sugestoes);
        let ultimas = sugestoes.len().saturating_sub(3);
        let opcoes: Vec<Opcao> = sugestoes
            .into_iter()
            .skip(ultimas)
            .map(|m| Opcao {
                inicio: m.inicio,
                fim: m.fim,
                mostra: format!("{} → {}", m.velho, m.novo),
                novo: m.novo,
                entra: false,
            })
            .collect();
        if !trocas.is_empty() || !opcoes.is_empty() {
            let aviso = (!trocas.is_empty()).then(|| {
                let (texto, velhas) = resume(&trocas);
                (texto, Some(Desfaz { nova: nova.clone(), original: pedido.frase.clone(), velhas }))
            });
            self.quando_der(Mudar { de: pedido.frase, para: nova, desde: agora, ja: false, aviso, opcoes });
        } else if pedido.quem == Quem::Atalho && self.frase.starts_with(&pedido.frase) {
            self.avisa("IA: nada para corrigir".into(), None);
        }
    }

    fn quando_der(&mut self, mudar: Mudar) {
        self.mudar = Some(mudar);
        self.tenta(None);
    }

    /// Nunca no meio de uma palavra nem sem o programa confirmar. `a_vista`: ele acabou de mostrar a frase inteira.
    fn tenta(&mut self, a_vista: Option<bool>) {
        let Some(m) = &self.mudar else { return };
        if !self.frase.starts_with(&m.de) || self.agora - m.desde > VALIDADE {
            self.mudar = None;
            if self.sozinha() && self.pausa_em.is_none() {
                self.pede(Quem::Sozinha); // com o relógio andando, a frase nova já vai na próxima pausa
            }
            return;
        }
        let na_palavra = self.frase.last().is_some_and(|c| c.is_alphanumeric());
        let digitando = !m.ja && na_palavra && self.agora - self.ultima_tecla < PARADO;
        if digitando || self.balao.escolhida.is_some() || self.acento.is_some() || self.segurando {
            self.tenta_em = Some(self.agora + DE_NOVO);
            return;
        }
        if m.de != m.para {
            match a_vista {
                Some(true) => self.confirmada = Some(self.vez),
                _ if self.confirmada == Some(self.vez) => {}
                None => return self.le(),
                Some(false) => {
                    self.tenta_em = self.recuo();
                    return;
                }
            }
            if let Some(chegou) = self.a_caminho.map(|t| t + SILENCIO).filter(|c| *c > self.agora) {
                self.tenta_em = Some(chegou);
                return;
            }
        }
        let Some(Mudar { de, mut para, aviso, opcoes, .. }) = self.mudar.take() else { return };
        let inteira = self.frase.len() == de.len();
        if de != para {
            self.desfazer = None;
            para.extend(&self.frase[de.len()..]);
            self.reescreve(para);
        }
        if inteira {
            self.enviada = self.frase.clone();
        }
        if let Some((texto, desfaz)) = aviso {
            self.avisa(texto, desfaz);
        }
        if self.balao.opcoes.is_empty() && self.agora - self.ultima_tecla >= PARADO {
            if !opcoes.is_empty() {
                self.abre(opcoes, true);
            } else if na_palavra {
                self.mudou(); // o balão da última palavra fechou na troca
            }
        }
    }

    /// Desfaz a última troca da IA; senão, corrige a seleção ou a frase.
    fn atalho_ia(&mut self) {
        if let Some(Desfaz { nova, original, velhas }) = self.desfazer_ia.take() {
            self.desfeitas.extend(velhas);
            let aviso = Some(("IA: troca desfeita".into(), None));
            self.quando_der(Mudar { de: nova, para: original, desde: self.agora, ja: true, aviso, opcoes: Vec::new() });
        } else {
            self.atalho = true;
            self.le();
        }
    }

    fn atalho_leu(&mut self, selecionado: &Option<Vec<char>>) {
        match selecionado {
            Some(texto) if texto.len() > MAIOR_FRASE || texto.iter().any(|c| c.is_control()) => {
                self.avisa("IA: selecione um trecho menor, dentro da linha".into(), None);
            }
            Some(texto) if palavras(texto) > 0 => {
                self.selecao = Some(Selecao { texto: texto.clone(), troca: None });
                self.acoes.push(Acao::PedeIa(PedidoIa {
                    quem: Quem::Atalho,
                    frase: texto.clone(),
                    comeco: 0,
                    confirmado: true,
                    da_selecao: true,
                    desfeitas: Vec::new(),
                }));
            }
            _ if palavras(&self.frase) > 0 => self.pedir = Some((Quem::Atalho, self.agora)),
            _ => self.acoes.push(Acao::DevolveAtalho),
        }
    }

    fn respondeu_selecao(&mut self, original: Vec<char>, trocas: Vec<Mudanca>) {
        let Some(selecao) = self.selecao.as_mut().filter(|s| s.texto == original) else { return };
        if trocas.is_empty() {
            self.selecao = None;
            self.avisa("IA: nada para corrigir".into(), None);
            return;
        }
        let (aviso, velhas) = resume(&trocas);
        selecao.troca = Some((aplica(&original, &trocas, &mut []), aviso, velhas));
        self.le();
    }

    /// A correção entra no lugar da seleção, se ela continua lá.
    fn troca_selecao(&mut self, selecionado: &Option<Vec<char>>) {
        if self.selecao.as_ref().is_none_or(|s| s.troca.is_none()) {
            return;
        }
        if self.segurando {
            self.le_em = Some(self.agora + DE_NOVO);
            return;
        }
        let Some(Selecao { texto, troca: Some((nova, aviso, velhas)) }) = self.selecao.take() else { return };
        if selecionado.as_ref() != Some(&texto) {
            return;
        }
        let campo = self.campo;
        self.esquece();
        self.campo = campo;
        self.reescreve(nova.clone());
        self.avisa(aviso, Some(Desfaz { nova, original: texto, velhas }));
    }
}

fn palavras(texto: &[char]) -> usize {
    texto.split(|c| c.is_whitespace()).filter(|p| !p.is_empty()).count()
}

fn minusculas(texto: &[char]) -> Vec<String> {
    texto.iter().collect::<String>().to_lowercase().split_whitespace().map(str::to_owned).collect()
}

/// O texto com as trocas. As sugestões continuam apontando para as mesmas palavras.
fn aplica(texto: &[char], trocas: &[Mudanca], sugestoes: &mut [Mudanca]) -> Vec<char> {
    let mut texto = texto.to_vec();
    for t in trocas.iter().rev() {
        texto.splice(t.inicio..t.fim, t.novo.chars());
        let (cresceu, encolheu) = (t.novo.chars().count(), t.fim - t.inicio);
        for s in sugestoes.iter_mut().filter(|s| s.inicio > t.inicio) {
            s.inicio = s.inicio + cresceu - encolheu;
            s.fim = s.fim + cresceu - encolheu;
        }
    }
    texto
}

/// O que aparece quando a IA troca, e as palavras em que ela não mexe mais se a pessoa desfizer.
fn resume(trocas: &[Mudanca]) -> (String, BTreeSet<String>) {
    let ultimas = &trocas[trocas.len().saturating_sub(4)..];
    let mudou: Vec<String> = ultimas.iter().map(|t| format!("{} → {}", t.velho, t.novo)).collect();
    let velhas = trocas.iter().flat_map(|t| t.velho.to_lowercase().split(' ').map(str::to_owned).collect::<Vec<_>>());
    (format!("IA: {}", mudou.join(", ")), velhas.collect())
}

/// Teclas de acento, as letras que os recebem e no que viram.
const ACENTOS: [(&str, &str, &str); 6] = [
    ("´", "aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ"),
    ("'", "aeiouycAEIOUYC", "áéíóúýçÁÉÍÓÚÝÇ"), // o teclado americano internacional faz o ç assim; o ABNT, não
    ("`", "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
    ("^", "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
    ("~", "aonAON", "ãõñÃÕÑ"),
    ("¨\"", "aeiouyAEIOU", "äëïöüÿÄËÏÖÜ"),
];

/// A letra com o acento, como o Windows junta. `None`: não existe, e saem os dois, um depois do outro.
fn junta(acento: char, letra: char) -> Option<char> {
    let (_, de, para) = ACENTOS.iter().find(|(teclas, ..)| teclas.contains(acento))?;
    de.chars().zip(para.chars()).find_map(|(d, p)| (d == letra).then_some(p))
}

/// A letra sem o acento.
pub fn separa(junta: char) -> char {
    let letras = ACENTOS.iter().flat_map(|(_, de, para)| para.chars().zip(de.chars()));
    letras.into_iter().find_map(|(p, d)| (p == junta).then_some(d)).unwrap_or(junta)
}

#[cfg(test)]
#[path = "testes.rs"]
mod testes;
