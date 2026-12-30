//! Registro, cofre de senhas, programas instalados e os comandos que a janela de configurações chama.

use crate::corretor;
use serde_json::{Value, json};
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, io, ptr, slice};
use tecla_certa::ajustes::Ajustes;
use tecla_certa_ia::Ia;
use windows::ApplicationModel::{Package, StartupTask, StartupTaskState};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Security::Credentials::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR, h, w};

type Resultado = Result<String, String>;

const ABRE_JUNTO: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NOME: PCWSTR = w!("Tecla Certa");
pub const CHAVE: PCWSTR = w!("Tecla Certa: chave da IA (Anthropic)");
pub const CONTA: PCWSTR = w!("Tecla Certa: token do Claude Code (1 ano)");

// ---- o registro

fn numero(pasta: PCWSTR, nome: PCWSTR) -> Option<u32> {
    let (mut valor, mut tamanho) = (0u32, 4u32);
    let onde = Some((&raw mut valor).cast::<c_void>());
    let achou =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, pasta, nome, RRF_RT_REG_DWORD, None, onde, Some(&mut tamanho)) };
    achou.is_ok().then_some(valor)
}

/// `qual`: `AppsUseLightTheme` para janelas, `SystemUsesLightTheme` para a barra de tarefas.
pub fn escuro(qual: PCWSTR) -> bool {
    numero(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), qual) == Some(0)
}

/// O "tamanho do texto" das configurações do Windows: 1 é o normal.
pub fn escala_da_letra() -> f32 {
    numero(w!(r"Software\Microsoft\Accessibility"), w!("TextScaleFactor")).unwrap_or(100) as f32 / 100.0
}

// ---- os programas

pub fn programa_da_janela(janela: HWND) -> Option<PathBuf> {
    let mut processo = 0;
    let mut nome = [0u16; 1024];
    let mut tamanho = nome.len() as u32;
    unsafe {
        GetWindowThreadProcessId(janela, Some(&mut processo));
        let aberto = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, processo).ok()?;
        let achou = QueryFullProcessImageNameW(aberto, PROCESS_NAME_WIN32, PWSTR(nome.as_mut_ptr()), &mut tamanho);
        let _ = CloseHandle(aberto);
        achou.ok()?;
    }
    Some(String::from_utf16_lossy(&nome[..tamanho as usize]).into())
}

/// Como o programa aparece na lista de desligados.
pub fn id(programa: &Path) -> String {
    programa.file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// O nome que o próprio programa se dá, o mesmo do Gerenciador de Tarefas.
pub fn nome(programa: &Path) -> String {
    descricao(&HSTRING::from(programa))
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| programa.file_stem().unwrap_or_default().to_string_lossy().into_owned())
}

fn descricao(arquivo: &HSTRING) -> Option<String> {
    unsafe {
        let tamanho = GetFileVersionInfoSizeW(arquivo, None);
        let mut dados = vec![0u8; tamanho as usize];
        GetFileVersionInfoW(arquivo, None, tamanho, dados.as_mut_ptr().cast()).ok()?;
        let le = |campo: &str| {
            let (mut onde, mut letras) = (ptr::null_mut(), 0);
            let achou = VerQueryValueW(dados.as_ptr().cast(), &HSTRING::from(campo), &mut onde, &mut letras).as_bool();
            (achou && !onde.is_null()).then_some((onde, letras as usize))
        };
        let idioma = slice::from_raw_parts(le(r"\VarFileInfo\Translation")?.0.cast::<u16>(), 2);
        let (texto, letras) = le(&format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", idioma[0], idioma[1]))?;
        let texto = slice::from_raw_parts(texto.cast::<u16>(), letras);
        Some(String::from_utf16_lossy(texto).trim_end_matches('\0').to_owned())
    }
}

/// Os do menu Iniciar.
fn programas() -> Vec<Value> {
    let mut achados = Vec::new();
    let mut le = || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let atalho: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let arquivo: IPersistFile = atalho.cast()?;
        let mut pastas: Vec<PathBuf> = ["ProgramData", "APPDATA"]
            .into_iter()
            .filter_map(|v| Some(PathBuf::from(env::var_os(v)?).join(r"Microsoft\Windows\Start Menu\Programs")))
            .collect();
        while let Some(pasta) = pastas.pop() {
            for caminho in fs::read_dir(pasta).into_iter().flatten().flatten().map(|a| a.path()) {
                if caminho.is_dir() {
                    pastas.push(caminho);
                    continue;
                }
                let mut alvo = [0u16; 1024];
                let e_atalho = caminho.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
                if !e_atalho
                    || arquivo.Load(&HSTRING::from(caminho.as_path()), STGM_READ).is_err()
                    || atalho.GetPath(&mut alvo, ptr::null_mut(), 0).is_err()
                {
                    continue;
                }
                let fim = alvo.iter().position(|c| *c == 0).unwrap_or(0);
                let alvo = PathBuf::from(String::from_utf16_lossy(&alvo[..fim]));
                let id = id(&alvo);
                let e_programa = alvo.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
                if e_programa && !id.starts_with("unins") && !id.starts_with("tecla-certa") {
                    let nome = caminho.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    achados.push(json!({ "nome": nome, "ids": [id] }));
                }
            }
        }
        windows::core::Result::Ok(())
    };
    let _ = le(); // sem a lista, a janela ainda abre
    achados.sort_by_key(|p| p["ids"][0].to_string());
    achados.dedup_by_key(|p| p["ids"][0].to_string());
    achados
}

