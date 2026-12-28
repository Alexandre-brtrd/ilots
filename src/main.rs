#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn, clippy::missing_safety_doc)]
//! Îlots : une barre des tâches en verre sombre pour Windows.
mod activites; mod applis; mod audio; mod bande; mod bascule; mod catalogue; mod cherche; mod config; mod demo; mod fond; mod galerie; mod gfx; mod ile; mod ia; mod media; mod menage; mod meteo; mod metronome; mod notifs; mod perf; mod presse; mod rapides; mod recents; mod reglages; mod sansfil; mod ui; mod util; mod windows_bar; mod zone;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use ui::*;
use util::*;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::POWERBROADCAST_SETTING;
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    static CENTRE: Cell<isize> = const { Cell::new(0) };
    static M_SHELL: Cell<u32> = const { Cell::new(0) };
    static M_BARRE: Cell<u32> = const { Cell::new(0) };
    static GARDIEN: Cell<isize> = const { Cell::new(0) };
    static DEPART: Cell<Option<Instant>> = const { Cell::new(None) };
    static RESERVES: RefCell<Vec<(isize, RECT, i32)>> = const { RefCell::new(vec![]) };
    static FIN: Cell<bool> = const { Cell::new(false) };
    static TIC: Cell<u32> = const { Cell::new(0) };
}
/// Accès à l'état. Rend None si on est déjà dedans (message imbriqué) : le prochain tic rattrapera.
fn avec<T>(f: impl FnOnce(&mut Ui) -> T) -> Option<T> { UI.with(|u| u.try_borrow_mut().ok().and_then(|mut u| u.as_mut().map(f))) }
fn centre() -> HWND { applis::hw(CENTRE.get()) }

unsafe fn fenetre(classe: PCWSTR, nom: PCWSTR, style: WINDOW_EX_STYLE) -> HWND {
    let hi = GetModuleHandleW(None).unwrap();
    CreateWindowExW(style, classe, nom, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None).unwrap_or_default()
}
unsafe fn cree_barre() -> HWND { fenetre(windows_bar::CLASSE_BARRE, w!("Îlots"), WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_ACCEPTFILES) }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = |i: usize| args.get(i).map(|s| s.as_str()).unwrap_or("");
    if a(0) == "--ligne-etat" { ia::ligne_etat(); return; }
    std::panic::set_hook(Box::new(|i| config::journal(&format!("erreur interne : {i}"))));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        match a(0) {
            "--gardien" => { windows_bar::gardien(a(1).parse().unwrap_or(0)); return; }
            "--restaurer" => { windows_bar::rend(true); return; }
            "--fond" => { menus_sombres(); fond::processus(&args[1..]); return; }
            "--ascii-essai" => { fond::essai_ascii(a(1), a(2), a(3).parse().unwrap_or(1920), a(4).parse().unwrap_or(1080), &args[5.min(args.len())..].iter().filter_map(|t| t.parse().ok()).collect::<Vec<f64>>()); return; }
            "--fond-essai" => { fond::essai(a(1), &args[2.min(args.len())..]); return; }
            "--quitter" => {
                if let Ok(h) = FindWindowW(w!("IlotsCentre"), None) { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                return;
            }
            "--brancher-claude" => { let r = ia::branche_claude(); println!("{}", r.unwrap_or_else(|e| e)); return; }
            _ => {}
        }
        let demo = a(0) == "--demo";
        if a(0).is_empty() && propose_installation() { return; }
        let _verrou = CreateMutexW(None, true, w!("Local\\IlotsUnique"));
        if !demo && GetLastError() == ERROR_ALREADY_EXISTS { return; }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        menus_sombres();
        classes();
        let (mut cfg, cfg_ok) = config::lit();
        if !demo && (cfg.epingles.is_none() || cfg.reprise < 3) {
            // la première version oubliait les applis du Store : on reprend tout, sans perdre les ajouts faits depuis
            let mut l = applis::importe_epingles();
            for e in cfg.epingles.take().unwrap_or_default() {
                if !l.iter().any(|x| applis::cle_epingle(x) == applis::cle_epingle(&e) || applis::meme_appli(x, &e)) { l.push(e); }
            }
            cfg.epingles = Some(l);
            cfg.reprise = 3;
            if cfg_ok { config::ecrit(&cfg); }
        }
        // explorateur WinRust installé : il prend la place de celui de Windows dans la barre, une seule fois
        let nv = format!("{}\\winrust-files\\rs-files.exe", std::env::var("ProgramFiles").unwrap_or_default());
        if !demo && !cfg.explorateur_vu && std::path::Path::new(&nv).exists() {
            let e = config::Epingle { nom: "Explorateur WinRust".into(), exe: nv.clone(), ..Default::default() };
            let l = cfg.epingles.get_or_insert_with(Vec::new);
            l.retain(|x| !x.exe.eq_ignore_ascii_case(&nv));
            match l.iter().position(|x| x.exe.to_lowercase().ends_with("\\explorer.exe")) { Some(i) => l[i] = e, None => l.insert(0, e) }
            cfg.explorateur = nv;
            cfg.explorateur_vu = true;
            if cfg_ok { config::ecrit(&cfg); }
        }
        let g = match gfx::Gfx::new(&cfg.police) {
            Ok(g) => g,
            Err(e) => { config::journal(&format!("Direct2D indisponible : {e}")); MessageBoxW(None, w!("Îlots ne peut pas dessiner sur ce PC (Direct2D indisponible)."), w!("Îlots"), MB_ICONERROR); return; }
        };
        let c = fenetre(w!("IlotsCentre"), w!("Îlots"), WS_EX_TOOLWINDOW);
        CENTRE.set(c.0 as isize);
        let menu = fenetre(w!("IlotsMenu"), w!(""), WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
        let vign = fenetre(w!("IlotsVignettes"), w!(""), WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
        let al = fenetre(w!("IlotsAlt"), w!(""), WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
        let cadre = fenetre(w!("IlotsVignettes"), w!(""), WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
        let avig = fenetre(w!("IlotsVignettes"), w!(""), WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
        let alt = bascule::Alt::new(al, cadre, avig);
        let ile = ile::Ile::new(fenetre(w!("IlotsIle"), w!(""), WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_ACCEPTFILES));
        let h = CENTRE.get();
        let reveil = move || { let _ = PostMessageW(Some(applis::hw(h)), WM_REVEIL, WPARAM(0), LPARAM(0)); };
        let ic = applis::Icones::new(reveil);
        if demo { demo::joue(cfg, g, menu, vign, alt, ile, ic, a(1), cree_barre); return; }

        let pf = perf::demarre(reveil);
        let ia = ia::demarre(pf.1.clone(), cfg.releve_claude_min, reveil);
        let me = media::demarre(reveil);
        let ra = rapides::demarre(reveil);
        presse::ACTIF.store(cfg.presse_papiers, std::sync::atomic::Ordering::Relaxed);
        presse::demarre(reveil);
        activites::demarre(reveil);
        if !cfg.raccourci_claude { rapides::raccourci_claude(&cfg.dossier_claude); cfg.raccourci_claude = true; if cfg_ok { config::ecrit(&cfg); } }
        let ui = Ui::new(cfg, cfg_ok, g, menu, vign, alt, ile, ic, pf, ia, me, ra);
        let mut ui = ui;
        let (m, t) = meteo::demarre(ui.cfg.ville.clone(), reveil);
        ui.ile.meteo = m; ui.ile.mtx = Some(t);
        let (s, o) = sansfil::demarre(reveil);
        ui.sf = s; ui.sfo = Some(o);
        let (n, t) = notifs::demarre(reveil);
        ui.ile.notifs = n; ui.ile.ntx = Some(t);
        ui.ile_reprend();
        UI.with(|u| *u.borrow_mut() = Some(ui));
        avec(|u| { u.ajuste_ecrans(cree_barre); u.maj_son(); u.maj_fenetres(); u.maj_tourne(true); });

        // le gardien d'abord : à partir d'ici, tout arrêt rend la barre de Windows
        match windows_bar::lance_gardien() { Some(g) => GARDIEN.set(g.0 as isize), None => { config::journal("gardien impossible à lancer, on s'arrête là"); return; } }
        windows_bar::masque();
        reserve();
        if avec(|u| u.cfg.applis_cachees).unwrap_or(false) { DEPART.set(Some(Instant::now())); zone::cree(c); }
        M_SHELL.set(RegisterWindowMessageW(w!("SHELLHOOK")));
        M_BARRE.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let _ = RegisterShellHookWindow(c);
        let f = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(evenement), 0, 0, f);
        SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, None, Some(evenement), 0, 0, f);
        suit_premier(GetForegroundWindow());
        surveille_explorer();
        touche_windows::demarre(c.0 as isize);
        let _ = windows::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(c, 0);
        let _ = windows::Win32::System::Power::RegisterPowerSettingNotification(HANDLE(c.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        SetTimer(Some(c), T_LENT, 1000, None);
        avec(|u| { u.verifie_jeu(); u.dessine_barres(); });
        util::lit_anime();
        config::journal("démarrée");
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    }
}

fn dossier_installe() -> std::path::PathBuf { std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("Ilots") }
/// Lancée depuis un autre dossier (Téléchargements...) : propose de s'installer. Vrai si la copie installée prend le relais.
unsafe fn propose_installation() -> bool {
    let Ok(moi) = std::env::current_exe() else { return false };
    let d = dossier_installe();
    if moi.parent() == Some(d.as_path()) || std::env::var_os("ILOTS_DOSSIER").is_some() { return false; }
    let r = MessageBoxW(None, w!("Installer Îlots et le lancer à chaque démarrage de Windows ?\n\nOui : installe et lance.\nNon : simple essai, sans rien installer.\n\nPour revenir à la barre Windows : clic droit sur l’heure, puis Quitter."), w!("Îlots"), MB_YESNOCANCEL | MB_ICONQUESTION | MB_SETFOREGROUND);
    if r == IDNO { return false; }
    if r != IDYES { return true; }
    // une version déjà lancée laisse la place
    if let Ok(h) = FindWindowW(w!("IlotsCentre"), None) { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); }
    let cible = d.join("ilots.exe");
    let _ = std::fs::create_dir_all(&d);
    let mut res = std::fs::copy(&moi, &cible);
    for _ in 0..20 { if res.is_ok() { break; } std::thread::sleep(Duration::from_millis(300)); res = std::fs::copy(&moi, &cible); }
    if let Err(e) = res { MessageBoxW(None, &hs(&format!("L’installation a échoué : {e}")), w!("Îlots"), MB_ICONERROR | MB_SETFOREGROUND); return true; }
    ecrit_demarrage(&cible);
    let _ = std::process::Command::new(&cible).spawn();
    true
}
unsafe fn desinstalle() {
    if MessageBoxW(None, w!("Désinstaller Îlots ? La barre Windows revient, et Îlots ne se lancera plus au démarrage."), w!("Îlots"), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) != IDYES { return; }
    let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, DEMARRAGE, w!("Ilots"));
    ia::debranche_claude();
    ferme_tout(true);
    MessageBoxW(None, w!("C’est fait. Tu peux supprimer le dossier qui va s’ouvrir, et celui des réglages (%APPDATA%\\Ilots) si tu veux tout effacer."), w!("Îlots"), MB_ICONINFORMATION | MB_SETFOREGROUND);
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.display().to_string())) { ShellExecuteW(None, None, &hs(&d), None, None, SW_SHOWNORMAL); }
    PostQuitMessage(0);
}

