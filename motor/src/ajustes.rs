//! Ajustes da pessoa, `ajustes.json`, por cima dos de fábrica. Quem muda grava o arquivo; o corretor vigia.

use serde_json::{Map, Value};
use std::path::PathBuf;
use std::{env, fs, io};

pub struct Ajustes(pub PathBuf);

impl Ajustes {
    /// Os deste usuário, no lugar de cada sistema.
    pub fn do_usuario() -> Ajustes {
        Ajustes(pasta("XDG_CONFIG_HOME", ".config").join("ajustes.json"))
    }

    fn da_pessoa(&self) -> Map<String, Value> {
        fs::read_to_string(&self.0).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn le(&self) -> Map<String, Value> {
        let mut todos: Map<String, Value> =
            serde_json::from_str(include_str!("../dados/padrao.json")).expect("padrao.json");
        todos.extend(self.da_pessoa());
        todos
    }

    pub fn grava(&self, mudou: impl IntoIterator<Item = (&'static str, Value)>) -> io::Result<()> {
        let mut da_pessoa = self.da_pessoa();
        da_pessoa.extend(mudou.into_iter().map(|(nome, valor)| (nome.to_owned(), valor)));
        if let Some(pasta) = self.0.parent() {
            fs::create_dir_all(pasta)?;
        }
        let novo = self.0.with_extension("novo");
        fs::write(&novo, serde_json::to_string_pretty(&da_pessoa)?)?;
        fs::rename(novo, &self.0)
    }

    /// Nomes, com `*`, dos programas em que o corretor fica parado.
    pub fn parados(&self) -> Vec<String> {
        let lista = self.le()["desligado_em"].as_array().cloned().unwrap_or_default();
        lista.iter().filter_map(|p| p.as_str().map(str::to_lowercase)).collect()
    }
}

/// Onde ficam as palavras ensinadas deste usuário.
pub fn palavras() -> PathBuf {
    pasta("XDG_DATA_HOME", ".local/share").join("palavras.txt")
}

#[cfg(not(windows))]
fn pasta(variavel: &str, padrao: &str) -> PathBuf {
    let da_pessoa = env::var_os(variavel).map(PathBuf::from).filter(|p| p.is_absolute());
    da_pessoa.unwrap_or_else(|| env::home_dir().unwrap_or_default().join(padrao)).join("tecla-certa")
}

#[cfg(windows)]
fn pasta(_variavel: &str, _padrao: &str) -> PathBuf {
    env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("Tecla Certa")
}

/// Só o `*` vale, como na lista de fábrica.
pub fn casa(padrao: &str, nome: &str) -> bool {
    match padrao.split_once('*') {
        None => padrao == nome,
        Some((antes, depois)) => nome
            .strip_prefix(antes)
            .is_some_and(|sobra| depois.is_empty() || sobra.char_indices().any(|(i, _)| casa(depois, &sobra[i..]))),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn asterisco_na_lista_de_programas() {
        assert!(casa("kitty", "kitty") && !casa("kitty", "kitty2"));
        assert!(casa("code-*", "code-insiders") && casa("code-*", "code-") && !casa("code-*", "code"));
        assert!(casa("*wezterm*", "org.wezfurlong.wezterm") && casa("*wezterm*", "wezterm-gui"));
        assert!(!casa("*wezterm*", "kitty") && !casa("a*b", "abc"));
    }

    #[test]
    fn ajustes_da_pessoa_por_cima_dos_de_fabrica() {
        let pasta = env::temp_dir().join(format!("tecla-certa-ajustes-{}", std::process::id()));
        let ajustes = Ajustes(pasta.join("ajustes.json"));
        assert_eq!(ajustes.le()["ia"], false);
        assert!(ajustes.parados().contains(&"kitty".to_owned()));
        ajustes.grava([("ia", true.into())]).unwrap();
        ajustes.grava([("atalho", "Pause".into())]).unwrap();
        assert_eq!(ajustes.da_pessoa().len(), 2);
        assert_eq!((&ajustes.le()["ia"], &ajustes.le()["atalho"]), (&true.into(), &"Pause".into()));
        assert_eq!(ajustes.le()["ia_atalho"], "F9");
        fs::remove_dir_all(pasta).unwrap();
    }
}
