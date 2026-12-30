//! O ícone perto do relógio e o menu dele.

use crate::sistema;
use std::cell::RefCell;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

/// Mensagem que a janela principal recebe quando mexem no ícone.
pub const MEXERAM: u32 = WM_APP + 1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Escolha {
    Ligado,
    Programa,
    Configuracoes,
}

pub struct Menu {
    pub situacao: String,
    pub ligado: bool,
    /// O último programa usado, e se o corretor trabalha nele.
    pub programa: Option<(String, bool)>,
}

thread_local! {
    static ICONE: RefCell<HICON> = RefCell::default();
}

fn dados(janela: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: janela, uID: 1, ..Default::default() }
}

/// `simbolo`: TC, IA, IA! ou ||.
pub fn mostra(janela: HWND, simbolo: &str, situacao: &str) {
    let Ok(novo) = desenha(simbolo) else { return };
    let mut n = dados(janela);
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = MEXERAM;
    n.hIcon = novo;
    let dica: Vec<u16> = format!("Tecla Certa: {situacao}").encode_utf16().take(n.szTip.len() - 1).collect();
    n.szTip[..dica.len()].copy_from_slice(&dica);
    unsafe {
        if !Shell_NotifyIconW(NIM_MODIFY, &n).as_bool() {
            let _ = Shell_NotifyIconW(NIM_ADD, &n);
        }
        let _ = DestroyIcon(ICONE.replace(novo));
    }
}

pub fn tira(janela: HWND) {
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &dados(janela)) };
}

/// As letras na cor da barra de tarefas, com fundo transparente.
fn desenha(simbolo: &str) -> Result<HICON> {
    unsafe {
        let lado = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
        let hdc = CreateCompatibleDC(None);
        let cabecalho = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: lado,
            biHeight: -lado,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut pontos = std::ptr::null_mut();
        let imagem = CreateDIBSection(
            Some(hdc),
            &BITMAPINFO { bmiHeader: cabecalho, ..Default::default() },
            DIB_RGB_COLORS,
            &mut pontos,
            None,
            0,
        )?;
        let antiga = SelectObject(hdc, imagem.into());
        let altura = if simbolo.len() > 2 { lado * 5 / 8 } else { lado * 13 / 16 };
        let mut f = LOGFONTW {
            lfHeight: -altura,
            lfWeight: FW_BOLD.0 as i32,
            lfQuality: ANTIALIASED_QUALITY,
            ..Default::default()
        };
        f.lfFaceName[..8].copy_from_slice(&"Segoe UI".encode_utf16().collect::<Vec<_>>());
        let fonte = CreateFontIndirectW(&f);
        let fonte_antiga = SelectObject(hdc, fonte.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(0xffffff));
        let mut caixa = RECT { left: 0, top: 0, right: lado, bottom: lado };
        let mut texto: Vec<u16> = simbolo.encode_utf16().collect();
        DrawTextW(hdc, &mut texto, &mut caixa, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP);
        let _ = GdiFlush();
        // O branco do desenho vira a transparência; a cor é uma só.
        let tinta = if sistema::escuro(w!("SystemUsesLightTheme")) { 0xff } else { 0x20 };
        for ponto in std::slice::from_raw_parts_mut(pontos.cast::<[u8; 4]>(), (lado * lado) as usize) {
            let forca = ponto[1];
            let cor = (tinta * u32::from(forca) / 255) as u8;
            *ponto = [cor, cor, cor, forca];
        }
        SelectObject(hdc, fonte_antiga);
        SelectObject(hdc, antiga);
        let mascara = CreateBitmap(lado, lado, 1, 1, None);
        let icone = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            hbmMask: mascara,
            hbmColor: imagem,
            ..Default::default()
        });
        let _ = DeleteObject(mascara.into());
        let _ = DeleteObject(imagem.into());
        let _ = DeleteObject(fonte.into());
        let _ = DeleteDC(hdc);
        icone
    }
}

/// Abre o menu no mouse e espera a escolha. Enquanto ele está aberto, as mensagens continuam sendo atendidas.
pub fn abre_menu(janela: HWND, menu: Menu) -> Option<Escolha> {
    unsafe {
        let m = CreatePopupMenu().ok()?;
        let marca = |marcado: bool| if marcado { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(m, MF_STRING | MF_GRAYED, 0, &HSTRING::from(menu.situacao.replace('&', "&&")));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING | marca(menu.ligado), 1, w!("Corrigir enquanto digito"));
        if let Some((nome, corrige)) = &menu.programa {
            let texto = format!("Corrigir em {}", nome.replace('&', "&&"));
            let _ = AppendMenuW(m, MF_STRING | marca(*corrige), 2, &HSTRING::from(texto));
        }
        let _ = AppendMenuW(m, MF_STRING, 3, w!("Configurações…"));
        let mut onde = POINT::default();
        let _ = GetCursorPos(&mut onde);
        let _ = SetForegroundWindow(janela); // sem isto, clicar fora não fecha o menu
        let como = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let escolhido = TrackPopupMenu(m, como, onde.x, onde.y, None, janela, None);
        let _ = DestroyMenu(m);
        match escolhido.0 {
            1 => Some(Escolha::Ligado),
            2 => Some(Escolha::Programa),
            3 => Some(Escolha::Configuracoes),
            _ => None,
        }
    }
}
