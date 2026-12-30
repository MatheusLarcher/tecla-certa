//! Janela de configurações, a mesma no Linux e no Windows. Cada mudança vale na hora: ela grava `ajustes.json`, que o
//! corretor vigia. O que depende do sistema fica em `sistema`.
#![windows_subsystem = "windows"]

mod sistema;

use serde_json::Value;
use sistema::Programa;
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::io::Write;
use std::path::Path;
use std::process::ChildStdin;
use std::rc::Rc;
use std::time::{Duration, SystemTime};
use std::{fs, thread};
use tecla_certa::Ensinadas;
use tecla_certa::ajustes::{self, Ajustes, casa};

slint::include_modules!();

const AJUDA: &str = "https://platform.claude.com/docs/en/get-api-key";
const CLAUDE_CODE: &str = "https://code.claude.com/docs/pt/setup";
// As duas listas não se cruzam: o mesmo atalho não serve para as duas coisas.
const ATALHOS: &[&str] = &["Shift+F9", "Shift+F8", "Shift+F7", "Pause"];
const ATALHOS_DA_IA: &[&str] = &["F9", "F8", "F7", "Ctrl+F9", "Ctrl+F8", "Ctrl+F7"];
/// Na ordem em que a janela mostra.
const MODOS: &[&str] = &["sozinha", "sugere", "atalho"];

type Resultado = Result<String, String>;

fn parado(padroes: &[String], programa: &Programa) -> bool {
    padroes.iter().any(|p| programa.ids.iter().any(|id| casa(p, id)))
}

fn lista<'a>(itens: impl IntoIterator<Item = &'a str>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from_iter(itens.into_iter().map(SharedString::from)))
}

