//! Galerie des fonds animés : sa fenêtre, et ce que fait chaque clic. Vit dans le processus des fonds.
//! Ordre d'emprunt, toujours le même : `atelier`, puis `avec`.
use super::{atelier::*, biblio::*, catalogue::{self, Item, Ordre, Source}, galerie_dessin::*};
use crate::socle::{config, formats::ext};
use crate::systeme::{fenetres::*, image::Img, nos_fenetres::*, processus::lance};
use crate::dessin::{controles::*, essais::*, gfx::*};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{atomic::Ordering::Relaxed, mpsc::Sender, Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, *};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Ce que fait un clic dans la galerie.
#[derive(Clone, PartialEq, Debug)]
pub enum Q {
    // fenêtre
    Ferme, Reduit, Allume, Onglet(u8),
    /// Rien, mais la zone couvre ce qui est dessous.
    Champ,
    // bibliothèque
    Ajoute, Prend(String), Retire(String), Genre(u8),
    // réglages du fond choisi. `Curseur` : voir `regle`
    Effet(u8), Cadre(&'static str), Teinte(usize), Curseur(u8), Defaut, Ecran(Option<String>),
    // réglages de tous les fonds
    Images(u32), AsciiS(u32), Agrandie(bool), Batterie(u8), Rotation(u32), Souris(bool),
    // Workshop et banques en ligne
    Trouve(Box<Item>), Source(Source), Cherche, Suite, Site(&'static str), Relit,
    // fichier arrivé dans Téléchargements
    Garde(String), Ignore(String),
}
pub const MA_GALERIE: u8 = 0;
pub const WORKSHOP: u8 = 1;
pub const EN_LIGNE: u8 = 2;
/// Ce que la galerie retient tant qu'elle est ouverte.
#[derive(Default)]
pub struct Etat {
    pub onglet: u8, pub defile: f32,
    /// Ma galerie : genre montré (0 : tous), et texte cherché.
    pub genre: u8, pub texte: Saisie,
    /// Écran dont on règle le fond ; None : tous.
    pub ecran: Option<String>,
    /// Curseur tenu, et sa place.
    pub tire: Option<(Q, R)>,
    pub vignettes: HashMap<String, Option<Img>>,
    /// Fonds dont on a déjà tenté de fabriquer la vignette.
    essayees: Vec<String>,
}
impl Etat {
    /// Le fond qu'on règle.
    pub fn choix(&self, a: &Atelier) -> String { match &self.ecran { Some(e) => a.chemin_pour(e), None => a.b.choix.clone() } }
}
struct Galerie {
    h: HWND, g: Gfx, s: Option<Surface>, ech: f32, x: i32, y: i32,
    /// Elle n'a pas encore été montrée : sa place vient de nous, ensuite de Windows.
    neuve: bool,
    zones: Zones<Q>, souris: (f32, f32), e: Etat,
}
thread_local! { static GALERIE_OUVERTE: RefCell<Option<Galerie>> = const { RefCell::new(None) }; }
fn avec<T>(f: impl FnOnce(&mut Galerie) -> T) -> Option<T> { GALERIE_OUVERTE.with(|g| g.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f))) }
/// Vrai aussi si l'état est emprunté : répondre non ferait fermer le processus.
pub fn ouverte() -> bool { GALERIE_OUVERTE.with(|g| g.try_borrow().map(|g| g.is_some()).unwrap_or(true)) }

/// Fonds trouvés ailleurs. Rien ne démarre avant la première ouverture de la galerie.
static CATALOGUE: OnceLock<(catalogue::Partage, Mutex<Sender<Ordre>>)> = OnceLock::new();
pub fn cat() -> &'static catalogue::Partage { &CATALOGUE.get_or_init(|| { let (p, t) = catalogue::demarre(); (p, Mutex::new(t)) }).0 }
fn commande(o: Ordre) { cat(); if let Some(c) = CATALOGUE.get() { let _ = c.1.lock().unwrap().send(o); } }
pub fn finis() -> Vec<(String, String, String, Option<Img>)> { CATALOGUE.get().map(|c| std::mem::take(&mut c.0.lock().unwrap().finis)).unwrap_or_default() }

