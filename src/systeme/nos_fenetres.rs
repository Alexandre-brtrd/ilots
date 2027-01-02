//! Registre de nos fenêtres : classes, messages, minuteries, et les petites aides communes aux procédures.
use crate::socle::formats::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

// ---- classes ----
/// Reçoit tout ce qui ne vise pas une fenêtre visible. Seule à répondre à WM_CLOSE : elle quitte Îlots.
pub const CLASSE_CENTRE: PCWSTR = w!("IlotsCentre");
pub const CLASSE_BARRE: PCWSTR = w!("IlotsBarre");
pub const CLASSE_MENU: PCWSTR = w!("IlotsMenu");
/// Aperçus du menu, aperçus et cadre d'Alt+Tab.
pub const CLASSE_VIGNETTES: PCWSTR = w!("IlotsVignettes");
pub const CLASSE_ALT: PCWSTR = w!("IlotsAlt");
pub const CLASSE_ILE: PCWSTR = w!("IlotsIle");
/// Écran de veille : le fond, et ce qui change par-dessus.
pub const CLASSE_REPOS: PCWSTR = w!("IlotsRepos");
pub const CLASSE_PRESSE: PCWSTR = w!("IlotsPresse");
/// Même nom que la barre de Windows : les applis y envoient leur icône.
pub const CLASSE_ZONE: PCWSTR = w!("Shell_TrayWnd");
/// Sous-processus des fonds.
pub const CLASSE_FOND: PCWSTR = w!("IlotsFond");
pub const CLASSE_TOILE: PCWSTR = w!("IlotsToile");
pub const CLASSE_GALERIE: PCWSTR = w!("IlotsGalerie");

// ---- messages : prochain numéro libre, +30 ----
/// Fil du crochet clavier : repose le crochet.
pub const M_REPOSE: u32 = WM_APP;
/// Centre et menu : un relevé a changé.
pub const WM_REVEIL: u32 = WM_APP + 1;
/// Fenêtre du presse-papiers : recopie l'élément `w`.
pub const M_RECOPIE: u32 = WM_APP + 1;
/// Barres : nouvelles de Windows sur la place réservée.
pub const WM_BARRE_APPLI: u32 = WM_APP + 2;
/// Centre : une icône de la zone cachée a changé.
pub const WM_ZONE: u32 = WM_APP + 9;
pub const WM_DEMARRER: u32 = WM_APP + 12;
/// Centre : une fenêtre qu'on a fermée devrait l'être ; `l` la désigne.
pub const WM_FERMEE: u32 = WM_APP + 13;
pub const WM_EXPLORER: u32 = WM_APP + 14;
/// Menu : le catalogue ou les noms de fichiers ont avancé.
pub const WM_TROUVE: u32 = WM_APP + 15;
pub const WM_RECHERCHE: u32 = WM_APP + 16;
/// Centre : touche d'Alt+Tab. 0 suivant, 1 précédent, 2 annuler, 3 à 6 flèches, 7 fermer.
pub const WM_ALT: u32 = WM_APP + 17;
pub const WM_ALT_FIN: u32 = WM_APP + 18;
pub const WM_ALT_TIC: u32 = WM_APP + 19;
/// Centre : 1 muet, 2 moins, 3 plus, 4 verrouillage majuscules.
pub const WM_ILE: u32 = WM_APP + 20;
pub const WM_ILE_TIC: u32 = WM_APP + 21;
/// Sous-processus des fonds : un ordre, dans `w`.
pub const WM_FOND: u32 = WM_APP + 22;
pub const WM_BANDE: u32 = WM_APP + 23;
/// Centre, chaque seconde, venu des fonds : pause dans `w`, images par seconde dans `l`.
pub const WM_FOND_ETAT: u32 = WM_APP + 24;
/// Centre : barre parcourue au clavier. 0 entrée, 1 précédent, 2 suivant, 3 valider, 4 sortir.
pub const WM_CLAVIER: u32 = WM_APP + 25;
/// Centre, venu des fonds : allumé (1) ou éteint (0) depuis la galerie.
pub const WM_FOND_ALLUME: u32 = WM_APP + 26;
/// Centre : une seconde copie vient d'être lancée, on montre les réglages.
pub const WM_REGLAGES: u32 = WM_APP + 27;
pub const WM_REPOS_TIC: u32 = WM_APP + 28;
/// Centre : une touche vient de mettre fin à l'écran de veille.
pub const WM_REPOS: u32 = WM_APP + 29;

