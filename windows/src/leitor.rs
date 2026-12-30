//! Pergunta ao programa em foco o que há no campo e onde está o cursor. Um programa travado demora a responder, por
//! isso as perguntas saem de uma linha separada, e só a última de cada tipo interessa.

use crate::calculo::{Correio, Recado};
use crate::logica::{Leitura, Pedido};
use std::sync::mpsc::{self, Sender};
use std::thread;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, OBJID_CARET,
};
use windows::core::{Interface, Result};

/// ms para um programa responder a cada pergunta.
const LIMITE: u32 = 500;
const MAIOR_SELECAO: i32 = 700;

pub enum Pergunta {
    Texto(Pedido),
    Cursor,
}

pub fn abre(correio: Correio) -> Sender<Pergunta> {
    let (envia, recebe) = mpsc::channel();
    thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let uia = abre_uia();
        while let Ok(primeira) = recebe.recv() {
            let (mut texto, mut cursor) = (None, false);
            for pergunta in std::iter::once(primeira).chain(recebe.try_iter()) {
                match pergunta {
                    Pergunta::Texto(pedido) => texto = Some(pedido),
                    Pergunta::Cursor => cursor = true,
                }
            }
            if cursor {
                correio.manda(Recado::Cursor(onde_esta_o_cursor()));
            }
            if let Some(pedido) = texto {
                let leitura = uia.as_ref().map(|uia| le_campo(uia, pedido.letras as i32)).unwrap_or_default();
                correio.manda(Recado::Leu(pedido, leitura));
            }
        }
    });
    envia
}

fn abre_uia() -> Result<IUIAutomation> {
    unsafe {
        let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        uia.SetConnectionTimeout(LIMITE)?;
        uia.SetTransactionTimeout(LIMITE)?;
        uia.cast()
    }
}

fn le_campo(uia: &IUIAutomation, letras: i32) -> Leitura {
    let Ok(campo) = (unsafe { uia.GetFocusedElement() }) else { return Leitura::default() };
    // `true`: quem não sabe responder diz que não sabe, em vez de dizer que não é senha.
    let senha = unsafe { campo.GetCurrentPropertyValueEx(UIA_IsPasswordPropertyId, true) };
    let senha = senha.ok().and_then(|v| bool::try_from(&v).ok());
    if senha == Some(true) {
        return Leitura { senha, ..Default::default() };
    }
    // `GetSelection`, e não `GetCaretRange`: o Chrome só tem o primeiro.
    let le = || unsafe {
        let texto: IUIAutomationTextPattern = campo.GetCurrentPatternAs(UIA_TextPatternId)?;
        let selecao = texto.GetSelection()?.GetElement(0)?;
        let antes = selecao.Clone()?;
        antes.MoveEndpointByRange(TextPatternRangeEndpoint_End, &selecao, TextPatternRangeEndpoint_Start)?;
        antes.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -letras)?;
        let depois = selecao.Clone()?;
        depois.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &selecao, TextPatternRangeEndpoint_End)?;
        depois.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, 1)?;
        let selecao = selecao.GetText(MAIOR_SELECAO)?.to_string();
        Result::Ok(Leitura {
            senha,
            antes: Some(antes.GetText(-1)?.to_string()),
            selecao: (!selecao.is_empty()).then_some(selecao),
            no_meio: depois.GetText(1)?.to_string().starts_with(char::is_alphanumeric),
        })
    };
    le().unwrap_or(Leitura { senha, ..Default::default() })
}

/// A janela que recebe as teclas: quase sempre o campo, e não o programa inteiro.
pub fn em_foco() -> Option<HWND> {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(GetForegroundWindow(), None), &mut g) }.ok()?;
    Some(g.hwndFocus)
}

fn onde_esta_o_cursor() -> Option<RECT> {
    unsafe {
        let mut objeto: Option<IAccessible> = None;
        let onde = (&raw mut objeto).cast();
        AccessibleObjectFromWindow(em_foco()?, OBJID_CARET.0 as u32, &IAccessible::IID, onde).ok()?;
        let (mut x, mut y, mut largura, mut altura) = (0, 0, 0, 0);
        objeto?.accLocation(&mut x, &mut y, &mut largura, &mut altura, &VARIANT::from(0i32)).ok()?;
        (altura > 0).then_some(RECT { left: x, top: y, right: x + largura, bottom: y + altura })
    }
}
