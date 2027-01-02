//! Menu du clic droit de Windows, pour un fichier ou une appli. Il charge les extensions des autres logiciels :
//! il vit donc dans un processus à part, le temps du menu. Si l'une d'elles plante, la barre n'en sait rien.
use super::{fenetres::*, nos_fenetres::menus_sombres};
use crate::socle::{fichiers::journal, formats::hs};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::{LibraryLoader::GetModuleHandleW, Ole::*, Threading::GetCurrentProcessId};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
use windows::Win32::UI::Shell::{*, Common::ITEMIDLIST};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Côté barre : montre le menu complet de `quoi`, ou ses propriétés seules.
pub unsafe fn demande(quoi: &str, proprietes: bool) {
    let Ok(e) = std::env::current_exe() else { return };
    match std::process::Command::new(e).args([if proprietes { "--proprietes" } else { "--menu-windows" }, quoi]).spawn() {
        // il doit pouvoir passer devant, sinon son menu ne se refermerait pas
        Ok(p) => { let _ = AllowSetForegroundWindow(p.id()); }
        Err(e) => journal(&format!("menu de Windows impossible à lancer : {e}")),
    }
}
thread_local! { static MENU: RefCell<Option<IContextMenu3>> = const { RefCell::new(None) }; }
/// Les sous-menus (« Envoyer vers », « Ouvrir avec ») se remplissent quand on les ouvre.
unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        if let Some(c) = MENU.with(|x| x.borrow().clone()) {
            let mut r = LRESULT(0);
            if c.HandleMenuMsg2(m, w, l, Some(&mut r)).is_ok() { return r; }
        }
    }
    DefWindowProcW(h, m, w, l)
}
/// Côté processus à part.
pub unsafe fn affiche(quoi: &str, proprietes: bool) {
    let _ = OleInitialize(None);
    menus_sombres();
    if let Err(e) = montre(quoi, proprietes) { journal(&format!("menu de Windows ({quoi}) : {e}")); }
    // « Copier » doit survivre à ce processus
    let _ = OleFlushClipboard();
}
unsafe fn montre(quoi: &str, proprietes: bool) -> Result<()> {
    let i = GetModuleHandleW(None)?.into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: i, lpszClassName: w!("IlotsMenuWindows"), ..Default::default() });
    let p = souris();
    let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("IlotsMenuWindows"), w!(""), WS_POPUP, p.x, p.y, 0, 0, None, None, Some(i), None)?;
    let mut id: *mut ITEMIDLIST = std::ptr::null_mut();
    SHParseDisplayName(&hs(quoi), None, &mut id, 0, None)?;
    let mut enfant: *mut ITEMIDLIST = std::ptr::null_mut();
    let d: IShellFolder = SHBindToParent(id, Some(&mut enfant))?;
    let c: IContextMenu = d.GetUIObjectOf(h, &[enfant as *const _], None)?;
    let m = CreatePopupMenu()?;
    let plus = if GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 { CMF_EXTENDEDVERBS } else { CMF_NORMAL };
    c.QueryContextMenu(m, 0, 1, 0x7FFF, plus).ok()?;
    let _ = SetForegroundWindow(h);
    let mut ordre = CMINVOKECOMMANDINFO {
        cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as u32, fMask: SEE_MASK_NOASYNC, hwnd: h, lpVerb: s!("properties"), nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    if !proprietes {
        MENU.with(|x| *x.borrow_mut() = c.cast().ok());
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, h, None).0;
        if r <= 0 { return Ok(()); }
        ordre.lpVerb = PCSTR((r - 1) as usize as *const u8);
    }
    c.InvokeCommand(&ordre)?;
    attend();
    Ok(())
}
/// Propriétés, copie en cours : ces fenêtres sont à nous, partir les fermerait.
unsafe fn attend() {
    let (moi, mut vu) = (GetCurrentProcessId(), Instant::now());
    while vu.elapsed() < Duration::from_secs(5) {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        let ouverte = toutes().into_iter().any(|f| {
            let mut p = 0;
            GetWindowThreadProcessId(f, Some(&mut p));
            p == moi && IsWindowVisible(f).as_bool()
        });
        if ouverte { vu = Instant::now(); }
        MsgWaitForMultipleObjects(None, false, 100, QS_ALLINPUT);
    }
}