// ---- fenêtre ----
pub unsafe fn ouvre() {
    if let Some(h) = avec(|g| g.h) { let _ = ShowWindow(h, SW_RESTORE); passe_devant(h); return; }
    cat();
    catalogue::VEILLE.store(true, Relaxed);
    let Ok(g) = Gfx::new(&config::lit().0.police) else { return };
    let hi = GetModuleHandleW(None).unwrap();
    let (ex, style) = (WS_EX_LAYERED | WS_EX_APPWINDOW | WS_EX_ACCEPTFILES, WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU);
    let Ok(h) = CreateWindowExW(ex, CLASSE_GALERIE, w!("Fonds animés"), style, 0, 0, 0, 0, None, None, Some(hi.into()), None) else { return };
    let Some(e) = ecran(MonitorFromPoint(souris(), MONITOR_DEFAULTTOPRIMARY)) else { return };
    let r = e.travail;
    let ech = e.ech.min((r.bottom - r.top) as f32 / (H + 2.0 * O)).min((r.right - r.left) as f32 / (L + 2.0 * O));
    let mut u = Galerie::neuve(h, g, ech);
    if let Some(s) = &u.s { (u.x, u.y) = (r.left + (r.right - r.left - s.w) / 2, r.top + (r.bottom - r.top - s.h) / 2); }
    GALERIE_OUVERTE.with(|x| *x.borrow_mut() = Some(u));
    rafraichit();
    let _ = ShowWindow(h, SW_SHOW);
    passe_devant(h);
}
pub unsafe fn rafraichit() { atelier(|a| avec(|g| g.dessine(a))); }
/// Une vignette à la fois, entre deux images du fond.
pub unsafe fn travaille() {
    if !ouverte() { return; }
    let fait = atelier(|a| avec(|g| {
        let e = &mut g.e;
        let manque = |f: &&Fond| !e.essayees.contains(&f.chemin) && e.vignettes.get(&f.chemin).is_none_or(|v| v.is_none());
        let Some(f) = a.b.liste.iter().find(manque).cloned() else { return false };
        a.m.fabrique_vignette(&f);
        e.vignettes.remove(&f.chemin);
        e.essayees.push(f.chemin);
        true
    })).flatten();
    if fait == Some(true) { rafraichit(); }
}
impl Galerie {
    unsafe fn neuve(h: HWND, g: Gfx, ech: f32) -> Galerie {
        let s = Surface::new(h, ((L + 2.0 * O) * ech) as i32, ((H + 2.0 * O) * ech) as i32);
        Galerie {
            h, g, s: Some(s), ech, x: 0, y: 0, neuve: true, zones: Default::default(), souris: (-1.0, -1.0),
            e: Etat { texte: Saisie::neuve(40), ..Default::default() }
        }
    }
    unsafe fn dessine(&mut self, a: &Atelier) {
        if IsIconic(self.h).as_bool() { return; }
        let Some(mut s) = self.s.take() else { return };
        self.g.debut(&s, self.ech);
        self.zones.vide();
        // le curseur tenu reste éclairé
        let tire = self.e.tire.clone().map(|t| t.0);
        let mut toile = Toile { g: &mut self.g, zones: &mut self.zones, p: self.souris, ech: self.ech, tire: tire.as_ref() };
        peint(&mut toile, &mut self.e, a);
        self.g.fin(&mut s);
        let mut w = RECT::default();
        let _ = GetWindowRect(self.h, &mut w);
        if !self.neuve && w.right > w.left { (self.x, self.y) = (w.left, w.top); }
        self.neuve = false;
        s.montre(self.x, self.y, 255);
        self.s = Some(s);
    }
    fn pointe(&mut self, l: LPARAM) { let (x, y) = xy(l); self.souris = (x as f32 / self.ech, y as f32 / self.ech); }
    unsafe fn regle(&mut self, a: &mut Atelier) {
        let Some((Q::Curseur(n), r)) = self.e.tire.clone() else { return };
        let v = part(r, self.souris.0);
        if n == SON { a.b.volume = if v < 0.02 { 0.0 } else { v }; return; }
        // les valeurs neutres attirent le curseur
        let aimant = |v: f32| if (v - 1.0).abs() < 0.05 { 1.0 } else { v };
        let c = self.e.choix(a);
        if let Some(f) = a.b.liste.iter_mut().find(|f| f.chemin == c) {
            match n {
                FORCE => f.force = aimant(v * 2.0),
                LUMIERE => f.lumiere = aimant((v * 1.5).max(0.05)),
                COULEURS => f.saturation = aimant(v * 2.0),
                FLOU => f.flou = v,
                TAILLE => f.taille = aimant(0.5 + v * 1.5),
                INTENSITE => f.intensite = aimant(v * 2.0),
                _ => f.vitesse = aimant(0.25 + v * 1.75),
            }
        }
        a.repeint();
    }
}