unsafe fn classes() {
    let hi: HINSTANCE = GetModuleHandleW(None).unwrap().into();
    let cur = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
    let noir = windows::Win32::Graphics::Gdi::HBRUSH(windows::Win32::Graphics::Gdi::GetStockObject(windows::Win32::Graphics::Gdi::BLACK_BRUSH).0);
    for (n, p) in [(windows_bar::CLASSE_BARRE, p_barre as unsafe extern "system" fn(_, _, _, _) -> _), (w!("IlotsMenu"), p_menu), (w!("IlotsVignettes"), p_vign), (w!("IlotsAlt"), p_alt), (w!("IlotsIle"), p_ile), (w!("IlotsCentre"), p_centre)] {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(p), hInstance: hi, lpszClassName: n, hCursor: cur, hbrBackground: noir, ..Default::default() });
    }
}
/// Menus contextuels sombres, comme ceux de Windows 11 en mode sombre.
unsafe fn menus_sombres() {
    let Ok(l) = LoadLibraryW(w!("uxtheme.dll")) else { return };
    if let Some(f) = GetProcAddress(l, PCSTR(135 as *const u8)) { let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f); f(2); }
    if let Some(f) = GetProcAddress(l, PCSTR(136 as *const u8)) { let f: unsafe extern "system" fn() = std::mem::transmute(f); f(); }
}
/// Réserve la place de la barre pour que les fenêtres agrandies s'arrêtent au-dessus.
unsafe fn reserve() {
    let Some(l) = avec(|u| u.reserves()) else { return };
    let l: Vec<_> = l.into_iter().map(|(h, r, n)| (h.0 as isize, r, n)).collect();
    let avant = RESERVES.with(|r| std::mem::replace(&mut *r.borrow_mut(), l.clone()));
    for (h, rc, n) in l {
        let mut a = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: applis::hw(h), uCallbackMessage: WM_BARRE_APPLI, uEdge: ABE_BOTTOM, ..Default::default() };
        if !avant.iter().any(|x| x.0 == h) { SHAppBarMessage(ABM_NEW, &mut a); }
        a.rc = RECT { top: rc.bottom - n, ..rc };
        SHAppBarMessage(ABM_QUERYPOS, &mut a);
        a.rc.top = a.rc.bottom - n;
        SHAppBarMessage(ABM_SETPOS, &mut a);
    }
}
unsafe fn libere(h: HWND) {
    let mut a = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() };
    SHAppBarMessage(ABM_REMOVE, &mut a);
    RESERVES.with(|r| r.borrow_mut().retain(|x| x.0 != h.0 as isize));
}
unsafe fn surveille_explorer() {
    if let Some(h) = windows_bar::vraie_barre() {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let k = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(evenement), pid, 0, WINEVENT_OUTOFCONTEXT);
        let v = CROCHET.replace(k.0 as isize);
        if v != 0 { let _ = UnhookWinEvent(HWINEVENTHOOK(v as *mut _)); }
    }
}
thread_local! { static CROCHET: std::cell::Cell<isize> = const { std::cell::Cell::new(0) }; static FORME: std::cell::Cell<(isize, bool, bool, bool)> = const { std::cell::Cell::new((0, false, false, false)) }; static SUIVI: std::cell::Cell<(u32, isize)> = const { std::cell::Cell::new((0, 0)) }; }
/// Écoute les changements de forme de la seule appli de devant : écouter tout Windows coûterait à chaque mouvement de souris.
unsafe fn suit_premier(h: HWND) {
    let mut pid = 0;
    // un fil précis : une appli à plusieurs fils en enverrait dix fois plus
    let fil = GetWindowThreadProcessId(h, Some(&mut pid));
    let (p, k) = SUIVI.get();
    if fil == p || pid == 0 || pid == std::process::id() { return; }
    if k != 0 { let _ = UnhookWinEvent(HWINEVENTHOOK(k as *mut _)); }
    let k = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(evenement), pid, fil, WINEVENT_OUTOFCONTEXT);
    SUIVI.set((fil, k.0 as isize));
}
unsafe extern "system" fn evenement(_: HWINEVENTHOOK, e: u32, h: HWND, o: i32, _: i32, _: u32, _: u32) {
    if FIN.get() { return; }
    // les fonds en pause guettent moins souvent : c'est nous qui les prévenons
    // la fenêtre de devant s'agrandit, se réduit ou passe en plein écran : la barre suit tout de suite
    if matches!(e, EVENT_OBJECT_LOCATIONCHANGE | EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND) {
        if o != 0 || (e == EVENT_OBJECT_LOCATIONCHANGE && h != GetForegroundWindow()) { return; }
        if e == EVENT_OBJECT_LOCATIONCHANGE {
            let (mut r, mut i) = (RECT::default(), MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() });
            let _ = GetWindowRect(h, &mut r);
            let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
            let m = i.rcMonitor;
            let v = (h.0 as isize, IsZoomed(h).as_bool(), IsIconic(h).as_bool(), r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom);
            if FORME.replace(v) == v { return; }
        }
        avec(|u| { u.verifie_jeu(); if !u.en_jeu { u.dessine_barres(); } });
        fond::envoie(fond::REGARDE);
        return;
    }
    if e == EVENT_SYSTEM_FOREGROUND { suit_premier(h); fond::envoie(fond::REGARDE); avec(|u| { u.note_active(h); u.verifie_jeu(); if !u.en_jeu { u.maj_fenetres(); u.dessine_barres(); } }); }
    // Windows essaie de remontrer sa barre (menu Démarrer, notification...) : on la recache
    else if o == 0 && matches!(classe(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { windows_bar::recache(); }
}
unsafe fn refait_ecrans() {
    if let Some(trop) = avec(|u| { u.ferme_menu(); let t = u.ajuste_ecrans(cree_barre); u.verifie_jeu(); u.dessine_barres(); t }) {
        for h in trop { libere(h); let _ = DestroyWindow(h); }
        reserve();
    }
}
/// Range tout et rend la barre de Windows. `attendre` : laisse à l'Explorateur le temps de revenir s'il redémarre.
unsafe fn ferme_tout(attendre: bool) {
    // rien ne doit recacher la barre de Windows une fois rendue
    if FIN.replace(true) { return; }
    touche_windows::remet_a_zero();
    touche_windows::WIN_S.store(false, std::sync::atomic::Ordering::Relaxed);
    touche_windows::WIN_T.store(false, std::sync::atomic::Ordering::Relaxed);
    touche_windows::ILE.store(false, std::sync::atomic::Ordering::Relaxed);
    touche_windows::ALT_TAB.store(false, std::sync::atomic::Ordering::Relaxed);
    touche_windows::WIN_E.store(false, std::sync::atomic::Ordering::Relaxed);
    touche_windows::ACTIF.store(false, std::sync::atomic::Ordering::Relaxed);
    let _ = KillTimer(Some(centre()), T_LENT);
    let l: Vec<isize> = RESERVES.with(|r| r.borrow().iter().map(|x| x.0).collect());
    for h in l { let _ = ShowWindow(applis::hw(h), SW_HIDE); libere(applis::hw(h)); }
    zone::detruit();
    windows_bar::rend(attendre);
    if let Ok(h) = FindWindowW(fond::CLASSE, None) { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); }
    config::journal("arrêt normal");
}
unsafe fn quitte() { ferme_tout(true); PostQuitMessage(0); }

