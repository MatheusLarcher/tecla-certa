//! Interface em C, para quem não é Rust. Textos em UTF-8; as respostas são JSON e voltam por `tc_soltar`.

use crate::{Motor, ia, json as respostas};
use serde_json::{Value, json};
use std::ffi::{CStr, CString, c_char, c_int};
use std::path::Path;
use std::ptr;

/// # Safety
/// `t` é nulo ou um texto em C terminado em zero.
unsafe fn texto<'a>(t: *const c_char) -> &'a str {
    if t.is_null() { "" } else { unsafe { CStr::from_ptr(t) }.to_str().unwrap_or_default() }
}

fn devolve(valor: Value) -> *mut c_char {
    CString::new(valor.to_string()).map_or(ptr::null_mut(), CString::into_raw)
}

/// `arquivo` guarda as palavras ensinadas; nulo, elas valem só até fechar.
///
/// # Safety
/// Vale para todas as funções: os textos terminam em zero e `motor` veio de `tc_abrir`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_abrir(arquivo: *const c_char) -> *mut Motor {
    let arquivo = unsafe { texto(arquivo) };
    Box::into_raw(Box::new(Motor::abrir((!arquivo.is_empty()).then(|| Path::new(arquivo)))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_fechar(motor: *mut Motor) {
    drop(unsafe { Box::from_raw(motor) });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_soltar(resposta: *mut c_char) {
    if !resposta.is_null() {
        drop(unsafe { CString::from_raw(resposta) });
    }
}

/// {"existe", "troca", "sugestoes", "incompleta"}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_avaliar(motor: &Motor, palavra: *const c_char, inicio_de_frase: c_int) -> *mut c_char {
    devolve(respostas::avaliacao(&motor.avaliar(unsafe { texto(palavra) }, inicio_de_frase != 0)))
}

/// O mesmo, com "inicio" e "fim" da palavra que termina no cursor, em letras. Sem palavra, devolve `null`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_avaliar_texto(motor: &Motor, antes: *const c_char) -> *mut c_char {
    devolve(motor.avaliar_texto(unsafe { texto(antes) }).map_or(Value::Null, |t| {
        let mut resposta = respostas::avaliacao(&t.avaliacao);
        resposta["inicio"] = t.inicio.into();
        resposta["fim"] = t.fim.into();
        resposta
    }))
}

/// 1 se gravou.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_ensinar(motor: &mut Motor, palavra: *const c_char) -> c_int {
    motor.ensinadas.ensinar(unsafe { texto(palavra) }).is_ok().into()
}

/// 1 se gravou.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_esquecer(motor: &mut Motor, palavra: *const c_char) -> c_int {
    motor.ensinadas.esquecer(unsafe { texto(palavra) }).is_ok().into()
}

/// Lista de textos.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_ensinadas(motor: &Motor) -> *mut c_char {
    devolve(motor.ensinadas.lista().collect())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_recarregar(motor: &mut Motor) {
    motor.ensinadas.recarregar();
}

/// O que pedir à IA: {"inicio", "texto", "modelo", "instrucao"}. `inicio` conta as letras deixadas de fora.
///
/// # Safety
/// `frase` termina em zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_ia_envio(frase: *const c_char) -> *mut c_char {
    let envio = ia::envio(unsafe { texto(frase) });
    devolve(json!({ "inicio": envio.inicio, "texto": envio.texto, "modelo": ia::MODELO, "instrucao": ia::INSTRUCAO }))
}

/// O que aceitar da resposta: {"texto", "trocas", "sugestoes"}, com "inicio", "fim", "velho" e "novo" em cada mudança.
/// `frase` começa no `inicio` do envio. `desfeitas`: palavras em minúsculas, separadas por espaço.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_ia_filtrar(
    motor: &Motor,
    frase: *const c_char,
    resposta: *const c_char,
    desfeitas: *const c_char,
) -> *mut c_char {
    let desfeitas: Vec<&str> = unsafe { texto(desfeitas) }.split_whitespace().collect();
    devolve(respostas::revisao(&motor.filtrar(unsafe { texto(frase) }, unsafe { texto(resposta) }, &desfeitas)))
}
