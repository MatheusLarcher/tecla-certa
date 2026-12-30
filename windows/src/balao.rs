//! O balão ao lado da palavra. Nunca pega o foco. O que vai entrar sozinho no espaço aparece em vermelho, como a caneta
//! de quem corrige.

use crate::logica::Balao;
use crate::{corretor, sistema};
use std::cell::RefCell;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

/// Distância da linha do texto e da borda da tela, em pixels de uma tela comum.
const FOLGA: f32 = 4.0;

#[derive(Clone, Copy)]
struct Cores {
    folha: COLORREF,
    tinta: COLORREF,
    pauta: COLORREF,
    caneta: COLORREF,
}

struct Celula {
    texto: Vec<u16>,
    caixa: RECT,
    cor: COLORREF,
    forte: bool,
    opcao: Option<usize>,
}

#[derive(Default)]
struct Desenho {
    janela: HWND,
    celulas: Vec<Celula>,
    escolhida: Option<usize>,
    cores: Option<Cores>,
    fontes: [HFONT; 2],
    risco: i32,
    /// Onde o balão abriu: enquanto a linha for a mesma ele não anda com o cursor.
    ancora: Option<POINT>,
}

thread_local! {
    static DESENHO: RefCell<Desenho> = RefCell::default();
}

fn rgb(cor: u32) -> COLORREF {
    COLORREF((cor & 0xff) << 16 | cor & 0xff00 | cor >> 16)
}

/// As da janela de configurações, ou as da pessoa, se ela usa alto contraste.
fn cores() -> Cores {
    let mut alto = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let onde = Some((&raw mut alto).cast());
    let leu = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, alto.cbSize, onde, Default::default()) };
    if leu.is_ok() && alto.dwFlags.contains(HCF_HIGHCONTRASTON) {
        let cor = |qual| COLORREF(unsafe { GetSysColor(qual) });
        let (folha, tinta) = (cor(COLOR_WINDOW), cor(COLOR_WINDOWTEXT));
        return Cores { folha, tinta, pauta: cor(COLOR_GRAYTEXT), caneta: cor(COLOR_HOTLIGHT) };
    }
    if sistema::escuro(w!("AppsUseLightTheme")) {
        Cores { folha: rgb(0x14231d), tinta: rgb(0xedf2ec), pauta: rgb(0x2f473b), caneta: rgb(0xf0938b) }
    } else {
        Cores { folha: rgb(0xfbfcfe), tinta: rgb(0x1b2a4a), pauta: rgb(0xc9d8ee), caneta: rgb(0xb8242f) }
    }
}

pub fn cria() -> Result<()> {
    unsafe {
        let classe = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(recebe),
            hCursor: LoadCursorW(None, IDC_HAND)?,
            lpszClassName: w!("TeclaCertaBalao"),
            ..Default::default()
        };
        RegisterClassW(&classe);
        let estilo = WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let janela = CreateWindowExW(
            estilo,
            classe.lpszClassName,
            w!("Tecla Certa"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        // Cantos redondos só existem do Windows 11 em diante; antes, fica quadrado.
        let redondo = DWMWCP_ROUNDSMALL;
        let _ = DwmSetWindowAttribute(janela, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const redondo).cast(), 4);
        DESENHO.with_borrow_mut(|d| d.janela = janela);
    }
    Ok(())
}

pub fn contem(ponto: POINT) -> bool {
    let janela = DESENHO.with_borrow(|d| d.janela);
    unsafe { WindowFromPoint(ponto) == janela }
}

pub fn esconde() {
    let janela = DESENHO.with_borrow_mut(|d| {
        d.ancora = None;
        d.janela
    });
    let _ = unsafe { ShowWindow(janela, SW_HIDE) };
}

