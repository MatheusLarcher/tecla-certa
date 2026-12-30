//! Tecla Certa, corretor de português do Brasil, no Windows.
//!
//!   tecla-certa                  abre as configurações
//!   tecla-certa corrigir         o corretor, que fica na bandeja
//!   tecla-certa ligar            abre o corretor agora e junto com o Windows
//!   tecla-certa desligar         fecha e não abre mais
//!   tecla-certa chave gravar     lê a chave da IA na entrada, nunca na linha de comando
//!   tecla-certa chave apagar | testar
//!   tecla-certa conta entrar | testar | sair    a conta Claude no lugar da chave, só no pacote pessoal
//!   tecla-certa resumo           o que a janela de configurações precisa saber, em JSON
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod balao;
#[cfg(windows)]
mod bandeja;
#[cfg(windows)]
mod calculo;
#[cfg(windows)]
mod conta;
#[cfg(windows)]
mod corretor;
#[cfg(windows)]
mod leitor;
#[cfg(any(windows, test))]
mod logica;
#[cfg(windows)]
mod sistema;
#[cfg(windows)]
mod teclado;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let resultado = match argumentos.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        // Na Microsoft Store, quem chama sem dizer nada é o início do Windows: o menu Iniciar já abre a outra janela.
        #[cfg(not(feature = "teste"))]
        [] if sistema::da_loja() => corretor::roda(),
        [] => sistema::abre_configuracoes(),
        #[cfg(not(feature = "teste"))]
        ["corrigir"] => corretor::roda(),
        #[cfg(feature = "teste")]
        ["corrigir", janela, minutos] => corretor::roda_no_teste(janela, minutos.parse().expect("minutos")),
        ["ligar"] => sistema::liga(),
        ["desligar"] => sistema::desliga(),
        ["chave", "gravar"] => sistema::grava_chave(),
        ["chave", "apagar"] => sistema::apaga_chave(),
        ["chave", "testar"] => sistema::testa_chave(),
        ["conta", "entrar"] => sistema::entra_na_conta(),
        ["conta", "testar"] => sistema::testa_conta(),
        ["conta", "sair"] => sistema::sai_da_conta(),
        ["resumo"] => Ok(sistema::resumo()),
        _ => Err("Comando que o tecla-certa não conhece.".into()),
    };
    match resultado {
        Ok(texto) => {
            println!("{texto}");
            std::process::ExitCode::SUCCESS
        }
        Err(erro) => {
            eprintln!("{erro}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Este programa é do Windows. No Linux, o corretor está na pasta linux/.");
}
