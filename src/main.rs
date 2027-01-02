#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn, clippy::missing_safety_doc)]
//! Îlots : une barre des tâches en verre sombre pour Windows.
//!
//! Les dossiers forment des couches, chacune ne connaissant que les précédentes :
//! `socle` (formats, fichiers, réglages), `systeme` (Windows), `applis`, `releves` (ce qu'on mesure), `dessin`,
//! `fond` (le sous-processus des fonds animés), `barre`, `repos` (l'écran de veille), `menus`, `bascule` (Alt+Tab), `ile`, puis `app` qui relie tout.
mod socle { pub mod config; pub mod fichiers; pub mod formats; }
mod systeme {
    pub mod animation; pub mod barre_windows; pub mod crochet; pub mod fenetres; pub mod http; pub mod image;
    pub mod installation; pub mod menu_windows; pub mod nos_fenetres; pub mod processus; pub mod zone_cachee;
}
mod applis;
mod releves;
mod dessin { pub mod controles; pub mod essais; pub mod gfx; pub mod miniatures; pub mod pictos; }
mod fond;
mod barre;
mod repos;
mod menus;
mod bascule;
mod ile;
mod app;
mod demo;
use app::*;
use applis::{cle_epingle, importe_epingles, meme_appli, Icones};
use releves::{ia, Releves};
use socle::{config::*, fichiers::journal};
use std::time::Instant;
use systeme::{animation::lit_anime, barre_windows, crochet, fenetres::hw, installation::*, menu_windows, nos_fenetres::*, zone_cachee};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::RegisterPowerSettingNotification;
use windows::Win32::System::RemoteDesktop::WTSRegisterSessionNotification;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let premier = args.first().map(String::as_str).unwrap_or("");
    // appelé par Claude Code à chaque réponse : rien d'autre ne doit démarrer
    if premier == "--ligne-etat" { ia::ligne_etat(); return; }
    std::panic::set_hook(Box::new(|i| journal(&format!("erreur interne : {i}"))));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if !commande(premier, args.get(1..).unwrap_or_default()) { barre(premier, args.get(1)); }
    }
}
/// Arguments qui font autre chose que lancer la barre. Faux si `a` n'en est pas un.
unsafe fn commande(a: &str, suite: &[String]) -> bool {
    match a {
        "--gardien" => barre_windows::gardien(suite.first().and_then(|p| p.parse().ok()).unwrap_or(0)),
        "--restaurer" => barre_windows::rend(true),
        "--fond" => { menus_sombres(); fond::processus::processus(suite); }
        "--menu-windows" | "--proprietes" => if let Some(q) = suite.first() { menu_windows::affiche(q, a == "--proprietes"); },
        "--quitter" => { poste(CLASSE_CENTRE, WM_CLOSE, 0, 0); }
        "--brancher-claude" => println!("{}", ia::branche_claude().unwrap_or_else(|e| e)),
        "--fond-essai" => fond::processus::essai(suite.first().map(String::as_str).unwrap_or(""), suite.get(1..).unwrap_or_default()),
        "--ascii-essai" => {
            let s = |i: usize| suite.get(i).map(String::as_str).unwrap_or("");
            let instants: Vec<f64> = suite.iter().skip(4).filter_map(|t| t.parse().ok()).collect();
            fond::processus::essai_ascii(s(0), s(1), s(2).parse().unwrap_or(1920), s(3).parse().unwrap_or(1080), &instants);
        }
        _ => return false,
    }
    true
}
/// La barre elle-même. L'ordre compte : chaque étape s'appuie sur les précédentes.
unsafe fn barre(argument: &str, dossier: Option<&String>) {
    let demo = argument == "--demo";
    if argument.is_empty() && propose_installation() { return; }
    // une seule barre à la fois ; le verrou n'est jamais fermé, il tient jusqu'à la fin du processus
    let _verrou = CreateMutexW(None, true, w!("Local\\IlotsUnique"));
    if !demo && GetLastError() == ERROR_ALREADY_EXISTS {
        // déjà lancée : c'est qu'on cherche son interface
        if argument.is_empty() {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            poste(CLASSE_CENTRE, WM_REGLAGES, 0, 0);
        }
        return;
    }
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    menus_sombres();
    classes();
    let (mut cfg, cfg_ok) = lit();
    if !demo && migre(&mut cfg) && cfg_ok { ecrit(&cfg); }
    let g = match dessin::gfx::Gfx::new(&cfg.police) {
        Ok(g) => g,
        Err(e) => {
            journal(&format!("Direct2D indisponible : {e}"));
            MessageBoxW(None, w!("Îlots ne peut pas dessiner sur ce PC (Direct2D indisponible)."), w!("Îlots"), MB_ICONERROR);
            return;
        }
    };
    // le centre d'abord : les fils lui parlent
    let c = cree(CLASSE_CENTRE, w!("Îlots"), WS_EX_TOOLWINDOW);
    let h = c.0 as isize;
    hors(|x| x.centre.set(h));
    let reveil = move || { let _ = PostMessageW(Some(hw(h)), WM_REVEIL, WPARAM(0), LPARAM(0)); };
    let dessus = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let couche = dessus | WS_EX_LAYERED;
    let menu = menus::Menu::neuf(cree(CLASSE_MENU, w!(""), couche), cree(CLASSE_VIGNETTES, w!(""), dessus));
    let alt = bascule::Alt::new(cree(CLASSE_ALT, w!(""), couche), cree(CLASSE_VIGNETTES, w!(""), couche), cree(CLASSE_VIGNETTES, w!(""), dessus));
    let mut ile = ile::Ile::new(cree(CLASSE_ILE, w!(""), couche | WS_EX_ACCEPTFILES));
    let icones = Icones::new(reveil);
    if demo { demo::joue(Ui::neuve(cfg, false, g, icones, Releves::muets(), menu, ile, alt), dossier.map(String::as_str).unwrap_or("")); return; }

    let releves = Releves::demarre(&cfg, reveil);
    ile.reprend();
    installe(Ui::neuve(cfg, cfg_ok, g, icones, releves, menu, ile, alt));
    avec(|u| { u.ajuste_ecrans(); u.releves.maj_pc(); u.maj_applis(); u.maj_tourne(true); });

    // le gardien avant tout : à partir d'ici, tout arrêt rend la barre de Windows
    let Some(gardien) = barre_windows::lance_gardien() else { journal("gardien impossible à lancer, on s'arrête là"); return };
    hors(|x| x.gardien.set(gardien.0 as isize));
    barre_windows::masque();
    reserve();
    if avec(|u| u.cfg.applis_cachees) == Some(true) { hors(|x| x.depart.set(Some(Instant::now()))); zone_cachee::cree(c); }
    ecoute(c);
    SetTimer(Some(c), T_LENT, 1000, None);
    avec(|u| { u.verifie_jeu(); u.dessine_barres(); });
    lit_anime();
    raconte(argument);
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
}
/// S'abonne à tout ce que Windows peut nous apprendre.
unsafe fn ecoute(c: HWND) {
    hors(|x| { x.m_shell.set(RegisterWindowMessageW(w!("SHELLHOOK"))); x.m_barre.set(RegisterWindowMessageW(w!("TaskbarCreated"))); });
    let _ = RegisterShellHookWindow(c);
    let f = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(evenement), 0, 0, f);
    SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, None, Some(evenement), 0, 0, f);
    suit_premier(GetForegroundWindow());
    surveille_explorer();
    crochet::demarre(c.0 as isize);
    let _ = WTSRegisterSessionNotification(c, 0);
    let _ = RegisterPowerSettingNotification(HANDLE(c.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
}
/// Au journal : comment on a démarré, et si on le fera encore demain.
unsafe fn raconte(argument: &str) {
    match argument {
        "--relance" => journal("relancée par le gardien"),
        "--auto" => journal(&format!("démarrée avec Windows, {} s après l'allumage", GetTickCount64() / 1000)),
        _ => journal("démarrée"),
    }
    let t = if !inscrit() { "non" } else if demarrage_bloque() { "désactivé dans le Gestionnaire des tâches" } else { "oui" };
    journal(&format!("démarrage avec Windows : {t}"));
}
/// Ce qui ne se fait qu'une fois, après une installation ou une mise à jour. Vrai si les réglages ont changé.
unsafe fn migre(cfg: &mut Config) -> bool {
    let mut change = false;
    if cfg.epingles.is_none() || cfg.reprise < 3 {
        // la première version oubliait les applis du Store : on reprend tout, sans perdre les ajouts faits depuis
        let mut l = importe_epingles();
        for e in cfg.epingles.take().unwrap_or_default() { if !l.iter().any(|x| cle_epingle(x) == cle_epingle(&e) || meme_appli(x, &e)) { l.push(e); } }
        (cfg.epingles, cfg.reprise, change) = (Some(l), 3, true);
    }
    // explorateur WinRust installé : il prend la place de celui de Windows dans la barre
    let nv = format!("{}\\winrust-files\\rs-files.exe", std::env::var("ProgramFiles").unwrap_or_default());
    if !cfg.explorateur_vu && std::path::Path::new(&nv).exists() {
        let e = Epingle { nom: "Explorateur WinRust".into(), exe: nv.clone(), ..Default::default() };
        let l = cfg.epingles.get_or_insert_with(Vec::new);
        l.retain(|x| !x.exe.eq_ignore_ascii_case(&nv));
        match l.iter().position(|x| x.exe.to_lowercase().ends_with("\\explorer.exe")) { Some(i) => l[i] = e, None => l.insert(0, e) }
        (cfg.explorateur, cfg.explorateur_vu, change) = (nv, true, true);
    }
    if !cfg.raccourci_claude { ia::raccourci_claude(&cfg.dossier_claude); (cfg.raccourci_claude, change) = (true, true); }
    change
}
