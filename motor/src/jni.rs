//! Ponte com o teclado Android: `com.larchertech.teclacerta.Motor`. Um motor só, para o teclado e as configurações.

use crate::{Avaliacao, Motor, ia, json as respostas};
use jni::errors::{Result, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::jboolean;
use jni::{Env, EnvUnowned, jni_mangle};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{OnceLock, RwLock};

static MOTOR: OnceLock<RwLock<Motor>> = OnceLock::new();
const OFENSIVAS: &str = include_str!("../dados/ofensivas.txt");

/// Um erro aqui vira exceção em Kotlin, nunca derruba o teclado sem dizer por quê.
fn responde<'a, T: Default>(mut env: EnvUnowned<'a>, faz: impl FnOnce(&mut Env<'a>) -> Result<T>) -> T {
    env.with_env(faz).resolve::<ThrowRuntimeExAndDefault>()
}

fn motor() -> &'static RwLock<Motor> {
    MOTOR.get().expect("o motor ainda não foi aberto")
}

fn le<T>(faz: impl FnOnce(&Motor) -> T) -> T {
    faz(&motor().read().expect("motor inteiro"))
}

/// `dicionario` é o `palavras.fst` e `pares`, o `pares.fst`; `arquivo` guarda as palavras ensinadas. Da segunda vez em diante não faz nada.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn abre<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    dicionario: JByteArray<'a>,
    pares: JByteArray<'a>,
    arquivo: JString<'a>,
) {
    responde(env, |env| {
        let (dicionario, pares) = (env.convert_byte_array(&dicionario)?, env.convert_byte_array(&pares)?);
        let arquivo = arquivo.try_to_string(env)?;
        MOTOR.get_or_init(|| {
            RwLock::new(Motor::com_dicionario(dicionario.leak(), pares.leak(), Some(Path::new(&arquivo))))
        });
        Ok(())
    })
}

/// Tira os palavrões do que o corretor propõe, para quem deixa ligado o "bloquear palavras ofensivas" do teclado.
fn limpa(avaliacao: &mut Avaliacao) {
    let limpa = |s: &String| !OFENSIVAS.lines().any(|o| o == s.to_lowercase());
    avaliacao.sugestoes.retain(limpa);
    avaliacao.troca = avaliacao.troca.take().filter(limpa);
}

/// A palavra que termina o texto, a pontuação colada nela e o que o motor achou: {"palavra", "depois", "existe", "troca",
/// "sugestoes", "incompleta"}. Vazio: o texto não termina em palavra.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn avalia<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    antes: JString<'a>,
    sem_ofensivas: jboolean,
) -> JString<'a> {
    responde(env, |env| {
        let antes = antes.try_to_string(env)?;
        let resposta = le(|m| m.avaliar_texto(&antes)).map(|mut trecho| {
            if sem_ofensivas {
                limpa(&mut trecho.avaliacao);
            }
            let letras = |de, quantas| antes.chars().skip(de).take(quantas).collect::<String>();
            let mut resposta = respostas::avaliacao(&trecho.avaliacao);
            resposta["palavra"] = letras(trecho.inicio, trecho.fim - trecho.inicio).into();
            resposta["depois"] = letras(trecho.fim, usize::MAX).into();
            resposta.to_string()
        });
        JString::from_str(env, resposta.unwrap_or_default())
    })
}

/// Se gravou.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn ensina<'a>(env: EnvUnowned<'a>, _: JClass<'a>, palavra: JString<'a>) -> jboolean {
    responde(env, |env| {
        let palavra = palavra.try_to_string(env)?;
        Ok(motor().write().expect("motor inteiro").ensinadas.ensinar(&palavra).is_ok())
    })
}

/// A pessoa apagou logo depois da troca. Se isso ensinou a palavra.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn desfeita<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    digitada: JString<'a>,
    trocada: JString<'a>,
) -> jboolean {
    responde(env, |env| {
        let (digitada, trocada) = (digitada.try_to_string(env)?, trocada.try_to_string(env)?);
        Ok(motor().write().expect("motor inteiro").desfeita(&digitada, &trocada))
    })
}

