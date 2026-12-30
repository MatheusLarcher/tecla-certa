//! A chamada inteira contra o servidor falso, sem internet.

use std::net::TcpListener;
use std::time::{Duration, Instant};
use std::{env, thread};
use tecla_certa_ia::{Falha, Ia, Resposta};

fn corrige(chave: &str, frase: &str) -> Result<Resposta, Falha> {
    let tokio = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    tokio.block_on(async { Ia::nova(chave)?.corrige(frase).await })
}

#[test]
fn responde_ou_diz_o_que_houve() {
    let escuta = TcpListener::bind("127.0.0.1:0").unwrap();
    // SAFETY: é o único teste deste programa e nenhuma outra linha de execução começou.
    unsafe { env::set_var("TECLA_CERTA_ENDERECO", format!("http://{}", escuta.local_addr().unwrap())) };
    thread::spawn(|| servidor_falso::atende(escuta, Duration::from_millis(50)));

    let r = corrige("chave", "vou fica aqui até tarde").unwrap();
    assert_eq!((r.inicio, r.texto.as_str()), (0, "vou ficar aqui até tarde"));
    for (chave, falha) in [
        ("vencida", Falha::Chave),
        ("organizacao", Falha::SemWorkspace),
        ("sem-credito", Falha::SemCredito),
        ("limite", Falha::Limite),
        ("recusa", Falha::Recusa),
        ("chave\u{7}quebrada", Falha::Chave),
    ] {
        assert_eq!(corrige(chave, "vou fica aqui"), Err(falha), "{chave}");
    }
    let comeco = Instant::now();
    assert_eq!(corrige("demora", "vou fica aqui"), Err(Falha::Demora));
    assert!(comeco.elapsed() < Duration::from_secs(5));
}

#[test]
fn sem_rede() {
    // Uma porta fechada: quem a tinha já saiu.
    let endereco = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let r = std::process::Command::new(env!("CARGO_BIN_EXE_tecla-certa-ia"))
        .env("TECLA_CERTA_ENDERECO", format!("http://{endereco}"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut p| {
            use std::io::Write;
            p.stdin.take().unwrap().write_all("chave\n{\"id\": 7, \"frase\": \"oi\"}\n".as_bytes())?;
            p.wait_with_output()
        });
    let linha: serde_json::Value = serde_json::from_slice(&r.unwrap().stdout).unwrap();
    assert_eq!((linha["id"].as_i64(), linha["erro"].as_str()), (Some(7), Some("rede")));
}
