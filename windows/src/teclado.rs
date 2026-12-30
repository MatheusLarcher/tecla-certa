//! Ouve o teclado e o mouse e digita as correções.

use crate::logica::{Tecla, separa};
use crate::{balao, corretor, leitor};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

/// Vai em `dwExtraInfo` das teclas digitadas aqui: o gancho deixa passar só elas. As de outros programas contam.
const MARCA: usize = 0x07EC_1AD1;
/// Nas da pessoa que esperaram uma correção terminar.
const DEVOLVIDA: usize = 0x07EC_1AD2;
const ACENTO_FICA: u32 = 0x4; // `ToUnicodeEx` não gasta o acento que a pessoa está digitando

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Atalho {
    tecla: VIRTUAL_KEY,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
}

impl Atalho {
    /// "Ctrl+F9", como está nos ajustes.
    pub fn le(texto: &str) -> Option<Atalho> {
        let mut partes: Vec<&str> = texto.split('+').collect();
        let tecla = match partes.pop()? {
            "Pause" => VK_PAUSE,
            f => VIRTUAL_KEY(VK_F1.0 + f.strip_prefix('F')?.parse::<u16>().ok().filter(|n| (1..=24).contains(n))? - 1),
        };
        let tem = |nome| partes.contains(&nome);
        Some(Atalho { tecla, ctrl: tem("Ctrl"), alt: tem("Alt"), shift: tem("Shift"), win: tem("Super") })
    }
}

thread_local! {
    /// O de pausar e o da IA.
    pub static ATALHOS: Cell<[Option<Atalho>; 2]> = const { Cell::new([None; 2]) };
    /// Teclas que o programa não viu descer: também não pode ver subir.
    static COMIDAS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    /// O que o corretor vai digitar. O gancho só põe aqui: digitada de dentro dele, a correção se embaralha com a tecla
    /// que ele está tratando (visto no Bloco de Notas do Windows 11).
    static FILA: RefCell<VecDeque<INPUT>> = const { RefCell::new(VecDeque::new()) };
    /// Há correção na fila ou saindo. Até ela terminar, as teclas e os cliques da pessoa esperam em `GUARDADAS`.
    static DIGITANDO: Cell<bool> = const { Cell::new(false) };
    static GUARDADAS: RefCell<VecDeque<INPUT>> = const { RefCell::new(VecDeque::new()) };
}

pub fn ouve() -> Result<()> {
    unsafe {
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho), None, 0)?;
        SetWindowsHookExW(WH_MOUSE_LL, Some(gancho_do_mouse), None, 0)?;
    }
    Ok(())
}

fn apertada(tecla: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(tecla.0.into()) < 0 }
}

/// Ctrl, Alt ou Windows: com eles, um Backspace nosso apagaria a palavra inteira.
pub fn segurando() -> bool {
    [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(apertada)
}

unsafe extern "system" fn gancho(codigo: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let t = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
    if codigo == HC_ACTION as i32 && t.dwExtraInfo != MARCA {
        if DIGITANDO.get() && t.dwExtraInfo != DEVOLVIDA {
            guarda(copia(t, DEVOLVIDA));
            return LRESULT(1);
        }
        if come(t, w.0 as u32) || vai_para_a_fila(t) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, codigo, w, l) }
}

fn guarda(entrada: INPUT) {
    GUARDADAS.with_borrow_mut(|g| g.push_back(entrada));
}

/// A tecla produziu uma correção, que tem de chegar antes dela.
fn vai_para_a_fila(t: &KBDLLHOOKSTRUCT) -> bool {
    FILA.with_borrow_mut(|fila| {
        let ha_correcao = !fila.is_empty();
        if ha_correcao {
            fila.push_back(copia(t, MARCA));
        }
        ha_correcao
    })
}

