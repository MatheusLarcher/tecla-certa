//! O que demora, fora do gancho: a conta do motor e a conversa com a IA.

use crate::conta::ContaClaude;
use crate::logica::{Leitura, Pedido, PedidoIa};
use crate::sistema;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;
use tecla_certa::ia::Revisao;
use tecla_certa::{Motor, Trecho};
use tecla_certa_ia::{Falha, Ia, Resposta};
use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Há recado para a linha principal.
pub const RECADO: u32 = WM_APP;
/// O espaço espera a conta da última letra no máximo isto. O Windows tira o gancho que demora 300 ms ou mais.
const ESPERA: Duration = Duration::from_millis(50);

pub enum Recado {
    Avaliou(String, Option<Trecho>),
    Leu(Pedido, Leitura),
    /// Onde está o cursor de texto, para o balão.
    Cursor(Option<RECT>),
    Respondeu(PedidoIa, usize, Revisao),
    /// `true`: só outra chave resolve, e até lá nada é enviado.
    Falha(Option<(bool, String)>),
    MudouArquivo,
}

#[derive(Clone)]
pub struct Correio(pub Sender<Recado>, pub isize);

impl Correio {
    pub fn manda(&self, recado: Recado) {
        let _ = self.0.send(recado); // o corretor está fechando
        let _ = unsafe { PostMessageW(Some(HWND(self.1 as _)), RECADO, WPARAM(0), LPARAM(0)) };
    }
}

pub enum Conta {
    Avalia(String),
    Ensina(String),
    Recarrega,
    Filtra(PedidoIa, Resposta),
}

type Pronta = Arc<(Mutex<Option<(String, Option<Trecho>)>>, Condvar)>;

pub struct Calculo {
    pub envia: Sender<Conta>,
    pronta: Pronta,
}

impl Calculo {
    pub fn abre(palavras: PathBuf, correio: Correio) -> Calculo {
        let (envia, recebe) = mpsc::channel();
        let pronta = Pronta::default();
        let nossa = pronta.clone();
        thread::spawn(move || {
            let mut motor = Motor::abrir(Some(&palavras));
            for conta in recebe {
                match conta {
                    Conta::Avalia(texto) => {
                        let trecho = motor.avaliar_texto(&texto);
                        *nossa.0.lock().unwrap() = Some((texto.clone(), trecho.clone()));
                        nossa.1.notify_one();
                        correio.manda(Recado::Avaliou(texto, trecho));
                    }
                    Conta::Ensina(palavra) => {
                        let _ = motor.ensinadas.ensinar(&palavra); // sem gravar, vale até fechar
                    }
                    Conta::Recarrega => motor.ensinadas.recarregar(),
                    Conta::Filtra(pedido, r) => {
                        let original: String = pedido.texto().chars().skip(r.inicio).collect();
                        let desfeitas: Vec<&str> = pedido.desfeitas.iter().map(String::as_str).collect();
                        let revisao = motor.filtrar(&original, &r.texto, &desfeitas);
                        correio.manda(Recado::Respondeu(pedido, r.inicio, revisao));
                    }
                }
            }
        });
        Calculo { envia, pronta }
    }

    /// A conta deste texto, que quase sempre já está pronta.
    pub fn espera(&self, texto: &str) -> Option<Option<Trecho>> {
        let falta = |pronta: &mut Option<(String, _)>| pronta.as_ref().is_none_or(|(t, _)| t != texto);
        let (pronta, demorou) = self.pronta.1.wait_timeout_while(self.pronta.0.lock().unwrap(), ESPERA, falta).unwrap();
        (!demorou.timed_out()).then(|| pronta.as_ref().and_then(|(_, trecho)| trecho.clone()))
    }
}

/// Quem responde aos pedidos.
enum Quem {
    Chave(Option<Ia>),
    Conta(ContaClaude),
}

/// `None` faz ler a chave de novo no próximo pedido.
pub fn abre_ia(conta: Sender<Conta>, correio: Correio) -> UnboundedSender<Option<PedidoIa>> {
    let (envia, mut recebe) = tokio::sync::mpsc::unbounded_channel::<Option<PedidoIa>>();
    thread::spawn(move || {
        let andamento = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio");
        andamento.block_on(async {
            let mut quem: Option<Quem> = None;
            while let Some(pedido) = recebe.recv().await {
                let Some(pedido) = pedido else {
                    quem = None;
                    continue;
                };
                if quem.is_none() {
                    quem = match quem_responde(&conta, &correio) {
                        Ok(quem) => Some(quem),
                        Err(falha) => {
                            correio.manda(Recado::Falha(Some(falha)));
                            continue;
                        }
                    };
                }
                let ia = match quem.as_mut().expect("acabou de abrir") {
                    Quem::Chave(ia) => ia.clone(),
                    Quem::Conta(claude) => {
                        if claude.pede(pedido).is_err() {
                            quem = None; // o próximo pedido abre outro
                        }
                        continue;
                    }
                };
                let (conta, correio) = (conta.clone(), correio.clone());
                tokio::spawn(async move {
                    let resposta = match ia {
                        Some(ia) => ia.corrige(&pedido.texto()).await,
                        None => Err(Falha::Chave),
                    };
                    match resposta {
                        Ok(r) => {
                            correio.manda(Recado::Falha(None));
                            let _ = conta.send(Conta::Filtra(pedido, r));
                        }
                        Err(falha) => {
                            let sem_volta = matches!(falha, Falha::Chave | Falha::SemWorkspace);
                            correio.manda(Recado::Falha(Some((sem_volta, falha.explica().into()))));
                        }
                    }
                });
            }
        });
    });
    envia
}

/// O erro diz se só mexendo na chave ou na conta resolve.
fn quem_responde(conta: &Sender<Conta>, correio: &Correio) -> Result<Quem, (bool, String)> {
    if !sistema::usa_conta() {
        let chave = sistema::le(sistema::CHAVE).ok_or((true, "Falta gravar a chave da IA.".to_owned()))?;
        return Ok(Quem::Chave(Ia::nova(&chave).ok()));
    }
    let token = sistema::le(sistema::CONTA).ok_or((true, "Falta entrar na conta Claude.".to_owned()))?;
    let claude = ContaClaude::abre(&token, conta.clone(), correio.clone());
    claude.map(Quem::Conta).map_err(|_| (false, "O auxiliar da IA não abriu.".to_owned()))
}
