//! L'île : une pilule en haut de l'écran. Fine au repos, elle s'étire pour ce qui se passe et s'ouvre au survol.
use crate::gfx::*;
use crate::media::Ordre;
use crate::metronome::Metronome;
use crate::perf::Reseau;
use crate::ui::*;
use crate::util::*;
use crate::{applis, config, fond, meteo, notifs, presse, rapides};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Touches relayées par le crochet clavier : 1 muet, 2 moins, 3 plus, 4 verrouillage majuscules.
pub const WM_ILE: u32 = WM_APP + 20;
pub const WM_ILE_TIC: u32 = WM_APP + 21;
const T_VIE: usize = 1;
pub static METRO: Metronome = Metronome::new(WM_ILE_TIC);
/// Place autour de la pilule, pour l'ombre et le rebond.
const BORD: f32 = 22.0;
const LARGE: f32 = 400.0;
const HAUT_MAX: f32 = 376.0;
const DESSUS: f32 = 6.0;
/// Pages, de gauche à droite.
const PAGES: usize = 5;
const METEO: usize = 1;
const NOTIFS: usize = 2;
const FOND: usize = 3;
const REGLAGES: usize = 4;
/// Bas de page : les points.
const PIED: f32 = 20.0;
const ANNONCES: [(&str, &str); 8] = [("son", "Volume"), ("copie", "Copies"), ("musique", "Musique"), ("notifs", "Notifs"), ("batterie", "Batterie"), ("reseau", "Réseau"), ("majuscules", "Majuscules"), ("claude", "Claude")];
const BOUTONS: [(&str, &str); 8] = [("micro", "Micro"), ("capture", "Capture"), ("eveil", "Rester éveillé"), ("sombre", "Mode sombre"), ("verrou", "Verrouiller"), ("bluetooth", "Bluetooth"), ("calcul", "Calculatrice"), ("claude", "Claude Code")];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Vue { Repos, Compact, Eclair, Ouvert }
#[derive(Clone, PartialEq, Debug)]
pub enum Signe { Son(f32, bool), Batterie(u8, bool), Copie, Reseau(Reseau), Majuscules(bool), Claude(f32), Fini, Musique, Notif }
impl Signe {
    /// Nom dans les réglages ; vide si l'annonce ne se coupe pas.
    fn cle(&self) -> &'static str { match self { Signe::Son(..) => "son", Signe::Batterie(..) => "batterie", Signe::Copie => "copie", Signe::Reseau(_) => "reseau", Signe::Majuscules(_) => "majuscules", Signe::Claude(_) => "claude", Signe::Musique => "musique", Signe::Notif => "notifs", Signe::Fini => "" } }
}
/// Ce que la fenêtre doit faire après un clic, hors de l'interface.
#[derive(Clone, PartialEq, Debug)]
pub enum Suite { Rien, Capture, Verrou, Claude, Lance(String), Clavier, Rend(isize), Galerie }
/// Message bref. `duree` en secondes.
#[derive(Clone)]
struct Eclair { signe: Signe, titre: String, detail: String, image: Option<(u64, Arc<Img>)>, duree: f32, debut: Instant }
#[derive(Clone, PartialEq, Debug)]
enum Geste { Precedent, Pause, Suivant, Va, Appli, Lance(u64), Suspend, Ajoute, Arrete, Bouton(&'static str), Page(usize),
    Ville, Prend(usize), Position, Notif(u32), Efface(u32), Vide, Autorise, Annonce(&'static str), Choix(&'static str), Taille, Ouverture, Agrandie, Unite, Fond, FondAvance(bool), FondSouris, Galerie }
/// `fin` : instant d'arrivée. En pause, `reste` garde le temps restant.
struct Minuteur { fin: Instant, total: Duration, pause: Option<Duration> }
fn fichier_minuteur() -> std::path::PathBuf { config::dossier().join("minuteur.json") }
/// Le minuteur survit à un redémarrage d'Îlots.
fn garde_minuteur(m: &Option<Minuteur>) {
    match m {
        Some(m) => config::ecrit_atomique(&fichier_minuteur(), serde_json::json!({ "fin": epoch() + m.reste().as_secs() as i64, "total": m.total.as_secs(), "pause": m.pause.map(|p| p.as_secs()) }).to_string().as_bytes()),
        None => { let _ = std::fs::remove_file(fichier_minuteur()); }
    }
}
fn reprend_minuteur() -> Option<Minuteur> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(fichier_minuteur()).ok()?).ok()?;
    let total = Duration::from_secs(v["total"].as_u64()?.min(86400));
    let pause = v["pause"].as_u64().map(|p| Duration::from_secs(p.min(86400)));
    let reste = v["fin"].as_i64()? - epoch();
    // terminé pendant l'absence : il sonne tout de suite, sauf s'il est vraiment ancien
    if pause.is_none() && reste < -600 { let _ = std::fs::remove_file(fichier_minuteur()); return None; }
    Some(Minuteur { fin: Instant::now() + Duration::from_secs(reste.clamp(0, 86400) as u64), total, pause })
}
impl Minuteur { fn reste(&self) -> Duration { self.pause.unwrap_or_else(|| self.fin.saturating_duration_since(Instant::now())) } }
/// Derniers états connus : seul un changement déclenche un message.
#[derive(Default)]
struct Vus { son: Option<(f32, bool)>, secteur: Option<bool>, pct: Option<u8>, reseau: Option<Reseau>, copie: Option<u64>, titre: Option<String>, claude: Option<f32> }
pub struct Ile {
    pub hwnd: HWND, s: Option<Surface>, pub visible: bool, ech: f32, x: i32, y: i32, l: f32,
    vue: Vue, w: f32, h: f32, vw: f32, vh: f32, fw: f32, fh: f32, fondu: Instant, tic: Instant,
    eclair: Option<Eclair>, survol: Option<Instant>, sortie: Option<Instant>, souris: (f32, f32), zones: Vec<(R, Geste)>,
    minuteur: Option<Minuteur>, fini: bool, vus: Vus, pub depart: Instant, battement: u32,
    /// Page visée, et position réelle pendant le glissement
    page: usize, pos: f32, vpos: f32, prise: Option<(f32, f32, bool)>, roule: (i32, Option<Instant>), defile: usize, force: bool,
    /// Nom de ville en cours de frappe, et fenêtre à qui rendre le clavier
    /// Bibliothèque des fonds, relue quand la page s'affiche ou qu'on change
    fonds: Option<(fond::Biblio, Instant)>,
    saisie: Option<String>, retour: isize,
    pub meteo: meteo::Partage, pub mtx: Option<Sender<meteo::Demande>>, pub notifs: notifs::Partage, pub ntx: Option<Sender<notifs::Ordre>>,
    reseau_du: Option<Reseau>, haut_vu: i32, vie: u32, fonds_date: Option<std::time::SystemTime>, fonds_vig: Option<(String, Option<(u64, Arc<crate::gfx::Img>)>, Instant)>, micro_actif: bool, camera_active: bool, micro_coupe: Option<bool>, pub eveil: bool,
}
impl Ile {
    pub fn new(hwnd: HWND) -> Ile {
        let n = Instant::now();
        Ile { hwnd, s: None, visible: false, ech: 1.0, x: 0, y: 0, l: LARGE + 2.0 * BORD, vue: Vue::Repos, w: 96.0, h: 8.0, vw: 0.0, vh: 0.0, fw: 96.0, fh: 8.0, fondu: n, tic: n,
            eclair: None, survol: None, sortie: None, souris: (-1.0, -1.0), zones: vec![], minuteur: None, fini: false, vus: Vus::default(), depart: n, battement: 0, page: 0, pos: 0.0, vpos: 0.0, prise: None, roule: (0, None), defile: 0, force: false, fonds: None, saisie: None, retour: 0, meteo: Default::default(), mtx: None, notifs: Default::default(), ntx: None, reseau_du: None, haut_vu: 0, vie: 0, fonds_date: None, fonds_vig: None, micro_actif: false, camera_active: false, micro_coupe: None, eveil: false }
    }
    fn pilule(&self) -> R { R::new((self.l - self.w) / 2.0, DESSUS, self.w, self.h) }
}

/// Micro ou caméra en cours d'utilisation, d'après le registre de confidentialité de Windows.
unsafe fn en_usage(quoi: &str) -> bool {
    unsafe fn cherche(k: HKEY, fond: bool) -> bool {
        for i in 0..400 {
            let mut n = [0u16; 512];
            let mut l = n.len() as u32;
            if RegEnumKeyExW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut l, None, None, None, None).is_err() { return false; }
            let nom = PCWSTR(n.as_ptr());
            let mut s = HKEY::default();
            if RegOpenKeyExW(k, nom, None, KEY_READ, &mut s).is_err() { continue; }
            let oui = if fond && wz(&n) == "NonPackaged" { cherche(s, false) } else {
                let lit = |v: PCWSTR| { let (mut x, mut t) = (0u64, 8u32); RegQueryValueExW(s, v, None, None, Some(&mut x as *mut _ as *mut u8), Some(&mut t)).is_ok().then_some(x) };
                // commencé et jamais arrêté : en cours
                lit(w!("LastUsedTimeStart")).unwrap_or(0) != 0 && lit(w!("LastUsedTimeStop")) == Some(0)
            };
            let _ = RegCloseKey(s);
            if oui { return true; }
        }
        false
    }
    let mut k = HKEY::default();
    if RegOpenKeyExW(HKEY_CURRENT_USER, &hs(&format!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{quoi}")), None, KEY_READ, &mut k).is_err() { return false; }
    let r = cherche(k, true);
    let _ = RegCloseKey(k);
    r
}
/// Windows signale les changements du registre de confidentialité : sans signal, rien à relire.
unsafe fn usage_change() -> bool {
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    thread_local! { static VEILLE: std::cell::Cell<Option<(isize, isize)>> = const { std::cell::Cell::new(None) }; }
    let arme = |k: HKEY, e: HANDLE| RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME, Some(e), true).is_ok();
    match VEILLE.get() {
        Some((k, e)) => {
            let (k, e) = (HKEY(k as *mut _), HANDLE(e as *mut _));
            if WaitForSingleObject(e, 0) != WAIT_OBJECT_0 { return false; }
            arme(k, e);
            true
        }
        None => {
            let mut k = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore"), None, KEY_READ | KEY_NOTIFY, &mut k).is_err() { return true; }
            match CreateEventW(None, false, false, None) { Ok(e) if arme(k, e) => VEILLE.set(Some((k.0 as isize, e.0 as isize))), _ => { let _ = RegCloseKey(k); } }
            true
        }
    }
}
fn decompte(d: Duration) -> String { let s = (d.as_millis() as u64).div_ceil(1000); if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }

fn presse_neuve(avant: Option<u64>, c: u64) -> Option<presse::Item> { if avant.is_none() || avant == Some(c) { None } else { presse::tete().1 } }
impl Ui {
    /// Montre ou retire l'île. `libre` : aucune appli en plein écran ou agrandie sur son écran.
    pub unsafe fn ile_place(&mut self, libre: bool) {
        let Some(b) = self.barres.first() else { return };
        let (rc, ech) = (b.rc, b.ech * self.cfg.ile_taille.clamp(0.7, 1.5));
        let on = self.cfg.ile && libre;
        let i = &mut self.ile;
        if !on {
            if i.visible { i.visible = false; i.vie = 0; i.s = None; i.zones.clear(); i.vue = Vue::Repos; i.survol = None; i.eclair = None; i.saisie = None; i.prise = None; i.page = 0; i.pos = 0.0; METRO.arrete(); let _ = KillTimer(Some(i.hwnd), T_VIE); let _ = ShowWindow(i.hwnd, SW_HIDE); }
            return;
        }
        let pw = (i.l * ech).round() as i32;
        let (x, y) = (rc.left + (rc.right - rc.left - pw) / 2, rc.top);
        if i.visible && (x, y, ech) == (i.x, i.y, i.ech) { return; }
        i.x = x; i.y = y; i.ech = ech;
        i.s = Some(Surface::new(i.hwnd, pw, ((HAUT_MAX + BORD) * ech).round() as i32));
        i.visible = true;
        // elle naît du bord de l'écran
        i.w = 40.0; i.h = 2.0; i.vw = 0.0; i.vh = 0.0;
        self.ile_vise();
        self.ile_dessine();
        let _ = SetWindowPos(self.ile.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    fn musique_joue(&self) -> bool { self.media.lock().unwrap().as_ref().map(|m| m.joue).unwrap_or(false) }
    /// Choisit ce que l'île doit montrer, et la taille qui va avec.
    unsafe fn ile_vise(&mut self) {
        let h_page = self.haut_page(self.ile.page);
        let au_clic = self.cfg.ile_clic;
        let mus = self.media.lock().unwrap().clone();
        let joue = mus.as_ref().map(|m| m.joue).unwrap_or(false);
        let i = &mut self.ile;
        if i.eclair.as_ref().map(|e| e.debut.elapsed().as_secs_f32() > e.duree).unwrap_or(false) { i.eclair = None; if i.fini { i.fini = false; } }
        let temoins = [i.micro_actif, i.camera_active, i.eveil].iter().filter(|x| **x).count() as f32;
        let pret = i.survol.is_some_and(|s| s.elapsed().as_millis() > 190) && (!au_clic || i.force);
        let ouvert = i.vue == Vue::Ouvert && (i.saisie.is_some() || i.prise.is_some() || i.survol.is_some() || i.sortie.map(|s| s.elapsed().as_millis() < 380).unwrap_or(false));
        let vue = if ouvert || pret { Vue::Ouvert } else if i.eclair.is_some() { Vue::Eclair } else if joue || i.minuteur.is_some() || temoins > 0.0 { Vue::Compact } else { Vue::Repos };
        let (w, h) = match vue {
            Vue::Repos => (96.0, 8.0),
            Vue::Compact => ((if joue { 118.0 } else { 14.0 }) + if i.minuteur.is_some() { 84.0 } else { 0.0 } + temoins * 24.0 + 6.0, 32.0),
            Vue::Eclair => match &i.eclair { Some(Eclair { signe: Signe::Son(..), .. }) => (264.0, 40.0), Some(Eclair { signe: Signe::Majuscules(_), .. }) => (196.0, 40.0), _ => (316.0, 54.0) },
            Vue::Ouvert => (LARGE, h_page),
        };
        if vue != i.vue { i.vue = vue; i.fondu = Instant::now(); i.zones.clear(); 
            if vue == Vue::Ouvert {
                // on arrive d'une notification : c'est elle qu'on veut lire
                i.page = if matches!(i.eclair, Some(Eclair { signe: Signe::Notif, .. })) { NOTIFS } else { 0 };
                i.pos = i.page as f32; i.vpos = 0.0; i.defile = 0; i.eclair = None;
                let m = i.meteo.lock().unwrap();
                if m.ville.is_some() && !m.occupe && m.releve.map(|r| r.elapsed().as_secs() > 900).unwrap_or(true) { if let Some(t) = &i.mtx { let _ = t.send(meteo::Demande::Rafraichit); } }
                drop(m);
                return self.ile_vise();
            }
            i.force = false;
        }
        if (w, h) != (i.fw, i.fh) || (i.w - w).abs() > 0.1 || (i.h - h).abs() > 0.1 || (i.prise.is_none() && (i.pos - i.page as f32).abs() > 0.001) {
            i.fw = w; i.fh = h;
            i.tic = i.tic.max(Instant::now() - Duration::from_millis(16));
            METRO.lance(i.hwnd);
        }
        // au repos, plus rien ne tourne
        if vue == Vue::Repos && i.survol.is_none() { i.vie = 0; let _ = KillTimer(Some(i.hwnd), T_VIE); } else { let vite = joue || vue != Vue::Compact || i.survol.is_some() || i.sortie.is_some() || i.eclair.is_some(); let v = if vite { 80 } else { 500 }; if i.vie != v { i.vie = v; SetTimer(Some(i.hwnd), T_VIE, v, None); } }
    }
    pub fn ile_reprend(&mut self) { self.ile.minuteur = reprend_minuteur(); }
    /// Prévient de ce qu'Îlots a dû abandonner, plutôt que de le dire seulement au journal.
    pub unsafe fn ile_previent(&mut self, titre: &str, detail: &str) { self.ile_annonce(Signe::Fini, titre, detail, None, 6.0); }
    unsafe fn ile_annonce(&mut self, signe: Signe, titre: &str, detail: &str, image: Option<(u64, Arc<Img>)>, duree: f32) {
        if !self.ile.visible || self.cfg.ile_silences.iter().any(|s| s == signe.cle()) { return; }
        // ouverte, l'île montre déjà tout ; et rien ne recouvre un minuteur qui sonne
        if (self.ile.vue == Vue::Ouvert || self.ile.fini) && signe != Signe::Fini { return; }
        let meme = self.ile.vue == Vue::Eclair && self.ile.eclair.as_ref().map(|e| std::mem::discriminant(&e.signe) == std::mem::discriminant(&signe)).unwrap_or(false);
        self.ile.eclair = Some(Eclair { signe, titre: titre.into(), detail: detail.into(), image, duree, debut: Instant::now() });
        if !meme { self.ile.fondu = Instant::now(); }
        self.ile_vise();
        self.ile_dessine();
    }
    /// Touche de volume ou de verrouillage des majuscules.
    pub unsafe fn ile_touche(&mut self, k: usize) {
        match k {
            1 => { self.audio.muet(); self.son = self.audio.volume(); }
            2 | 3 => { let v = self.audio.volume().map(|s| s.0).unwrap_or(0.0); self.volume(((v * 50.0).round() + if k == 3 { 1.0 } else { -1.0 }) / 50.0); }
            _ => { let on = GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0; self.ile_annonce(Signe::Majuscules(on), if on { "Majuscules" } else { "Minuscules" }, "", None, 1.2); return; }
        }
        self.dessine_barres();
        self.ile.vus.son = self.son;
        if let Some((v, m)) = self.son { self.ile_annonce(Signe::Son(v, m), "", "", None, 1.5); }
    }
    /// Une fois par seconde, même en jeu : le minuteur doit sonner.
    pub unsafe fn ile_seconde(&mut self, n: u32) {
        if self.ile.minuteur.as_ref().map(|m| m.pause.is_none() && m.reste().is_zero()).unwrap_or(false) {
            self.ile.minuteur = None;
            garde_minuteur(&None);
            self.ile.fini = true;
            let f = hs(&format!("{}\\Media\\Alarm01.wav", std::env::var("WINDIR").unwrap_or("C:\\Windows".into())));
            let _ = PlaySoundW(&f, None, SND_FILENAME | SND_ASYNC);
            self.ile_annonce(Signe::Fini, "Minuteur terminé", "Clique pour arrêter", None, 30.0);
            if !self.ile.visible { self.ile.fini = false; }
        }
        if !self.ile.visible { return; }
        if n % 3 == 0 && usage_change() { self.ile.micro_actif = en_usage("microphone"); self.ile.camera_active = en_usage("webcam"); }
        let neuf = self.ile.depart.elapsed().as_secs() < 6;
        // volume changé ailleurs (casque, appli, molette)
        let son = self.son;
        if let (Some(a), Some(b)) = (self.ile.vus.son, son) { if ((a.0 - b.0).abs() > 0.004 || a.1 != b.1) && !neuf && self.menu.zone.is_none() { self.ile_annonce(Signe::Son(b.0, b.1), "", "", None, 1.5); } }
        self.ile.vus.son = son;
        if let Some(b) = self.batterie {
            let (s, p) = (self.ile.vus.secteur.replace(b.secteur), self.ile.vus.pct.replace(b.pct));
            if s.is_some() && s != Some(b.secteur) {
                let d = match (b.secteur, b.temps) { (true, Some(t)) => format!("Pleine dans {}", duree(t)), (false, Some(t)) => format!("Il reste {}", duree(t)), _ => format!("{} %", b.pct) };
                self.ile_annonce(Signe::Batterie(b.pct, b.secteur), if b.secteur { "En charge" } else { "Sur batterie" }, &d, None, 3.0);
            } else if let Some(p) = p { if !b.secteur { for seuil in [20, 10, 5] { if p > seuil && b.pct <= seuil { self.ile_annonce(Signe::Batterie(b.pct, false), "Batterie faible", &format!("{} % restants", b.pct), None, 5.0); } } } }
        }
        let r = self.perf.lock().unwrap().reseau;
        let mut a = self.ile.vus.reseau.replace(r);
        // le nom du réseau est relu d'abord ; l'annonce part à la seconde suivante
        if a.is_some() && a != Some(r) && !neuf { let _ = self.rapo.send(crate::rapides::Ordre::Lit); self.ile.reseau_du = a; a = None; }
        else if let Some(x) = self.ile.reseau_du.take() { a = Some(x); }
        if a.is_some() && a != Some(r) && !neuf {
            let nom = self.rap.lock().unwrap().reseau.clone();
            let (t, d) = match r { Reseau::Aucun => ("Hors ligne", String::new()), Reseau::Cable => ("Connecté", "Câble réseau".into()), _ => ("Connecté", if nom.is_empty() { "Wi-Fi".into() } else { nom }) };
            self.ile_annonce(Signe::Reseau(r), t, &d, None, 2.6);
        }
        let pire = self.ia.lock().unwrap().iter().find(|u| u.nom == "Claude").and_then(|u| u.pire());
        if let Some(p) = pire { if let Some(a) = self.ile.vus.claude.replace(p) { for s in [80.0, 95.0] { if a < s && p >= s { self.ile_annonce(Signe::Claude(p), "Limite Claude proche", &format!("{p:.0} % utilisés"), None, 5.0); } } } }
        self.ile_vise();
        if self.ile.vue != Vue::Repos { self.ile_dessine(); }
    }
    /// Nouveau morceau, nouvelle copie.
    pub unsafe fn ile_nouvelles(&mut self) {
        if !self.ile.visible { return; }
        let m = self.media.lock().unwrap().clone();
        let t = m.as_ref().map(|m| m.titre.clone()).unwrap_or_default();
        let avant = self.ile.vus.titre.replace(t.clone());
        if let Some(m) = m.filter(|m| m.joue && avant.is_some() && avant.as_ref() != Some(&t)) {
            let im = m.pochette.clone();
            self.ile_annonce(Signe::Musique, &m.titre, &m.artiste, im, 2.8);
        }
        let c = presse::courant();
        let avant = self.ile.vus.copie.replace(c);
        if let Some(i) = presse_neuve(avant, c) {
            let im = i.mini.map(|m| (graine(&format!("ilec{}", i.id)), m));
            self.ile_annonce(Signe::Copie, "Copié", &i.titre, im, 1.5);
        }
        let n = self.ile.notifs.lock().unwrap().neuves.drain(..).max_by_key(|n| (n.quand, n.id));
        if let Some(n) = n { let d = if n.texte.is_empty() { n.appli.clone() } else { n.texte.clone() }; self.ile_annonce(Signe::Notif, &n.titre, &d, n.logo, 5.0); }
        // la ville choisie est gardée pour la prochaine fois
        let v = self.ile.meteo.lock().unwrap().ville.clone();
        if v != self.cfg.ville && self.ile.mtx.is_some() { self.cfg.ville = v; self.ile_garde(); }
        self.ile_vise();
        if self.ile.vue != Vue::Repos { self.ile_dessine(); }
    }
    fn ile_garde(&self) { if self.cfg_ok { config::ecrit(&self.cfg); } }

    // ---- pages ----
    fn haut_page(&self, p: usize) -> f32 {
        PIED + match p {
            0 => 16.0 + if self.media.lock().unwrap().is_some() { 134.0 } else { 58.0 } + 76.0 + 76.0,
            METEO => { let m = self.ile.meteo.lock().unwrap(); if self.ile.saisie.is_some() || m.ville.is_none() { 134.0 + 34.0 * m.villes.len() as f32 } else { 262.0 } }
            NOTIFS => { let n = self.ile.notifs.lock().unwrap(); 52.0 + 54.0 * n.l.len().clamp(1, 4) as f32 }
            FOND => 188.0,
            _ => 278.0,
        }
    }
    unsafe fn ile_page(&mut self, p: usize) {
        if p != self.ile.page { self.ile.saisie = None; }
        self.ile.page = p.min(PAGES - 1);
        self.ile_vise();
        self.ile_dessine();
    }
    /// Molette ou pavé tactile. `cote` : mouvement horizontal.
    pub unsafe fn ile_roule(&mut self, d: i32, cote: bool) {
        self.ile_pointe();
        if self.ile.vue != Vue::Ouvert { if !cote { self.ile_touche(if d > 0 { 3 } else { 2 }); } return; }
        let (x, y) = self.ile.souris;
        // sur une durée du minuteur, la molette la règle
        if !cote && self.ile.page == 0 {
            if let Some((r, _)) = self.ile.zones.iter().find(|z| z.0.has(x, y) && matches!(z.1, Geste::Lance(_))).cloned() {
                let l = (LARGE - 36.0 - 32.0) / 5.0 + 8.0;
                let k = ((r.x - (self.ile.l - LARGE) / 2.0 - 18.0) / l).round() as usize;
                if let Some(m) = self.cfg.ile_minuteurs.get_mut(k) { *m = if d > 0 { if *m < 5 { *m + 1 } else { (*m / 5 + 1) * 5 } } else if *m <= 5 { *m - 1 } else { (*m - 1) / 5 * 5 }.clamp(1, 180); }
                self.ile_garde(); self.ile_dessine(); return;
            }
        }
        if !cote && self.ile.page == NOTIFS {
            let n = self.ile.notifs.lock().unwrap().l.len();
            if n > 4 { self.ile.defile = if d > 0 { self.ile.defile.saturating_sub(1) } else { (self.ile.defile + 1).min(n - 4) }; self.ile_dessine(); return; }
        }
        // un geste du pavé tactile envoie des dizaines de petits pas : une seule page par geste
        let (mut s, quand) = self.ile.roule;
        if quand.map(|q| q.elapsed().as_millis() > 170).unwrap_or(true) { s = 0; }
        if s != i32::MAX {
            s += if cote { d } else { -d };
            if s.abs() >= 60 {
                let p = if s > 0 { (self.ile.page + 1).min(PAGES - 1) } else { self.ile.page.saturating_sub(1) };
                s = i32::MAX;
                self.ile_page(p);
            }
        }
        self.ile.roule = (s, Some(Instant::now()));
    }
    pub unsafe fn ile_appui(&mut self) {
        self.ile_pointe();
        if self.ile.vue == Vue::Ouvert { self.ile.prise = Some((self.ile.souris.0, self.ile.pos, false)); SetCapture(self.ile.hwnd); }
    }
    pub unsafe fn ile_lache(&mut self) -> Suite {
        let p = self.ile.prise.take();
        let _ = ReleaseCapture();
        let Some((x0, _, true)) = p else { return self.ile_clic() };
        let dx = self.ile.souris.0 - x0;
        let n = self.ile.page;
        self.ile_page(if dx < -45.0 { n + 1 } else if dx > 45.0 { n.saturating_sub(1) } else { n });
        Suite::Rien
    }
    pub unsafe fn ile_capture_perdue(&mut self) { if self.ile.prise.take().is_some() { self.ile_vise(); } }

    // ---- choix de la ville ----
    pub unsafe fn ile_tape(&mut self, c: char) {
        let Some(s) = &mut self.ile.saisie else { return };
        match c { '\u{8}' => { s.pop(); } c if c.is_control() => return, c => if s.chars().count() < 40 { s.push(c) } }
        if s.trim().chars().count() >= 2 { if let Some(t) = &self.ile.mtx { let _ = t.send(meteo::Demande::Cherche(s.clone())); } } else { let mut m = self.ile.meteo.lock().unwrap(); m.villes.clear(); m.erreur = None; }
        self.ile_vise(); self.ile_dessine();
    }
    pub unsafe fn ile_clavier(&mut self, k: VIRTUAL_KEY) -> Suite {
        if self.ile.saisie.is_none() { return Suite::Rien; }
        match k {
            VK_ESCAPE => { self.ile.saisie = None; self.ile.meteo.lock().unwrap().villes.clear(); }
            VK_RETURN => if !self.ile_ville(0) { return Suite::Rien; },
            _ => return Suite::Rien,
        }
        self.ile_vise(); self.ile_dessine();
        Suite::Rend(self.ile.retour)
    }
    fn ile_ville(&mut self, i: usize) -> bool {
        let Some(v) = self.ile.meteo.lock().unwrap().villes.get(i).cloned() else { return false };
        if let Some(t) = &self.ile.mtx { let _ = t.send(meteo::Demande::Ville(v)); }
        self.ile.saisie = None;
        true
    }
    pub unsafe fn ile_inactive(&mut self) { if self.ile.saisie.take().is_some() { self.ile_vise(); self.ile_dessine(); } }

    // ---- souris ----
    unsafe fn ile_pointe(&mut self) -> bool {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let i = &mut self.ile;
        i.souris = ((p.x - i.x) as f32 / i.ech, (p.y - i.y) as f32 / i.ech);
        let r = i.pilule();
        // jusqu'au bord de l'écran, et un peu plus large que la barrette du repos
        R::new(r.x - 6.0, -4.0, r.w + 12.0, r.bottom() + 8.0).has(i.souris.0, i.souris.1)
    }
    pub unsafe fn ile_souris(&mut self) {
        if !self.ile.visible { return; }
        let avant = self.ile.zones.iter().position(|z| z.0.has(self.ile.souris.0, self.ile.souris.1));
        if self.ile_pointe() {
            self.ile.sortie = None;
            if self.ile.survol.is_none() { self.ile.survol = Some(Instant::now()); self.ile.vie = 80; SetTimer(Some(self.ile.hwnd), T_VIE, 80, None); }
        }
        if let Some((x0, p0, b)) = self.ile.prise {
            let dx = self.ile.souris.0 - x0;
            if b || dx.abs() > 7.0 { self.ile.prise = Some((x0, p0, true)); self.ile.pos = (p0 - dx / LARGE).clamp(-0.12, PAGES as f32 - 0.88); self.ile.vpos = 0.0; self.ile_dessine(); return; }
        }
        let ici = self.ile.zones.iter().position(|z| z.0.has(self.ile.souris.0, self.ile.souris.1));
        if self.ile.vue == Vue::Ouvert && avant != ici { self.ile_dessine(); }
    }
    pub unsafe fn ile_vie(&mut self) {
        if !self.ile.visible { return; }
        let v = self.ile.vue;
        if self.ile.survol.is_some() || v == Vue::Ouvert {
            if self.ile_pointe() { self.ile.sortie = None; if self.ile.survol.is_none() { self.ile.survol = Some(Instant::now()); } }
            else { self.ile.survol = None; if self.ile.sortie.is_none() { self.ile.sortie = Some(Instant::now()); } }
        }
        if v != Vue::Ouvert && self.ile.survol.map(|s| s.elapsed().as_millis() > 190).unwrap_or(false) { self.ile.micro_coupe = self.audio.micro(); }
        self.ile_vise();
        // les ondes bougent avec la musique ; le reste ne change qu'une fois par seconde
        self.ile.battement = self.ile.battement.wrapping_add(1);
        if self.ile.vue != v || (self.musique_joue() && matches!(self.ile.vue, Vue::Compact | Vue::Ouvert)) || self.ile.battement % 6 == 0 { self.ile_dessine(); }
    }
    pub unsafe fn ile_clic(&mut self) -> Suite {
        self.ile_pointe();
        if self.ile.fini { self.ile.fini = false; self.ile.eclair = None; let _ = PlaySoundW(None, None, SND_ASYNC); self.ile_vise(); self.ile_dessine(); return Suite::Rien; }
        if self.ile.vue != Vue::Ouvert { self.ile.force = true; self.ile.survol = Some(Instant::now() - Duration::from_secs(1)); self.ile.micro_coupe = self.audio.micro(); self.ile_vise(); self.ile_dessine(); return Suite::Rien; }
        let (x, y) = self.ile.souris;
        let Some((r, g)) = self.ile.zones.iter().rev().find(|z| z.0.has(x, y)).cloned() else { return Suite::Rien };
        let mut suite = Suite::Rien;
        let minut = matches!(g, Geste::Lance(_) | Geste::Suspend | Geste::Ajoute | Geste::Arrete);
        match g {
            Geste::Precedent => { let _ = self.ordres.send(Ordre::Precedent); }
            Geste::Suivant => { let _ = self.ordres.send(Ordre::Suivant); }
            Geste::Pause => { let _ = self.ordres.send(Ordre::Pause); if let Some(m) = self.media.lock().unwrap().as_mut() { m.pos = m.position(); m.releve = Some(Instant::now()); m.joue = !m.joue; } }
            Geste::Va => { let mut m = self.media.lock().unwrap(); if let Some(m) = m.as_mut().filter(|m| m.duree > 0.0) { m.pos = ((x - r.x) / r.w).clamp(0.0, 1.0) as f64 * m.duree; m.releve = Some(Instant::now()); let _ = self.ordres.send(Ordre::Va(m.pos)); } }
            Geste::Appli => {
                let id = self.media.lock().unwrap().as_ref().map(|m| m.appli.clone()).unwrap_or_default();
                let n = applis::radical(&id).to_lowercase();
                if let Some(f) = self.ep.iter().chain(&self.ouv).flat_map(|a| &a.fens).find(|f| f.aumid.eq_ignore_ascii_case(&id) || applis::radical(&f.exe).to_lowercase() == n) { applis::active(applis::hw(f.h)); }
            }
            Geste::Lance(m) => { let d = Duration::from_secs(m.min(600) * 60); self.ile.minuteur = Some(Minuteur { fin: Instant::now() + d, total: d, pause: None }); }
            Geste::Suspend => if let Some(m) = &mut self.ile.minuteur { match m.pause.take() { Some(r) => m.fin = Instant::now() + r, None => m.pause = Some(m.reste()) } },
            Geste::Ajoute => if let Some(m) = &mut self.ile.minuteur { let d = Duration::from_secs(60); m.total += d; m.fin += d; if let Some(p) = &mut m.pause { *p += d; } },
            Geste::Arrete => self.ile.minuteur = None,
            Geste::Page(p) => { self.ile_page(p); return suite; }
            Geste::Ville => { self.ile.saisie = Some(String::new()); self.ile.retour = GetForegroundWindow().0 as isize; let mut m = self.ile.meteo.lock().unwrap(); m.villes.clear(); m.erreur = None; suite = Suite::Clavier; }
            Geste::Prend(i) => { self.ile_ville(i); suite = Suite::Rend(self.ile.retour); }
            Geste::Position => { if let Some(t) = &self.ile.mtx { let _ = t.send(meteo::Demande::Position); } self.ile.meteo.lock().unwrap().occupe = true; if self.ile.saisie.take().is_some() { suite = Suite::Rend(self.ile.retour); } }
            Geste::Efface(id) => { self.ile.notifs.lock().unwrap().efface(id); if let Some(t) = &self.ile.ntx { let _ = t.send(notifs::Ordre::Efface(id)); } self.ile.defile = self.ile.defile.saturating_sub(1); }
            Geste::Vide => { let l = self.ile.notifs.lock().unwrap().vide(); if let Some(t) = &self.ile.ntx { let _ = t.send(notifs::Ordre::Vide(l)); } self.ile.defile = 0; }
            Geste::Autorise => suite = Suite::Lance("ms-settings:privacy-notifications".into()),
            Geste::Notif(id) => {
                let a = self.ile.notifs.lock().unwrap().l.iter().find(|n| n.id == id).map(|n| n.aumid.clone()).unwrap_or_default();
                // la fenêtre de l'appli si elle est ouverte, sinon l'appli
                if let Some(f) = self.ep.iter().chain(&self.ouv).flat_map(|a| &a.fens).find(|f| !a.is_empty() && f.aumid.eq_ignore_ascii_case(&a)) { applis::active(applis::hw(f.h)); } else if !a.is_empty() { suite = Suite::Lance(format!("shell:AppsFolder\\{a}")); }
            }
            Geste::Annonce(c) => { let l = &mut self.cfg.ile_silences; if l.iter().any(|x| x == c) { l.retain(|x| x != c); } else { l.push(c.into()); } self.ile_garde(); }
            Geste::Choix(c) => { let l = &mut self.cfg.ile_boutons; if l.iter().any(|x| x == c) { if l.len() > 1 { l.retain(|x| x != c); } } else { l.push(c.into()); while l.len() > 4 { l.remove(0); } } self.ile_garde(); }
            Geste::Taille => { let t = self.cfg.ile_taille; self.cfg.ile_taille = if t < 0.95 { 1.0 } else if t < 1.1 { 1.15 } else { 0.88 }; self.ile_garde(); let (w, h) = (self.ile.w, self.ile.h); self.ile_place(true); self.ile.w = w; self.ile.h = h; self.ile_dessine(); }
            Geste::Ouverture => { self.cfg.ile_clic = !self.cfg.ile_clic; self.ile.force = true; self.ile_garde(); }
            Geste::Agrandie => { self.cfg.ile_agrandie = !self.cfg.ile_agrandie; self.ile_garde(); }
            Geste::Unite => { self.cfg.fahrenheit = !self.cfg.fahrenheit; self.ile_garde(); }
            Geste::Fond => { self.cfg.fond = !self.cfg.fond; self.ile_garde(); if self.cfg.fond { self.lien.lance(fond::ACTIVE, &[]); } else { self.lien.arrete(); } self.ile.fonds = None; }
            Geste::FondAvance(av) => { if self.cfg.fond { self.lien.lance(if av { fond::SUIVANT } else { fond::PRECEDENT }, &[]); } self.ile.fonds = None; }
            Geste::FondSouris => { if self.cfg.fond { self.lien.lance(fond::SOURIS, &[]); if let Some((b, t)) = &mut self.ile.fonds { b.souris = !b.souris; *t = Instant::now(); } } }
            Geste::Galerie => { self.lien.lance(fond::GALERIE, &[]); suite = Suite::Galerie; }
            Geste::Bouton("verrou") => suite = Suite::Verrou,
            Geste::Bouton("claude") => suite = Suite::Claude,
            Geste::Bouton("calcul") => suite = Suite::Lance("calc.exe".into()),
            Geste::Bouton("bluetooth") => rapides::bascule(&self.rap, &self.rapo, 1),
            Geste::Bouton("micro") => { self.audio.micro_bascule(); self.ile.micro_coupe = self.audio.micro(); }
            Geste::Bouton("sombre") => rapides::bascule(&self.rap, &self.rapo, 2),
            Geste::Bouton("eveil") => {
                self.ile.eveil = !self.ile.eveil;
                SetThreadExecutionState(if self.ile.eveil { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS });
            }
            Geste::Bouton(_) => suite = Suite::Capture,
        }
        if minut { garde_minuteur(&self.ile.minuteur); }
        // on s'en va ailleurs : l'île se referme
        if matches!(suite, Suite::Capture | Suite::Verrou | Suite::Claude | Suite::Lance(_) | Suite::Galerie) { self.ile.survol = None; self.ile.sortie = Some(Instant::now() - Duration::from_secs(1)); }
        self.ile_vise();
        self.ile_dessine();
        suite
    }

    // ---- animation et dessin ----
    pub unsafe fn ile_tic(&mut self) {
        METRO.recu();
        let i = &mut self.ile;
        if !i.visible { METRO.arrete(); return; }
        let mut dt = i.tic.elapsed().as_secs_f32().min(0.05);
        i.tic = Instant::now();
        // ressort : un léger dépassement à l'ouverture, presque aucun à la fermeture
        let (k, c) = if i.fh * i.fw >= i.h * i.w { (340.0, 27.0) } else { (300.0, 33.0) };
        if !anime() { i.w = i.fw; i.h = i.fh; i.vw = 0.0; i.vh = 0.0; if i.prise.is_none() { i.pos = i.page as f32; i.vpos = 0.0; } dt = 0.0; }
        while dt > 0.0 {
            let d = dt.min(0.004);
            i.vw += ((i.fw - i.w) * k - i.vw * c) * d; i.w += i.vw * d;
            i.vh += ((i.fh - i.h) * k - i.vh * c) * d; i.h += i.vh * d;
            if i.prise.is_none() { i.vpos += ((i.page as f32 - i.pos) * 260.0 - i.vpos * 29.0) * d; i.pos += i.vpos * d; }
            dt -= d;
        }
        i.w = i.w.clamp(8.0, LARGE + 14.0); i.h = i.h.clamp(2.0, HAUT_MAX - DESSUS - 6.0);
        let pose = (i.w - i.fw).abs() < 0.25 && (i.h - i.fh).abs() < 0.25 && i.vw.abs() < 4.0 && i.vh.abs() < 4.0 && i.prise.is_none() && (i.pos - i.page as f32).abs() < 0.0015 && i.vpos.abs() < 0.02;
        if pose { i.w = i.fw; i.h = i.fh; i.vw = 0.0; i.vh = 0.0; i.pos = i.page as f32; i.vpos = 0.0; }
        if pose && i.fondu.elapsed().as_millis() > 260 { METRO.arrete(); }
        self.ile_dessine();
    }
    pub unsafe fn ile_dessine(&mut self) {
        let Some(mut s) = self.ile.s.take() else { return };
        let r = self.ile.pilule();
        let ray = (r.h / 2.0).min(30.0);
        // seules les lignes où l'île se trouve, ou se trouvait, sont redessinées et envoyées
        let ici = ((r.bottom() + 18.0) * self.ile.ech).ceil() as i32;
        let haut = ici.max(std::mem::replace(&mut self.ile.haut_vu, ici));
        self.g.debut_haut(&s, self.ile.ech, haut);
        // presque invisible, mais Windows l'attrape : la souris poussée tout en haut de l'écran compte aussi
        self.g.rr(R::new(r.x, 0.0, r.w, DESSUS + 8.0), 2.0, gris(0.0, 0.012));
        if r.h > 14.0 { for k in 1..=5 { let k = k as f32; self.g.rr(R::new(r.x - k * 1.6, r.y - k * 0.6, r.w + k * 3.2, r.h + k * 2.6), ray + k * 1.6, gris(0.0, 0.055)); } }
        self.g.rr(r, ray, gris(0.0, 1.0));
        self.g.bord(r.inset(0.5), ray - 0.5, bl(if self.ile.vue == Vue::Repos { 0.30 } else { 0.13 }), 1.0);
        self.ile.zones.clear();
        self.g.fondu = ((self.ile.fondu.elapsed().as_secs_f32() - 0.05) / 0.17).clamp(0.0, 1.0);
        self.g.rogne(r);
        // le contenu est posé à sa place finale : la pilule le découvre en s'étirant
        let f = R::new((self.ile.l - self.ile.fw) / 2.0, DESSUS, self.ile.fw, self.ile.fh);
        match self.ile.vue { Vue::Repos => {} Vue::Compact => self.ile_compact(f), Vue::Eclair => self.ile_eclair(f), Vue::Ouvert => self.ile_ouvert(f) }
        self.g.derogne();
        self.g.fondu = 1.0;
        self.g.fin(&mut s);
        s.montre_haut(self.ile.x, self.ile.y, haut);
        self.ile.s = Some(s);
    }
    unsafe fn ondes(&mut self, x: f32, y: f32, joue: bool) {
        let t = self.ile.depart.elapsed().as_secs_f32();
        for k in 0..5 {
            let q = k as f32;
            let h = if joue { 4.0 + 10.0 * (0.5 + 0.5 * (t * (5.1 + q * 1.3) + q * 1.9).sin()) * (0.55 + 0.45 * (t * 2.3 + q).cos().abs()) } else { 3.0 };
            self.g.rr(R::new(x + q * 4.4, y - h / 2.0, 2.6, h), 1.3, bl(0.92));
        }
    }
    unsafe fn pochette(&mut self, r: R, ray: f32) {
        let m = self.media.lock().unwrap().clone();
        match m.and_then(|m| m.pochette) {
            Some((k, p)) => self.g.image(k, &p, r, 1.0),
            None => { self.g.rr(r, ray, bl(0.13)); let (x, y, t) = (r.cx(), r.cy(), r.w * 0.5); self.g.rond(x - t * 0.18, y + t * 0.30, t * 0.17, bl(0.85)); self.g.trait_((x, y + t * 0.28), (x, y - t * 0.42), bl(0.85), (t * 0.10).max(1.2)); self.g.trait_((x, y - t * 0.42), (x + t * 0.30, y - t * 0.24), bl(0.85), (t * 0.12).max(1.2)); }
        }
    }
    unsafe fn ile_compact(&mut self, r: R) {
        let joue = self.musique_joue();
        let mut x = r.x + 9.0;
        if joue {
            self.pochette(R::new(r.x + 6.0, r.y + 5.0, 22.0, 22.0), 6.0);
            self.ondes(r.x + 88.0, r.cy(), true);
            x = r.x + 122.0;
        }
        if let Some((d, p, pause)) = self.ile.minuteur.as_ref().map(|m| (m.reste(), m.reste().as_secs_f32() / m.total.as_secs_f32().max(1.0), m.pause.is_some())) {
            anneau(&self.g, x + 10.0, r.cy(), 7.5, 2.6, Some(p * 100.0));
            self.g.txt(&decompte(d), R::new(x + 24.0, r.y, 58.0, r.h), 13.0, 600, Al::G, bl(if pause { 0.5 } else { 0.97 }));
            x += 84.0;
        }
        for (k, on) in [self.ile.micro_actif, self.ile.camera_active, self.ile.eveil].into_iter().enumerate() {
            if !on { continue; }
            dessine_geste(&self.g, k, x + 11.0, r.cy(), 14.0, bl(0.92));
            x += 24.0;
        }
    }
    unsafe fn ile_eclair(&mut self, r: R) {
        let Some(e) = self.ile.eclair.clone() else { return };
        let y = r.cy();
        match e.signe {
            Signe::Son(v, m) => {
                haut_parleur(&self.g, r.x + 27.0, y, 18.0, bl(0.95), Some((v, m)));
                let b = R::new(r.x + 50.0, y - 3.0, r.w - 104.0, 6.0);
                self.g.rr(b, 3.0, bl(0.18));
                if v > 0.0 { self.g.rr(R::new(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, bl(if m { 0.35 } else { 1.0 })); }
                self.g.txt(&if m { "Muet".to_string() } else { format!("{:.0}", v * 100.0) }, R::new(r.right() - 50.0, r.y, 38.0, r.h), 12.5, 600, Al::D, bl(0.9));
                return;
            }
            Signe::Majuscules(on) => {
                let c = bl(if on { 1.0 } else { 0.55 });
                let x = r.x + 28.0;
                self.g.poly(&[(x, y - 8.0), (x + 8.0, y + 0.5), (x + 4.0, y + 0.5), (x + 4.0, y + 4.5), (x - 4.0, y + 4.5), (x - 4.0, y + 0.5), (x - 8.0, y + 0.5), (x, y - 8.0)], on, c, 1.6);
                if on { self.g.rr(R::new(x - 4.0, y + 6.5, 8.0, 2.0), 1.0, c); }
                self.g.txt(&e.titre, R::new(r.x + 50.0, r.y, r.w - 64.0, r.h), 13.5, 600, Al::G, bl(0.96));
                return;
            }
            _ => {}
        }
        let q = R::new(r.x + 10.0, r.y + 9.0, 36.0, 36.0);
        if let Some((k, im)) = &e.image {
            let z = (q.w / im.w as f32).min(q.h / im.h as f32);
            let (w, h) = (im.w as f32 * z, im.h as f32 * z);
            self.g.image(*k, im, R::new(q.cx() - w / 2.0, q.cy() - h / 2.0, w, h), 1.0);
        } else {
            self.g.rond(q.cx(), q.cy(), 18.0, bl(0.13));
            let (x, c) = (q.cx(), bl(0.96));
            match e.signe {
                Signe::Batterie(p, ch) => batterie(&self.g, x, y + if ch { 1.5 } else { 0.0 }, 21.0, c, p, ch),
                Signe::Copie => presse_papiers(&self.g, x, y, 17.0, c),
                Signe::Reseau(n) => reseau(&self.g, x, y, 18.0, c, n, None),
                Signe::Claude(p) => anneau(&self.g, x, y, 10.0, 3.4, Some(p)),
                Signe::Fini => { self.g.cercle(x, y + 1.0, 8.5, c, 1.8); self.g.trait_((x, y + 1.0), (x, y - 4.0), c, 1.8); self.g.trait_((x, y + 1.0), (x + 3.5, y + 3.0), c, 1.8); self.g.trait_((x - 3.0, y - 10.5), (x + 3.0, y - 10.5), c, 1.8); }
                Signe::Notif => cloche(&self.g, x, y, 18.0, c),
                _ => self.pochette(q, 9.0),
            }
        }
        let d = if e.detail.is_empty() { 0.0 } else { 8.5 };
        let fin = if e.signe == Signe::Musique { 46.0 } else { 18.0 };
        self.g.txt(&e.titre, R::new(r.x + 58.0, y - d - 11.0, r.w - 58.0 - fin, 22.0), 13.5, 600, Al::G, bl(0.98));
        if d > 0.0 { self.g.txt(&e.detail, R::new(r.x + 58.0, y - 1.0, r.w - 58.0 - fin, 19.0), 11.5, 500, Al::G, bl(0.6)); }
        if e.signe == Signe::Musique { self.ondes(r.right() - 40.0, y, true); }
    }
    unsafe fn ile_ouvert(&mut self, r: R) {
        let pos = self.ile.pos;
        for p in 0..PAGES {
            let d = p as f32 - pos;
            if d.abs() >= 0.999 { continue; }
            let q = R::new(r.x + d * LARGE, r.y, r.w, r.h);
            match p { 0 => self.page_accueil(q), METEO => self.page_meteo(q), NOTIFS => self.page_notifs(q), FOND => self.page_fond(q), _ => self.page_reglages(q) }
        }
        // les points suivent le glissement
        let y = r.bottom() - 13.0;
        for p in 0..PAGES {
            let v = (1.0 - (p as f32 - pos).abs()).clamp(0.0, 1.0);
            let x = r.cx() + (p as f32 - (PAGES as f32 - 1.0) / 2.0) * 15.0;
            let w = 5.0 + 5.0 * v;
            self.g.rr(R::new(x - w / 2.0, y - 2.5, w, 5.0), 2.5, bl(0.28 + 0.67 * v));
            self.ile.zones.push((R::new(x - 7.5, y - 9.0, 15.0, 18.0), Geste::Page(p)));
        }
    }
    unsafe fn bouton(&mut self, c: R, t: &str, on: bool, g: Geste) {
        let s = c.has(self.ile.souris.0, self.ile.souris.1);
        self.g.rr(c, c.h / 2.0, bl(match (on, s) { (true, true) => 1.0, (true, false) => 0.92, (false, true) => 0.26, _ => 0.13 }));
        self.g.txt(t, c, 11.5, 600, Al::C, if on { gris(0.04, 1.0) } else { bl(0.92) });
        self.ile.zones.push((c, g));
    }
    fn degres(&self, c: f64) -> String { let v = if self.cfg.fahrenheit { c * 1.8 + 32.0 } else { c }.round(); format!("{}°", if v == 0.0 { 0.0 } else { v }).replace('-', "\u{2212}") }
    unsafe fn page_meteo(&mut self, r: R) {
        let p = self.ile.souris;
        let (x0, w) = (r.x + 18.0, r.w - 36.0);
        let (ville, temps, erreur, occupe, villes) = { let m = self.ile.meteo.lock().unwrap(); (m.ville.clone(), m.temps.clone(), m.erreur, m.occupe, m.villes.clone()) };
        if self.ile.saisie.is_some() || ville.is_none() {
            self.g.txt("Météo", R::new(x0, r.y + 12.0, 200.0, 24.0), 14.5, 650, Al::G, bl(0.98));
            let c = R::new(x0, r.y + 44.0, w, 36.0);
            let s = self.ile.saisie.clone();
            self.g.rr(c, 12.0, bl(if s.is_some() { 0.16 } else { 0.11 }));
            if s.is_some() { self.g.bord(c.inset(0.5), 11.5, bl(0.4), 1.0); }
            let t = s.clone().unwrap_or_default();
            self.g.txt(if t.is_empty() { "Écris le nom de ta ville" } else { &t }, R::new(c.x + 13.0, c.y, c.w - 26.0, c.h), 13.0, 500, Al::G, bl(if t.is_empty() { 0.45 } else { 0.97 }));
            if s.is_some() { let l = if t.is_empty() { 0.0 } else { self.g.largeur(&t, 13.0, 500) + 1.0 }; self.g.rr(R::new(c.x + 12.0 + l, c.y + 10.0, 1.6, 16.0), 0.8, bl(0.9)); } else { self.ile.zones.push((c, Geste::Ville)); }
            let mut y = r.y + 86.0;
            for (i, v) in villes.iter().enumerate() {
                let l = R::new(x0, y, w, 32.0);
                if l.has(p.0, p.1) || i == 0 { self.g.rr(l, 10.0, bl(if l.has(p.0, p.1) { 0.16 } else { 0.07 })); }
                let q = self.g.largeur(&v.nom, 13.0, 600).min(w * 0.55);
                self.g.txt(&v.nom, R::new(l.x + 13.0, l.y, q + 2.0, l.h), 13.0, 600, Al::G, bl(0.97));
                self.g.txt(&v.detail, R::new(l.x + q + 23.0, l.y, l.w - q - 34.0, l.h), 11.5, 500, Al::G, bl(0.5));
                self.ile.zones.push((l, Geste::Prend(i)));
                y += 34.0;
            }
            self.bouton(R::new(x0, y + 6.0, 150.0, 30.0), if occupe { "Recherche…" } else { "Utiliser ma position" }, false, Geste::Position);
            if let Some(e) = erreur { self.g.txt(e, R::new(x0 + 162.0, y + 6.0, w - 162.0, 30.0), 11.5, 500, Al::G, bl(0.6)); }
            return;
        }
        let v = ville.unwrap_or_default();
        let l = self.g.largeur(&v.nom, 13.5, 600).min(210.0);
        let z = R::new(x0 - 6.0, r.y + 11.0, l + 34.0, 24.0);
        if z.has(p.0, p.1) { self.g.rr(z, 8.0, bl(0.13)); }
        self.g.txt(&v.nom, R::new(x0, z.y, l + 4.0, z.h), 13.5, 600, Al::G, bl(0.8));
        let (a, b) = (x0 + l + 14.0, z.cy());
        self.g.poly(&[(a - 3.5, b - 1.5), (a, b + 2.0), (a + 3.5, b - 1.5)], false, bl(0.6), 1.5);
        self.ile.zones.push((z, Geste::Ville));
        self.g.txt("Open-Meteo", R::new(r.right() - 98.0, r.bottom() - 23.0, 80.0, 20.0), 9.5, 500, Al::D, bl(0.35));
        let Some(t) = temps else { self.g.txt(if let Some(e) = erreur.filter(|_| !occupe) { e } else { "Relevé en cours…" }, R::new(x0, r.y + 90.0, w, 40.0), 13.0, 500, Al::C, bl(0.6)); return };
        self.g.txt(&self.degres(t.temp), R::new(x0 - 2.0, r.y + 34.0, 130.0, 54.0), 42.0, 600, Al::G, bl(1.0));
        ciel(&self.g, t.code, t.jour, r.right() - 44.0, r.y + 40.0, 46.0);
        let lt = self.g.largeur(&self.degres(t.temp), 42.0, 600) + 16.0;
        self.g.txt(meteo::nom(t.code), R::new(x0 + lt, r.y + 41.0, w - lt - 60.0, 20.0), 13.5, 600, Al::G, bl(0.96));
        self.g.txt(&format!("Ressenti {} · {} km/h · {} % hum.", self.degres(t.ressenti), t.vent.round(), t.humidite), R::new(x0 + lt, r.y + 60.0, w - lt - 20.0, 20.0), 11.5, 500, Al::G, bl(0.55));
        let y = r.y + 96.0;
        self.g.trait_((x0, y), (r.right() - 18.0, y), bl(0.10), 1.0);
        let c = w / 7.0;
        for (k, h) in t.heures.iter().take(7).enumerate() {
            let q = R::new(x0 + k as f32 * c, y + 6.0, c, 14.0);
            self.g.txt(&h.h, q, 10.5, 500, Al::C, bl(0.5));
            ciel(&self.g, h.code, h.jour, q.cx(), y + 34.0, 21.0);
            self.g.txt(&self.degres(h.temp), R::new(q.x, y + 48.0, c, 16.0), 12.0, 600, Al::C, bl(0.95));
            if h.pluie >= 20 { self.g.txt(&format!("{} %", h.pluie), R::new(q.x, y + 62.0, c, 13.0), 9.5, 500, Al::C, bl(0.5)); }
        }
        let y = y + 82.0;
        self.g.trait_((x0, y), (r.right() - 18.0, y), bl(0.10), 1.0);
        let c = w / 5.0;
        for (k, j) in t.jours.iter().skip(1).take(5).enumerate() {
            let q = R::new(x0 + k as f32 * c, y + 8.0, c, 14.0);
            let n = crate::util::jour_semaine(j.date.0, j.date.1, j.date.2);
            self.g.txt(&if k == 0 { "Demain".into() } else { NOMS[n as usize % 7].to_string() }, q, 10.5, 500, Al::C, bl(0.5));
            ciel(&self.g, j.code, true, q.cx(), y + 37.0, 23.0);
            self.g.txt(&format!("{}  {}", self.degres(j.max), self.degres(j.min)), R::new(q.x, y + 53.0, c, 16.0), 11.5, 600, Al::C, bl(0.9));
        }
    }
    unsafe fn page_notifs(&mut self, r: R) {
        let p = self.ile.souris;
        let (x0, w) = (r.x + 18.0, r.w - 36.0);
        let (l, refus) = { let n = self.ile.notifs.lock().unwrap(); (n.l.clone(), n.refus) };
        self.g.txt("Notifications", R::new(x0, r.y + 12.0, 200.0, 24.0), 14.5, 650, Al::G, bl(0.98));
        if l.is_empty() {
            self.g.txt(if refus { "Windows ne laisse pas Îlots lire les notifications" } else { "Rien de nouveau" }, R::new(x0, r.y + 50.0, w, 40.0), 12.5, 500, Al::C, bl(0.55));
            if refus { self.bouton(R::new(r.right() - 18.0 - 110.0, r.y + 11.0, 110.0, 26.0), "Autoriser", false, Geste::Autorise); }
            return;
        }
        self.bouton(R::new(r.right() - 18.0 - 96.0, r.y + 11.0, 96.0, 26.0), "Tout effacer", false, Geste::Vide);
        let d = self.ile.defile.min(l.len().saturating_sub(4));
        for (k, n) in l.iter().skip(d).take(4).enumerate() {
            let q = R::new(x0 - 6.0, r.y + 46.0 + k as f32 * 54.0, w + 12.0, 51.0);
            let s = q.has(p.0, p.1);
            self.g.rr(q, 14.0, bl(if s { 0.15 } else { 0.07 }));
            self.ile.zones.push((q, Geste::Notif(n.id)));
            let i = R::new(q.x + 10.0, q.cy() - 14.0, 28.0, 28.0);
            match &n.logo { Some((k, im)) => self.g.image(*k, im, i, 1.0), None => { self.g.rond(i.cx(), i.cy(), 14.0, bl(0.15)); cloche(&self.g, i.cx(), i.cy(), 15.0, bl(0.9)); } }
            let (tx, tw) = (q.x + 48.0, q.w - 48.0 - 60.0);
            self.g.txt(&n.titre, R::new(tx, q.y + 6.0, tw, 20.0), 12.5, 600, Al::G, bl(0.97));
            self.g.txt(if n.texte.is_empty() { &n.appli } else { &n.texte }, R::new(tx, q.y + 25.0, tw + if s { 14.0 } else { 46.0 }, 18.0), 11.5, 500, Al::G, bl(0.6));
            if s {
                let c = R::new(q.right() - 36.0, q.cy() - 13.0, 26.0, 26.0);
                let v = c.has(p.0, p.1);
                if v { self.g.rond(c.cx(), c.cy(), 13.0, bl(0.2)); }
                let co = bl(if v { 1.0 } else { 0.6 });
                self.g.trait_((c.cx() - 4.0, c.cy() - 4.0), (c.cx() + 4.0, c.cy() + 4.0), co, 1.6);
                self.g.trait_((c.cx() - 4.0, c.cy() + 4.0), (c.cx() + 4.0, c.cy() - 4.0), co, 1.6);
                self.ile.zones.push((c, Geste::Efface(n.id)));
            } else {
                let a = (epoch() - n.quand).max(0);
                let t = if a < 60 { "à l'instant".into() } else if a < 3600 { format!("{} min", a / 60) } else if a < 86400 { format!("{} h", a / 3600) } else { format!("{} j", a / 86400) };
                self.g.txt(&t, R::new(q.right() - 72.0, q.y + 6.0, 60.0, 20.0), 10.5, 500, Al::D, bl(0.45));
            }
        }
    }
    unsafe fn page_fond(&mut self, r: R) {
        let p = self.ile.souris;
        let (x0, w) = (r.x + 18.0, r.w - 36.0);
        // relue seulement si elle a changé sur le disque
        if self.ile.fonds.as_ref().map(|f| f.1.elapsed().as_millis() > 900).unwrap_or(true) {
            let d = std::fs::metadata(config::dossier().join("fonds.json")).and_then(|m| m.modified()).ok();
            if self.ile.fonds.is_none() || d != self.ile.fonds_date { self.ile.fonds = Some((fond::Biblio::lit(), Instant::now())); self.ile.fonds_date = d; self.ile.fonds_vig = None; }
            else if let Some(f) = &mut self.ile.fonds { f.1 = Instant::now(); }
        }
        let (nom, chemin) = { let b = &self.ile.fonds.as_ref().unwrap().0; b.fond(&b.choix).map(|f| (f.nom.clone(), f.chemin.clone())).unwrap_or_default() };
        let on = self.cfg.fond;
        self.g.txt("Fond animé", R::new(x0, r.y + 12.0, 200.0, 24.0), 14.5, 650, Al::G, bl(0.98));
        let c = R::new(r.right() - 62.0, r.y + 13.0, 44.0, 23.0);
        self.g.rr(c, 11.5, bl(if on { 0.94 } else { 0.2 }));
        self.g.rond(if on { c.right() - 11.5 } else { c.x + 11.5 }, c.cy(), 8.0, if on { gris(0.04, 1.0) } else { bl(0.92) });
        self.ile.zones.push((R::new(c.x - 6.0, c.y - 6.0, c.w + 12.0, c.h + 12.0), Geste::Fond));
        let v = R::new(x0, r.y + 48.0, 144.0, 81.0);
        if self.ile.fonds_vig.as_ref().map(|f| f.0 != chemin || (f.1.is_none() && f.2.elapsed().as_millis() > 900)).unwrap_or(true) { let i = fond::vignette(&chemin).map(|i| (graine_px(&i.px) ^ 7, Arc::new(i))); self.ile.fonds_vig = Some((chemin.clone(), i, Instant::now())); }
        match self.ile.fonds_vig.as_ref().and_then(|f| f.1.clone()) { Some((k, i)) => self.g.image(k, &i, v, if on { 1.0 } else { 0.4 }), None => self.g.rr(v, 6.0, bl(0.08)) }
        self.g.bord(v.inset(-0.5), 4.0, bl(0.18), 1.0);
        let tx = x0 + 158.0;
        self.g.txt(&nom, R::new(tx, r.y + 46.0, w - 158.0, 22.0), 13.5, 600, Al::G, bl(0.96));
        let k = self.lien.cout;
        let gpu = self.perf.lock().unwrap().gpu_fond;
        let (a, b) = if !on { ("Éteint : ne consomme rien".to_string(), String::new()) } else if k.pause == 1 { ("En pause".into(), "une fenêtre couvre l'écran".into()) } else if k.pause > 0 { ("En pause".into(), "pour économiser la batterie".into()) } else { (format!("Processeur {} % · GPU {:.0} %", virg(k.cpu as f64, 1), gpu), format!("{} Mo · {} images/s", k.ram / 1048576, k.images_s)) };
        self.g.txt(&a, R::new(tx, r.y + 67.0, w - 158.0, 18.0), 11.5, 500, Al::G, bl(0.6));
        self.g.txt(&b, R::new(tx, r.y + 83.0, w - 158.0, 18.0), 11.5, 500, Al::G, bl(0.6));
        for (i, av) in [(0, false), (1, true)] {
            let c = R::new(tx + i as f32 * 40.0, r.y + 103.0, 34.0, 27.0);
            let s = c.has(p.0, p.1) && on;
            self.g.rr(c, 13.5, bl(if s { 0.26 } else { 0.13 }));
            let (x, y, d) = (c.cx(), c.cy(), if av { 1.0 } else { -1.0 });
            self.g.poly(&[(x - 2.5 * d, y - 5.0), (x + 2.5 * d, y), (x - 2.5 * d, y + 5.0)], false, bl(if on { 0.92 } else { 0.35 }), 1.7);
            self.ile.zones.push((c, Geste::FondAvance(av)));
        }
        let l = (w - 8.0) / 2.0;
        let sou = self.ile.fonds.as_ref().map(|f| f.0.souris).unwrap_or(true);
        self.bouton(R::new(x0, r.y + 144.0, l, 32.0), if sou { "Effets souris : oui" } else { "Effets souris : non" }, sou && on, Geste::FondSouris);
        self.bouton(R::new(x0 + l + 8.0, r.y + 144.0, l, 32.0), "Ouvrir la galerie", false, Geste::Galerie);
    }
    unsafe fn page_reglages(&mut self, r: R) {
        let (x0, w) = (r.x + 18.0, r.w - 36.0);
        let c = (w - 18.0) / 4.0;
        let mut y = r.y + 12.0;
        let sil = self.cfg.ile_silences.clone();
        let bts = self.cfg.ile_boutons.clone();
        for (titre, l) in [("Ce qu'elle annonce", ANNONCES), ("Ses quatre boutons", BOUTONS)] {
            self.g.txt(titre, R::new(x0, y, w, 20.0), 12.0, 600, Al::G, bl(0.6));
            for (k, (cle, nom)) in l.into_iter().enumerate() {
                let q = R::new(x0 + (k % 4) as f32 * (c + 6.0), y + 24.0 + (k / 4) as f32 * 34.0, c, 28.0);
                let (on, g) = if l == ANNONCES { (!sil.iter().any(|s| s == cle), Geste::Annonce(cle)) } else { (bts.iter().any(|s| s == cle), Geste::Choix(cle)) };
                self.bouton(q, match nom { "Rester éveillé" => "Éveillé", "Mode sombre" => "Sombre", n => n }, on, g);
            }
            y += 100.0;
        }
        self.g.txt("Affichage", R::new(x0, y, w, 20.0), 12.0, 600, Al::G, bl(0.6));
        let t = self.cfg.ile_taille;
        let l = [(if t < 0.95 { "Petite" } else if t < 1.1 { "Normale" } else { "Grande" }, false, Geste::Taille), (if self.cfg.ile_clic { "Au clic" } else { "Au survol" }, false, Geste::Ouverture), ("Si agrandie", self.cfg.ile_agrandie, Geste::Agrandie), (if self.cfg.fahrenheit { "°F" } else { "°C" }, false, Geste::Unite)];
        for (k, (n, on, g)) in l.into_iter().enumerate() { self.bouton(R::new(x0 + k as f32 * (c + 6.0), y + 24.0, c, 28.0), n, on, g); }
    }
    unsafe fn page_accueil(&mut self, r: R) {
        let p = self.ile.souris;
        let mus = self.media.lock().unwrap().clone();
        let (x0, w) = (r.x + 18.0, r.w - 36.0);
        let mut y = r.y + 16.0;
        if let Some(m) = &mus {
            let q = R::new(x0, y, 58.0, 58.0);
            self.pochette(q, 13.0);
            let rt = R::new(x0 + 72.0, y + 6.0, w - 72.0 - 34.0, 24.0);
            self.g.txt(&m.titre, rt, 15.5, 650, Al::G, bl(0.99));
            self.g.txt(&m.artiste, R::new(rt.x, y + 30.0, rt.w, 20.0), 12.5, 500, Al::G, bl(0.6));
            self.ondes(r.right() - 42.0, y + 20.0, m.joue);
            self.ile.zones.push((R::new(x0, y, w, 58.0), Geste::Appli));
            // avancement
            let b = R::new(x0 + 40.0, y + 66.0, w - 80.0, 18.0);
            let vise = b.has(p.0, p.1) && m.duree > 0.0;
            let e = if vise { 7.0 } else { 5.0 };
            let part = if m.duree > 0.0 { (m.position() / m.duree) as f32 } else { 0.0 };
            self.g.rr(R::new(b.x, b.cy() - e / 2.0, b.w, e), e / 2.0, bl(0.18));
            if part > 0.0 { self.g.rr(R::new(b.x, b.cy() - e / 2.0, (b.w * part.clamp(0.0, 1.0)).max(e), e), e / 2.0, bl(0.95)); }
            if m.duree > 0.0 {
                self.g.txt(&chrono(m.position()), R::new(x0, b.y, 36.0, 18.0), 10.5, 500, Al::G, bl(0.55));
                self.g.txt(&chrono(m.duree), R::new(r.right() - 54.0, b.y, 36.0, 18.0), 10.5, 500, Al::D, bl(0.55));
                self.ile.zones.push((b, Geste::Va));
            }
            for (k, g) in [Geste::Precedent, Geste::Pause, Geste::Suivant].into_iter().enumerate() {
                let c = R::new(r.cx() - 72.0 + k as f32 * 50.0, y + 88.0, 44.0, 38.0);
                let s = c.has(p.0, p.1);
                let (x, yy, co) = (c.cx(), c.cy(), bl(if s { 1.0 } else { 0.88 }));
                if s { self.g.rond(x, yy, 19.0, bl(0.12)); }
                if k == 1 {
                    if m.joue { for d in [-6.5, 2.0] { self.g.rr(R::new(x + d, yy - 9.0, 4.5, 18.0), 1.6, co); } } else { self.g.poly(&[(x - 6.0, yy - 9.5), (x - 6.0, yy + 9.5), (x + 10.0, yy)], true, co, 0.0); }
                } else {
                    let q = if k == 0 { -1.0 } else { 1.0 };
                    for d in [-7.5, 1.0] { self.g.poly(&[(x + q * d, yy - 6.5), (x + q * d, yy + 6.5), (x + q * (d + 8.0), yy)], true, co, 0.0); }
                }
                self.ile.zones.push((c, g));
            }
            y += 134.0;
        } else {
            let t = heure();
            self.g.txt(&format!("{:02}:{:02}", t.wHour, t.wMinute), R::new(x0, y, 110.0, 40.0), 27.0, 600, Al::G, bl(0.99));
            let me = self.ile.meteo.lock().unwrap().temps.as_ref().map(|t| t.temp).map(|t| format!(" · {}", self.degres(t))).unwrap_or_default();
            self.g.txt(&format!("{} {} {}{me}", JOURS[t.wDayOfWeek as usize], t.wDay, MOIS[t.wMonth as usize - 1]), R::new(x0 + 110.0, y, w - 110.0, 40.0), 13.0, 500, Al::D, bl(0.6));
            y += 58.0;
        }
        self.g.trait_((x0, y - 5.0), (r.right() - 18.0, y - 5.0), bl(0.10), 1.0);
        // minuteur
        let bouton = |u: &mut Ui, c: R, t: &str, g: Geste| {
            let s = c.has(u.ile.souris.0, u.ile.souris.1);
            u.g.rr(c, c.h / 2.0, bl(if s { 0.95 } else { 0.13 }));
            u.g.txt(t, c, 12.0, 600, Al::C, if s { gris(0.04, 1.0) } else { bl(0.92) });
            u.ile.zones.push((c, g));
        };
        if let Some((d, part, pause)) = self.ile.minuteur.as_ref().map(|m| (m.reste(), m.reste().as_secs_f32() / m.total.as_secs_f32().max(1.0), m.pause.is_some())) {
            anneau(&self.g, x0 + 21.0, y + 33.0, 17.0, 4.5, Some(part * 100.0));
            self.g.txt(&decompte(d), R::new(x0 + 52.0, y + 13.0, 100.0, 40.0), 25.0, 600, Al::G, bl(if pause { 0.5 } else { 0.99 }));
            bouton(self, R::new(r.right() - 18.0 - 210.0, y + 18.0, 66.0, 30.0), if pause { "Reprendre" } else { "Pause" }, Geste::Suspend);
            bouton(self, R::new(r.right() - 18.0 - 138.0, y + 18.0, 66.0, 30.0), "+ 1 min", Geste::Ajoute);
            bouton(self, R::new(r.right() - 18.0 - 66.0, y + 18.0, 66.0, 30.0), "Arrêter", Geste::Arrete);
        } else {
            self.g.txt("Minuteur", R::new(x0, y + 2.0, 120.0, 22.0), 12.0, 600, Al::G, bl(0.6));
            let c = (w - 4.0 * 8.0) / 5.0;
            for (k, m) in self.cfg.ile_minuteurs.clone().into_iter().take(5).enumerate() { bouton(self, R::new(x0 + k as f32 * (c + 8.0), y + 27.0, c, 32.0), &format!("{m} min"), Geste::Lance(m)); }
        }
        y += 76.0;
        self.g.trait_((x0, y - 5.0), (r.right() - 18.0, y - 5.0), bl(0.10), 1.0);
        // actions rapides, au choix
        let (sombre, bt) = { let e = self.rap.lock().unwrap(); (e.sombre, e.bluetooth == Some(true)) };
        let l: Vec<(&'static str, &'static str)> = self.cfg.ile_boutons.iter().filter_map(|b| BOUTONS.iter().find(|x| x.0 == b)).take(4).copied().collect();
        let c = w / l.len().max(1) as f32;
        for (k, (cle, nom)) in l.into_iter().enumerate() {
            let on = match cle { "micro" => self.ile.micro_coupe == Some(true), "eveil" => self.ile.eveil, "sombre" => sombre, "bluetooth" => bt, _ => false };
            let nom = if cle == "micro" && on { "Micro coupé" } else { nom };
            let q = R::new(x0 + k as f32 * c, y, c, 70.0);
            let s = q.has(p.0, p.1);
            let (x, yy) = (q.cx(), y + 25.0);
            self.g.rond(x, yy, 20.0, bl(if on { if s { 1.0 } else { 0.94 } } else if s { 0.24 } else { 0.13 }));
            let co = if on { gris(0.04, 1.0) } else { bl(0.94) };
            match cle {
                "sombre" | "bluetooth" => { let n = if cle == "sombre" { 2 } else { 1 }; self.g.image(graine(&format!("ilepic{n}{on}")), &rapides::pictogramme(n, on), R::new(x - 10.0, yy - 10.0, 20.0, 20.0), 1.0) }
                "claude" => { self.g.poly(&[(x - 7.0, yy - 6.0), (x - 1.0, yy), (x - 7.0, yy + 6.0)], false, co, 1.9); self.g.trait_((x + 1.0, yy + 6.0), (x + 8.0, yy + 6.0), co, 1.9); }
                _ => dessine_geste(&self.g, match cle { "micro" => 0, "eveil" => 2, "verrou" => 4, "calcul" => 5, _ => 3 }, x, yy, 19.0, co),
            }
            if cle == "micro" && on { self.g.trait_((x - 7.5, yy - 7.5), (x + 7.5, yy + 7.5), co, 1.8); }
            self.g.txt(nom, R::new(q.x, y + 49.0, q.w, 18.0), 10.5, 500, Al::C, bl(if s || on { 0.95 } else { 0.62 }));
            self.ile.zones.push((q, Geste::Bouton(cle)));
        }
    }
    /// Essais : chaque état dessiné une fois, sans animation.
    pub unsafe fn ile_demo(&mut self, dossier: &str) {
        self.ile_place(true);
        let f = |u: &mut Ui, n: &str| { u.ile_vise(); u.ile.w = u.ile.fw; u.ile.h = u.ile.fh; u.ile.fondu = Instant::now() - Duration::from_secs(1); u.ile_dessine(); ecrit_image(u.ile.s.as_mut().unwrap(), &format!("{dossier}/ile_{n}.bgra")); };
        let m = self.media.lock().unwrap().take();
        f(self, "repos");
        self.ile.minuteur = Some(Minuteur { fin: Instant::now() + Duration::from_secs(272), total: Duration::from_secs(600), pause: None });
        f(self, "minuteur");
        *self.media.lock().unwrap() = m;
        self.ile.micro_actif = true;
        f(self, "compact");
        for (n, s, t, d) in [("son", Signe::Son(0.64, false), "", ""), ("batterie", Signe::Batterie(78, true), "En charge", "Pleine dans 41 min"), ("majuscules", Signe::Majuscules(true), "Majuscules", ""), ("musique", Signe::Musique, "Midnight City", "M83"), ("copie", Signe::Copie, "Copié", "https://github.com/exemple"), ("fini", Signe::Fini, "Minuteur terminé", "Clique pour arrêter")] {
            self.ile.eclair = None; self.ile.vue = Vue::Repos;
            self.ile_annonce(s, t, d, None, 9.0); f(self, n);
        }
        self.ile.eclair = None;
        self.ile.survol = Some(Instant::now() - Duration::from_secs(1));
        f(self, "ouvert");
        self.ile.minuteur = None; self.media.lock().unwrap().take(); self.ile.eveil = true;
        f(self, "ouvert2");
        self.ile.eveil = false;
        self.ile.page = METEO; self.ile.pos = 1.0;
        f(self, "meteo0");
        { let mut m = self.ile.meteo.lock().unwrap(); m.villes = vec![config::Ville { nom: "Paris".into(), detail: "Île-de-France, France".into(), ..Default::default() }, config::Ville { nom: "Paris".into(), detail: "Texas, États-Unis".into(), ..Default::default() }]; }
        self.ile.saisie = Some("pari".into());
        f(self, "meteo1");
        self.ile.saisie = None;
        { let mut m = self.ile.meteo.lock().unwrap(); m.ville = Some(config::Ville { nom: "Montréal".into(), ..Default::default() });
          m.temps = Some(meteo::Temps { temp: -4.2, ressenti: -9.6, humidite: 80, vent: 18.0, code: 73, jour: true,
            heures: [(0, true), (2, true), (3, true), (45, true), (63, false), (95, false), (0, false)].iter().enumerate().map(|(i, c)| meteo::Heure { h: format!("{} h", 12 + i * 2), temp: -4.0 + i as f64, code: c.0, jour: c.1, pluie: i as i64 * 12 }).collect(),
            jours: [3, 2, 0, 80, 85, 95].iter().enumerate().map(|(i, c)| meteo::Jour { date: (2026, 12, 27 + i as i32), code: *c, max: i as f64, min: i as f64 - 7.0 }).collect() }); }
        f(self, "meteo2");
        self.ile.page = NOTIFS; self.ile.pos = 2.0;
        f(self, "notifs0");
        let n = |id: u32, t: &str, x: &str, a: i64| notifs::Notif { id, titre: t.into(), texte: x.into(), quand: epoch() - a, appli: "Discord".into(), ..Default::default() };
        self.ile.notifs.lock().unwrap().l = vec![n(1, "Yassine", "On se voit demain à 10 h pour l'atelier ?", 20), n(2, "Discord", "Nouveau message dans #général", 300), n(3, "Outlook", "Compte rendu de la réunion de mardi", 7300)];
        f(self, "notifs");
        self.ile.page = FOND; self.ile.pos = 3.0; self.cfg.fond = true; self.lien.cout = fond::Cout { cpu: 0.6, ram: 74 << 20, gpu: 0.0, images_s: 30, pause: 0 };
        f(self, "fond");
        self.cfg.fond = false;
        self.ile.page = REGLAGES; self.ile.pos = 4.0;
        f(self, "reglages");
        self.ile.pos = 1.4; self.ile.page = METEO;
        f(self, "glisse");
        self.ile.page = 0; self.ile.pos = 0.0; self.ile.survol = None; self.ile.sortie = None; self.ile_place(false);
    }
}
/// Jours courts, dans l'ordre de `jour_semaine`.
const NOMS: [&str; 7] = ["Lun.", "Mar.", "Mer.", "Jeu.", "Ven.", "Sam.", "Dim."];
pub unsafe fn cloche(g: &Gfx, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F) {
    let e = t * 0.1;
    g.arc(x, y - t * 0.08, t * 0.29, 180.0, 360.0, c, e);
    g.poly(&[(x - t * 0.29, y - t * 0.08), (x - t * 0.29, y + t * 0.10), (x - t * 0.42, y + t * 0.26), (x + t * 0.42, y + t * 0.26), (x + t * 0.29, y + t * 0.10), (x + t * 0.29, y - t * 0.08)], false, c, e);
    g.arc(x, y + t * 0.32, t * 0.12, 10.0, 170.0, c, e);
}
/// Temps qu'il fait, dans un carré de côté `t`.
unsafe fn ciel(g: &Gfx, code: i64, jour: bool, x: f32, y: f32, t: f32) {
    let c = gris(0.96, 1.0);
    let astre = |x: f32, y: f32, t: f32| {
        if jour {
            g.rond(x, y, t * 0.21, c);
            for k in 0..8 { let (s, o) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos(); g.trait_((x + o * t * 0.32, y + s * t * 0.32), (x + o * t * 0.43, y + s * t * 0.43), c, t * 0.075); }
        } else { g.rond(x, y, t * 0.30, c); g.rond(x + t * 0.15, y - t * 0.11, t * 0.26, gris(0.0, 1.0)); }
    };
    let nuage = |x: f32, y: f32, t: f32, d: f32, c| {
        g.rond(x - t * 0.20, y + t * 0.04, t * 0.17 + d, c);
        g.rond(x + t * 0.03, y - t * 0.09, t * 0.24 + d, c);
        g.rond(x + t * 0.25, y + t * 0.05, t * 0.16 + d, c);
        g.rr(R::new(x - t * 0.37 - d, y + t * 0.01 - d, t * 0.78 + 2.0 * d, t * 0.20 + 2.0 * d), t * 0.10 + d, c);
    };
    match code {
        0 => astre(x, y, t),
        1 | 2 => { astre(x + t * 0.17, y - t * 0.15, t * 0.85); nuage(x - t * 0.05, y + t * 0.13, t * 0.9, t * 0.06, gris(0.0, 1.0)); nuage(x - t * 0.05, y + t * 0.13, t * 0.9, 0.0, c); }
        45 | 48 => for (k, l) in [0.30, 0.42, 0.36].into_iter().enumerate() { let q = y + t * (k as f32 - 1.0) * 0.22; g.trait_((x - t * l, q), (x + t * l, q), c, t * 0.09); },
        51..=67 | 71..=86 | 95..=99 => {
            nuage(x, y - t * 0.12, t * 0.95, 0.0, c);
            let b = y + t * 0.22;
            if code >= 95 { g.poly(&[(x + t * 0.06, b - t * 0.08), (x - t * 0.12, b + t * 0.13), (x, b + t * 0.13), (x - t * 0.05, b + t * 0.30), (x + t * 0.14, b + t * 0.06), (x + t * 0.02, b + t * 0.06)], true, c, 0.0); }
            else if (71..=77).contains(&code) || code >= 85 { for (i, d) in [(-0.22, 0.0), (0.02, 0.10), (0.25, 0.0)] { g.rond(x + t * i, b + t * (0.05 + d), t * 0.055, c); } }
            else { for (i, d) in [(-0.20, 0.0), (0.03, 0.06), (0.25, 0.0)] { g.trait_((x + t * i, b + t * d), (x + t * (i - 0.06), b + t * (d + 0.17)), c, t * 0.07); } }
        }
        _ => nuage(x, y, t, 0.0, c),
    }
}
/// 0 micro, 1 caméra, 2 tasse (rester éveillé), 3 capture d'écran, 4 cadenas, 5 calculatrice.
pub unsafe fn dessine_geste(g: &Gfx, i: usize, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F) {
    let e = t * 0.095;
    match i {
        0 => {
            g.rr(R::new(x - t * 0.15, y - t * 0.46, t * 0.30, t * 0.54), t * 0.15, c);
            g.arc(x, y - t * 0.08, t * 0.29, 8.0, 172.0, c, e);
            g.trait_((x, y + t * 0.24), (x, y + t * 0.42), c, e);
        }
        1 => { g.rr(R::new(x - t * 0.46, y - t * 0.27, t * 0.60, t * 0.54), t * 0.13, c); g.poly(&[(x + t * 0.20, y - t * 0.04), (x + t * 0.46, y - t * 0.24), (x + t * 0.46, y + t * 0.24), (x + t * 0.20, y + t * 0.04)], true, c, 0.0); }
        2 => {
            g.poly(&[(x - t * 0.36, y - t * 0.12), (x + t * 0.22, y - t * 0.12), (x + t * 0.17, y + t * 0.34), (x - t * 0.31, y + t * 0.34)], true, c, 0.0);
            g.arc(x + t * 0.22, y + t * 0.07, t * 0.15, -80.0, 80.0, c, e);
            for d in [-0.18, 0.05] { g.trait_((x + t * d, y - t * 0.27), (x + t * d, y - t * 0.42), c, e); }
        }
        4 => { g.rr(R::new(x - t * 0.32, y - t * 0.06, t * 0.64, t * 0.48), t * 0.10, c); g.arc(x, y - t * 0.12, t * 0.20, 180.0, 360.0, c, e); for d in [-0.20, 0.20] { g.trait_((x + t * d, y - t * 0.13), (x + t * d, y), c, e); } }
        5 => { g.bord(R::new(x - t * 0.30, y - t * 0.42, t * 0.60, t * 0.84), t * 0.10, c, e); g.rr(R::new(x - t * 0.17, y - t * 0.29, t * 0.34, t * 0.15), t * 0.03, c); for i in 0..3 { for j in 0..2 { g.rond(x + t * (i as f32 - 1.0) * 0.145, y + t * (0.04 + j as f32 * 0.18), t * 0.055, c); } } }
        _ => {
            let (a, b) = (t * 0.40, t * 0.20);
            for (i, j) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] { g.poly(&[(x + i * (a - b), y + j * a), (x + i * a, y + j * a), (x + i * a, y + j * (a - b))], false, c, e); }
            g.rond(x, y, t * 0.13, c);
        }
    }
}