/// Mostra a escolha gravada, mesmo que alguém tenha posto no arquivo uma que a lista não tem.
fn escolha(opcoes: &[&'static str], atual: &str) -> (ModelRc<SharedString>, i32) {
    let onde = opcoes.iter().position(|o| *o == atual);
    let todas = opcoes.iter().copied().chain(onde.is_none().then_some(atual));
    (lista(todas), onde.unwrap_or(opcoes.len()) as i32)
}

fn conta(janela: &Janela, resultado: Resultado) {
    janela.set_recado_ruim(resultado.is_err());
    janela.set_recado(resultado.unwrap_or_else(|erro| erro).into());
}

/// Faz o que demora sem travar a janela.
fn no_fundo(janela: &Janela, aviso: &str, faz: impl FnOnce() -> Resultado + Send + 'static) {
    janela.set_trabalhando(true);
    conta(janela, Ok(aviso.into()));
    let janela = janela.as_weak();
    thread::spawn(move || {
        let resultado = faz();
        let _ = janela.upgrade_in_event_loop(move |janela| {
            janela.set_trabalhando(false);
            conta(&janela, resultado);
            janela.invoke_atualiza();
        });
    });
}

fn mudou_em(arquivos: [&Path; 2]) -> [Option<SystemTime>; 2] {
    arquivos.map(|a| fs::metadata(a).and_then(|m| m.modified()).ok())
}

fn main() -> Result<(), slint::PlatformError> {
    let janela = Janela::new()?;
    let resumo = sistema::resumo();
    janela.set_letra(resumo.letra);
    janela.set_ativo(resumo.ativo);
    janela.set_falha(resumo.falha.as_str().into());
    janela.set_como_ativa(sistema::COMO_ATIVA.into());
    janela.set_conta_existe(resumo.tem_claude.is_some());
    janela.set_falta_claude(resumo.tem_claude == Some(false));
    let conta_existe = resumo.tem_claude.is_some();

    let ajustes = Rc::new(Ajustes::do_usuario());
    let mut programas = resumo.programas;
    programas.sort_by_key(|p| p.nome.to_lowercase());
    let programas = Rc::new(programas);
    let separados = {
        let (ajustes, programas) = (ajustes.clone(), programas.clone());
        move || {
            let padroes = ajustes.parados();
            let (parados, livres): (Vec<_>, Vec<_>) = programas.iter().cloned().partition(|p| parado(&padroes, p));
            (padroes, parados, livres)
        }
    };

    janela.on_atualiza({
        let (janela, ajustes, separados) = (janela.as_weak(), ajustes.clone(), separados.clone());
        move || {
            let janela = janela.unwrap();
            let atuais = ajustes.le();
            let texto = |nome: &str| atuais[nome].as_str().unwrap_or_default().to_owned();
            janela.set_ligado(atuais["ligado"] == true);
            janela.set_ia(atuais["ia"] == true);
            janela.set_chave_gravada(atuais["ia_chave"] == true);
            janela.set_conta_ligada(conta_existe && atuais["ia_conta"] == true);
            janela.set_ia_modo(MODOS.iter().position(|m| *m == texto("ia_modo")).unwrap_or(0) as i32);
            let (opcoes, qual) = escolha(ATALHOS, &texto("atalho"));
            janela.set_atalhos(opcoes);
            janela.set_atalho(qual);
            let (opcoes, qual) = escolha(ATALHOS_DA_IA, &texto("ia_atalho"));
            janela.set_atalhos_da_ia(opcoes);
            janela.set_ia_atalho(qual);
            let (_, parados, livres) = separados();
            janela.set_parados(lista(parados.iter().map(|p| p.nome.as_str())));
            janela.set_programas(lista(livres.iter().map(|p| p.nome.as_str())));
            janela.set_palavras(lista(Ensinadas::abrir(Some(&ajustes::palavras())).lista()));
        }
    });
    janela.invoke_atualiza();

    let grava = {
        let (janela, ajustes) = (janela.as_weak(), ajustes.clone());
        move |mudou: Vec<(&'static str, Value)>| {
            let janela = janela.unwrap();
            let resultado = ajustes.grava(mudou).map(|_| String::new());
            conta(&janela, resultado.map_err(|erro| format!("Não deu para gravar os ajustes: {erro}")));
            janela.invoke_atualiza();
        }
    };
    janela.on_mudou({
        let (janela, ajustes, grava) = (janela.as_weak(), ajustes.clone(), grava.clone());
        move || {
            let janela = janela.unwrap();
            let atuais = ajustes.le();
            let escolhido = |opcoes: &[&'static str], qual: i32, nome: &str| {
                opcoes.get(qual as usize).map_or(atuais[nome].clone(), |o| (*o).into())
            };
            grava(vec![
                ("ligado", janela.get_ligado().into()),
                ("atalho", escolhido(ATALHOS, janela.get_atalho(), "atalho")),
                ("ia", janela.get_ia().into()),
                ("ia_modo", escolhido(MODOS, janela.get_ia_modo(), "ia_modo")),
                ("ia_atalho", escolhido(ATALHOS_DA_IA, janela.get_ia_atalho(), "ia_atalho")),
            ]);
        }
    });
    janela.on_aceita_ia({
        let (janela, grava) = (janela.as_weak(), grava.clone());
        move || {
            grava(vec![("ia", true.into())]);
            let janela = janela.unwrap();
            if !janela.get_chave_gravada() && !janela.get_conta_ligada() {
                let falta = if conta_existe { "entrar na conta ou gravar uma chave" } else { "gravar a chave" };
                conta(&janela, Ok(format!("IA ligada. Falta {falta} para ela começar.")));
            }
        }
    });

    let nova = janela.as_weak();
    janela.on_ativa(move |ativa| {
        let janela = nova.unwrap();
        let volta = janela.as_weak();
        no_fundo(&janela, if ativa { "Ativando…" } else { "Desativando…" }, move || {
            let resultado = sistema::ativa(ativa);
            let deu_certo = resultado.is_ok();
            let _ = volta.upgrade_in_event_loop(move |janela| janela.set_ativo(ativa == deu_certo));
            resultado
        });
    });
    let nova = janela.as_weak();
    janela.on_grava_chave(move || {
        let janela = nova.unwrap();
        let chave = janela.get_chave().to_string();
        janela.set_chave(SharedString::new());
        no_fundo(&janela, "Gravando e testando a chave…", move || {
            sistema::grava_chave(&chave)?;
            sistema::testa_chave()
        });
    });
    let nova = janela.as_weak();
    janela.on_testa_chave(move || no_fundo(&nova.unwrap(), "Testando a chave…", sistema::testa_chave));
    let nova = janela.as_weak();
    janela.on_apaga_chave(move || no_fundo(&nova.unwrap(), "Apagando a chave…", sistema::apaga_chave));

    // Existe enquanto a pessoa está no navegador. Fechar cancela o login, e fechar a janela também.
    let login: Rc<RefCell<Option<ChildStdin>>> = Rc::default();
    janela.on_entra_na_conta({
        let (janela, login) = (janela.as_weak(), login.clone());
        move || {
            let janela = janela.unwrap();
            conta(&janela, Ok(String::new()));
            let mut comando = match sistema::abre_login() {
                Ok(comando) => comando,
                Err(erro) => return conta(&janela, Err(erro)),
            };
            *login.borrow_mut() = comando.stdin.take();
            janela.set_endereco(SharedString::new());
            janela.set_entrando(true);
            let volta = janela.as_weak();
            thread::spawn(move || {
                let resultado = sistema::acompanha_login(comando, |r| {
                    let _ = volta.upgrade_in_event_loop(move |janela| match r["aviso"].as_str() {
                        Some(aviso) => conta(&janela, Err(aviso.into())),
                        None => janela.set_endereco(r["endereco"].as_str().unwrap_or_default().into()),
                    });
                });
                let _ = volta.upgrade_in_event_loop(move |janela| {
                    janela.set_entrando(false);
                    conta(&janela, resultado);
                    janela.invoke_atualiza();
                });
            });
        }
    });
    janela.on_envia_codigo({
        let (janela, login) = (janela.as_weak(), login.clone());
        move || {
            let janela = janela.unwrap();
            let codigo = janela.get_codigo();
            janela.set_codigo(SharedString::new());
            if let Some(login) = login.borrow_mut().as_mut() {
                conta(&janela, Ok("Conferindo o código…".into()));
                let _ = writeln!(login, "{codigo}"); // o login acabou agora mesmo: quem conta é ele
            }
        }
    });
    janela.on_cancela_login(move || drop(login.borrow_mut().take()));
    let nova = janela.as_weak();
    janela.on_testa_conta(move || no_fundo(&nova.unwrap(), "Testando a conta…", sistema::testa_conta));
    let nova = janela.as_weak();
    janela.on_sai_da_conta(move || no_fundo(&nova.unwrap(), "Saindo da conta…", sistema::sai_da_conta));

    let abre = |janela: slint::Weak<Janela>, endereco: &str| {
        if sistema::abre(endereco).is_err() {
            conta(&janela.unwrap(), Err(format!("Não deu para abrir o navegador. O endereço é {endereco}")));
        }
    };
    let nova = janela.as_weak();
    janela.on_abre_ajuda(move || abre(nova.clone(), AJUDA));
    let nova = janela.as_weak();
    janela.on_baixa_claude(move || abre(nova.clone(), CLAUDE_CODE));
    let nova = janela.as_weak();
    janela.on_abre_login(move || abre(nova.clone(), &nova.unwrap().get_endereco()));

    janela.on_para_programa({
        let (separados, grava) = (separados.clone(), grava.clone());
        move |i| {
            let (mut padroes, _, livres) = separados();
            if let Some(programa) = livres.get(i as usize) {
                padroes.extend(programa.ids.iter().cloned());
                grava(vec![("desligado_em", padroes.into())]);
            }
        }
    });
    janela.on_volta_programa(move |i| {
        let (mut padroes, parados, _) = separados();
        if let Some(programa) = parados.get(i as usize) {
            padroes.retain(|p| !programa.ids.iter().any(|id| casa(p, id)));
            grava(vec![("desligado_em", padroes.into())]);
        }
    });
    let nova = janela.as_weak();
    janela.on_esquece_palavra(move |i| {
        let janela = nova.unwrap();
        let mut ensinadas = Ensinadas::abrir(Some(&ajustes::palavras()));
        let Some(palavra) = ensinadas.lista().nth(i as usize).map(str::to_owned) else { return };
        let resultado = ensinadas.esquecer(&palavra).map(|_| String::new());
        conta(&janela, resultado.map_err(|erro| format!("Não deu para apagar a palavra: {erro}")));
        janela.invoke_atualiza();
    });

    // O atalho e o menu do ícone também mudam os ajustes, e o Backspace ensina palavra.
    let vigia = Timer::default();
    let (nova, palavras) = (janela.as_weak(), ajustes::palavras());
    let mut antes = mudou_em([&ajustes.0, &palavras]);
    vigia.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let agora = mudou_em([&ajustes.0, &palavras]);
        if agora != antes {
            antes = agora;
            nova.unwrap().invoke_atualiza();
        }
    });
    slint::set_xdg_app_id("com.larchertech.teclacerta")?;
    janela.run()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn atalho_fora_da_lista_aparece() {
        assert_eq!(escolha(ATALHOS, "Shift+F8").1, 1);
        assert_eq!(escolha(ATALHOS, "Super+F1").1, ATALHOS.len() as i32);
        assert!(ATALHOS.iter().all(|a| !ATALHOS_DA_IA.contains(a)));
    }
}