thread_local! { static GROUPE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; static VERROU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; static ETEINT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; static ABSENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
unsafe fn bureau_ouvert() -> bool { use windows::Win32::System::StationsAndDesktops::*; match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(1)) { Ok(d) => { let _ = CloseDesktop(d); true } Err(_) => false } }
/// Suspend les relevés tant que l'écran est éteint ou la session verrouillée ; au retour, tout repart à neuf.
unsafe fn absence() {
    let a = VERROU.get() || ETEINT.get();
    if ABSENT.replace(a) == a { return; }
    avec(|u| { u.reg.pause.store(a || u.en_jeu, std::sync::atomic::Ordering::Relaxed); if a { u.ferme_menu(); } });
    media::PAUSE.store(a, std::sync::atomic::Ordering::Relaxed);
    if a { notifs::ACTIF.store(false, std::sync::atomic::Ordering::Relaxed); return; }
    touche_windows::remet_a_zero();
    avec(|u| { let _ = u.ordres.send(media::Ordre::Regarde); });
    SetTimer(Some(centre()), 9, 300, None);
}
unsafe fn veille_gardien() {
    if WaitForSingleObject(HANDLE(GARDIEN.get() as *mut _), 0) == WAIT_OBJECT_0 {
        if let Some(g) = windows_bar::lance_gardien() { let _ = CloseHandle(HANDLE(GARDIEN.replace(g.0 as isize) as *mut _)); }
    }
}
unsafe extern "system" fn p_centre(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if FIN.get() { return DefWindowProcW(h, m, w, l); }
    match m {
        // nouvelles du processus des fonds, chaque seconde
        fond::WM_FOND_ETAT => { avec(|u| u.lien.nouvelles(w.0 as u8, l.0 as u32)); }
        // allumé ou éteint depuis la galerie
        fond::WM_FOND => { avec(|u| { u.cfg.fond = w.0 == 1; if u.cfg_ok { config::ecrit(&u.cfg); } u.rafraichit(); }); }
        // session verrouillée ou écran éteint : plus personne ne regarde
        WM_WTSSESSION_CHANGE if matches!(w.0 as u32, WTS_SESSION_LOCK | WTS_SESSION_UNLOCK) => { VERROU.set(w.0 as u32 == WTS_SESSION_LOCK); absence(); }
        WM_POWERBROADCAST => {
            if w.0 as u32 == PBT_POWERSETTINGCHANGE && l.0 != 0 {
                let s = &*(l.0 as *const POWERBROADCAST_SETTING);
                if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE { ETEINT.set(s.Data[0] == 0); absence(); }
            }
            return LRESULT(1);
        }
        WM_TIMER if w.0 == T_LENT => {
            let n = TIC.get().wrapping_add(1);
            TIC.set(n);
            if ABSENT.get() {
                // un signe de vie sur un bureau ouvert : l'annonce du retour s'est perdue
                let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
                let vu = GetLastInputInfo(&mut i).as_bool() && windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(i.dwTime) < 1500;
                if vu && bureau_ouvert() { VERROU.set(false); ETEINT.set(false); absence(); }
                else { avec(|u| u.ile_seconde(n)); veille_gardien(); return LRESULT(0); }
            }
            let jeu = avec(|u| {
                u.verifie_jeu();
                u.ile_seconde(n);
                if !u.lien.veille(u.cfg.fond) { u.cfg.fond = false; u.ile_previent("Fond animé désactivé", "Il s'est arrêté trois fois de suite"); if u.cfg_ok { config::ecrit(&u.cfg); } }
                if u.en_jeu { return true; }
                u.maj_son(); u.maj_fenetres();
                if n % 3 == 0 { u.maj_tourne(false); }
                if n % 5 == 0 && u.menu.zone.is_none() { u.au_dessus(); }
                u.rafraichit();
                false
            }).unwrap_or(true);
            // en jeu, la touche Windows reste celle de Windows
            touche_windows::WIN_S.store(!jeu && avec(|u| { u.allege(); u.cfg.recherche }).unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            touche_windows::WIN_T.store(!jeu, std::sync::atomic::Ordering::Relaxed);
            touche_windows::ALT_TAB.store(!jeu && avec(|u| u.cfg.alt_tab).unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            touche_windows::ILE.store(!jeu && avec(|u| u.ile.visible).unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            notifs::ACTIF.store(avec(|u| u.ile.visible).unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            presse::ACTIF.store(avec(|u| u.cfg.presse_papiers).unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            touche_windows::ACTIF.store(!jeu && avec(|u| u.cfg.menu_demarrer).unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            touche_windows::WIN_E.store(!jeu && avec(|u| !u.cfg.explorateur.is_empty()).unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            if avec(|u| u.menu.zone.is_none()).unwrap_or(false) && reglages::RELIRE.swap(false, std::sync::atomic::Ordering::Relaxed) { relit(); }
            if !jeu { zone::devant(); windows_bar::recache(); }
            veille_gardien();
        }
        WM_REVEIL => { avec(|u| u.rafraichit()); }
        zone::WM_ZONE => { avec(|u| if u.menu.zone == Some(Zone::Cachees) { u.rafraichit(); }); }
        WM_DISPLAYCHANGE | WM_DPICHANGED => { SetTimer(Some(h), 9, 600, None); }
        WM_SETTINGCHANGE if w.0 == 0x2F => {}
        // thème changé ailleurs : le bouton « Sombre » repart du bon état
        WM_SETTINGCHANGE => { util::lit_anime(); avec(|u| { let _ = u.rapo.send(rapides::Ordre::Lit); }); }
        WM_TIMER if w.0 == 10 => { let _ = KillTimer(Some(h), 10); GROUPE.set(false); if !ABSENT.get() { avec(|u| if !u.en_jeu { u.maj_fenetres(); u.dessine_barres(); }); } }
        WM_TIMER if w.0 == 9 => { let _ = KillTimer(Some(h), 9); refait_ecrans(); }
        WM_FERMEE => {
            let f = applis::hw(l.0);
            if IsWindow(Some(f)).as_bool() && IsWindowVisible(f).as_bool() {
                let p = GetLastActivePopup(f);
                if p != f || !IsWindowEnabled(f).as_bool() { avec(|u| { u.fermees.remove(&l.0); u.ferme_menu(); }); applis::active(f); }
            }
            avec(|u| { u.maj_fenetres(); u.maj_tourne(true); u.rafraichit(); u.suit_fenetres(); });
        }
        ile::WM_ILE => { avec(|u| u.ile_touche(w.0)); }
        bascule::WM_ALT if w.0 == 7 => { if let Some(Some(f)) = avec(|u| u.alt_retire()) { ferme_fenetre(f); } }
        bascule::WM_ALT => { avec(|u| u.alt_touche(w.0)); }
        bascule::WM_ALT_FIN => alt_valide(),
        touche_windows::WM_EXPLORER => if let Some(e) = avec(|u| u.cfg.explorateur.clone()) { lance(e, String::new()); },
        touche_windows::WM_CLAVIER => {
            let r = avec(|u| u.au_clavier(w.0));
            touche_windows::AU_CLAVIER.store(avec(|u| u.clavier.is_some()).unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            if let Some(Some(z)) = r { execute(Action::Clic(z)); }
        }
        touche_windows::WM_RECHERCHE => ouvre_recherche(Zone::Recherche),
        touche_windows::WM_DEMARRER => ouvre_recherche(Zone::Demarrer),
        WM_CLOSE => quitte(),
        // la session se ferme : pas le temps d'attendre l'Explorateur, le témoin sur le disque suffira au prochain démarrage
        WM_ENDSESSION if w.0 != 0 => { ferme_tout(false); PostQuitMessage(0); }
        WM_QUERYENDSESSION => return LRESULT(1),
        _ if m != 0 && m == M_SHELL.get() => {
            avec(|u| {
                match w.0 as u32 { 0x8006 => { u.clignote.insert(l.0); } 6 if u.clignote.contains(&l.0) && u.actif == l.0 => { u.clignote.remove(&l.0); } _ => {} }
            });
            // un titre animé en envoie plusieurs par seconde : on les regroupe
            if !GROUPE.replace(true) { SetTimer(Some(h), 10, 80, None); }
        }
        
        _ if m != 0 && m == M_BARRE.get() => {
            // notre propre annonce au démarrage ne compte pas ; ensuite, c'est Explorer qui a redémarré
            if DEPART.get().map(|d| d.elapsed() > Duration::from_secs(4)).unwrap_or(true) {
                config::journal("Explorer a redémarré");
                windows_bar::masque();
                RESERVES.with(|r| r.borrow_mut().clear());
                reserve();
                surveille_explorer();
                zone::devant();
            }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
fn xy(l: LPARAM) -> (i32, i32) { (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32) }

unsafe extern "system" fn p_barre(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEMOVE => { avec(|u| { u.souris_bouge(h); u.suit_souris(h); }); }
        WM_DISPLAYCHANGE | WM_DPICHANGED => { SetTimer(Some(centre()), 9, 600, None); }
        bande::WM_BANDE => {
            bande::METRO.recu(); avec(|u| u.tic_bande()); }
        WM_TIMER if w.0 == bande::T_TEINTE => { let _ = KillTimer(Some(h), w.0); avec(|u| { u.verifie_jeu(); u.dessine_barres(); }); }
        WM_TIMER if w.0 == T_SURVOL => { avec(|u| u.tic_survol(h)); }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            if avec(|u| { u.souris_bouge(h); u.prend(p.x, p.y) }).unwrap_or(false) { SetCapture(h); }
        }
        WM_CAPTURECHANGED => { avec(|u| if u.prise.take().is_some() { u.redessine_tout(); }); }
        WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP => {
            if m == WM_LBUTTONUP {
                let glisse = avec(|u| u.lache()).unwrap_or(false);
                let _ = ReleaseCapture();
                if glisse { return LRESULT(0); }
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let z = avec(|u| u.zone_ecran(p.x, p.y)).flatten();
            match (m, z) {
                (WM_RBUTTONUP, Some(Zone::Demarrer)) => touches(&[VK_LWIN, VK_X]),
                (WM_RBUTTONUP, z) => menu_contexte(h, z),
                (WM_MBUTTONUP, Some(Zone::Epinglee(c) | Zone::Ouverte(c))) => nouvelle(&c),
                (WM_MBUTTONUP, _) => {}
                (_, Some(z)) => execute(Action::Clic(z)),
                _ => {}
            }
        }
        WM_MOUSEWHEEL => {
            let (x, y) = xy(l);
            avec(|u| { let z = u.zone_ecran(x, y); u.molette((w.0 >> 16) as i16 as i32, z) });
        }
        WM_DROPFILES => {
            let d = HDROP(w.0 as *mut _);
            for i in 0..DragQueryFileW(d, u32::MAX, None) {
                let mut b = [0u16; 1024];
                DragQueryFileW(d, i, Some(&mut b));
                if let Some(e) = applis::epingle_fichier(&wz(&b)) { avec(|u| u.ajoute(e, false)); }
            }
            DragFinish(d);
        }
        WM_BARRE_APPLI => {
            if w.0 as u32 == ABN_FULLSCREENAPP { avec(|u| u.verifie_jeu()); }
        }
        WM_CLOSE => {} // Alt+F4 ne ferme pas la barre
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
unsafe extern "system" fn p_menu(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_REVEIL => { avec(|u| u.rafraichit()); }
        WM_MOUSEMOVE => { avec(|u| u.suit_souris(h)); }
        WM_TIMER if w.0 == T_ANIME => { avec(|u| u.tic_anime()); }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            let (x, y) = xy(l);
            avec(|u| { let a = u.action_menu(x, y); if matches!(a, Action::Volume | Action::Position | Action::Luminosite | Action::VolumeDe(_) | Action::Regle(_)) { u.commence_glisse(a); } });
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_LBUTTONDBLCLK | WM_MBUTTONUP => {
            let (x, y) = xy(l);
            let a = avec(|u| u.action_menu(x, y)).unwrap_or(Action::Rien);
            match (&a, m) {
                (Action::Cachee(hw, id), _) => {
                    if let Some(i) = zone::liste().into_iter().find(|i| i.hwnd == *hw && i.id == *id) {
                        zone::clic(&i, if m == WM_RBUTTONUP { &[WM_RBUTTONDOWN, WM_RBUTTONUP] } else { &[WM_LBUTTONDOWN, WM_LBUTTONUP] });
                        // clic droit : notre menu reste visible pendant que celui de l'appli est ouvert
                        if m == WM_RBUTTONUP { avec(|u| u.gele(i.pid)); } else { avec(|u| u.ferme_menu()); }
                    }
                }
                (Action::Clic(z @ Zone::Epinglee(_)), WM_RBUTTONUP) => { let b = avec(|u| u.barres.first().map(|b| b.hwnd)).flatten().unwrap_or(h); menu_contexte(b, Some(z.clone())); }
                (Action::Clic(Zone::Epinglee(c)), WM_MBUTTONUP) => nouvelle(c),
                // clic droit sur un fichier trouvé : montrer où il est rangé
                (Action::Lance(e), WM_RBUTTONUP) if avec(|u| u.menu.zone == Some(Zone::Recherche)).unwrap_or(false) && e.chemin.get(1..3) == Some(":\\") => {
                    avec(|u| u.ferme_menu());
                    lance("explorer.exe".into(), format!("/select,\"{}\"", e.chemin));
                }
                (Action::Fenetre(f), WM_MBUTTONUP) => execute(Action::Ferme(*f)),
                (_, WM_LBUTTONUP) => execute(a),
                _ => {}
            }
        }
        WM_MOUSEWHEEL => { avec(|u| u.molette((w.0 >> 16) as i16 as i32, None)); }
        WM_KEYDOWN => { if let Some(Some(e)) = avec(|u| u.touche_menu(VIRTUAL_KEY(w.0 as u16))) { execute(Action::Lance(e)); } }
        WM_CHAR => { if let Some(c) = char::from_u32(w.0 as u32) { avec(|u| u.tape(c)); } }
        // clic ailleurs : le menu se ferme, sauf si le clic vient de son propre bouton
        WM_ACTIVATE if w.0 & 0xFFFF == 0 => { avec(|u| if u.fige() && u.zone_souris().map(|z| z.1) != u.menu.zone { u.ferme_menu(); }); }
        WM_TROUVE => { avec(|u| u.cherche()); }
        WM_CLOSE => {}
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// Met devant la fenêtre choisie avec Alt+Tab.
unsafe fn alt_valide() {
    let Some(h) = avec(|u| u.alt_fin()).flatten() else { return };
    premier_plan(h);
    avec(|u| u.note_active(h));
}
/// Windows réserve le premier plan à l'appli active : on s'y rattache le temps de le donner.
unsafe fn premier_plan(h: HWND) {
    let h = applis::dialogue(h);
    if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
    if SetForegroundWindow(h).as_bool() && GetForegroundWindow() == h { return; }
    let (moi, lui) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
    if lui != 0 && lui != moi && AttachThreadInput(moi, lui, true).as_bool() {
        let _ = BringWindowToTop(h);
        let _ = SetForegroundWindow(h);
        let _ = AttachThreadInput(moi, lui, false);
    }
    if GetForegroundWindow() != h { SwitchToThisWindow(h, true); }
}
unsafe fn suite_ile(h: HWND, s: ile::Suite) {
    use ile::Suite::*;
    match s {
        Rien | Galerie => {}
        Capture => touches(&[VK_LWIN, VK_LSHIFT, VK_S]),
        Verrou => { let _ = windows::Win32::System::Shutdown::LockWorkStation(); }
        Claude => execute(Action::Terminal),
        Lance(c) => lance(c, String::new()),
        Clavier => prend_clavier(h),
        Rend(f) => { let f = applis::hw(f); if IsWindow(Some(f)).as_bool() { let _ = SetForegroundWindow(f); } }
    }
}
unsafe extern "system" fn p_ile(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        ile::WM_ILE_TIC => {
            ile::METRO.recu(); avec(|u| u.ile_tic()); }
        WM_TIMER => { avec(|u| u.ile_vie()); }
        WM_MOUSEMOVE => { avec(|u| u.ile_souris()); }
        // vidéo ou image déposée sur l'île : elle devient le fond
        WM_DROPFILES => {
            let d = HDROP(w.0 as *mut _);
            let v: Vec<String> = (0..DragQueryFileW(d, u32::MAX, None)).map(|i| { let mut b = [0u16; 2048]; DragQueryFileW(d, i, Some(&mut b)); wz(&b) }).filter(|f| fond::reconnu(f) || std::path::Path::new(f).is_dir()).collect();
            DragFinish(d);
            if !v.is_empty() { avec(|u| u.lien.lance(fond::ACTIVE, &v)); }
        }
        WM_LBUTTONDOWN => { avec(|u| u.ile_appui()); }
        WM_LBUTTONUP => { if let Some(s) = avec(|u| u.ile_lache()) { suite_ile(h, s); } }
        WM_CAPTURECHANGED => { avec(|u| u.ile_capture_perdue()); }
        WM_RBUTTONUP => menu_contexte(h, None),
        WM_MOUSEWHEEL => { avec(|u| u.ile_roule((w.0 >> 16) as i16 as i32, false)); }
        WM_MOUSEHWHEEL => { avec(|u| u.ile_roule((w.0 >> 16) as i16 as i32, true)); }
        WM_CHAR => { if let Some(c) = char::from_u32(w.0 as u32) { avec(|u| u.ile_tape(c)); } }
        WM_KEYDOWN => { if let Some(s) = avec(|u| u.ile_clavier(VIRTUAL_KEY(w.0 as u16))) { suite_ile(h, s); } }
        WM_ACTIVATE if w.0 & 0xFFFF == 0 && std::env::var_os("ILOTS_ESSAI").is_none() => { avec(|u| u.ile_inactive()); }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE => {}
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
unsafe extern "system" fn p_alt(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        bascule::WM_ALT_TIC => {
            bascule::METRO.recu(); avec(|u| u.alt_tic()); }
        WM_TIMER if w.0 == bascule::T_ATTENTE => { avec(|u| u.alt_montre()); }
        WM_TIMER if w.0 == bascule::T_GARDE => { if avec(|u| u.alt_perdu()).unwrap_or(false) { alt_valide(); } else { avec(|u| u.alt_vif()); } }
        WM_MBUTTONUP => { if let Some(Some(f)) = avec(|u| { u.alt_souris(false); u.alt_retire() }) { ferme_fenetre(f); } }
        WM_MOUSEMOVE => { avec(|u| u.alt_souris(false)); }
        WM_LBUTTONUP => { if avec(|u| u.alt_souris(true)).unwrap_or(false) { alt_valide(); } }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE => {}
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// Les aperçus laissent passer la souris vers le menu.
unsafe extern "system" fn p_vign(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCHITTEST { return LRESULT(HTTRANSPARENT as isize); }
    if m == WM_CLOSE { return LRESULT(0); }
    DefWindowProcW(h, m, w, l)
}

/// Ferme une fenêtre comme le ferait sa croix.
unsafe fn ferme_fenetre(h: isize) {
    let w = applis::hw(h);
    if let Err(e) = PostMessageW(Some(w), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)) {
        if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
            // appli lancée en administrateur : Windows bloque l'ordre, on passe par une autorisation
            let mut pid = 0;
            GetWindowThreadProcessId(w, Some(&mut pid));
            avec(|u| u.ferme_menu());
            std::thread::spawn(move || { let _ = ShellExecuteW(None, w!("runas"), w!("taskkill.exe"), &hs(&format!("/pid {pid}")), None, SW_HIDE); });
        }
        return;
    }
    avec(|u| u.retire_fenetre(h));
    // si l'appli demande « Enregistrer ? », sa question passe devant au lieu de rester cachée
    let c = CENTRE.get();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        unsafe { let _ = PostMessageW(Some(applis::hw(c)), WM_FERMEE, WPARAM(0), LPARAM(h)); }
    });
}
/// Quitte une appli pour de bon : ses fenêtres se ferment comme avec la croix, puis ce qui reste en arrière-plan s'arrête.
unsafe fn quitte_appli(cle: &str) {
    let Some(a) = avec(|u| u.appli(cle).cloned()).flatten() else { return };
    // dans un groupe, le menu reste ouvert pour en quitter plusieurs
    avec(|u| if !matches!(u.menu.zone, Some(Zone::Groupe(_))) { u.ferme_menu(); u.tait = u.zone_souris(); });
    let cibles = menage::cibles(&a);
    // Steam a son propre ordre d'arrêt, qui termine proprement les téléchargements
    if let Some(s) = cibles.iter().find(|c| c.1.to_lowercase().ends_with("\\steam.exe")) { lance(s.1.clone(), "-shutdown".into()); }
    else {
        for f in &a.fens { ferme_fenetre(f.h); }
        let av = !a.fens.is_empty();
        let c = CENTRE.get();
        std::thread::spawn(move || unsafe {
            menage::acheve(cibles, av);
            std::thread::sleep(Duration::from_millis(250));
            let _ = PostMessageW(Some(applis::hw(c)), WM_FERMEE, WPARAM(0), LPARAM(0));
        });
    }
}
const WM_FERMEE: u32 = WM_APP + 13;
unsafe fn nouvelle(c: &str) {
    let a = avec(|u| u.appli(c).cloned()).flatten();
    if let Some(a) = a { if let Some(e) = a.epingle.clone().or_else(|| applis::epingle_de(&a)) { applis::demarre(&e); } }
}
/// Menus où l'on tape : ils doivent recevoir le clavier, donc passer au premier plan.
unsafe fn ouvre_recherche(z: Zone) {
    let Some(Some(h)) = avec(|u| { u.bascule_recherche(z); u.menu.zone.is_some().then_some(u.menu.hwnd) }) else { return };
    prend_clavier(h);
}
unsafe fn prend_clavier(h: HWND) {
    if !SetForegroundWindow(h).as_bool() || GetForegroundWindow() != h {
        // Windows réserve le premier plan à l'appli active : on s'y rattache le temps de le prendre
        let (moi, lui) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
        if lui != 0 && lui != moi { let _ = AttachThreadInput(moi, lui, true); let _ = SetForegroundWindow(h); let _ = AttachThreadInput(moi, lui, false); }
    }
    let _ = SetFocus(Some(h));
}
/// Touche Windows seule : ouvre notre menu. Les combinaisons (Win+E, Win+D...) passent intactes.
mod touche_windows {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
    pub static ACTIF: AtomicBool = AtomicBool::new(false);
    static CIBLE: AtomicIsize = AtomicIsize::new(0);
    static SEULE: AtomicBool = AtomicBool::new(false);
    /// L'état réel du clavier : après un verrouillage, le relâchement de la touche ne nous parvient pas.
    unsafe fn win_bas() -> bool { GetAsyncKeyState(VK_LWIN.0 as i32) < 0 || GetAsyncKeyState(VK_RWIN.0 as i32) < 0 }
    static TID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    /// Retour de verrouillage ou de veille : plus rien d'enfoncé, et un crochet tout neuf (Windows retire en silence celui qu'il a trouvé trop lent).
    pub fn remet_a_zero() {
        for b in [&T_PRIS, &AU_CLAVIER, &E_PRIS, &S_PRIS, &SEULE, &ALT_OUVERT] { b.store(false, Relaxed); }
        AVALEE.store(0, Relaxed);
        unsafe { let _ = PostThreadMessageW(TID.load(Relaxed), WM_APP, WPARAM(0), LPARAM(0)); }
    }
    static E_PRIS: AtomicBool = AtomicBool::new(false);
    /// Win+E ouvre l'explorateur choisi.
    pub static WIN_E: AtomicBool = AtomicBool::new(false);
    pub const WM_EXPLORER: u32 = WM_APP + 14;
    /// Win+S ouvre notre recherche. Win+Maj+S, la capture d'écran, reste à Windows.
    pub static WIN_S: AtomicBool = AtomicBool::new(false);
    static S_PRIS: AtomicBool = AtomicBool::new(false);
    /// Win+T : la barre se parcourt au clavier, avec les flèches, Entrée et Échap.
    pub static WIN_T: AtomicBool = AtomicBool::new(false);
    static T_PRIS: AtomicBool = AtomicBool::new(false);
    pub static AU_CLAVIER: AtomicBool = AtomicBool::new(false);
    pub const WM_CLAVIER: u32 = WM_APP + 25;
    /// Notre Alt+Tab. Ctrl+Alt+Tab reste à Windows.
    pub static ALT_TAB: AtomicBool = AtomicBool::new(false);
    /// L'île est affichée : elle montre elle-même le volume, à la place de la bulle de Windows.
    pub static ILE: AtomicBool = AtomicBool::new(false);
    static ALT_OUVERT: AtomicBool = AtomicBool::new(false);
    static AVALEE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    pub const WM_RECHERCHE: u32 = WM_APP + 16;
    pub const WM_DEMARRER: u32 = WM_APP + 12;
    pub fn demarre(h: isize) {
        CIBLE.store(h, Relaxed);
        // un fil dédié : le clavier ne doit jamais attendre le dessin
        std::thread::spawn(|| unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            TID.store(GetCurrentThreadId(), Relaxed);
            let pose = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(clavier), GetModuleHandleW(None).ok().map(|m| m.into()), 0);
            let mut k = pose().ok();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                if m.message == WM_APP { if let Some(k) = k.take() { let _ = UnhookWindowsHookEx(k); } k = pose().ok(); continue; }
                DispatchMessageW(&m);
            }
        });
    }
    /// Vrai si la touche est pour nous : elle ne va pas plus loin.
    unsafe fn alt_tab(k: &KBDLLHOOKSTRUCT, bas: bool) -> bool {
        let v = VIRTUAL_KEY(k.vkCode as u16);
        if ILE.load(Relaxed) {
            let n = match v { VK_VOLUME_MUTE => 1, VK_VOLUME_DOWN => 2, VK_VOLUME_UP => 3, _ => 0 };
            if n > 0 { if bas { let _ = PostMessageW(Some(applis::hw(CIBLE.load(Relaxed))), ile::WM_ILE, WPARAM(n), LPARAM(0)); } return true; }
            // au relâchement, l'état du verrouillage est à jour
            if v == VK_CAPITAL && !bas { let _ = PostMessageW(Some(applis::hw(CIBLE.load(Relaxed))), ile::WM_ILE, WPARAM(4), LPARAM(0)); }
        }
        if bas && AU_CLAVIER.load(Relaxed) && !win_bas() {
            let n = match v { VK_LEFT | VK_UP => 1, VK_RIGHT | VK_DOWN | VK_TAB => 2, VK_RETURN | VK_SPACE => 3, _ => 4 };
            let _ = PostMessageW(Some(applis::hw(CIBLE.load(Relaxed))), WM_CLAVIER, WPARAM(n), LPARAM(0));
            if n == 4 { AU_CLAVIER.store(false, Relaxed); }
            // Échap est pour nous ; toute autre touche rend le clavier à l'appli et lui parvient
            if n < 4 || v == VK_ESCAPE { AVALEE.store(k.vkCode, Relaxed); return true; }
        }
        let envoie = |m: u32, w: usize| { let _ = PostMessageW(Some(applis::hw(CIBLE.load(Relaxed))), m, WPARAM(w), LPARAM(0)); };
        if !bas {
            if matches!(v, VK_LMENU | VK_RMENU | VK_MENU) { if ALT_OUVERT.swap(false, Relaxed) { envoie(bascule::WM_ALT_FIN, 0); } return false; }
            // le relâchement d'une touche qu'on a prise ne doit pas arriver seul à l'appli
            return AVALEE.compare_exchange(k.vkCode, 0, Relaxed, Relaxed).is_ok();
        }
        let mut ouvert = ALT_OUVERT.load(Relaxed);
        // le relâchement d'Alt s'est perdu (demande d'administrateur, verrouillage) : le panneau est déjà refermé
        if ouvert && GetAsyncKeyState(VK_MENU.0 as i32) >= 0 { ALT_OUVERT.store(false, Relaxed); ouvert = false; }
        let ordre = if v == VK_TAB && k.flags.0 & LLKHF_ALTDOWN.0 != 0 && ALT_TAB.load(Relaxed) && GetAsyncKeyState(VK_CONTROL.0 as i32) >= 0 && !win_bas() {
            usize::from(GetAsyncKeyState(VK_SHIFT.0 as i32) < 0)
        } else if ouvert {
            match v { VK_DELETE => 7, VK_ESCAPE => 2, VK_LEFT => 3, VK_RIGHT => 4, VK_UP => 5, VK_DOWN => 6, _ => return false }
        } else { return false };
        AVALEE.store(k.vkCode, Relaxed);
        if !ouvert {
            ALT_OUVERT.store(true, Relaxed);
            // sans cette touche neutre, l'appli croirait à un Alt seul et ouvrirait sa barre de menus
            touches(&[VIRTUAL_KEY(0xE8)]);
        }
        if ordre == 2 { ALT_OUVERT.store(false, Relaxed); }
        envoie(bascule::WM_ALT, ordre);
        true
    }
    unsafe extern "system" fn clavier(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if n == 0 && alt_tab(&*(l.0 as *const KBDLLHOOKSTRUCT), w.0 as u32 == WM_KEYDOWN || w.0 as u32 == WM_SYSKEYDOWN) { return LRESULT(1); }
        if n == 0 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.flags.0 & LLKHF_INJECTED.0 == 0 {
                let bas = w.0 as u32 == WM_KEYDOWN || w.0 as u32 == WM_SYSKEYDOWN;
                if let Some((pris, actif, msg)) = if k.vkCode == VK_E.0 as u32 { Some((&E_PRIS, &WIN_E, WM_EXPLORER)) } else if k.vkCode == VK_S.0 as u32 { Some((&S_PRIS, &WIN_S, WM_RECHERCHE)) } else if k.vkCode == VK_T.0 as u32 { Some((&T_PRIS, &WIN_T, WM_CLAVIER)) } else { None } {
                    let seul = [VK_CONTROL, VK_MENU, VK_SHIFT].iter().all(|v| GetAsyncKeyState(v.0 as i32) >= 0);
                    if bas && win_bas() && actif.load(Relaxed) && seul {
                        if !pris.swap(true, Relaxed) { SEULE.store(false, Relaxed); touches(&[VIRTUAL_KEY(0xE8)]); let _ = PostMessageW(Some(applis::hw(CIBLE.load(Relaxed))), msg, WPARAM(0), LPARAM(0)); }
                        return LRESULT(1);
                    }
                    if !bas && pris.swap(false, Relaxed) { return LRESULT(1); }
                }
            }
        }
        if n == 0 && ACTIF.load(Relaxed) {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            let win = k.vkCode == VK_LWIN.0 as u32 || k.vkCode == VK_RWIN.0 as u32;
            let bas = w.0 as u32 == WM_KEYDOWN || w.0 as u32 == WM_SYSKEYDOWN;
            // les touches simulées (dont les nôtres) ne comptent pas
            if k.flags.0 & LLKHF_INJECTED.0 == 0 {
                if win && bas { if !SEULE.load(Relaxed) { SEULE.store([VK_CONTROL, VK_MENU, VK_SHIFT].iter().all(|v| GetAsyncKeyState(v.0 as i32) >= 0), Relaxed); } }
                else if win { if SEULE.swap(false, Relaxed) {
                    // une touche sans effet glissée avant le relâchement : Windows n'ouvre pas son propre menu
                    touches(&[VIRTUAL_KEY(0xE8)]);
                    let _ = PostMessageW(Some(applis::hw(CIBLE.load(Relaxed))), WM_DEMARRER, WPARAM(0), LPARAM(0));
                } }
                else if bas { SEULE.store(false, Relaxed); }
            }
        }
        CallNextHookEx(None, n, w, l)
    }
}
unsafe fn execute(a: Action) {
    if a == Action::Clic(Zone::Ajouter) { ouvre_recherche(Zone::Ajouter); return; }
    if a == Action::Clic(Zone::Demarrer) && avec(|u| u.cfg.menu_demarrer).unwrap_or(false) { ouvre_recherche(Zone::Demarrer); return; }
    if a == Action::Clic(Zone::Recherche) && avec(|u| u.cfg.recherche).unwrap_or(false) { ouvre_recherche(Zone::Recherche); return; }
    if let Action::Energie(i) = a {
        if !avec(|u| u.arme(i)).unwrap_or(false) { return; }
        avec(|u| u.ferme_menu());
        match i {
            0 => lance("ms-settings:".into(), String::new()),
            1 => { let _ = windows::Win32::System::Shutdown::LockWorkStation(); }
            2 => { std::thread::spawn(|| { let _ = windows::Win32::System::Power::SetSuspendState(false, false, false); }); }
            i => lance("shutdown.exe".into(), format!("/{} /t 0", if i == 3 { "r" } else { "s" })),
        }
        return;
    }
    if let Action::Choisit(i) = a { avec(|u| u.choisit(i)); return; }
    let garde = matches!(a, Action::Rien | Action::Volet(_) | Action::Appareil(_) | Action::Decouvre | Action::Associe(_) | Action::Wifi(_) | Action::Valide | Action::Oeil | Action::Toutes | Action::Recopie(_) | Action::Efface(_) | Action::EffaceTout | Action::Quitte(_) | Action::Menage | Action::Coche(_) | Action::Balaie | Action::Reglage(_) | Action::Regle(_) | Action::Media(..) | Action::MuetDe(_) | Action::VolumeDe(_) | Action::Pause | Action::Suivant | Action::Precedent | Action::Position | Action::Volume | Action::Luminosite | Action::Tuile(0..=2) | Action::Muet | Action::Mois(_) | Action::Ferme(_) | Action::Clic(Zone::Cachees | Zone::Presse | Zone::Groupe(_)));
    if !garde { avec(|u| { u.ferme_menu(); u.tait = u.zone_souris(); }); }
    match a {
        Action::Lance(e) => applis::demarre(&e),
        Action::Fenetre(h) => applis::active(applis::hw(h)),
        Action::Ferme(h) => ferme_fenetre(h),
        Action::Ouvre(u) => lance(u, String::new()),
        Action::Gestionnaire | Action::Clic(Zone::Perf) => if let Some(g) = avec(|u| u.cfg.gestionnaire_des_taches.clone()) { lance(g, String::new()); },
        Action::Volet(n) => { avec(|u| u.volet(n)); }
        Action::Appareil(id) => { avec(|u| u.bt(sansfil::OrdreBt::Bascule(id))); }
        Action::Decouvre => { avec(|u| u.bt(sansfil::OrdreBt::Decouvre)); }
        Action::Associe(id) => { avec(|u| u.bt(sansfil::OrdreBt::Associe(id))); }
        Action::Wifi(n) => { if let Some((true, h)) = avec(|u| (u.wifi_choisit(&n), u.menu.hwnd)) { prend_clavier(h); } }
        Action::Oeil => { avec(|u| { u.mdp_vu = !u.mdp_vu; u.rafraichit(); }); }
        Action::Valide => { avec(|u| u.wifi_valide()); }
        Action::Recopie(i) => presse::recopie(i),
        Action::Efface(i) => { presse::oublie(i); avec(|u| u.rafraichit()); }
        Action::EffaceTout => { presse::vide(); avec(|u| u.rafraichit()); }
        Action::Toutes => { avec(|u| u.bascule_toutes()); }
        Action::Quitte(c) => quitte_appli(&c),
        Action::Menage => { avec(|u| u.menage_ouvre()); }
        Action::Coche(i) => { avec(|u| u.menage_coche(i)); }
        Action::Balaie => { avec(|u| u.menage_ferme()); }
        Action::Pause => { avec(|u| u.ordres.send(media::Ordre::Pause)); }
        Action::Suivant => { avec(|u| u.ordres.send(media::Ordre::Suivant)); }
        Action::Precedent => { avec(|u| u.ordres.send(media::Ordre::Precedent)); }
        Action::Media(id, k) => { avec(|u| u.ordres.send(media::Ordre::Pour(id, k))); }
        Action::MuetDe(c) => { activites::regle(c, activites::Reglage::Muet); avec(|u| u.rafraichit()); }
        Action::Reglage(i) => { avec(|u| u.reglage(i)); }
        Action::Fichier => lance("notepad.exe".into(), format!("\"{}\"", config::dossier().join("config.json").display())),
        Action::Muet => { avec(|u| { u.audio.muet(); u.maj_son(); u.rafraichit(); }); }
        Action::Terminal => { if let Some(d) = avec(|u| u.cfg.dossier_claude.clone()) { let (e, a) = rapides::commande_claude(&d); lance(e, a); } }
        Action::Tuile(i) => match rapides::TUILES[i].2 {
            "wifi" | "bluetooth" | "sombre" => { avec(|u| { rapides::bascule(&u.rap, &u.rapo, i); u.rafraichit(); }); }
            "projeter" => touches(&[VK_LWIN, VK_P]),
            "diffuser" => touches(&[VK_LWIN, VK_K]),
            u => lance(u.into(), String::new()),
        },
        Action::Mois(d) => { avec(|u| u.change_mois(d)); }
        Action::Clic(z) => match z {
            Zone::Demarrer => touches(&[VK_LWIN]),
            Zone::Recherche => touches(&[VK_LWIN, VK_S]),
            Zone::Reseau => lance("ms-settings:network-wifi".into(), String::new()),
            Zone::Batterie => lance("ms-settings:powersleep".into(), String::new()),
            Zone::Son => touches(&[VK_LCONTROL, VK_LWIN, VK_V]),
            Zone::Heure => touches(&[VK_LWIN, VK_N]),
            Zone::Ia => {
                let u = avec(|u| u.ia.lock().unwrap().iter().find(|x| !x.ouvrir.is_empty()).map(|x| x.ouvrir.clone())).flatten();
                if let Some(x) = u { lance(x, String::new()); }
            }
            Zone::Musique => {
                let r = avec(|u| {
                    let id = u.media.lock().unwrap().as_ref().map(|m| m.appli.clone())?;
                    let n = applis::radical(&id).to_lowercase();
                    let f = u.ep.iter().chain(&u.ouv).flat_map(|a| &a.fens).find(|f| f.aumid.eq_ignore_ascii_case(&id) || applis::radical(&f.exe).to_lowercase() == n).map(|f| f.h);
                    Some((id, f))
                }).flatten();
                match r { Some((_, Some(h))) => applis::active(applis::hw(h)), Some((id, None)) if !id.is_empty() && !id.contains(".exe") => lance(format!("shell:AppsFolder\\{id}"), String::new()), _ => {} }
            }
            Zone::Epinglee(c) | Zone::Ouverte(c) => {
                if GetKeyState(VK_SHIFT.0 as i32) < 0 { nouvelle(&c); return; }
                let Some(a) = avec(|u| u.appli(&c).cloned()).flatten() else { return };
                // réduite, une fenêtre peut rester « au premier plan » pour Windows : elle ne compte pas
                let fg = GetForegroundWindow();
                let fg = if IsIconic(fg).as_bool() { 0 } else { fg.0 as isize };
                if a.fens.is_empty() { nouvelle(&c); }
                else if a.fens.len() == 1 && a.fens[0].h == fg { let _ = ShowWindowAsync(applis::hw(fg), SW_MINIMIZE); }
                else if let Some(i) = a.fens.iter().position(|f| f.h == fg) { applis::active(applis::hw(a.fens[(i + 1) % a.fens.len()].h)); }
                else {
                    // la dernière utilisée est la plus haute dans la pile
                    let l = applis::toutes();
                    if let Some(h) = l.iter().find(|h| a.fens.iter().any(|f| f.h == h.0 as isize)) { applis::active(*h); }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

const DEMARRAGE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
unsafe fn au_demarrage() -> bool { RegGetValueW(HKEY_CURRENT_USER, DEMARRAGE, w!("Ilots"), RRF_RT_REG_SZ, None, None, None).is_ok() }
unsafe fn bascule_demarrage() {
    if au_demarrage() { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, DEMARRAGE, w!("Ilots")); return; }
    if let Ok(e) = std::env::current_exe() { ecrit_demarrage(&e); }
}
unsafe fn ecrit_demarrage(e: &std::path::Path) {
    let v: Vec<u16> = format!("\"{}\"", e.display()).encode_utf16().chain([0]).collect();
    let _ = RegSetKeyValueW(HKEY_CURRENT_USER, DEMARRAGE, w!("Ilots"), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2);
}
unsafe fn menu_contexte(h: HWND, z: Option<Zone>) {
    avec(|u| u.ferme_menu());
    let Ok(m) = CreatePopupMenu() else { return };
    let aj = |id: usize, t: &str, f: MENU_ITEM_FLAGS| unsafe { let _ = AppendMenuW(m, MF_STRING | f, id, &hs(t)); };
    let sep = || unsafe { let _ = AppendMenuW(m, MF_SEPARATOR, 0, None); };
    let cle = match &z { Some(Zone::Epinglee(c) | Zone::Ouverte(c)) => Some(c.clone()), _ => None };
    let app = cle.as_ref().and_then(|c| avec(|u| u.appli(c).cloned()).flatten());
    let groupes = avec(|u| u.groupes()).unwrap_or_default();
    let grp = match &z { Some(Zone::Groupe(g)) => Some(g.clone()), _ => None };
    const NOMS: [&str; 7] = ["Jeux", "Travail", "École", "Création", "Réseaux", "Musique", "Outils"];
    if let Some(g) = &grp {
        aj(0, g, MF_GRAYED);
        sep();
        if let Ok(s) = CreatePopupMenu() {
            for (i, n) in NOMS.iter().enumerate() { let _ = AppendMenuW(s, MF_STRING | if n == g { MF_CHECKED } else { MF_ENABLED }, 40 + i, &hs(n)); }
            let _ = AppendMenuW(m, MF_POPUP, s.0 as usize, w!("Renommer"));
        }
        aj(50, "Dissocier le groupe", MF_ENABLED);
    } else if let Some(a) = &app {
        aj(1, &a.nom, MF_ENABLED);
        sep();
        if a.epingle.is_some() { aj(2, "Détacher de la barre", MF_ENABLED);
            let dans = a.epingle.as_ref().map(|e| e.groupe.clone()).unwrap_or_default();
            if let Ok(s) = CreatePopupMenu() {
                for (i, g) in groupes.iter().enumerate().take(9) { let _ = AppendMenuW(s, MF_STRING | if *g == dans { MF_CHECKED } else { MF_ENABLED }, 30 + i, &hs(g)); }
                if !groupes.is_empty() { let _ = AppendMenuW(s, MF_SEPARATOR, 0, None); }
                let _ = AppendMenuW(s, MF_STRING, 29, w!("Nouveau groupe"));
                let _ = AppendMenuW(m, MF_POPUP, s.0 as usize, w!("Mettre dans un groupe"));
            }
            if !dans.is_empty() { aj(28, "Sortir du groupe", MF_ENABLED); }
        } else { aj(2, "Épingler à la barre", MF_ENABLED); }
        if !a.fens.is_empty() { sep(); aj(5, if a.fens.len() > 1 { "Fermer toutes les fenêtres" } else { "Fermer la fenêtre" }, MF_ENABLED); }
    } else {
        aj(10, "Gestionnaire des tâches", MF_ENABLED);
        aj(11, "Réglages…", MF_ENABLED);
        aj(12, "Relire les réglages", MF_ENABLED);
        sep();
        aj(20, "Île en haut de l'écran", if avec(|u| u.cfg.ile).unwrap_or(true) { MF_CHECKED } else { MF_ENABLED });
        if avec(|u| u.cfg.ile).unwrap_or(false) { aj(21, "Garder l'île par-dessus une fenêtre agrandie", if avec(|u| u.cfg.ile_agrandie).unwrap_or(false) { MF_CHECKED } else { MF_ENABLED }); }
        aj(22, "Fonds d'écran animés…", MF_ENABLED);
        aj(18, "Îlots groupés au centre", if avec(|u| u.cfg.centree).unwrap_or(true) { MF_CHECKED } else { MF_ENABLED });
        sep();
        aj(19, "Lancer Claude Code", MF_ENABLED);
        aj(13, "Dossier des IA", MF_ENABLED);
        aj(14, "Brancher Claude Code", MF_ENABLED);
        sep();
        aj(15, "Lancer au démarrage de Windows", if au_demarrage() { MF_CHECKED } else { MF_ENABLED });
        aj(17, "Désinstaller", MF_ENABLED);
        aj(16, "Quitter et rendre la barre Windows", MF_ENABLED);
    }
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let _ = SetForegroundWindow(h);
    let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_CENTERALIGN, p.x, p.y - 12, None, h, None).0;
    let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(m);
    let c = cle.unwrap_or_default();
    let maj = || { avec(|u| { u.maj_fenetres(); u.dessine_barres(); }); };
    match r {
        1 => nouvelle(&c),
        2 => { avec(|u| u.epingle(&c)); maj(); }
        28 => { avec(|u| u.groupe_appli(&c, Some(""))); }
        29 => { avec(|u| u.groupe_appli(&c, None)); }
        30..=38 => { if let Some(g) = groupes.get(r as usize - 30) { avec(|u| u.groupe_appli(&c, Some(g))); } }
        40..=46 => { if let Some(g) = &grp { avec(|u| u.renomme_groupe(g, NOMS[r as usize - 40])); } }
        50 => { if let Some(g) = &grp { avec(|u| u.renomme_groupe(g, "")); } }
        5 => if let Some(a) = app { for f in a.fens { ferme_fenetre(f.h); } },
        10 => execute(Action::Gestionnaire),
        11 => if let Some(h) = avec(|u| { u.ouvre_reglages(); u.menu.hwnd }) { prend_clavier(h); },
        12 => relit(),
        13 => lance(config::dossier().join("ia").display().to_string(), String::new()),
        14 => { let r = ia::branche_claude(); let (t, i) = match r { Ok(t) => (t, MB_ICONINFORMATION), Err(t) => (t, MB_ICONWARNING) }; MessageBoxW(None, &hs(&t), w!("Îlots"), i | MB_SETFOREGROUND); }
        15 => bascule_demarrage(),
        16 => quitte(),
        17 => desinstalle(),
        18 => { avec(|u| { u.cfg.centree = !u.cfg.centree; if u.cfg_ok { config::ecrit(&u.cfg); } u.redessine_tout(); }); }
        19 => execute(Action::Terminal),
        22 => { avec(|u| u.lien.lance(fond::GALERIE, &[])); }
        21 => { avec(|u| { u.cfg.ile_agrandie = !u.cfg.ile_agrandie; if u.cfg_ok { config::ecrit(&u.cfg); } u.verifie_jeu(); }); }
        20 => { avec(|u| { u.cfg.ile = !u.cfg.ile; if u.cfg_ok { config::ecrit(&u.cfg); } u.verifie_jeu(); }); }
        _ => {}
    }
}
unsafe fn relit() {
    let (c, ok) = config::lit();
    if !ok { MessageBoxW(None, w!("Le fichier config.json contient une erreur. Les réglages actuels sont conservés."), w!("Îlots"), MB_ICONWARNING | MB_SETFOREGROUND); return; }
    let zone_avant = avec(|u| {
        let z = u.cfg.applis_cachees;
        if u.cfg.police != c.police { if let Ok(mut g) = gfx::Gfx::new(&c.police) { g.generation = u.g.generation + 1; u.g = g; } }
        u.cfg = c.clone(); u.cfg_ok = true;
        for b in &mut u.barres { b.s = None; b.bande.oublie(); b.visible = false; }
        u.maj_fenetres();
        z
    }).unwrap_or(false);
    if c.applis_cachees && !zone_avant { DEPART.set(Some(Instant::now())); zone::cree(centre()); } else if !c.applis_cachees && zone_avant { zone::detruit(); }
    refait_ecrans();
}