// ---- a chave ou o token da conta, no Gerenciador de Credenciais

pub fn le(qual: PCWSTR) -> Option<String> {
    let mut achada = ptr::null_mut();
    unsafe {
        CredReadW(qual, CRED_TYPE_GENERIC, None, &mut achada).ok()?;
        let c = &*achada;
        let chave = slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
        CredFree(achada.cast());
        String::from_utf8(chave).ok()
    }
}

pub fn grava_chave() -> Resultado {
    let mut linha = String::new();
    io::stdin().read_line(&mut linha).map_err(|erro| erro.to_string())?;
    let chave = linha.trim();
    if chave.is_empty() || !chave.chars().all(|c| c.is_ascii_graphic()) {
        return Err("Isto não parece uma chave da Anthropic. Copie a chave inteira e cole de novo.".into());
    }
    grava(CHAVE, chave)?;
    anota("ia_chave", true)?;
    Ok("Chave gravada.".into())
}

fn grava(qual: PCWSTR, segredo: &str) -> Result<(), String> {
    let mut dados = segredo.as_bytes().to_vec();
    let credencial = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(qual.0.cast_mut()),
        UserName: PWSTR(NOME.0.cast_mut()),
        CredentialBlob: dados.as_mut_ptr(),
        CredentialBlobSize: dados.len() as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&credencial, 0) }.map_err(|erro| format!("O cofre do Windows não gravou: {erro}"))
}

fn apaga(qual: PCWSTR) -> Result<(), String> {
    if le(qual).is_none() {
        return Ok(());
    }
    unsafe { CredDeleteW(qual, CRED_TYPE_GENERIC, None) }
        .map_err(|erro| format!("O cofre do Windows não apagou: {erro}"))
}

pub fn apaga_chave() -> Resultado {
    apaga(CHAVE)?;
    anota("ia_chave", false)?;
    Ok("Chave apagada.".into())
}

/// O corretor vigia os ajustes: é assim que ele fica sabendo da chave ou da conta nova.
fn anota(qual: &'static str, tem: bool) -> Result<(), String> {
    Ajustes::do_usuario().grava([(qual, tem.into())]).map_err(|erro| format!("Não deu para gravar os ajustes: {erro}"))
}

pub fn testa_chave() -> Resultado {
    let chave = le(CHAVE).ok_or("Nenhuma chave gravada.")?;
    let espera = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|erro| erro.to_string())?;
    let pergunta = async { Ia::nova(&chave)?.corrige("eu quero sabe mais não deu").await };
    espera.block_on(pergunta).map_err(|falha| falha.explica())?;
    anota("ia_chave", true)?; // se a IA tinha parado, volta
    Ok("A chave funciona.".into())
}

// ---- a conta Claude

/// Só existe no pacote pessoal.
pub fn auxiliar_da_conta() -> PathBuf {
    env::current_exe().unwrap_or_default().with_file_name("tecla-certa-claude.exe")
}

pub fn usa_conta() -> bool {
    Ajustes::do_usuario().le()["ia_conta"] == true && auxiliar_da_conta().exists()
}

/// O token vem do auxiliar por um cano e vai direto para o cofre: não aparece na tela nem em arquivo.
pub fn entra_na_conta() -> Resultado {
    let nao_abriu = |erro| format!("O auxiliar da conta não abriu: {erro}");
    let mut auxiliar =
        Command::new(auxiliar_da_conta()).arg("entrar").stdout(Stdio::piped()).spawn().map_err(nao_abriu)?;
    for linha in BufReader::new(auxiliar.stdout.take().expect("saída")).lines().map_while(Result::ok) {
        let r: Value = serde_json::from_str(&linha).unwrap_or_default();
        if let Some(erro) = r["erro"].as_str() {
            return Err(erro.into());
        }
        let Some(token) = r["token"].as_str() else {
            println!("{linha}"); // o endereço e os avisos, para a janela
            continue;
        };
        grava(CONTA, token)?;
        anota("ia_conta", true)?;
        return Ok("Conta Claude conectada.".into());
    }
    Err("O login não terminou. Tente de novo.".into())
}