// ---- ordres aux fonds (6 : libre) ----
pub const ACTIVE: usize = 1;
pub const ARRETE: usize = 2;
pub const SUIVANT: usize = 3;
pub const PRECEDENT: usize = 4;
pub const GALERIE: usize = 5;
pub const SOURIS: usize = 7;
pub const REPEINT: usize = 8;
pub const DEPOSE: usize = 9;
/// Une fenêtre a changé de forme : c'est le moment de regarder si le bureau est couvert.
pub const REGARDE: usize = 10;

// ---- minuteries, par fenêtre ----
/// Barre : la souris est dessus, ou un menu est ouvert.
pub const T_SURVOL: usize = 1;
/// Barre : la fenêtre agrandie est posée, on relit sa couleur.
pub const T_TEINTE: usize = 4;
/// Centre : le battement, chaque seconde.
pub const T_LENT: usize = 2;
/// Centre : les écrans ont changé.
pub const T_ECRANS: usize = 9;
/// Centre : titres et fenêtres annoncés par Windows, regroupés.
pub const T_SHELL: usize = 10;
pub const T_ANIME: usize = 3;
/// Alt+Tab : un appui bref ne montre rien ; puis on surveille le relâchement d'Alt.
pub const T_ATTENTE: usize = 1;
pub const T_GARDE: usize = 2;
pub const T_VIE: usize = 1;
/// Fenêtres qui n'en ont qu'une : presse-papiers, fonds.
pub const T_SEUL: usize = 1;

// ---- aides ----
pub unsafe fn inscrit_classe(c: &WNDCLASSW) {
    let cur = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
    RegisterClassW(&WNDCLASSW { hInstance: GetModuleHandleW(None).unwrap().into(), hCursor: cur, ..*c });
}
pub unsafe fn cree(classe: PCWSTR, nom: PCWSTR, style: WINDOW_EX_STYLE) -> HWND {
    let hi = GetModuleHandleW(None).unwrap();
    CreateWindowExW(style, classe, nom, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None).unwrap_or_default()
}
/// Barre, menu, île et Alt+Tab : un clic ne leur donne pas le focus, et Alt+F4 ne les ferme pas.
pub fn commun(m: u32) -> Option<LRESULT> {
    match m { WM_MOUSEACTIVATE => Some(LRESULT(MA_NOACTIVATE as isize)), WM_CLOSE => Some(LRESULT(0)), _ => None }
}
/// Position de la souris, rangée dans `lParam`.
pub fn xy(l: LPARAM) -> (i32, i32) { (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32) }
pub fn molette(w: WPARAM) -> i32 { (w.0 >> 16) as i16 as i32 }
pub fn caractere(w: WPARAM) -> Option<char> { char::from_u32(w.0 as u32) }
/// Repasse au-dessus des autres sans prendre le focus.
pub unsafe fn au_dessus(h: HWND, plus: SET_WINDOW_POS_FLAGS) {
    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | plus);
}
/// Fichiers lâchés sur une fenêtre.
pub unsafe fn fichiers_deposes(w: WPARAM) -> Vec<String> {
    let d = HDROP(w.0 as *mut _);
    let v = (0..DragQueryFileW(d, u32::MAX, None)).map(|i| {
        let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
        DragQueryFileW(d, i, Some(&mut b));
        wz(&b)
    }).collect();
    DragFinish(d);
    v
}
/// Envoie des chemins aux fonds, un par message. Faux dès que l'un d'eux n'est pas passé dans le délai.
pub unsafe fn envoie_chemins(h: HWND, ordre: usize, fichiers: &[String], delai: u32) -> bool {
    fichiers.iter().all(|f| {
        let mut u: Vec<u16> = f.encode_utf16().collect();
        let d = COPYDATASTRUCT { dwData: ordre, cbData: (u.len() * 2) as u32, lpData: u.as_mut_ptr() as _ };
        SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, delai, None).0 != 0
    })
}
/// Poste un message à la première fenêtre de cette classe, dans n'importe quel processus.
pub unsafe fn poste(classe: PCWSTR, m: u32, w: usize, l: isize) {
    if let Ok(h) = FindWindowW(classe, None) { let _ = PostMessageW(Some(h), m, WPARAM(w), LPARAM(l)); }
}
/// Menus contextuels sombres, comme ceux de Windows 11 en mode sombre.
pub unsafe fn menus_sombres() {
    let Ok(l) = LoadLibraryW(w!("uxtheme.dll")) else { return };
    if let Some(f) = GetProcAddress(l, PCSTR(135 as *const u8)) { let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f); f(2); }
    if let Some(f) = GetProcAddress(l, PCSTR(136 as *const u8)) { let f: unsafe extern "system" fn() = std::mem::transmute(f); f(); }
}