// ---- clics ----
/// Hors de tout emprunt : certaines actions ferment la fenêtre ou lancent un programme.
unsafe fn agit(q: Q) {
    match q {
        Q::Ferme => { if let Some(h) = avec(|g| g.h) { let _ = DestroyWindow(h); } return; }
        Q::Reduit => { if let Some(h) = avec(|g| g.h) { let _ = ShowWindow(h, SW_MINIMIZE); } return; }
        Q::Allume => if let Some(on) = atelier(|a| { let v = !a.actif; a.active(v); v }) { previent(on); },
        Q::Ajoute => { parcourt(); return; }
        Q::Champ | Q::Curseur(_) => return,
        Q::Site(u) => { lance(u.into(), String::new()); return; }
        Q::Genre(n) => { avec(|g| (g.e.genre, g.e.defile) = (n, 0.0)); }
        Q::Onglet(n) => {
            avec(|g| (g.e.onglet, g.e.defile) = (n, 0.0));
            let vide = { let e = cat().lock().unwrap(); e.res.is_empty() && !e.occupe };
            if n == WORKSHOP { commande(Ordre::Workshop); } else if n == EN_LIGNE && vide { commande(Ordre::Cherche(false)); }
        }
        Q::Relit => commande(Ordre::Workshop),
        Q::Source(s) => {
            { let mut e = cat().lock().unwrap(); if e.source == s { return; } e.source = s; e.res.clear(); }
            cherche();
        }
        Q::Cherche => cherche(),
        Q::Suite => if !cat().lock().unwrap().occupe { commande(Ordre::Cherche(true)); },
        Q::Garde(f) => { oublie_recu(&f); depose(&[f]); }
        Q::Ignore(f) => oublie_recu(&f),
        // sur le disque : tout de suite. En ligne : une fois téléchargé
        Q::Trouve(i) if i.fichier.starts_with("https://") => commande(Ordre::Prend(*i)),
        Q::Trouve(i) => { let v = cat().lock().unwrap().vig.get(&i.id).cloned(); adopte(&i.fichier, &i.titre, &i.credit, v.as_ref()); }
        Q::Ecran(e) => { avec(|g| g.e.ecran = e); }
        Q::Prend(c) => prend(c),
        q => { atelier(|a| { let choix = avec(|g| g.e.choix(a)).unwrap_or_default(); change(a, &choix, q); }); }
    }
    rafraichit();
}
unsafe fn cherche() { avec(|g| g.e.defile = 0.0); commande(Ordre::Cherche(false)); }
fn oublie_recu(f: &str) { cat().lock().unwrap().recus.retain(|x| x != f); }
/// Choisit un fond, pour tous les écrans ou pour celui qu'on règle. Allume le fond s'il était éteint.
unsafe fn prend(c: String) {
    let ecran = avec(|g| g.e.ecran.clone()).flatten();
    let allume = atelier(|a| {
        if let Some(f) = a.b.liste.iter_mut().find(|f| f.chemin == c) { f.erreur.clear(); }
        match ecran { Some(e) => { a.b.par_ecran.insert(e, c); } None => { a.b.choix = c; a.b.par_ecran.clear(); } }
        a.b.ecrit();
        let eteint = !a.actif;
        if eteint { a.active(true); } else { a.choisit(); }
        a.repeint();
        eteint
    });
    if allume == Some(true) { previent(true); }
}
/// Change un réglage du fond `choix`, ou de tous.
unsafe fn change(a: &mut Atelier, choix: &str, q: Q) {
    let b = &mut a.b;
    let mut retire = false;
    match q {
        Q::Retire(c) => {
            b.liste.retain(|f| f.chemin != c);
            b.par_ecran.retain(|_, v| *v != c);
            if b.choix == c { b.choix = "scene:caracteres".into(); }
            retire = true;
        }
        Q::Images(n) => b.images_s = n,
        Q::AsciiS(n) => { b.ascii_s = n; b.images_s = b.images_s.max(n); }
        Q::Agrandie(v) => b.pause_agrandie = v,
        Q::Batterie(n) => b.batterie = n,
        Q::Rotation(n) => b.rotation_min = n,
        Q::Souris(v) => b.souris = v,
        q => if let Some(f) = b.liste.iter_mut().find(|f| f.chemin == choix) {
            match q {
                Q::Effet(0) => f.parallaxe = !f.parallaxe,
                Q::Effet(1) => f.ondes = !f.ondes,
                Q::Effet(2) => f.halo = !f.halo,
                Q::Effet(_) => f.trainee = !f.trainee,
                Q::Cadre(n) => f.cadrage = n.to_string(),
                Q::Teinte(n) => f.teinte = n,
                Q::Defaut => {
                    let s = f.scene().is_some();
                    *f = Fond { chemin: f.chemin.clone(), nom: f.nom.clone(), parallaxe: !s, ondes: !s, ..Default::default() };
                }
                _ => {}
            }
        },
    }
    a.b.ecrit();
    if retire && a.actif { a.choisit(); }
    a.repeint();
}
/// Sélecteur de fichiers de Windows, à part pour que le fond continue de bouger.
unsafe fn parcourt() {
    unsafe fn choisis() -> Result<Vec<String>> {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
        let t = HSTRING::from(VIDEOS.iter().chain(&IMAGES).chain(&["hlsl"]).map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"));
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Vidéos, GIF, images"), pszSpec: PCWSTR(t.as_ptr()) }])?;
        d.Show(None)?;
        let r = d.GetResults()?;
        let mut v = vec![];
        for i in 0..r.GetCount()? {
            let n = r.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            v.push(n.to_string().unwrap_or_default());
            CoTaskMemFree(Some(n.0 as _));
        }
        Ok(v)
    }
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let (Ok(l), Ok(h)) = (choisis(), FindWindowW(CLASSE_FOND, None)) { envoie_chemins(h, 0, &l, 30_000); }
    });
}

