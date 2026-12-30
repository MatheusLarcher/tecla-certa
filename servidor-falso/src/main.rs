//! `servidor-falso [porta] [atraso em ms]`

use std::net::TcpListener;
use std::time::Duration;
use std::{env, io};

fn main() -> io::Result<()> {
    let numero = |i: usize, padrao: u64| env::args().nth(i).and_then(|n| n.parse().ok()).unwrap_or(padrao);
    let escuta = TcpListener::bind(("127.0.0.1", numero(1, 8765) as u16))?;
    println!("http://{}", escuta.local_addr()?);
    servidor_falso::atende(escuta, Duration::from_millis(numero(2, 1000)));
    Ok(())
}
