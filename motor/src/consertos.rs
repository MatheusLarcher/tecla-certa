use crate::ensinadas::grava;
use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

/// Vezes que a pessoa precisa apagar a mesma troca para ela sair do aprendizado.
const RECUSAS: u8 = 2;

struct Conserto {
    certa: String,
    /// Vezes que a pessoa apagou o que entrou. Com `RECUSAS` a troca não vale mais, e fica só para a IA não a ensinar de novo.
    recusas: u8,
}

/// O que a pessoa ou a IA puseram no lugar do que estava errado: "larhcer" e "Larcher", "as menina" e "as meninas".
pub struct Consertos {
    trocas: BTreeMap<String, Conserto>,
    arquivo: Option<PathBuf>,
}

impl Consertos {
    /// Um por linha em `arquivo`: errada, certa e, se houver, as recusas, com uma tabulação no meio.
    pub fn abrir(arquivo: Option<PathBuf>) -> Consertos {
        let mut consertos = Consertos { trocas: BTreeMap::new(), arquivo };
        consertos.recarregar();
        consertos
    }

    /// `errada` em minúsculas.
    pub fn certa(&self, errada: &str) -> Option<&str> {
        self.trocas.get(errada).filter(|c| c.recusas < RECUSAS).map(|c| c.certa.as_str())
    }

    /// Os que valem.
    pub fn lista(&self) -> impl Iterator<Item = (&str, &str)> {
        self.trocas.keys().filter_map(|errada| Some((errada.as_str(), self.certa(errada)?)))
    }

    pub fn recusado(&self, errada: &str, certa: &str) -> bool {
        self.trocas.get(errada).is_some_and(|c| c.recusas >= RECUSAS && c.certa.to_lowercase() == certa.to_lowercase())
    }

    /// Sem o arquivo, a lista fica vazia: é a cópia de segurança de antes de ele existir.
    pub fn recarregar(&mut self) {
        if let Some(arquivo) = &self.arquivo {
            let texto = std::fs::read_to_string(arquivo).unwrap_or_default();
            let linha = |l: &str| {
                let mut partes = l.split('\t');
                let (errada, certa) = (partes.next()?.to_owned(), partes.next()?.to_owned());
                let recusas = partes.next().and_then(|r| r.parse().ok()).unwrap_or(0);
                Some((errada, Conserto { certa, recusas }))
            };
            self.trocas = texto.lines().filter_map(linha).collect();
        }
    }

    pub fn lembrar(&mut self, errada: String, certa: String) -> io::Result<()> {
        self.trocas.remove(&certa.to_lowercase()); // ela acabou de querer esta
        self.trocas.insert(errada, Conserto { certa, recusas: 0 });
        self.gravar()
    }

    /// Conta mais uma recusa; `de_vez`, todas. Devolve se a troca deixou de valer.
    pub fn recusar(&mut self, errada: &str, de_vez: bool) -> io::Result<bool> {
        let Some(conserto) = self.trocas.get_mut(errada) else { return Ok(false) };
        conserto.recusas = if de_vez { RECUSAS } else { RECUSAS.min(conserto.recusas + 1) };
        let saiu = conserto.recusas == RECUSAS;
        self.gravar().map(|()| saiu)
    }

    /// Não deixa nem a recusa.
    pub fn esquecer(&mut self, errada: &str) -> io::Result<()> {
        if self.trocas.remove(errada).is_some() { self.gravar() } else { Ok(()) }
    }

    fn gravar(&self) -> io::Result<()> {
        grava(
            self.arquivo.as_deref(),
            self.trocas.iter().map(|(errada, c)| format!("{errada}\t{}\t{}", c.certa, c.recusas)),
        )
    }
}
