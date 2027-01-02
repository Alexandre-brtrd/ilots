//! Crochet clavier, sur son propre fil : touche Windows seule, Win+E, Win+S, Win+T, Alt+Tab et touches de volume.
//! Il ne fait que lire des drapeaux et poster des messages : plus lent, Windows le retirerait en silence.
use super::{fenetres::hw, nos_fenetres::*, processus::touches};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Ce que la barre veut prendre à cet instant. Tout est faux tant qu'elle n'a pas battu une fois, et pendant un jeu.
#[derive(Default)]
pub struct Voulu {
    /// Touche Windows seule : notre menu. Les combinaisons (Win+D...) passent intactes.
    pub win: bool,
    /// Win+E ouvre l'explorateur choisi.
    pub e: bool,
    /// Win+S ouvre notre recherche. Win+Maj+S, la capture d'écran, reste à Windows.
    pub s: bool,
    /// Win+T : la barre se parcourt au clavier, avec les flèches, Entrée et Échap.
    pub t: bool,
    /// Notre Alt+Tab. Ctrl+Alt+Tab reste à Windows.
    pub alt_tab: bool,
    /// L'île est affichée : elle montre elle-même le volume, à la place de la bulle de Windows.
    pub volume: bool,
}
struct Crochet {
    cible: AtomicIsize, fil: AtomicU32,
    // voulu par la barre
    win: AtomicBool, e: AtomicBool, s: AtomicBool, t: AtomicBool, alt_tab: AtomicBool, volume: AtomicBool, parcours: AtomicBool,
    // frappe en cours
    seule: AtomicBool, e_pris: AtomicBool, s_pris: AtomicBool, t_pris: AtomicBool, alt_ouvert: AtomicBool, avalee: AtomicU32,
    // écran de veille : gardé, et touche qui l'a fermé
    garde: AtomicBool, reveil: AtomicU32,
}
const NON: AtomicBool = AtomicBool::new(false);
static K: Crochet = Crochet {
    cible: AtomicIsize::new(0), fil: AtomicU32::new(0),
    win: NON, e: NON, s: NON, t: NON, alt_tab: NON, volume: NON, parcours: NON,
    seule: NON, e_pris: NON, s_pris: NON, t_pris: NON, alt_ouvert: NON, avalee: AtomicU32::new(0),
    garde: NON, reveil: AtomicU32::new(0),
};
/// Touche sans effet : glissée au bon moment, elle empêche Windows d'ouvrir son menu et les applis leur barre de menus.
const NEUTRE: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

pub fn veut(v: Voulu) {
    for (a, b) in [(&K.win, v.win), (&K.e, v.e), (&K.s, v.s), (&K.t, v.t), (&K.alt_tab, v.alt_tab), (&K.volume, v.volume)] { a.store(b, Relaxed); }
}
/// La barre est parcourue au clavier : flèches, Entrée et Échap sont pour elle.
pub fn parcours(oui: bool) { K.parcours.store(oui, Relaxed); }
/// L'écran de veille est affiché : la première touche le ferme, sans arriver à l'appli cachée dessous.
pub fn garde(oui: bool) { K.garde.store(oui, Relaxed); }
/// Volume et lecture : elles ne mettent pas fin à la veille.
fn de_musique(v: VIRTUAL_KEY) -> bool { (VK_VOLUME_MUTE.0..=VK_MEDIA_PLAY_PAUSE.0).contains(&v.0) }
/// Une touche ou un bouton est enfoncé, musique à part : au cas où Windows aurait retiré notre crochet.
pub unsafe fn touche_tenue() -> bool { (1..255u16).map(VIRTUAL_KEY).any(|v| !de_musique(v) && enfoncee(v)) }
/// Retour de verrouillage ou de veille : plus rien d'enfoncé, et un crochet tout neuf (Windows retire en silence celui qu'il a trouvé trop lent).
pub fn remet_a_zero() {
    for b in [&K.t_pris, &K.parcours, &K.e_pris, &K.s_pris, &K.seule, &K.alt_ouvert, &K.garde] { b.store(false, Relaxed); }
    K.avalee.store(0, Relaxed);
    K.reveil.store(0, Relaxed);
    unsafe { let _ = PostThreadMessageW(K.fil.load(Relaxed), M_REPOSE, WPARAM(0), LPARAM(0)); }
}
pub fn demarre(h: isize) {
    K.cible.store(h, Relaxed);
    // un fil dédié : le clavier ne doit jamais attendre le dessin
    std::thread::spawn(|| unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        K.fil.store(GetCurrentThreadId(), Relaxed);
        let pose = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(clavier), GetModuleHandleW(None).ok().map(|m| m.into()), 0);
        let mut k = pose().ok();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == M_REPOSE { if let Some(k) = k.take() { let _ = UnhookWindowsHookEx(k); } k = pose().ok(); continue; }
            DispatchMessageW(&m);
        }
    });
}
unsafe fn envoie(m: u32, w: usize) { let _ = PostMessageW(Some(hw(K.cible.load(Relaxed))), m, WPARAM(w), LPARAM(0)); }
unsafe fn enfoncee(v: VIRTUAL_KEY) -> bool { GetAsyncKeyState(v.0 as i32) < 0 }
/// L'état réel du clavier : après un verrouillage, le relâchement de la touche ne nous parvient pas.
unsafe fn win_bas() -> bool { enfoncee(VK_LWIN) || enfoncee(VK_RWIN) }
unsafe fn sans_autre() -> bool { ![VK_CONTROL, VK_MENU, VK_SHIFT].iter().any(|v| enfoncee(*v)) }

