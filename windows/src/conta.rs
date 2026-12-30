//! A conta Claude no lugar da chave: um auxiliar, que só existe no pacote pessoal, conversa com o Claude Code.

use crate::calculo::{Conta, Correio, Recado};
use crate::logica::PedidoIa;
use crate::sistema;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Write};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use tecla_certa_ia::Resposta;

pub struct ContaClaude {
    entrada: ChildStdin,
    numero: u64,
    esperando: Arc<Mutex<BTreeMap<u64, PedidoIa>>>,
}

impl ContaClaude {
    pub fn abre(token: &str, conta: Sender<Conta>, correio: Correio) -> io::Result<ContaClaude> {
        let mut auxiliar =
            Command::new(sistema::auxiliar_da_conta()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let mut entrada = auxiliar.stdin.take().expect("entrada");
        writeln!(entrada, "{token}")?;
        let saida = BufReader::new(auxiliar.stdout.take().expect("saída"));
        let esperando: Arc<Mutex<BTreeMap<u64, PedidoIa>>> = Arc::default();
        let nossos = esperando.clone();
        thread::spawn(move || {
            for linha in saida.lines().map_while(Result::ok) {
                let r: Value = serde_json::from_str(&linha).unwrap_or_default();
                let numero = r["id"].as_u64().unwrap_or_default();
                let pedido = {
                    let mut nossos = nossos.lock().unwrap();
                    let depois = nossos.split_off(&(numero + 1));
                    // Os mais velhos o auxiliar pulou: a frase já tinha mudado.
                    std::mem::replace(&mut *nossos, depois).remove(&numero)
                };
                let Some(pedido) = pedido else { continue };
                if let Some(motivo) = r["motivo"].as_str() {
                    correio.manda(Recado::Falha(Some((r["erro"] == "chave", motivo.into()))));
                    continue;
                }
                correio.manda(Recado::Falha(None));
                let inicio = r["inicio"].as_u64().unwrap_or_default() as usize;
                let texto = r["resposta"].as_str().unwrap_or_default().to_owned();
                let _ = conta.send(Conta::Filtra(pedido, Resposta { inicio, texto, uso: (0, 0) }));
            }
            if !nossos.lock().unwrap().is_empty() {
                correio.manda(Recado::Falha(Some((false, "O auxiliar da IA fechou sozinho.".into()))));
            }
            let _ = auxiliar.wait();
        });
        Ok(ContaClaude { entrada, numero: 0, esperando })
    }

    /// Erro: o auxiliar fechou, e é preciso abrir outro.
    pub fn pede(&mut self, pedido: PedidoIa) -> io::Result<()> {
        self.numero += 1;
        let linha = json!({ "id": self.numero, "frase": pedido.texto() });
        self.esperando.lock().unwrap().insert(self.numero, pedido);
        writeln!(self.entrada, "{linha}")
    }
}

impl Drop for ContaClaude {
    /// Os ajustes mudaram: o que ainda estiver a caminho não vale mais.
    fn drop(&mut self) {
        self.esperando.lock().unwrap().clear();
    }
}
