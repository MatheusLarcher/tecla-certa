use std::collections::BTreeSet;
use std::fmt::Display;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// As palavras que a pessoa ensinou: é tudo o que o corretor grava do que ela digitou.
pub struct Ensinadas {
    palavras: BTreeSet<String>,
    arquivo: Option<PathBuf>,
}

impl Ensinadas {
    /// Uma por linha em `arquivo`. Sem ele, elas valem só até fechar.
    pub fn abrir(arquivo: Option<&Path>) -> Ensinadas {
        let mut ensinadas = Ensinadas { palavras: BTreeSet::new(), arquivo: arquivo.map(Path::to_owned) };
        ensinadas.recarregar();
        ensinadas
    }

    pub fn contem(&self, palavra: &str) -> bool {
        self.palavras.contains(palavra)
    }

    /// Lê de novo as palavras ensinadas: a janela de configurações é outro programa e também muda a lista.
    pub fn recarregar(&mut self) {
        if let Some(texto) = self.arquivo.as_ref().and_then(|a| fs::read_to_string(a).ok()) {
            self.palavras = texto.lines().map(str::to_owned).filter(|p| !p.is_empty()).collect();
        }
    }

    pub fn lista(&self) -> impl Iterator<Item = &str> {
        self.palavras.iter().map(String::as_str)
    }

    pub fn ensinar(&mut self, palavra: &str) -> io::Result<()> {
        self.recarregar();
        let palavra = palavra.trim().to_lowercase();
        if palavra.is_empty() || palavra.contains(char::is_whitespace) || !self.palavras.insert(palavra) {
            return Ok(());
        }
        self.gravar()
    }

    pub fn esquecer(&mut self, palavra: &str) -> io::Result<()> {
        self.recarregar();
        if self.palavras.remove(&palavra.to_lowercase()) { self.gravar() } else { Ok(()) }
    }

    fn gravar(&self) -> io::Result<()> {
        grava(self.arquivo.as_deref(), self.palavras.iter())
    }
}

/// Uma linha para cada, só para a própria pessoa ler. Sem arquivo não faz nada.
pub(crate) fn grava(arquivo: Option<&Path>, linhas: impl Iterator<Item = impl Display>) -> io::Result<()> {
    let Some(arquivo) = arquivo else { return Ok(()) };
    if let Some(pasta) = arquivo.parent() {
        fs::create_dir_all(pasta)?;
    }
    let novo = arquivo.with_extension("novo");
    let mut opcoes = fs::OpenOptions::new();
    opcoes.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opcoes, 0o600);
    let mut saida = opcoes.open(&novo)?;
    for linha in linhas {
        writeln!(saida, "{linha}")?;
    }
    saida.sync_all()?;
    fs::rename(novo, arquivo)
}
