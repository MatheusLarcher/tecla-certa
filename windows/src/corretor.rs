//! O corretor aberto: junta a lógica com o teclado, a leitura do campo, o balão, a IA e o ícone. Tudo o que mexe na
//! lógica roda na linha principal, a mesma do gancho: uma tecla da pessoa e uma troca nunca acontecem ao mesmo tempo.

use crate::bandeja::{self, Escolha, Menu};
use crate::calculo::{self, Calculo, Conta, Correio, RECADO, Recado};
use crate::leitor::{self, Pergunta};
use crate::logica::{Acao, Escolhas, Logica, Modo, PedidoIa, Tecla};
use crate::teclado::{self, ATALHOS, Atalho};
use crate::{balao, sistema};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use std::{fs, thread};
use tecla_certa::ajustes::{self, Ajustes, casa};
use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASSE: PCWSTR = w!("TeclaCertaCorretor");
/// Mensagens da janela para ela mesma: o gancho responde na hora e deixa para depois o que não é urgente.
const BALAO: u32 = WM_APP + 2;
const LIGA: u32 = WM_APP + 3;
const DIGITA: u32 = WM_APP + 4;
const RELOGIO: usize = 1;
const FIM_DO_TESTE: usize = 2;
const PROXIMA_TECLA: usize = 3;
/// ms entre as teclas, nos campos que perdem as que chegam juntas. A cada 10 ms eles já acompanham.
const RITMO: u32 = 15;

struct Estado {
    janela: HWND,
    logica: Logica,
    recebe: Receiver<Recado>,
    calculo: Calculo,
    leitor: Sender<Pergunta>,
    ia: UnboundedSender<Option<PedidoIa>>,
    /// Por que a IA parou, e se só outra chave resolve.
    falha: Option<(bool, String)>,
    parados: Vec<String>,
    /// O último programa usado. Clicar no ícone não muda o programa de que o menu fala.
    programa: Option<PathBuf>,
    foco: (isize, i32, i32),
    explorer_voltou: u32,
}

thread_local! {
    static ESTADO: RefCell<Option<Estado>> = const { RefCell::new(None) };
}

// ---- de fora: os comandos

pub fn aberto() -> Option<HWND> {
    unsafe { FindWindowW(CLASSE, None) }.ok()
}