/// `cursor`: onde a pessoa escreve. Sem ele, o balão vai para o rodapé da janela dela.
pub fn mostra(balao: &Balao, cursor: Option<RECT>) {
    unsafe {
        let da_frente = GetForegroundWindow();
        let mut dela = RECT::default();
        let _ = GetWindowRect(da_frente, &mut dela);
        let cursor_ou_rodape =
            cursor.unwrap_or(RECT { left: dela.left, right: dela.right, top: dela.bottom, bottom: dela.bottom });
        let ponto = POINT { x: cursor_ou_rodape.left, y: cursor_ou_rodape.top };
        let monitor = MonitorFromPoint(ponto, MONITOR_DEFAULTTONEAREST);
        let mut tela = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut tela);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let escala = dpi as f32 / 96.0;
        let folga = (FOLGA * escala) as i32;

        let (janela, tamanho, ancora, cores) = DESENHO.with_borrow_mut(|d| {
            let tamanho = d.arruma(balao, escala);
            (d.janela, tamanho, d.ancora, d.cores)
        });
        let area = tela.rcWork;
        let mut canto = match (cursor, ancora) {
            (Some(c), Some(a)) if a.y == c.bottom + folga => a,
            (Some(c), _) => POINT { x: c.left, y: c.bottom + folga },
            (None, _) => POINT {
                x: (dela.left + dela.right - tamanho.cx) / 2,
                y: dela.bottom.min(area.bottom) - tamanho.cy - 6 * folga,
            },
        };
        DESENHO.with_borrow_mut(|d| d.ancora = cursor.map(|_| canto));
        canto.x = canto.x.min(area.right - tamanho.cx - folga).max(area.left + folga);
        if canto.y + tamanho.cy > area.bottom {
            canto.y = cursor_ou_rodape.top - tamanho.cy - folga; // sem lugar embaixo, vai por cima da linha
        }
        let borda = cores.map(|c| c.pauta).unwrap_or_default();
        let _ = DwmSetWindowAttribute(janela, DWMWA_BORDER_COLOR, (&raw const borda).cast(), 4);
        let _ = SetWindowTextW(janela, &HSTRING::from(em_texto(balao)));
        let sem_foco = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = SetWindowPos(janela, Some(HWND_TOPMOST), canto.x, canto.y, tamanho.cx, tamanho.cy, sem_foco);
        let _ = InvalidateRect(Some(janela), None, false);
    }
}

/// Para leitor de tela, que lê o título da janela.
fn em_texto(balao: &Balao) -> String {
    let opcoes = balao.opcoes.iter().map(|o| o.mostra.as_str());
    balao.aviso.as_deref().into_iter().chain(opcoes).collect::<Vec<_>>().join(", ")
}

impl Desenho {
    /// Mede os textos e põe cada um no lugar.
    fn arruma(&mut self, balao: &Balao, escala: f32) -> SIZE {
        let cores = cores();
        let letra = escala * sistema::escala_da_letra();
        let px = |n: f32| (n * letra).round() as i32;
        self.cores = Some(cores);
        self.escolhida = balao.escolhida;
        self.risco = px(2.0).max(1);
        self.celulas.clear();
        for (fonte, peso) in self.fontes.iter_mut().zip([FW_NORMAL, FW_SEMIBOLD]) {
            let mut f = LOGFONTW {
                lfHeight: -px(14.0),
                lfWeight: peso.0 as i32,
                lfQuality: CLEARTYPE_QUALITY,
                ..Default::default()
            };
            f.lfFaceName[..8].copy_from_slice(&"Segoe UI".encode_utf16().collect::<Vec<_>>());
            unsafe {
                let _ = DeleteObject((*fonte).into());
                *fonte = CreateFontIndirectW(&f);
            }
        }
        let hdc = unsafe { GetDC(Some(self.janela)) };
        let mede = |texto: &[u16], fonte: HFONT| unsafe {
            let antiga = SelectObject(hdc, fonte.into());
            let mut tamanho = SIZE::default();
            let _ = GetTextExtentPoint32W(hdc, texto, &mut tamanho);
            SelectObject(hdc, antiga);
            tamanho
        };
        let altura = mede(&[u16::from(b'g')], self.fontes[1]).cy + px(12.0);
        let (mut x, mut y, mut largura) = (0, 0, 0);
        let mut poe = |celulas: &mut Vec<Celula>, x: &mut i32, y: i32, texto: &str, cor, forte: bool, opcao| {
            let texto: Vec<u16> = texto.encode_utf16().collect();
            let l = mede(&texto, self.fontes[usize::from(forte)]).cx + 2 * px(11.0);
            let caixa = RECT { left: *x, top: y, right: *x + l, bottom: y + altura };
            celulas.push(Celula { texto, caixa, cor, forte, opcao });
            *x += l;
            largura = largura.max(*x);
        };
        if let Some(aviso) = &balao.aviso {
            poe(&mut self.celulas, &mut x, y, aviso, cores.tinta, false, None);
            (x, y) = (0, y + altura);
        }
        if balao.ia && !balao.opcoes.is_empty() {
            poe(&mut self.celulas, &mut x, y, "IA", cores.caneta, true, None);
        }
        for (i, o) in balao.opcoes.iter().enumerate() {
            let cor = if o.entra { cores.caneta } else { cores.tinta };
            poe(&mut self.celulas, &mut x, y, &o.mostra, cor, o.entra, Some(i));
        }
        unsafe { ReleaseDC(Some(self.janela), hdc) };
        SIZE { cx: largura, cy: if x > 0 { y + altura } else { y } }
    }