pub fn testa_conta() -> Resultado {
    let token = le(CONTA).ok_or("Falta entrar na conta Claude.")?;
    let pergunta = || -> io::Result<Value> {
        let mut auxiliar = Command::new(auxiliar_da_conta()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let pedido = json!({ "id": 1, "frase": "eu quero sabe mais não deu" });
        writeln!(auxiliar.stdin.take().expect("entrada"), "{token}\n{pedido}")?;
        Ok(serde_json::from_slice(&auxiliar.wait_with_output()?.stdout)?)
    };
    let r = pergunta().map_err(|erro| format!("O auxiliar da conta não respondeu: {erro}"))?;
    if let Some(motivo) = r["motivo"].as_str() {
        return Err(motivo.into());
    }
    anota("ia_conta", true)?; // se a IA tinha parado, volta
    Ok("A conta funciona.".into())
}

pub fn sai_da_conta() -> Resultado {
    apaga(CONTA)?;
    anota("ia_conta", false)?;
    Ok("Conta Claude tirada deste computador.".into())
}

// ---- ligar e desligar

pub fn abre_configuracoes() -> Resultado {
    let programa = env::current_exe().map(|p| p.with_file_name("tecla-certa-configuracoes.exe"));
    let abriu = programa.and_then(|p| Command::new(p).spawn());
    abriu.map(|_| String::new()).map_err(|erro| format!("A janela de configurações não abriu: {erro}"))
}

/// Veio da Microsoft Store? Lá o Windows ignora a chave do registro: quem abre o corretor é uma tarefa do pacote.
pub fn da_loja() -> bool {
    Package::Current().is_ok()
}

/// O nome é o do manifesto, em `pacote/AppxManifest.xml`.
fn tarefa() -> windows::core::Result<StartupTask> {
    StartupTask::GetAsync(h!("TeclaCerta"))?.join()
}

fn ligada(estado: StartupTaskState) -> bool {
    matches!(estado, StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy)
}

fn abre_junto() -> bool {
    if da_loja() {
        return tarefa().and_then(|t| t.State()).is_ok_and(ligada);
    }
    unsafe { RegGetValueW(HKEY_CURRENT_USER, ABRE_JUNTO, NOME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

pub fn liga() -> Resultado {
    let programa = env::current_exe().map_err(|erro| erro.to_string())?;
    let nao_deixou = |erro| format!("O Windows não deixou o corretor abrir junto com ele: {erro}");
    if da_loja() {
        if !ligada(tarefa().and_then(|t| t.RequestEnableAsync()?.join()).map_err(nao_deixou)?) {
            return Err("O início do Tecla Certa está desligado no Windows. Ligue em Configurações > Aplicativos > Inicialização e tente de novo.".into());
        }
    } else {
        let comando: Vec<u16> = format!("\"{}\" corrigir\0", programa.display()).encode_utf16().collect();
        let (dados, tamanho) = (Some(comando.as_ptr().cast()), 2 * comando.len() as u32);
        let gravou = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, ABRE_JUNTO, NOME, REG_SZ.0, dados, tamanho) };
        gravou.ok().map_err(nao_deixou)?;
    }
    Ajustes::do_usuario().grava([("ligado", true.into())]).map_err(|erro| erro.to_string())?;
    if corretor::aberto().is_none() {
        Command::new(programa).arg("corrigir").spawn().map_err(|erro| format!("O corretor não abriu: {erro}"))?;
    }
    Ok("Tecla Certa ligado.".into())
}

pub fn desliga() -> Resultado {
    if abre_junto() {
        let tirou = if da_loja() {
            tarefa().and_then(|t| t.Disable())
        } else {
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, ABRE_JUNTO, NOME) }.ok()
        };
        tirou.map_err(|erro| format!("O Windows não tirou o corretor do início: {erro}"))?;
    }
    corretor::fecha();
    Ok("Tecla Certa desligado.".into())
}

pub fn resumo() -> String {
    // 10,5 pontos são os 14 pixels do texto comum do Windows.
    let letra = 10.5 * escala_da_letra();
    let auxiliar = auxiliar_da_conta();
    let tem_claude = || Command::new(&auxiliar).arg("estado").status().is_ok_and(|s| s.success());
    json!({
        "ativo": abre_junto(), "falha": corretor::falha(), "letra": letra, "programas": programas(),
        "tem_claude": auxiliar.exists().then(tem_claude),
    })
    .to_string()
}
