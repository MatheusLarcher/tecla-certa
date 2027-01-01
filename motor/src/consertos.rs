use crate::ensinadas::grava;
use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

/// O que a pessoa apagou e o que escreveu no lugar: "larhcer" e "Larcher". A troca vale sempre, até ela excluir.
pub struct Consertos {
    trocas: BTreeMap<String, String>,
    arquivo: Option<PathBuf>,
}

impl Consertos {
    /// Um por linha em `arquivo`, com uma tabulação no meio.
    pub fn abrir(arquivo: Option<PathBuf>) -> Consertos {
        let mut consertos = Consertos { trocas: BTreeMap::new(), arquivo };
        consertos.recarregar();
        consertos
    }

    /// `errada` em minúsculas.
    pub fn certa(&self, errada: &str) -> Option<&str> {
        self.trocas.get(errada).map(String::as_str)
    }

    pub fn lista(&self) -> impl Iterator<Item = (&str, &str)> {
        self.trocas.iter().map(|(errada, certa)| (errada.as_str(), certa.as_str()))
    }

    /// Sem o arquivo, a lista fica vazia: é a cópia de segurança de antes de ele existir.
    pub fn recarregar(&mut self) {
        if let Some(arquivo) = &self.arquivo {
            let texto = std::fs::read_to_string(arquivo).unwrap_or_default();
            self.trocas = texto.lines().filter_map(|l| l.split_once('\t')).map(|(e, c)| (e.into(), c.into())).collect();
        }
    }

    pub fn lembrar(&mut self, errada: String, certa: String) -> io::Result<()> {
        self.trocas.remove(&certa.to_lowercase()); // ela acabou de querer esta
        self.trocas.insert(errada, certa);
        self.gravar()
    }

    pub fn esquecer(&mut self, errada: &str) -> io::Result<()> {
        if self.trocas.remove(errada).is_some() { self.gravar() } else { Ok(()) }
    }

    fn gravar(&self) -> io::Result<()> {
        grava(self.arquivo.as_deref(), self.lista().map(|(errada, certa)| format!("{errada}\t{certa}")))
    }
}