    fn pinta(&self, hdc: HDC, area: RECT) {
        let Some(cores) = self.cores else { return };
        let enche = |caixa: &RECT, cor| unsafe {
            let pincel = CreateSolidBrush(cor);
            FillRect(hdc, caixa, pincel);
            let _ = DeleteObject(pincel.into());
        };
        enche(&area, cores.folha);
        unsafe { SetBkMode(hdc, TRANSPARENT) };
        for (i, c) in self.celulas.iter().enumerate() {
            let escolhida = c.opcao.is_some() && c.opcao == self.escolhida;
            if escolhida {
                enche(&c.caixa, cores.pauta);
                enche(&RECT { top: c.caixa.bottom - self.risco, ..c.caixa }, cores.caneta);
            } else if c.opcao.is_some_and(|_| i > 0 && self.celulas[i - 1].caixa.top == c.caixa.top) {
                let meio = (c.caixa.bottom - c.caixa.top) / 4;
                let risco =
                    RECT { right: c.caixa.left + 1, top: c.caixa.top + meio, bottom: c.caixa.bottom - meio, ..c.caixa };
                enche(&risco, cores.pauta);
            }
            unsafe {
                let antiga = SelectObject(hdc, self.fontes[usize::from(c.forte)].into());
                SetTextColor(hdc, c.cor);
                let mut caixa = c.caixa;
                let como = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
                DrawTextW(hdc, &mut c.texto.clone(), &mut caixa, como);
                SelectObject(hdc, antiga);
            }
        }
    }
}

unsafe extern "system" fn recebe(janela: HWND, mensagem: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match mensagem {
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let tela = BeginPaint(janela, &mut p);
            let mut area = RECT::default();
            let _ = GetClientRect(janela, &mut area);
            // Desenha fora da tela e copia de uma vez, para não piscar.
            let (hdc, folha) = (CreateCompatibleDC(Some(tela)), CreateCompatibleBitmap(tela, area.right, area.bottom));
            let antiga = SelectObject(hdc, folha.into());
            DESENHO.with(|d| d.try_borrow().map(|d| d.pinta(hdc, area))).ok();
            let _ = BitBlt(tela, 0, 0, area.right, area.bottom, Some(hdc), 0, 0, SRCCOPY);
            SelectObject(hdc, antiga);
            let _ = DeleteObject(folha.into());
            let _ = DeleteDC(hdc);
            let _ = EndPaint(janela, &p);
            LRESULT(0)
        },
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => {
            let ponto = POINT { x: (l.0 & 0xffff) as i16 as i32, y: (l.0 >> 16 & 0xffff) as i16 as i32 };
            let opcao = DESENHO.with_borrow(|d| {
                let dentro = |c: &&Celula| unsafe { PtInRect(&c.caixa, ponto) }.as_bool();
                d.celulas.iter().find(dentro).and_then(|c| c.opcao)
            });
            if let Some(i) = opcao {
                corretor::clicou_no_balao(i);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(janela, mensagem, w, l) },
    }
}
