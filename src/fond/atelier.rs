//! L'atelier : les toiles accrochées au bureau, leur cadence, leurs pauses et le fond choisi.
use super::{moteur::*, source::*};
use super::biblio::*;
use crate::socle::fichiers::*;
use crate::systeme::{fenetres::*, image::Img, nos_fenetres::*, processus::*};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub struct ToileEcran {
    pub h: HWND, pub nom: String, pub ecran: isize, pub rc: RECT, pub sc: IDXGISwapChain1, pub rtv: Option<ID3D11RenderTargetView>,
    pub tampon: Tampon, pub chemin: String, pub couverte: bool, pub so: Souris, pub der: (f32, f32), pub cible: (f32, f32), pub distance: f32,
    pub i: usize, pub agite: Instant, pub bouton: bool, pub a_peindre: bool
}
pub struct Atelier {
    pub b: Biblio, pub m: Moteur, pub sources: Vec<Rc<RefCell<Source>>>, pub toiles: Vec<ToileEcran>, pub actif: bool, pub parent: HWND,
    pub hote: HWND, pub sureleve: bool,
    pub vu: Instant, pub der: Instant, pub pause: u8, pub images: u32, pub depuis: Instant, pub ips: u32, pub change: Instant, pub sale: bool,
    pub parent_proc: HANDLE,
    /// Écrans vus à la dernière installation, écran éteint, et date du dernier essai.
    pub vus: Vec<(isize, RECT)>, pub eteint: bool, pub essai: Instant, pub sur_pile: bool, pub dit: Instant, pub anime: Instant,
}
thread_local! { static AT: RefCell<Option<Atelier>> = const { RefCell::new(None) }; }
pub fn pose_atelier(x: Atelier) { AT.with(|a| *a.borrow_mut() = Some(x)); }
pub fn atelier<T>(f: impl FnOnce(&mut Atelier) -> T) -> Option<T> { AT.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }
/// Où s'accrocher : (parent, icônes au-dessus de nous, bureau « surélevé » de Windows 11 24H2 et suivants).
pub unsafe fn bureau() -> Option<(HWND, HWND, bool)> {
    let p = FindWindowW(w!("Progman"), None).ok()?;
    let mut r = 0;
    // demande à l'Explorateur de séparer les icônes du fond ; sans effet s'il l'a déjà fait
    SendMessageTimeoutW(p, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, Some(&mut r));
    if GetWindowLongPtrW(p, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0 {
        if let Ok(v) = FindWindowExW(Some(p), None, w!("SHELLDLL_DefView"), None) { return Some((p, v, true)); }
    }
    let mut h = None;
    while let Ok(x) = FindWindowExW(None, h, None, None) {
        if let Ok(v) = FindWindowExW(Some(x), None, w!("SHELLDLL_DefView"), None) {
            if let Ok(w) = FindWindowExW(None, Some(x), w!("WorkerW"), None) { return Some((w, v, false)); }
            return Some((p, v, x == p));
        }
        h = Some(x);
    }
    None
}
/// L'écran à l'origine d'abord, puis par nom.
unsafe fn nos_ecrans() -> Vec<(isize, RECT, String)> {
    let mut v: Vec<_> = ecrans().into_iter().map(|e| (e.id, e.rc, e.nom)).collect();
    v.sort_by_key(|e| (e.1.left != 0 || e.1.top != 0, e.2.clone()));
    v
}
impl Atelier {
    pub fn neuf(b: Biblio, m: Moteur, parent_proc: HANDLE) -> Atelier {
        let n = Instant::now();
        Atelier {
            b, m, sources: vec![], toiles: vec![], actif: false, parent: HWND::default(), hote: HWND::default(), sureleve: false,
            vu: n - Duration::from_secs(9), der: n, pause: 0, images: 0, depuis: n, ips: 0, change: n, sale: false, parent_proc, vus: vec![],
            eteint: false, essai: n, sur_pile: false, dit: n - Duration::from_secs(9), anime: n
        }
    }
}
impl Atelier {
    pub unsafe fn noms_ecrans(&self) -> Vec<String> { nos_ecrans().into_iter().map(|e| e.2).collect() }
    pub fn chemin_pour(&self, e: &str) -> String {
        self.b.par_ecran.get(e).cloned().filter(|c| self.b.fond(c).is_some()).unwrap_or_else(|| self.b.choix.clone())
    }
    pub unsafe fn carte_perdue(&self) {
        if let Err(e) = self.m.d.GetDeviceRemovedReason() { journal(&format!("fonds animés : carte graphique réinitialisée ({e})")); std::process::exit(3); }
    }
    pub unsafe fn installe(&mut self) {
        self.toiles_otees();
        self.vus = nos_ecrans().into_iter().map(|e| (e.0, e.1)).collect();
        self.essai = Instant::now();
        let g = self.vus.iter().fold((0, 0), |a, v| (a.0.max((v.1.right - v.1.left) as u32), a.1.max((v.1.bottom - v.1.top) as u32)));
        if g.0 > 0 { self.m.ecran = g; }
        let b = bureau();
        if b.is_none() { journal("fonds animés : bureau de Windows introuvable, fenêtre posée tout en bas"); }
        self.parent = b.map(|b| b.0).unwrap_or_default();
        self.hote = b.map(|b| b.1).unwrap_or_default();
        self.sureleve = matches!(b, Some((_, _, true)));
        let hi = GetModuleHandleW(None).unwrap();
        for (ecran, rc, nom) in nos_ecrans() {
            let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
            let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            let sur = matches!(b, Some((_, _, true)));
            if sur { ex |= WS_EX_LAYERED; }
            let Ok(f) = CreateWindowExW(
                ex, CLASSE_TOILE, w!(""), WS_POPUP | WS_DISABLED, rc.left, rc.top, w, h, None, None, Some(hi.into()), None
            ) else { continue };
            // la transparence se règle avant de changer de parent, sinon Windows 11 ne la compose pas
            if sur { let _ = SetLayeredWindowAttributes(f, COLORREF(0), 255, LWA_ALPHA); }
            if let Some((p, _, _)) = b {
                SetWindowLongPtrW(f, GWL_STYLE, (WS_CHILD | WS_DISABLED).0 as isize);
                if let Err(e) = SetParent(f, Some(p)) { journal(&format!("fonds animés : accrochage refusé : {e}")); }
                let mut o = [POINT { x: rc.left, y: rc.top }];
                MapWindowPoints(None, Some(p), &mut o);
                let _ = SetWindowPos(f, Some(if sur { self.hote } else { HWND_BOTTOM }), o[0].x, o[0].y, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED);
            } else { let _ = SetWindowPos(f, Some(HWND_BOTTOM), rc.left, rc.top, w, h, SWP_NOACTIVATE); }
            let sc = (|| -> Result<IDXGISwapChain1> {
                let fa: IDXGIFactory2 = self.m.d.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
                let mut d = DXGI_SWAP_CHAIN_DESC1 {
                    Width: w as u32, Height: h as u32, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, ..Default::default()
                };
                let s = fa.CreateSwapChainForHwnd(&self.m.d, f, &d, None, None).or_else(|_| {
                    d.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
                    d.BufferCount = 1;
                    fa.CreateSwapChainForHwnd(&self.m.d, f, &d, None, None)
                })?;
                let _ = fa.MakeWindowAssociation(f, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
                Ok(s)
            })();
            match sc {
                Ok(sc) => self.toiles.push(ToileEcran {
                    h: f, nom, ecran, rc, sc, rtv: None, tampon: Tampon::default(), chemin: String::new(), couverte: false,
                    so: Souris { x: 0.5, y: 0.5, ..Default::default() }, der: (-1.0, -1.0), cible: (0.5, 0.5), distance: 0.0, i: 0,
                    agite: Instant::now(), bouton: false, a_peindre: true
                }),
                Err(e) => { journal(&format!("fonds animés : affichage impossible : {e}")); let _ = DestroyWindow(f); }
            }
        }
        journal(&format!(
            "fonds animés : {} écran(s), bureau {}", self.toiles.len(),
            match b { Some((_, _, true)) => "surélevé", Some(_) => "classique", None => "absent" }
        ));
        self.choisit();
    }
    /// Les fenêtres partent, les sources restent : une vidéo ne repart pas de zéro quand on ne fait que se raccrocher.
    pub unsafe fn toiles_otees(&mut self) {
        if self.toiles.is_empty() { return; }
        for t in self.toiles.drain(..) { let _ = DestroyWindow(t.h); }
        // sans cela, la carte graphique retient la dernière image
        self.m.c.ClearState(); self.m.c.Flush();
    }
    pub unsafe fn demonte(&mut self) { self.toiles_otees(); self.sources.clear(); }
    /// Accorde les sources ouvertes aux choix de la bibliothèque.
    pub unsafe fn choisit(&mut self) {
        self.m.muet = self.b.volume <= 0.0;
        let mut garde: Vec<Rc<RefCell<Source>>> = vec![];
        for i in 0..self.toiles.len() {
            let mut c = self.chemin_pour(&self.toiles[i].nom);
            for _ in 0..2 {
                if garde.iter().any(|s| s.borrow().chemin == c) { break; }
                if let Some(s) = self.sources.iter().find(|s| s.borrow().chemin == c) { garde.push(s.clone()); break; }
                let Some(f) = self.b.fond(&c).cloned() else { c = "scene:caracteres".into(); continue };
                match self.m.ouvre(&f) {
                    Ok(s) => { self.erreur(&c, ""); garde.push(Rc::new(RefCell::new(s))); break; }
                    Err(e) => { self.erreur(&c, &e); c = "scene:caracteres".into(); }
                }
            }
            if self.toiles[i].chemin != c { self.toiles[i].chemin = c; self.toiles[i].tampon = Tampon::default(); }
            self.toiles[i].a_peindre = true;
        }
        self.sources = garde;
        self.change = Instant::now();
    }
    pub fn erreur(&mut self, c: &str, e: &str) {
        if let Some(f) = self.b.liste.iter_mut().find(|f| f.chemin == c) { if f.erreur != e { f.erreur = e.into(); self.sale = true; self.b.ecrit(); } }
    }
    pub unsafe fn active(&mut self, on: bool) {
        if on == self.actif { return; }
        self.actif = on;
        if on { self.installe(); } else {
            self.demonte();
            // bureau classique : l'Explorateur doit repeindre ce que nous cachions
            if !self.parent.is_invalid() { let _ = RedrawWindow(Some(self.parent), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN); }
        }
    }
    pub fn repeint(&mut self) { for t in &mut self.toiles { t.a_peindre = true; } }
    /// Deux fois par seconde : ce qui doit s'arrêter, repartir ou se raccrocher.
    pub unsafe fn surveille(&mut self) {
        if !self.actif { self.pause = 0; return; }
        let e = nos_ecrans();
        // carte graphique perdue (pilote mis à jour, réveil) : le processus repart à neuf
        self.carte_perdue();
        // écrans éteints : on ne démonte rien
        if e.is_empty() { self.pause = 3; for s in &self.sources { self.m.pause(&mut s.borrow_mut(), true); } return; }
        // comparé à ce qu'on a vu, pas à ce qui a réussi : un écran récalcitrant n'est retenté que toutes les 30 secondes
        let bouge = e.len() != self.vus.len() || e.iter().zip(&self.vus).any(|(e, t)| e.0 != t.0 || e.1 != t.1)
            || (self.toiles.len() < e.len() && self.essai.elapsed().as_secs() >= 30);
        let perdu = self.toiles.iter().any(|t| !IsWindow(Some(t.h)).as_bool())
            || (!self.parent.is_invalid() && !IsWindow(Some(self.parent)).as_bool()) || (self.parent.is_invalid() && bureau().is_some());
        if bouge || perdu { self.installe(); }
        // l'Explorateur glisse parfois son propre fond par-dessus : on se remet juste sous les icônes
        else if self.sureleve && GetWindow(self.hote, GW_HWNDNEXT).map(|h| !self.toiles.iter().any(|t| t.h == h)).unwrap_or(true) {
            for t in &self.toiles { let _ = SetWindowPos(t.h, Some(self.hote), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        }
        let e = alimentation();
        let (sur_pile, eco) = e.map(|e| (!e.secteur, e.economie)).unwrap_or_default();
        let verrou = !bureau_ouvert();
        self.sur_pile = sur_pile;
        let general = if verrou || self.eteint { 3 } else if sur_pile && (self.b.batterie == 2 || eco) { 2 } else { 0 };
        let l = toutes();
        let mut couvertes = 0;
        for t in &mut self.toiles {
            let c = plein_ecran(t.ecran, t.rc, &l) || (self.b.pause_agrandie && agrandie(t.ecran, &l).is_some());
            if t.couverte && !c { t.a_peindre = true; }
            t.couverte = c;
            couvertes += c as usize;
        }
        self.pause = if general > 0 { general } else if couvertes == self.toiles.len() && couvertes > 0 { 1 } else { 0 };
        for s in &self.sources {
            let mut s = s.borrow_mut();
            let vue = general == 0 && self.toiles.iter().any(|t| t.chemin == s.chemin && !t.couverte);
            self.m.pause(&mut s, !vue);
        }
        if self.pause == 0 && self.b.rotation_min > 0 && self.change.elapsed().as_secs() >= self.b.rotation_min as u64 * 60 {
            self.b.avance(1);
            self.b.ecrit();
            self.sale = true;
            self.choisit();
        }
    }
    pub fn cadence(&self) -> f64 {
        // une image fixe qui ne réagit à rien n'a pas besoin qu'on la regarde soixante fois par seconde
        let vit = self.b.souris;
        let (mut mobile, mut reagit) = (false, false);
        for s in &self.sources {
            let s = s.borrow();
            if !matches!(s.g, Genre::Image) { mobile = true; }
            if let Some(f) = self.b.fond(&s.chemin) { reagit |= vit && (f.parallaxe || f.ondes || f.halo || f.trainee); }
        }
        let calme = self.toiles.iter().all(|t| !t.a_peindre && t.agite.elapsed().as_secs() >= 3);
        let n = self.b.images_s.clamp(10, 240);
        let n = if mobile { n } else if !reagit && calme { 4 } else if calme { 30 } else { n };
        1.0 / if self.sur_pile && self.b.batterie == 1 { n.min(30) } else { n } as f64
    }
    /// Une image. Rend false si rien n'a bougé.
    pub unsafe fn image(&mut self, dt: f64) -> bool {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // la souris ne fait des vagues que sur le bureau, pas quand elle travaille dans une fenêtre
        let sous = GetAncestor(WindowFromPoint(p), GA_ROOT);
        let bureau = matches!(classe(sous).as_str(), "Progman" | "WorkerW" | "IlotsToile" | "#32769") || sous.is_invalid();
        let clic = bureau && GetAsyncKeyState(clic_gauche()) < 0;
        let d = dt as f32;
        let vit = self.b.souris;
        self.m.ascii_s = self.b.ascii_s.clamp(5, 240);
        let mut nouvelles: Vec<String> = vec![];
        let mut echecs = vec![];
        for s in &self.sources {
            let mut s = s.borrow_mut();
            if s.arretee { continue; }
            let Some(f) = self.b.fond(&s.chemin).cloned() else { continue };
            match self.m.anime(&mut s, &f, dt, self.b.volume) {
                Ok(true) => {
                    nouvelles.push(s.chemin.clone());
                    // première image d'une vidéo : elle donne la vignette si l'Explorateur n'en avait pas
                    if !s.vue {
                        s.vue = true;
                        if !fichier_vignette(&s.chemin).exists() {
                            if let Ok(px) = self.m.cliche(
                                &s, &Fond { parallaxe: false, ondes: false, ..f }, VIG.0, VIG.1, &Souris::default()
                            ) { let _ = std::fs::write(fichier_vignette(&s.chemin), px); self.sale = true; }
                        }
                    }
                }
                Ok(false) => {}
                Err(e) => echecs.push((s.chemin.clone(), e)),
            }
        }
        echecs.retain_mut(|(c, e)| {
            if e != RELANCE { return true; }
            let Some(f) = self.b.fond(c).cloned() else { return false };
            self.m.muet = self.b.volume <= 0.0;
            let n = match self.m.ouvre(&f) { Ok(n) => n, Err(x) => { *e = x; return true; } };
            if let (mut n, Some(s)) = (n, self.sources.iter().find(|s| &s.borrow().chemin == c)) {
                n.vue = true;
                let mut s = s.borrow_mut();
                let sans = |s: &Source| matches!(&s.g, Genre::Video { evt, .. } if evt.bmp.is_some());
                if sans(&n) == sans(&s) { n.tex = s.tex.take(); } *s = n;
            }
            false
        });
        if !echecs.is_empty() {
            self.carte_perdue();
            for (c, e) in &echecs { journal(&format!("fond {c} : {e}")); self.erreur(c, e); }
            self.sources.retain(|s| !echecs.iter().any(|e| e.0 == s.borrow().chemin));
            for t in &mut self.toiles { if echecs.iter().any(|e| e.0 == t.chemin) { t.chemin.clear(); } }
            self.repli();
            return false;
        }
        let mut fait = false;
        let loin = Souris { x: -9.0, y: -9.0, ..Default::default() };
        for t in &mut self.toiles {
            if t.couverte { continue; }
            let Some(f) = self.b.fond(&t.chemin) else { continue };
            // effets coupés : le fond se dessine comme si la souris n'existait pas
            let coupe;
            let f = if vit { f } else { coupe = Fond { parallaxe: false, ondes: false, halo: false, trainee: false, ..f.clone() }; &coupe };
            let Some(s) = self.sources.iter().find(|s| s.borrow().chemin == t.chemin) else { continue };
            let h = (t.rc.bottom - t.rc.top) as f32;
            let w = (t.rc.right - t.rc.left) as f32;
            let ici = p.x >= t.rc.left && p.x < t.rc.right && p.y >= t.rc.top && p.y < t.rc.bottom;
            let (x, y) = ((p.x - t.rc.left) as f32 / h, (p.y - t.rc.top) as f32 / h);
            for g in &mut t.so.gouttes { if g[3] > 0.0 { g[2] += d; if g[2] > 2.2 { g[3] = 0.0; } } }
            for q in &mut t.so.queue { if q[2] > 0.0 { q[2] += d; } }
            if ici {
                let saut = if t.der.0 < 0.0 { 0.0 } else { (x - t.der.0).hypot(y - t.der.1) };
                if saut > 0.0005 { t.agite = Instant::now(); }
                t.cible = (x * h / w, y);
                if bureau {
                    t.distance += saut;
                    if t.distance > 0.05 {
                        let v = (saut / d.max(0.004) * 0.35).clamp(0.12, 0.7);
                        t.so.gouttes[t.i] = [x, y, 0.0, v];
                        t.i = (t.i + 1) % 16;
                        t.distance = 0.0;
                    }
                    if clic && !t.bouton { t.so.gouttes[t.i] = [x, y, 0.0, 1.9]; t.i = (t.i + 1) % 16; t.agite = Instant::now(); }
                    if saut > 0.004 || t.so.queue[0][2] <= 0.0 { t.so.queue.rotate_right(1); t.so.queue[0] = [x, y, 0.001, 0.0]; }
                }
                t.der = (x, y);
            } else { t.der.0 = -1.0; }
            t.bouton = clic;
            let k = 1.0 - (-d * 9.0).exp();
            let (dx, dy) = (t.cible.0 - t.so.x, t.cible.1 - t.so.y);
            t.so.x += dx * k; t.so.y += dy * k;
            let la = if ici && bureau { 1.0 } else { 0.0 };
            let dl = la - t.so.la;
            t.so.la += dl * (1.0 - (-d * 5.0).exp());
            // une image ou une vidéo ne se redessine que si elle change ou si un effet bouge encore
            let effet = ((f.parallaxe || f.halo) && (dx.abs() + dy.abs() > 0.0006)) || (f.halo && dl.abs() > 0.01)
                || (f.ondes && t.so.gouttes.iter().any(|g| g[3] > 0.0))
                || (f.trainee && t.so.queue.iter().any(|q| q[2] > 0.0 && q[2] < 1.0));
            if !(nouvelles.contains(&t.chemin) || effet || t.a_peindre) { continue; }
            if t.rtv.is_none() { t.rtv = t.sc.GetBuffer::<ID3D11Texture2D>(0).and_then(|b| self.m.rtv(&b)).ok(); }
            let Some(r) = &t.rtv else { continue };
            match self.m.dessine(&s.borrow(), f, r, &mut t.tampon, w as u32, h as u32, if vit { &t.so } else { &loin }, (0.0, 0.0)) {
                Ok(true) => {
                    let p = t.sc.Present(0, DXGI_PRESENT(0));
                    if p == DXGI_ERROR_DEVICE_REMOVED || p == DXGI_ERROR_DEVICE_RESET {
                        journal("fonds animés : carte graphique réinitialisée");
                        std::process::exit(3);
                    }
                    // visible seulement une fois la première image prête : pas d'éclair noir
                    if t.a_peindre { let _ = ShowWindow(t.h, SW_SHOWNOACTIVATE); t.a_peindre = false; }
                    fait = true;
                }
                Ok(false) => {}
                Err(e) => {
                    if let Err(e) = self.m.d.GetDeviceRemovedReason() {
                        journal(&format!("fonds animés : carte graphique réinitialisée ({e})"));
                        std::process::exit(3);
                    }
                    if self.dit.elapsed().as_secs() >= 1 { self.dit = Instant::now(); journal(&format!("fonds animés : dessin impossible : {e}")); }
                }
            }
        }
        if fait { self.images += 1; }
        fait
    }
    /// Un fond vient de lâcher : on montre une scène fournie à la place.
    pub unsafe fn repli(&mut self) {
        let c = "scene:caracteres".to_string();
        if !self.sources.iter().any(|s| s.borrow().chemin == c) {
            if let Some(f) = self.b.fond(&c).cloned() { if let Ok(s) = self.m.ouvre(&f) { self.sources.push(Rc::new(RefCell::new(s))); } }
        }
        for t in &mut self.toiles { if t.chemin.is_empty() { t.chemin = c.clone(); t.a_peindre = true; } }
        self.sale = true;
    }
}
pub unsafe extern "system" fn p_toile(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m { WM_ERASEBKGND => LRESULT(1), WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize), _ => DefWindowProcW(h, m, w, l) }
}
/// Prévient Îlots que le fond a été allumé ou éteint d'ici.
pub unsafe fn previent(on: bool) { poste(CLASSE_CENTRE, WM_FOND_ALLUME, on as usize, 0); }
/// Ajoute un fichier connu par son titre, et l'affiche.
pub unsafe fn adopte(f: &str, nom: &str, credit: &str, v: Option<&Img>) {
    if let Some(v) = v { pose_vignette(f, v); }
    atelier(|a| {
        if let Some(c) = a.b.ajoute(f) {
            if let Some(x) = a.b.liste.iter_mut().find(|x| x.chemin == c) { x.nom = nom.into(); x.credit = credit.into(); x.erreur.clear(); }
        }
    });
    depose(&[f.to_string()]);
}
/// Fichiers déposés : ajoutés, et le premier devient le fond. La galerie se redessine au prochain tour de boucle.
pub unsafe fn depose(l: &[String]) {
    let allume = atelier(|a| {
        let mut un = None;
        for f in l { let c = a.b.ajoute(f); un = un.or(c); }
        let c = un?;
        a.b.choix = c; a.b.par_ecran.clear(); a.b.ecrit(); a.sale = true;
        if a.actif { a.choisit(); Some(false) } else { a.active(true); Some(true) }
    }).flatten();
    if allume == Some(true) { previent(true); }
}
