//! Chamada da IA, direto deste computador para a Anthropic, com a chave da pessoa. Nada daqui vai para arquivo ou log.

use anthropic::types::messages::{
    EffortLevel, MessageCreateParams, MessageParam, OutputConfig, StopReason, ThinkingConfigDisabled,
};
use anthropic::{CallError, Client};
use std::time::Duration;
use tecla_certa::ia::{self, INSTRUCAO, MODELO, TOKENS_NA_RESPOSTA};

/// Depois disso a frase já andou e a resposta não serve mais.
const ESPERA: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Falha {
    Chave,
    /// A chave vale para a organização inteira: a API exige uma criada dentro de um workspace.
    SemWorkspace,
    SemCredito,
    Limite,
    Demora,
    SemRede,
    /// O modelo recusou ou foi cortado no meio.
    Recusa,
    Servico,
}

impl Falha {
    /// Para os programas.
    pub fn nome(self) -> &'static str {
        match self {
            Falha::Chave => "chave",
            Falha::SemWorkspace => "workspace",
            Falha::SemCredito => "credito",
            Falha::Limite => "limite",
            Falha::Demora => "demora",
            Falha::SemRede => "rede",
            Falha::Recusa => "recusa",
            Falha::Servico => "servico",
        }
    }

    /// Para a pessoa: o que houve e o que fazer.
    pub fn explica(self) -> &'static str {
        match self {
            Falha::Chave => {
                "A Anthropic não aceitou a chave: ela está errada, venceu ou foi apagada. Crie outra e grave no lugar dela."
            }
            Falha::SemWorkspace => {
                "Esta chave vale para a organização inteira, e a IA precisa de uma chave de workspace. Crie outra e escolha um workspace no campo “Scope”."
            }
            Falha::SemCredito => {
                "A conta da Anthropic está sem crédito. Ponha crédito em platform.claude.com e tente de novo."
            }
            Falha::Limite => "A conta da Anthropic chegou ao limite de uso. Espere um pouco e tente de novo.",
            Falha::Demora => "A Anthropic demorou mais de 4 segundos para responder. Tente de novo.",
            Falha::SemRede => "Não deu para falar com a Anthropic. Confira a internet e tente de novo.",
            Falha::Recusa => "A IA não corrigiu esta frase. O texto ficou como estava.",
            Falha::Servico => "O serviço da Anthropic está com problema. Tente de novo mais tarde.",
        }
    }
}

impl From<CallError> for Falha {
    fn from(erro: CallError) -> Falha {
        match erro {
            CallError::Api(e) => match e.status().as_u16() {
                400 => Falha::SemWorkspace,
                401 | 403 => Falha::Chave,
                402 => Falha::SemCredito,
                429 => Falha::Limite,
                _ => Falha::Servico,
            },
            CallError::Timeout(_) => Falha::Demora,
            CallError::Connection(_) => Falha::SemRede,
            _ => Falha::Servico,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resposta {
    /// Letras do começo da frase que não foram enviadas.
    pub inicio: usize,
    /// Ainda precisa passar por `Motor::filtrar`.
    pub texto: String,
    /// Tokens enviados e recebidos.
    pub uso: (i64, i64),
}

#[derive(Clone)]
pub struct Ia(Client);

impl Ia {
    /// Guarde e reaproveite: a conexão fica aberta entre uma frase e outra.
    pub fn nova(chave: &str) -> Result<Ia, Falha> {
        let cliente = Client::builder().api_key(chave.trim()).max_retries(0).timeout(ESPERA);
        #[cfg(feature = "teste")]
        let cliente = match std::env::var("TECLA_CERTA_ENDERECO") {
            Ok(endereco) => cliente.base_url(endereco),
            Err(_) => cliente,
        };
        cliente.build().map(Ia).map_err(|_| Falha::Chave)
    }

    /// Esconde os dados pessoais e envia as últimas palavras da frase.
    pub async fn corrige(&self, frase: &str) -> Result<Resposta, Falha> {
        let envio = ia::envio(frase);
        let pedido = MessageCreateParams::new(MODELO, [MessageParam::user(envio.texto)], TOKENS_NA_RESPOSTA.into())
            .system(INSTRUCAO)
            .thinking(ThinkingConfigDisabled::new())
            .output_config(OutputConfig::new().effort(EffortLevel::Low));
        let resposta = self.0.messages().create(pedido).await?;
        if resposta.stop_reason != Some(StopReason::EndTurn) {
            return Err(Falha::Recusa);
        }
        let uso = (resposta.usage.input_tokens, resposta.usage.output_tokens);
        Ok(Resposta { inicio: envio.inicio, texto: resposta.text().to_string(), uso })
    }
}