unsafe extern "system" fn clavier(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n == 0 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let (v, bas) = (VIRTUAL_KEY(k.vkCode as u16), matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN));
        if reveille(k, v, bas) { return LRESULT(1); }
        if volume(v, bas) || parcourt(v, bas) || alt_tab(k, v, bas) { return LRESULT(1); }
        // pour la touche Windows, les frappes simulées (dont les nôtres) ne comptent pas
        if k.flags.0 & LLKHF_INJECTED.0 == 0 {
            if raccourci(v, bas) { return LRESULT(1); }
            if K.win.load(Relaxed) { touche_windows(v, bas); }
        }
    }
    CallNextHookEx(None, n, w, l)
}
// Chaque fonction rend vrai si la touche est pour nous : elle ne va pas plus loin.
unsafe fn reveille(k: &KBDLLHOOKSTRUCT, v: VIRTUAL_KEY, bas: bool) -> bool {
    // tenue enfoncée, elle se répète : on l'avale jusqu'à son relâchement
    if K.reveil.load(Relaxed) == k.vkCode { if !bas { K.reveil.store(0, Relaxed); } return true; }
    if !K.garde.load(Relaxed) { return false; }
    if de_musique(v) { return false; }
    // relâchement d'une touche enfoncée avant la veille : il doit arriver
    if !bas { return false; }
    K.garde.store(false, Relaxed);
    K.reveil.store(k.vkCode, Relaxed);
    envoie(WM_REPOS, 0);
    true
}
unsafe fn volume(v: VIRTUAL_KEY, bas: bool) -> bool {
    if !K.volume.load(Relaxed) { return false; }
    let n = match v { VK_VOLUME_MUTE => 1, VK_VOLUME_DOWN => 2, VK_VOLUME_UP => 3, _ => 0 };
    if n > 0 { if bas { envoie(WM_ILE, n); } return true; }
    // au relâchement, l'état du verrouillage est à jour
    if v == VK_CAPITAL && !bas { envoie(WM_ILE, 4); }
    false
}
unsafe fn parcourt(v: VIRTUAL_KEY, bas: bool) -> bool {
    if !bas || !K.parcours.load(Relaxed) || win_bas() { return false; }
    let n = match v { VK_LEFT | VK_UP => 1, VK_RIGHT | VK_DOWN | VK_TAB => 2, VK_RETURN | VK_SPACE => 3, _ => 4 };
    envoie(WM_CLAVIER, n);
    if n == 4 { K.parcours.store(false, Relaxed); }
    // Échap est pour nous ; toute autre touche rend le clavier à l'appli et lui parvient
    if n == 4 && v != VK_ESCAPE { return false; }
    K.avalee.store(v.0 as u32, Relaxed);
    true
}
unsafe fn alt_tab(k: &KBDLLHOOKSTRUCT, v: VIRTUAL_KEY, bas: bool) -> bool {
    if !bas {
        if matches!(v, VK_LMENU | VK_RMENU | VK_MENU) { if K.alt_ouvert.swap(false, Relaxed) { envoie(WM_ALT_FIN, 0); } return false; }
        // le relâchement d'une touche qu'on a prise ne doit pas arriver seul à l'appli
        return K.avalee.compare_exchange(k.vkCode, 0, Relaxed, Relaxed).is_ok();
    }
    let mut ouvert = K.alt_ouvert.load(Relaxed);
    // le relâchement d'Alt s'est perdu (demande d'administrateur, verrouillage) : le panneau est déjà refermé
    if ouvert && !enfoncee(VK_MENU) { K.alt_ouvert.store(false, Relaxed); ouvert = false; }
    let ordre = if v == VK_TAB && k.flags.0 & LLKHF_ALTDOWN.0 != 0 && K.alt_tab.load(Relaxed) && !enfoncee(VK_CONTROL) && !win_bas() {
        usize::from(enfoncee(VK_SHIFT))
    } else if ouvert {
        match v { VK_DELETE => 7, VK_ESCAPE => 2, VK_LEFT => 3, VK_RIGHT => 4, VK_UP => 5, VK_DOWN => 6, _ => return false }
    } else { return false };
    K.avalee.store(k.vkCode, Relaxed);
    if !ouvert { K.alt_ouvert.store(true, Relaxed); touches(&[NEUTRE]); }
    if ordre == 2 { K.alt_ouvert.store(false, Relaxed); }
    envoie(WM_ALT, ordre);
    true
}
/// Win+E, Win+S et Win+T.
unsafe fn raccourci(v: VIRTUAL_KEY, bas: bool) -> bool {
    let (pris, actif, msg) = match v {
        VK_E => (&K.e_pris, &K.e, WM_EXPLORER),
        VK_S => (&K.s_pris, &K.s, WM_RECHERCHE),
        VK_T => (&K.t_pris, &K.t, WM_CLAVIER),
        _ => return false
    };
    if bas && win_bas() && actif.load(Relaxed) && sans_autre() {
        if !pris.swap(true, Relaxed) { K.seule.store(false, Relaxed); touches(&[NEUTRE]); envoie(msg, 0); }
        return true;
    }
    !bas && pris.swap(false, Relaxed)
}
/// Enfoncée puis relâchée sans rien d'autre : notre menu s'ouvre à la place de celui de Windows.
unsafe fn touche_windows(v: VIRTUAL_KEY, bas: bool) {
    if !matches!(v, VK_LWIN | VK_RWIN) { if bas { K.seule.store(false, Relaxed); } return; }
    if bas { if !K.seule.load(Relaxed) { K.seule.store(sans_autre(), Relaxed); } }
    else if K.seule.swap(false, Relaxed) { touches(&[NEUTRE]); envoie(WM_DEMARRER, 0); }
}