pub fn fecha() {
    if let Some(janela) = aberto() {
        let _ = unsafe { PostMessageW(Some(janela), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// Por que a IA parou: o corretor deixa no título da janela dele, que ninguém vê.
pub fn falha() -> String {
    let mut titulo = [0u16; 512];
    let n = aberto().map_or(0, |janela| unsafe { GetWindowTextW(janela, &mut titulo) });
    String::from_utf16_lossy(&titulo[..n as usize])
}

// ---- a entrada

#[cfg(feature = "teste")]
static JANELA_DO_TESTE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[cfg(feature = "teste")]
pub fn roda_no_teste(titulo: &str, minutos: u32) -> Result<String, String> {
    JANELA_DO_TESTE.set(titulo.to_owned()).expect("uma vez só");
    abre(Some(minutos)).map_err(|erro| erro.to_string())
}

#[cfg(not(feature = "teste"))]
pub fn roda() -> Result<String, String> {
    abre(None).map_err(|erro| erro.to_string())
}

/// No teste, o corretor não vê tecla de outra janela.
fn pode_agir() -> bool {
    #[cfg(feature = "teste")]
    {
        let mut titulo = [0u16; 512];
        let n = unsafe { GetWindowTextW(GetForegroundWindow(), &mut titulo) } as usize;
        String::from_utf16_lossy(&titulo[..n]).contains(JANELA_DO_TESTE.get().expect("título"))
    }
    #[cfg(not(feature = "teste"))]
    true
}

fn abre(minutos: Option<u32>) -> windows::core::Result<String> {
    if aberto().is_some() {
        return Ok("O corretor já está aberto.".into());
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(recebe), lpszClassName: CLASSE, ..Default::default() });
        let janela =
            CreateWindowExW(Default::default(), CLASSE, None, WS_OVERLAPPED, 0, 0, 0, 0, None, None, None, None)?;
        balao::cria()?;
        let (envia, chega) = mpsc::channel();
        let correio = Correio(envia, janela.0 as isize);
        let calculo = Calculo::abre(ajustes::palavras(), correio.clone());
        let ia = calculo::abre_ia(calculo.envia.clone(), correio.clone());
        let escolhas = Escolhas { ligado: false, ia: false, modo: Modo::Sozinha, atalho_ia: String::new() };
        let estado = Estado {
            janela,
            logica: Logica::nova(escolhas, Instant::now()),
            recebe: chega,
            calculo,
            leitor: leitor::abre(correio.clone()),
            ia,
            falha: None,
            parados: Vec::new(),
            programa: None,
            foco: (0, 0, 0),
            explorer_voltou: RegisterWindowMessageW(w!("TaskbarCreated")),
        };
        ESTADO.set(Some(estado));
        vigia_arquivos(correio);
        le_ajustes();
        mudou_a_janela();
        teclado::ouve()?;
        for evento in [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_FOCUS] {
            SetWinEventHook(
                evento,
                evento,
                None,
                Some(mudou_o_foco),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
        }
        if let Some(minutos) = minutos {
            SetTimer(Some(janela), FIM_DO_TESTE, minutos * 60_000, None);
        }
        let mut mensagem = MSG::default();
        while GetMessageW(&mut mensagem, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&mensagem);
            DispatchMessageW(&mensagem);
        }
        bandeja::tira(janela);
    }
    Ok(String::new())
}

// ---- a lógica e o que ela pede

/// Passa algo à lógica, executa o que ela pedir e acerta o relógio. `None`: chamada de dentro de outra.
///
/// Nada aqui dentro pode esperar outro programa: nessa espera o Windows chama o gancho, e a tecla passaria sem a lógica ver.
fn com<T>(faz: impl FnOnce(&mut Estado) -> T) -> Option<T> {
    ESTADO.with(|e| {
        let mut e = e.try_borrow_mut().ok()?;
        let e = e.as_mut()?;
        e.logica.segurando = teclado::segurando();
        e.logica.corrige_sozinho = teclado::uma_por_vez();
        let resultado = faz(e);
        for acao in e.logica.acoes() {
            e.executa(acao);
        }
        e.relogio();
        Some(resultado)
    })
}

impl Estado {
    fn executa(&mut self, acao: Acao) {
        match acao {
            Acao::Avalia(texto) => drop(self.calculo.envia.send(Conta::Avalia(texto))),
            Acao::Ensina(palavra) => drop(self.calculo.envia.send(Conta::Ensina(palavra))),
            Acao::Le(pedido) => drop(self.leitor.send(Pergunta::Texto(pedido))),
            Acao::PedeIa(pedido) if self.falha.as_ref().is_none_or(|(sem_volta, _)| !sem_volta) => {
                drop(self.ia.send(Some(pedido)));
            }
            Acao::PedeIa(_) => {}
            Acao::Balao => self.lembra(BALAO, 0),
            Acao::Liga(ligado) => self.lembra(LIGA, ligado.into()),
            Acao::Digita { apaga, texto } => {
                teclado::digita(apaga, &texto);
                self.lembra(DIGITA, 0);
            }
            Acao::DevolveAtalho => {
                teclado::devolve_atalho();
                self.lembra(DIGITA, 0);
            }
        }
    }

    fn lembra(&self, mensagem: u32, valor: usize) {
        let _ = unsafe { PostMessageW(Some(self.janela), mensagem, WPARAM(valor), LPARAM(0)) };
    }

    fn relogio(&self) {
        unsafe {
            match self.logica.proximo() {
                Some(quando) => {
                    let falta = quando.saturating_duration_since(Instant::now()).as_millis() as u32;
                    SetTimer(Some(self.janela), RELOGIO, falta.max(USER_TIMER_MINIMUM), None);
                }
                None => drop(KillTimer(Some(self.janela), RELOGIO)),
            }
        }
    }

    /// O que o ícone mostra, e por quê.
    fn situacao(&self) -> (&'static str, &str) {
        let escolhas = self.logica.escolhas();
        match &self.falha {
            _ if !escolhas.ligado => ("||", "Em pausa"),
            _ if !escolhas.ia => ("TC", "Corrigindo sem internet"),
            Some((_, falha)) => ("IA!", falha.split(". ").next().unwrap_or(falha)), // o que fazer está nas configurações
            None => ("IA", "Corrigindo com a IA"),
        }
    }

    fn parado(&self, programa: &std::path::Path) -> bool {
        let id = sistema::id(programa);
        self.parados.iter().any(|p| casa(p, &id))
    }
}

/// Fora de `com`, porque o ícone espera o Explorer.
fn icone() {
    let Some((janela, simbolo, situacao, falha)) = com(|e| {
        let (simbolo, situacao) = e.situacao();
        let falha = e.falha.as_ref().map(|(_, falha)| falha.clone()).unwrap_or_default();
        (e.janela, simbolo, situacao.to_owned(), falha)
    }) else {
        return;
    };
    bandeja::mostra(janela, simbolo, &situacao);
    let _ = unsafe { SetWindowTextW(janela, &HSTRING::from(falha)) };
}

/// Uma tecla desceu ou subiu, e ainda não passou.
pub fn entre_teclas() {
    if pode_agir() {
        com(|e| e.logica.entre_teclas(Instant::now()));
    }
}

/// `true`: a tecla não deve chegar ao programa.
pub fn tecla(tecla: Tecla) -> bool {
    if !pode_agir() {
        return false;
    }
    com(|e| {
        let agora = Instant::now();
        if tecla == Tecla::Letra(' ')
            && let Some(texto) = e.logica.falta_avaliar()
            && let Some(trecho) = e.calculo.espera(&texto)
        {
            e.logica.avaliou(&texto, trecho, agora);
        }
        e.logica.tecla(tecla, agora)
    })
    .unwrap_or(false)
}

pub fn clique() {
    com(|e| e.logica.saiu_do_lugar());
}

pub fn rolou() {
    com(|e| e.logica.tira_o_balao());
}

pub fn clicou_no_balao(i: usize) {
    com(|e| e.logica.clicou_no_balao(i, Instant::now()));
}

unsafe extern "system" fn mudou_o_foco(
    _: HWINEVENTHOOK,
    evento: u32,
    janela: HWND,
    objeto: i32,
    filho: i32,
    _: u32,
    _: u32,
) {
    if evento == EVENT_SYSTEM_FOREGROUND {
        teclado::desiste();
        mudou_a_janela();
        return;
    }
    let foco = (janela.0 as isize, objeto, filho);
    com(|e| {
        if e.foco != foco {
            e.foco = foco;
            e.logica.saiu_do_lugar();
        }
    });
}

fn mudou_a_janela() {
    let programa = sistema::programa_da_janela(unsafe { GetForegroundWindow() });
    com(|e| {
        // Sem saber o programa, não mexe.
        e.logica.janela(programa.as_ref().is_some_and(|p| !e.parado(p)));
        if let Some(programa) = programa.filter(|p| sistema::id(p) != "explorer") {
            e.programa = Some(programa);
        }
    });
}

// ---- os ajustes

fn le_ajustes() {
    let ajustes = Ajustes::do_usuario();
    let a = ajustes.le();
    let texto = |nome: &str| a[nome].as_str().unwrap_or_default();
    ATALHOS.set([Atalho::le(texto("atalho")), Atalho::le(texto("ia_atalho"))]);
    let modo = match texto("ia_modo") {
        "sugere" => Modo::Sugere,
        "atalho" => Modo::Atalho,
        _ => Modo::Sozinha,
    };
    let (ligado, ia) = (a["ligado"] == true, a["ia"] == true);
    let escolhas = Escolhas { ligado, ia, modo, atalho_ia: texto("ia_atalho").to_owned() };
    com(|e| {
        e.parados = ajustes.parados();
        e.logica.mudaram(escolhas);
        // Mesmo com os ajustes iguais, a chave pode ser outra.
        e.falha = None;
        let _ = e.ia.send(None);
        let _ = e.calculo.envia.send(Conta::Recarrega);
    });
    icone();
    mudou_a_janela();
}

/// A janela de configurações é outro programa: ela grava, e o corretor lê de novo.
fn vigia_arquivos(correio: Correio) {
    let Some(pasta) = Ajustes::do_usuario().0.parent().map(ToOwned::to_owned) else { return };
    let _ = fs::create_dir_all(&pasta);
    thread::spawn(move || unsafe {
        let o_que = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let Ok(aviso) = FindFirstChangeNotificationW(&HSTRING::from(pasta.as_path()), false, o_que) else { return };
        while WaitForSingleObject(aviso, INFINITE) == WAIT_OBJECT_0 {
            thread::sleep(Duration::from_millis(50)); // gravar são três mudanças seguidas
            let _ = FindNextChangeNotification(aviso);
            correio.manda(Recado::MudouArquivo);
        }
    });
}

fn grava(nome: &'static str, valor: serde_json::Value) {
    let _ = Ajustes::do_usuario().grava([(nome, valor)]); // se não gravou, o menu volta a mostrar como estava
    le_ajustes();
}

// ---- as mensagens da janela

fn atende(recado: Recado) {
    let agora = Instant::now();
    match recado {
        Recado::Avaliou(texto, trecho) => drop(com(|e| e.logica.avaliou(&texto, trecho, agora))),
        Recado::Leu(pedido, leitura) => {
            com(|e| e.logica.leu(pedido, leitura, agora));
        }
        Recado::Respondeu(pedido, inicio, revisao) => drop(com(|e| e.logica.respondeu(pedido, inicio, revisao, agora))),
        Recado::Cursor(cursor) => {
            let Some(conteudo) = com(|e| e.logica.balao.clone()) else { return };
            if !conteudo.vazio() {
                balao::mostra(&conteudo, cursor);
            }
        }
        Recado::Falha(falha) => {
            if com(|e| std::mem::replace(&mut e.falha, falha.clone()) != falha) == Some(true) {
                icone();
            }
        }
        Recado::MudouArquivo => le_ajustes(),
    }
}

fn abre_menu(janela: HWND) {
    let Some(menu) = com(|e| Menu {
        situacao: e.situacao().1.to_owned(),
        ligado: e.logica.escolhas().ligado,
        programa: e.programa.as_ref().map(|p| (sistema::nome(p), !e.parado(p))),
    }) else {
        return;
    };
    let ligado = menu.ligado;
    match bandeja::abre_menu(janela, menu) {
        Some(Escolha::Ligado) => grava("ligado", (!ligado).into()),
        Some(Escolha::Programa) => {
            let Some(Some(id)) = com(|e| e.programa.as_ref().map(|p| sistema::id(p))) else { return };
            let mut lista = Ajustes::do_usuario().parados();
            let antes = lista.len();
            lista.retain(|p| !casa(p, &id));
            if lista.len() == antes {
                lista.push(id);
            }
            grava("desligado_em", lista.into());
        }
        Some(Escolha::Configuracoes) => drop(sistema::abre_configuracoes()),
        None => {}
    }
}

unsafe extern "system" fn recebe(janela: HWND, mensagem: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match mensagem {
        RECADO => {
            while let Some(recado) = com(|e| e.recebe.try_recv().ok()).flatten() {
                atende(recado);
            }
        }
        BALAO if teclado::digitando() => {} // o cursor ainda anda; quando parar, vem outro
        BALAO => {
            let vazio = com(|e| e.logica.balao.vazio());
            if vazio == Some(true) {
                balao::esconde();
            } else {
                com(|e| e.leitor.send(Pergunta::Cursor));
            }
        }
        LIGA => {
            grava("ligado", (w.0 != 0).into());
            com(|e| e.logica.avisa_que_ligou(Instant::now()));
        }
        DIGITA if teclado::uma_por_vez() => unsafe {
            SetTimer(Some(janela), PROXIMA_TECLA, RITMO, None);
        },
        DIGITA => teclado::esvazia(),
        WM_TIMER if w.0 == PROXIMA_TECLA => {
            if teclado::digita_uma() {
                unsafe { SetTimer(Some(janela), PROXIMA_TECLA, RITMO, None) }; // conta de novo: uma volta atrasada juntaria duas
            } else {
                let _ = unsafe { KillTimer(Some(janela), PROXIMA_TECLA) };
                com(|e| e.lembra(BALAO, 0));
            }
        }
        WM_TIMER if w.0 == RELOGIO => {
            com(|e| e.logica.relogio(Instant::now()));
        }
        WM_TIMER if w.0 == FIM_DO_TESTE => unsafe { PostQuitMessage(0) },
        bandeja::MEXERAM if matches!(l.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) => abre_menu(janela),
        WM_SETTINGCHANGE => icone(), // o tema da barra pode ter mudado
        WM_CLOSE | WM_ENDSESSION => unsafe { PostQuitMessage(0) },
        _ if com(|e| e.explorer_voltou) == Some(mensagem) => icone(),
        _ => return unsafe { DefWindowProcW(janela, mensagem, w, l) },
    }
    LRESULT(0)
}
