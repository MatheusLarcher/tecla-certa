//! O que depende do sistema a janela pede ao comando `tecla-certa`, que fica na mesma pasta.

use serde_json::Value;
use std::env;
use std::io::{self, Write};
use std::process::{Command, Stdio};

#[derive(Clone, Default)]
pub struct Programa {
    pub nome: String,
    /// Como o sistema chama o programa, em minúsculas.
    pub ids: Vec<String>,
}

pub struct Resumo {
    pub ativo: bool,
    /// Por que a IA parou; vazio se está tudo bem.
    pub falha: String,
    /// Tamanho da letra do sistema, em pixels.
    pub letra: f32,
    pub programas: Vec<Programa>,
}

pub const COMO_ATIVA: &str = if cfg!(windows) {
    "Ativar faz o corretor abrir junto com o Windows. Vale só para o seu usuário, e dá para voltar atrás quando quiser."
} else {
    "O Tecla Certa trabalha pelo IBus, o método de entrada do Linux. Ativar vale só para o seu usuário, e dá para voltar atrás quando quiser."
};

/// A chave vai pela entrada: na linha de comando qualquer programa a leria.
fn tecla_certa(argumentos: &[&str], entrada: &str) -> Result<String, String> {
    let roda = || -> io::Result<_> {
        let comando = env::current_exe()?.with_file_name("tecla-certa");
        let mut filho = Command::new(comando)
            .args(argumentos)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        // Quem não lê a entrada pode fechar antes; o que vale é a saída.
        let _ = filho.stdin.take().expect("entrada").write_all(entrada.as_bytes());
        filho.wait_with_output()
    };
    let saida = roda().map_err(|erro| format!("O comando tecla-certa não abriu: {erro}"))?;
    let texto = |t: &[u8]| String::from_utf8_lossy(t).trim().to_owned();
    if saida.status.success() { Ok(texto(&saida.stdout)) } else { Err(texto(&saida.stderr)) }
}

pub fn resumo() -> Resumo {
    let r: Value = serde_json::from_str(&tecla_certa(&["resumo"], "").unwrap_or_default()).unwrap_or_default();
    let programas = r["programas"].as_array().into_iter().flatten().map(|p| Programa {
        nome: p["nome"].as_str().unwrap_or_default().to_owned(),
        ids: p["ids"].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(str::to_owned)).collect(),
    });
    Resumo {
        ativo: r["ativo"] == true,
        falha: r["falha"].as_str().unwrap_or_default().to_owned(),
        letra: r["letra"].as_f64().unwrap_or(10.0) as f32 * 96.0 / 72.0,
        programas: programas.collect(),
    }
}

pub fn ativa(ativa: bool) -> Result<String, String> {
    tecla_certa(&[if ativa { "ligar" } else { "desligar" }], "")
}

pub fn grava_chave(chave: &str) -> Result<String, String> {
    tecla_certa(&["chave", "gravar"], &format!("{chave}\n"))
}

pub fn testa_chave() -> Result<String, String> {
    tecla_certa(&["chave", "testar"], "")
}

pub fn apaga_chave() -> Result<String, String> {
    tecla_certa(&["chave", "apagar"], "")
}

pub fn abre(endereco: &str) -> io::Result<()> {
    Command::new(if cfg!(windows) { "explorer" } else { "xdg-open" }).arg(endereco).spawn().map(drop)
}