/// Se gravou.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn esqueceSemAcento<'a>(env: EnvUnowned<'a>, _: JClass<'a>) -> jboolean {
    responde(env, |_| Ok(motor().write().expect("motor inteiro").esquece_sem_acento().is_ok()))
}

/// Se gravou.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn esquece<'a>(env: EnvUnowned<'a>, _: JClass<'a>, palavra: JString<'a>) -> jboolean {
    responde(env, |env| {
        let palavra = palavra.try_to_string(env)?;
        Ok(motor().write().expect("motor inteiro").ensinadas.esquecer(&palavra).is_ok())
    })
}

/// A pessoa apagou `apagada` e fechou a palavra que termina `texto`. Se isso ensinou a troca.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn aprende<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    apagada: JString<'a>,
    texto: JString<'a>,
) -> jboolean {
    responde(env, |env| {
        let (apagada, texto) = (apagada.try_to_string(env)?, texto.try_to_string(env)?);
        Ok(motor().write().expect("motor inteiro").aprende(&apagada, &texto))
    })
}

/// Se era uma troca aprendida.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn esqueceConserto<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    errada: JString<'a>,
    certa: JString<'a>,
) -> jboolean {
    responde(env, |env| {
        let (errada, certa) = (errada.try_to_string(env)?, certa.try_to_string(env)?);
        Ok(motor().write().expect("motor inteiro").esquece_conserto(&errada, &certa))
    })
}

/// Lista de pares: [errada, certa].
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn consertos<'a>(env: EnvUnowned<'a>, _: JClass<'a>) -> JString<'a> {
    responde(env, |env| {
        let lista: Value = le(|m| m.consertos.lista().map(|(errada, certa)| json!([errada, certa])).collect());
        JString::from_str(env, lista.to_string())
    })
}

/// Lista de textos.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn ensinadas<'a>(env: EnvUnowned<'a>, _: JClass<'a>) -> JString<'a> {
    responde(env, |env| JString::from_str(env, le(|m| m.ensinadas.lista().collect::<Value>()).to_string()))
}

/// Depois de voltar uma cópia de segurança, o arquivo das palavras é outro.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn recarrega<'a>(env: EnvUnowned<'a>, _: JClass<'a>) {
    responde(env, |_| {
        let mut motor = motor().write().expect("motor inteiro");
        motor.ensinadas.recarregar();
        motor.consertos.recarregar();
        Ok(())
    })
}

/// O pedido pronto para a API, com os dados escondidos: {"inicio", "corpo"}. `inicio` conta as letras deixadas de fora.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn pedido<'a>(env: EnvUnowned<'a>, _: JClass<'a>, frase: JString<'a>) -> JString<'a> {
    responde(env, |env| {
        let envio = ia::envio(&frase.try_to_string(env)?);
        let corpo = json!({
            "model": ia::MODELO,
            "max_tokens": ia::TOKENS_NA_RESPOSTA,
            "thinking": { "type": "disabled" },
            "output_config": { "effort": "low" },
            "system": ia::INSTRUCAO,
            "messages": [{ "role": "user", "content": envio.texto }],
        });
        JString::from_str(env, json!({ "inicio": envio.inicio, "corpo": corpo.to_string() }).to_string())
    })
}

/// O que aceitar da resposta: {"texto", "trocas", "sugestoes"}. `desfeitas`: em minúsculas, separadas por espaço.
#[jni_mangle("com.larchertech.teclacerta.Motor")]
pub extern "system" fn filtra<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    frase: JString<'a>,
    resposta: JString<'a>,
    desfeitas: JString<'a>,
) -> JString<'a> {
    responde(env, |env| {
        let (frase, resposta) = (frase.try_to_string(env)?, resposta.try_to_string(env)?);
        let desfeitas = desfeitas.try_to_string(env)?;
        let desfeitas: Vec<&str> = desfeitas.split_whitespace().collect();
        JString::from_str(env, respostas::revisao(&le(|m| m.filtrar(&frase, &resposta, &desfeitas))).to_string())
    })
}
