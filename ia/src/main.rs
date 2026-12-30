//! Auxiliar do corretor no Linux, aberto só com a IA ligada. Lê a chave na primeira linha da entrada, para ela não
//! aparecer na lista de processos, e depois um pedido por linha: {"id", "frase"}. Responde {"id", "inicio", "resposta"}
//! ou {"id", "erro", "motivo"}. Fecha quando a entrada acaba.

use serde_json::{Value, json};
use std::io::{self, Write};
use std::thread;
use tecla_certa_ia::{Falha, Ia};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

fn main() -> io::Result<()> {
    let mut chave = String::new();
    io::stdin().read_line(&mut chave)?;
    let ia = Ia::nova(&chave);
    let (envia, mut pedidos) = mpsc::unbounded_channel();
    thread::spawn(move || io::stdin().lines().map_while(Result::ok).try_for_each(|linha| envia.send(linha)));

    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
        let mut em_curso = JoinSet::new();
        while let Some(linha) = pedidos.recv().await {
            let ia = ia.clone();
            em_curso.spawn(async move { responde(ia, &linha).await });
            while em_curso.try_join_next().is_some() {}
        }
        while em_curso.join_next().await.is_some() {}
    });
    Ok(())
}

async fn responde(ia: Result<Ia, Falha>, linha: &str) {
    let pedido: Value = serde_json::from_str(linha).unwrap_or_default();
    let resposta = match ia {
        Ok(ia) => ia.corrige(pedido["frase"].as_str().unwrap_or_default()).await,
        Err(falha) => Err(falha),
    };
    let linha = match resposta {
        Ok(r) => json!({ "id": pedido["id"], "inicio": r.inicio, "resposta": r.texto }),
        Err(falha) => json!({ "id": pedido["id"], "erro": falha.nome(), "motivo": falha.explica() }),
    };
    let _ = writeln!(io::stdout(), "{linha}"); // quem pediu já fechou
}