pub unsafe extern "system" fn p_galerie(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => {
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            let (x, y) = xy(l);
            // l'en-tête sert de poignée, sauf ses boutons
            let poignee = avec(|g| { let p = ((x - r.left) as f32 / g.ech, (y - r.top) as f32 / g.ech); p.1 < O + 56.0 && g.zones.rang(p) == 0 }) == Some(true);
            return LRESULT(if poignee { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            let change = atelier(|a| avec(|g| {
                let avant = g.zones.rang(g.souris);
                g.pointe(l);
                g.regle(a);
                g.e.tire.is_some() || avant != g.zones.rang(g.souris)
            })).flatten();
            if change == Some(true) { rafraichit(); }
        }
        WM_MOUSELEAVE => { avec(|g| g.souris = (-1.0, -1.0)); rafraichit(); }
        WM_LBUTTONDOWN => {
            let tenu = atelier(|a| avec(|g| {
                g.pointe(l);
                g.e.tire = g.zones.sous(g.souris).filter(|z| matches!(z.1, Q::Curseur(_))).map(|(r, q)| (q, r));
                g.regle(a);
                g.e.tire.is_some()
            })).flatten();
            if tenu == Some(true) { SetCapture(h); rafraichit(); }
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let (tenu, q) = avec(|g| { g.pointe(l); (g.e.tire.take().is_some(), g.zones.sous(g.souris)) }).unwrap_or_default();
            // un curseur ne s'écrit qu'une fois lâché
            if tenu { atelier(|a| a.b.ecrit()); rafraichit(); } else if let Some((_, q)) = q { agit(q); }
        }
        WM_MOUSEWHEEL => { avec(|g| g.e.defile -= molette(w) as f32 / 120.0 * (PAS / 2.0)); rafraichit(); }
        WM_CHAR => if let Some(c) = caractere(w) { tape(c); },
        WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => { let _ = DestroyWindow(h); }
        WM_DROPFILES => depose(&fichiers_deposes(w)),
        WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => { rafraichit(); return DefWindowProcW(h, m, w, l); }
        WM_CLOSE => { let _ = DestroyWindow(h); }
        WM_DESTROY => {
            catalogue::VEILLE.store(false, Relaxed);
            GALERIE_OUVERTE.with(|g| if let Ok(mut g) = g.try_borrow_mut() { *g = None; });
            // sans fond ni galerie, le processus n'a plus de raison d'être
            if atelier(|a| !a.actif) == Some(true) { PostQuitMessage(0); }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// Texte tapé : il filtre la galerie, ou s'écrit dans le champ de recherche en ligne.
unsafe fn tape(c: char) {
    match avec(|g| g.e.onglet) {
        Some(MA_GALERIE) => { avec(|g| if g.e.texte.tape(c) { g.e.defile = 0.0; }); }
        Some(EN_LIGNE) if c == '\r' => { agit(Q::Cherche); return; }
        Some(EN_LIGNE) => { cat().lock().unwrap().texte.tape(c); }
        _ => return,
    }
    rafraichit();
}
/// 1 ASCII, 2 réactif, 3 vidéo, 4 image.
pub fn genre(f: &Fond) -> u8 {
    if f.ascii().is_some() { 1 } else if f.scene().is_some() { 2 } else if VIDEOS.contains(&ext(&f.chemin).as_str()) { 3 } else { 4 }
}

/// Essais : les onglets, et la souris sur chaque zone.
pub unsafe fn demo(d: &str, a: &mut Atelier) {
    let Ok(g) = Gfx::new(&config::Config::default().police) else { return };
    unsafe extern "system" fn p_essai(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }
    inscrit_classe(&WNDCLASSW { lpfnWndProc: Some(p_essai), lpszClassName: w!("IlotsGalerieEssai"), ..Default::default() });
    let h = cree(w!("IlotsGalerieEssai"), w!(""), WS_EX_LAYERED);
    let mut u = Galerie::neuve(h, g, 1.0);
    let un = |n: &str, c: &str, d: &str| Item {
        id: n.into(), titre: n.into(), credit: c.into(), fichier: format!("https://x/{n}"), detail: d.into(), ..Default::default()
    };
    {
        let mut e = cat().lock().unwrap();
        e.res = vec![un("Aurora", "NASA", "0:42"), un("Ocean", "", "HD"), un("Storm", "x", "4K")];
        e.suite = true;
        e.texte.texte = "ocean".into();
        e.cours.insert("Ocean".into(), 0.4);
    }
    let chemin = |f: Option<&Fond>| f.map(|f| f.chemin.clone()).unwrap_or_default();
    let (un, dernier) = (chemin(a.b.liste.get(1)), chemin(a.b.liste.last()));
    for (n, onglet, c, defile) in [("0", MA_GALERIE, &un, 0.0), ("defile", MA_GALERIE, &dernier, 200.0), ("2", EN_LIGNE, &un, 0.0)] {
        a.b.choix = c.clone();
        (u.e.onglet, u.e.defile, u.souris) = (onglet, defile, (-1.0, -1.0));
        cat().lock().unwrap().recus = if n == "defile" { vec!["C:\\video.mp4".into()] } else { vec![] };
        u.dessine(a);
        ecrit_image(u.s.as_mut().unwrap(), &format!("{d}/galerie_{n}.bgra"));
        ecrit_zones(d, &format!("galerie_{n}"), &u.zones.0, R::new(O, O, L, H));
        let mut l: Vec<R> = u.zones.0.iter().map(|z| z.0).collect();
        let mut i = 0;
        while i < l.len() {
            let c = l[i];
            i += 1;
            u.souris = (c.cx(), c.cy());
            u.dessine(a);
            ecrit_image(u.s.as_mut().unwrap(), &format!("{d}/survols/galerie_{n}_{:.0}_{:.0}.bgra", c.cx(), c.cy()));
            for (r, q) in u.zones.0.clone() {
                if !l.iter().any(|x| (x.cx(), x.cy()) == (r.cx(), r.cy())) { println!("survol galerie_{n} {:.1} {:.1} {q:?}", r.cx(), r.cy()); l.push(r); }
            }
        }
    }
    let _ = DestroyWindow(h);
}