fn copia(t: &KBDLLHOOKSTRUCT, marca: usize) -> INPUT {
    let mut como = KEYBD_EVENT_FLAGS(0);
    for (tem, flag) in [(LLKHF_EXTENDED, KEYEVENTF_EXTENDEDKEY), (LLKHF_UP, KEYEVENTF_KEYUP)] {
        como |= if t.flags.contains(tem) { flag } else { KEYBD_EVENT_FLAGS(0) };
    }
    let mut vk = VIRTUAL_KEY(t.vkCode as u16);
    if vk == VK_PACKET {
        (vk, como) = (VIRTUAL_KEY(0), como | KEYEVENTF_UNICODE); // a letra vem pronta em `scanCode`
    }
    let ki = KEYBDINPUT { wVk: vk, wScan: t.scanCode as u16, dwFlags: como, dwExtraInfo: marca, ..Default::default() };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

fn come(t: &KBDLLHOOKSTRUCT, mensagem: u32) -> bool {
    corretor::entre_teclas();
    if matches!(mensagem, WM_KEYUP | WM_SYSKEYUP) {
        return COMIDAS.with_borrow_mut(|c| c.extract_if(.., |v| *v == t.vkCode).count() > 0);
    }
    let Some(tecla) = traduz(VIRTUAL_KEY(t.vkCode as u16), t.scanCode) else { return false };
    let come = corretor::tecla(tecla);
    if come {
        COMIDAS.with_borrow_mut(|c| c.push(t.vkCode));
    }
    come
}

/// `None`: a tecla, sozinha, não escreve nem tira o cursor do lugar.
fn traduz(vk: VIRTUAL_KEY, codigo: u32) -> Option<Tecla> {
    if matches!(vk, VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN | VK_CAPITAL | VK_NUMLOCK | VK_SCROLL)
        || (VK_LSHIFT.0..=VK_RMENU.0).contains(&vk.0)
    {
        return None;
    }
    let (ctrl, alt, shift) = (apertada(VK_CONTROL), apertada(VK_MENU), apertada(VK_SHIFT));
    let win = apertada(VK_LWIN) || apertada(VK_RWIN);
    let atalho = Some(Atalho { tecla: vk, ctrl, alt, shift, win });
    let [pausa, ia] = ATALHOS.get();
    if atalho == pausa {
        return Some(Tecla::Pausa);
    }
    if atalho == ia {
        return Some(Tecla::Ia);
    }
    // Ctrl e Alt juntos são o AltGr, que escreve.
    if win || ctrl != alt || vk == VK_PACKET {
        return Some(Tecla::Outra);
    }
    Some(match vk {
        VK_BACK => Tecla::Apaga,
        VK_RETURN => Tecla::Enter,
        VK_ESCAPE => Tecla::Esc,
        VK_UP => Tecla::Cima,
        VK_DOWN => Tecla::Baixo,
        VK_LEFT => Tecla::Esquerda,
        VK_RIGHT => Tecla::Direita,
        _ => escreve(vk, codigo, [(VK_SHIFT, shift), (VK_CONTROL, ctrl), (VK_MENU, alt)]).unwrap_or(Tecla::Outra),
    })
}

/// A letra da tecla no teclado que o programa da frente usa.
///
/// Depois de um acento, a resposta do Windows depende de o programa já o ter recebido: ora "a", ora "ã", ora "~t". Quem
/// junta é a lógica, então daqui sai sempre a letra da tecla.
fn escreve(vk: VIRTUAL_KEY, codigo: u32, segura: [(VIRTUAL_KEY, bool); 3]) -> Option<Tecla> {
    if vk == VK_SPACE {
        return Some(Tecla::Letra(' '));
    }
    let mut estado = [0u8; 256];
    for (tecla, apertada) in segura {
        estado[usize::from(tecla.0)] = if apertada { 0x80 } else { 0 };
    }
    let mut letras = [0u16; 8];
    unsafe {
        estado[usize::from(VK_CAPITAL.0)] = (GetKeyState(VK_CAPITAL.0.into()) & 1) as u8;
        let teclado = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        let n = ToUnicodeEx(vk.0.into(), codigo, &estado, &mut letras, ACENTO_FICA, Some(teclado));
        let ultima = usize::try_from(n - 1).unwrap_or(0); // com o acento na frente vêm dois
        let letra = char::from_u32(letras[ultima].into()).filter(|c| n != 0 && !c.is_control())?;
        let e_acento = MapVirtualKeyExW(vk.0.into(), MAPVK_VK_TO_CHAR, Some(teclado)) >> 31 == 1;
        if n < 0 || n > 1 && e_acento {
            return Some(Tecla::Acento(letra));
        }
        let direta = VkKeyScanExW(letras[ultima], teclado) as u16;
        let com_altgr = segura[1].1; // sozinho, o Ctrl nem chega aqui
        let da_tecla = direta & 0xff == vk.0 && (direta >> 8 & 0b110 == 0b110) == com_altgr;
        Some(Tecla::Letra(if da_tecla { letra } else { separa(letra) }))
    }
}

unsafe extern "system" fn gancho_do_mouse(codigo: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if codigo == HC_ACTION as i32 {
        let m = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        let como = match w.0 as u32 {
            WM_LBUTTONDOWN => MOUSEEVENTF_LEFTDOWN,
            WM_LBUTTONUP => MOUSEEVENTF_LEFTUP,
            WM_RBUTTONDOWN => MOUSEEVENTF_RIGHTDOWN,
            WM_RBUTTONUP => MOUSEEVENTF_RIGHTUP,
            WM_MBUTTONDOWN => MOUSEEVENTF_MIDDLEDOWN,
            WM_MBUTTONUP => MOUSEEVENTF_MIDDLEUP,
            _ => MOUSE_EVENT_FLAGS(0),
        };
        if DIGITANDO.get() && como.0 != 0 && m.dwExtraInfo != DEVOLVIDA {
            let mi = MOUSEINPUT { dwFlags: como, dwExtraInfo: DEVOLVIDA, ..Default::default() };
            guarda(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
            return LRESULT(1);
        }
        let onde = m.pt;
        match w.0 as u32 {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN if !balao::contem(onde) => {
                corretor::clique()
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => corretor::rolou(),
            _ => {}
        }
    }
    unsafe { CallNextHookEx(None, codigo, w, l) }
}

fn evento(ki: KEYBDINPUT) -> [INPUT; 2] {
    [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP].map(|fim| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { dwFlags: ki.dwFlags | fim, dwExtraInfo: MARCA, ..ki } },
    })
}

fn tecla(vk: VIRTUAL_KEY) -> [INPUT; 2] {
    let codigo = unsafe { MapVirtualKeyW(vk.0.into(), MAPVK_VK_TO_VSC) } as u16;
    evento(KEYBDINPUT { wVk: vk, wScan: codigo, ..Default::default() })
}

fn enfileira(teclas: impl IntoIterator<Item = INPUT>) {
    DIGITANDO.set(true);
    FILA.with_borrow_mut(|fila| fila.extend(teclas));
}

/// Digita até `quantas` entradas da fila; sem fila, devolve a próxima coisa que a pessoa fez enquanto isso. `false`:
/// acabou.
fn manda(quantas: usize) -> bool {
    let mut leva: Vec<INPUT> = FILA.with_borrow_mut(|fila| fila.drain(..quantas.min(fila.len())).collect());
    if leva.is_empty() {
        leva.extend(GUARDADAS.with_borrow_mut(VecDeque::pop_front)); // passa pelo gancho, e pode pôr outra correção na fila
    }
    DIGITANDO.set(!leva.is_empty());
    unsafe { SendInput(&leva, size_of::<INPUT>() as i32) };
    !leva.is_empty()
}

/// Só de fora do gancho.
pub fn esvazia() {
    while manda(usize::MAX) {}
}

/// Uma tecla só, que são duas entradas: desce e sobe.
pub fn digita_uma() -> bool {
    manda(2)
}

pub fn digitando() -> bool {
    DIGITANDO.get()
}

/// Outro programa veio para a frente: o resto da correção não é para ele.
pub fn desiste() {
    FILA.with_borrow_mut(VecDeque::clear);
}

/// Os campos do Windows 11 que corrigem sozinhos, como o Bloco de Notas, perdem as teclas que chegam juntas.
pub fn uma_por_vez() -> bool {
    let mut classe = [0u16; 64];
    let n = leitor::em_foco().map_or(0, |campo| unsafe { GetClassNameW(campo, &mut classe) });
    let classe = String::from_utf16_lossy(&classe[..n as usize]);
    ["RichEditD2D", "Windows.UI.", "Microsoft.UI."].iter().any(|c| classe.starts_with(c))
}

pub fn digita(apaga: usize, texto: &str) {
    let letras = texto.encode_utf16().flat_map(|letra| match letra {
        0x20 => tecla(VK_SPACE), // há programa que espera a tecla de verdade
        _ => evento(KEYBDINPUT { wScan: letra, dwFlags: KEYEVENTF_UNICODE, ..Default::default() }),
    });
    enfileira(std::iter::repeat_n(tecla(VK_BACK), apaga).flatten().chain(letras));
}

/// O atalho da IA não tinha o que corrigir: a tecla vai para o programa.
pub fn devolve_atalho() {
    if let [_, Some(atalho)] = ATALHOS.get() {
        enfileira(tecla(atalho.tecla));
    }
}
