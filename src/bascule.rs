//! Alt+Tab : aperçus en direct, cadre qui glisse d'une fenêtre à l'autre, et envol vers la fenêtre choisie.
//! Le panneau n'est dessiné qu'une fois ; ensuite seuls bougent un petit cadre et des réglages confiés à la carte graphique.
use crate::systeme::{animation::*, fenetres::*, nos_fenetres::*};
use crate::applis::*;
use crate::releves::Contexte;
use crate::dessin::{controles::*, gfx::*, miniatures::*};
use crate::menus::{activites::{activites, bande, vif, Act}, grande_icone, grande_pochette};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Un appui bref change de fenêtre sans montrer le panneau.
const PATIENCE: u32 = 90;
/// Autour des cases, dans le panneau.
const TOUR: f32 = 18.0;
/// Ligne d'activité sous une image.
const BANDE: f32 = 28.0;
/// Une case à sa plus grande taille normale.
const CASE: (f32, f32) = (244.0, 180.0);
/// Fenêtres montrées au plus.
const FENETRES: usize = 24;
const NUL: R = R::new(0.0, 0.0, 0.0, 0.0);
pub static METRO: Metronome = Metronome::new(WM_ALT_TIC);

/// `Attente` : l'appui est peut-être bref. `Vol` : la fenêtre choisie rejoint sa place.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase { Repos, Attente, Ouvert, Vol }
struct Case {
    f: Fen, a: Appli,
    /// La case, et l'image dedans.
    r: R, v: R,
    /// Aperçu de Windows (0 : aucun), son opacité voulue et celle qu'il a reçue.
    t: isize, op: f32, posee: u8,
    act: Option<Act>,
    /// Place gardée pour l'activité sous l'image, même si elle s'arrête.
    bande: bool,
}
pub struct Alt {
    pub hwnd: HWND, pub cadre: HWND, pub vign: HWND, pub s: Option<Surface>, sc: Option<Surface>,
    phase: Phase, l: Vec<Case>, zones: Zones<usize>, sel: usize, cols: usize,
    ech: f32, x: i32, y: i32,
    /// Coin de la couche des aperçus, qui couvre tous les écrans.
    ox: i32, oy: i32,
    debut: Instant, entre: bool,
    /// Cadre : d'où il part, où il est, et depuis quand il glisse.
    de: (f32, f32), pos: (f32, f32), mouv: Instant,
    tic: Instant, vif: Instant,
    /// Souris à l'ouverture ; None dès qu'elle a bougé.
    souris: Option<POINT>,
    vol: Option<(R, R, Instant)>,
}
fn entre(a: R, b: R, t: f32) -> R { let m = |x: f32, y: f32| x + (y - x) * t; R::new(m(a.x, b.x), m(a.y, b.y), m(a.w, b.w), m(a.h, b.h)) }
fn rect(r: R) -> RECT { RECT { left: r.x.round() as i32, top: r.y.round() as i32, right: r.right().round() as i32, bottom: r.bottom().round() as i32 } }
/// La plus grande taille qui fait tenir `n` cases : échelle, colonnes, rangées.
fn repartit(n: usize, (l, h): (f32, f32)) -> (f32, usize, usize) {
    let mut o = (1.0, n, 1);
    for k in [1.12f32, 1.0, 0.88, 0.76, 0.64, 0.52, 0.42] {
        let rangs = n.div_ceil((((l * 0.92 - 2.0 * TOUR) / (CASE.0 * k)) as usize).clamp(1, 6));
        o = (k, n.div_ceil(rangs), rangs);
        if rangs as f32 * CASE.1 * k + 2.0 * TOUR <= h * 0.80 { break; }
    }
    o
}

impl Alt {
    pub fn new(hwnd: HWND, cadre: HWND, vign: HWND) -> Alt {
        let n = Instant::now();
        Alt {
            hwnd, cadre, vign, s: None, sc: None, phase: Phase::Repos, l: vec![], zones: Default::default(), sel: 0, cols: 1, ech: 1.0, x: 0, y: 0,
            ox: 0, oy: 0,
            debut: n, entre: false, de: (0.0, 0.0), pos: (0.0, 0.0), mouv: n, tic: n, vif: n, souris: None, vol: None,
        }
    }
    pub fn contient(&self, h: HWND) -> bool { h == self.hwnd || h == self.cadre || h == self.vign }
    /// Un choix est en cours, même si le panneau n'est pas encore montré.
    pub fn ouvert(&self) -> bool { matches!(self.phase, Phase::Attente | Phase::Ouvert) }

    // ---- choix ----
    /// Rassemble les fenêtres ; le panneau ne se montre que si Alt reste enfoncé. Faux s'il n'y en a aucune.
    pub unsafe fn prepare(&mut self, cx: &Contexte, mut l: Vec<Fen>, arriere: bool) -> bool {
        l.retain(|f| !cx.applis.fermees.contains_key(&f.h));
        // les dernières utilisées d'abord ; à défaut, l'ordre de la pile
        let pile = toutes();
        l.sort_by_cached_key(|f| (cx.applis.rang(f.h), pile.iter().position(|x| x.0 as isize == f.h)));
        l.truncate(FENETRES);
        let n = l.len();
        if n == 0 { return false; }
        // depuis le bureau, la première fenêtre est déjà la bonne
        let courante = cx.applis.mru.first() == Some(&l[0].h) && !IsIconic(hw(l[0].h)).as_bool();
        self.sel = if arriere { n - 1 } else if courante { 1 % n } else { 0 };
        self.pose_cases(cx, l);
        SetTimer(Some(self.hwnd), T_ATTENTE, PATIENCE, None);
        SetTimer(Some(self.hwnd), T_GARDE, 60, None);
        true
    }
    pub fn pose_cases(&mut self, cx: &Contexte, l: Vec<Fen>) {
        let seule = |f: &Fen| Appli {
            cle: format!("alt:{}", f.exe.to_lowercase()), nom: crate::socle::formats::radical(&f.exe), epingle: None, fens: vec![f.clone()]
        };
        self.cols = l.len();
        self.l = l.into_iter().map(|f| Case {
            a: cx.applis.de(f.h).cloned().unwrap_or_else(|| seule(&f)), f, r: NUL, v: NUL, t: 0, op: 0.0, posee: 0, act: None, bande: false
        }).collect();
        self.phase = Phase::Attente;
    }
    /// Touche pendant le choix : 0 suivant, 1 précédent, 3 à 6 flèches.
    pub unsafe fn deplace(&mut self, k: usize) {
        let (n, c, s) = (self.l.len(), self.cols.max(1), self.sel);
        if n == 0 { return; }
        self.choisit(match k { 0 | 4 => (s + 1) % n, 1 | 3 => (s + n - 1) % n, 5 => if s >= c { s - c } else { s }, _ => (s + c).min(n - 1) });
    }
    unsafe fn choisit(&mut self, i: usize) {
        if i == self.sel || i >= self.l.len() { return; }
        self.sel = i;
        if self.phase != Phase::Ouvert { return; }
        self.de = self.pos;
        self.mouv = Instant::now();
        METRO.lance(self.hwnd);
    }
    /// Vrai si le clic vise une fenêtre.
    pub unsafe fn survole(&mut self, clic: bool) -> bool {
        if self.phase != Phase::Ouvert { return false; }
        let p = souris();
        // le panneau s'ouvre parfois sous la souris : elle ne choisit que si elle bouge
        if !clic && self.souris.is_some_and(|s| (p.x - s.x).abs() + (p.y - s.y).abs() < 4) { return false; }
        self.souris = None;
        let Some((_, i)) = self.zones.sous(((p.x - self.x) as f32 / self.ech, (p.y - self.y) as f32 / self.ech)) else { return false };
        self.choisit(i);
        clic
    }
    /// Le relâchement d'Alt peut se perdre (demande d'administrateur, verrouillage) : on vérifie soi-même.
    pub unsafe fn perdu(&self) -> bool { self.ouvert() && GetAsyncKeyState(VK_MENU.0 as i32) >= 0 && std::env::var_os("ILOTS_ESSAI").is_none() }

    // ---- panneau ----
    /// Place, dessine et montre le panneau, sur l'écran donné.
    pub unsafe fn montre(&mut self, g: &mut Gfx, cx: &Contexte, (rc, ech): (RECT, f32)) {
        let _ = KillTimer(Some(self.hwnd), T_ATTENTE);
        if self.phase != Phase::Attente { return; }
        let (l, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let n = self.l.len();
        let (k, cols, rangs) = repartit(n, (l as f32 / ech, h as f32 / ech));
        let (tw, th) = (CASE.0 * k, CASE.1 * k);
        let cote = |cases: usize, t: f32| ((cases as f32 * t + 2.0 * (TOUR + OMBRE)) * ech).round() as i32;
        let (pw, ph) = (cote(cols, tw), cote(rangs, th));
        self.lit_activites(cx);
        (self.cols, self.ech) = (cols, ech);
        (self.x, self.y) = (rc.left + (l - pw) / 2, rc.top + ((h - ph) as f32 * 0.46) as i32);
        // la couche des aperçus couvre tous les écrans : la fenêtre choisie peut s'envoler vers n'importe lequel
        (self.ox, self.oy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let rg = CreateRectRgn(0, 0, 0, 0);
        let coin = ((self.x - self.ox) as f32, (self.y - self.oy) as f32);
        for (i, c) in self.l.iter_mut().enumerate() {
            let (li, co) = (i / cols, i % cols);
            // dernière ligne centrée
            let reste = if li == rangs - 1 { n - li * cols } else { cols };
            c.r = R::new(OMBRE + TOUR + (cols - reste) as f32 * tw / 2.0 + co as f32 * tw, OMBRE + TOUR + li as f32 * th, tw, th);
            // trop petites, les cases gardent toute la place pour l'image
            c.bande = c.act.is_some() && k >= 0.7;
            c.v = R::new(c.r.x + 10.0 * k, c.r.y + 10.0 * k, tw - 20.0 * k, th - 20.0 * k - 26.0 - if c.bande { BANDE + 5.0 } else { 0.0 });
            (c.op, c.t, c.posee) = (0.0, 0, 0);
            let Some((t, v)) = enregistre(self.vign, c.f.h, c.v) else { continue };
            (c.t, c.v) = (t, v);
            let q = rect(R::new(v.x * ech + coin.0, v.y * ech + coin.1, v.w * ech, v.h * ech));
            regle(t, Some(q), 0);
            ajoute_rond(rg, &q, (14.0 * ech) as i32);
        }
        SetWindowRgn(self.vign, Some(rg), false);
        self.s = Some(Surface::new(self.hwnd, pw, ph));
        // cadre de sélection, dessiné une seule fois puis déplacé
        let mut sc = Surface::new(self.cadre, (tw * ech).round() as i32, (th * ech).round() as i32);
        g.debut(&sc, ech);
        let q = R::new(0.0, 0.0, tw, th).inset(2.0);
        g.rr(q, 16.0, bl(0.13));
        g.bord(q, 16.0, bl(0.90), 2.0);
        g.fin(&mut sc);
        self.dessine(g, cx);
        self.phase = Phase::Ouvert;
        self.debut = Instant::now();
        (self.tic, self.entre) = (self.debut, false);
        self.pos = (self.l[self.sel].r.x, self.l[self.sel].r.y);
        self.de = self.pos;
        self.souris = Some(souris());
        for s in [self.s.as_ref(), Some(&sc)].into_iter().flatten() { s.montre(self.x, self.y, 0); }
        self.sc = Some(sc);
        let f = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        au_dessus(self.hwnd, f);
        au_dessus(self.cadre, f);
        let (vw, vh) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        let _ = SetWindowPos(self.vign, Some(HWND_TOPMOST), self.ox, self.oy, vw, vh, if self.l.iter().any(|c| c.t != 0) { f } else { SWP_NOACTIVATE });
        METRO.lance(self.hwnd);
    }
    /// Ce que fait chaque fenêtre en ce moment.
    fn lit_activites(&mut self, cx: &Contexte) { for c in &mut self.l { c.act = activites(cx, &c.a, Some(&c.f)).into_iter().next(); } }
    /// Panneau, titres, icônes et activités.
    pub unsafe fn dessine(&mut self, g: &mut Gfx, cx: &Contexte) {
        let Some(mut s) = self.s.take() else { return };
        let ech = self.ech;
        g.debut(&s, ech);
        g.verre(R::new(OMBRE, OMBRE, s.w as f32 / ech - 2.0 * OMBRE, s.h as f32 / ech - 2.0 * OMBRE), 24.0, (cx.cfg.opacite + 0.12).min(0.96));
        self.zones.vide();
        let mut toile = Toile { g: &mut *g, zones: &mut self.zones, p: (-1.0, -1.0), ech, tire: None };
        for (i, c) in self.l.iter().enumerate() { toile.pose(c.r, i); c.dessine(&mut toile, cx); }
        g.fin(&mut s);
        self.s = Some(s);
    }
    pub unsafe fn rafraichit(&mut self, g: &mut Gfx, cx: &Contexte) {
        if self.phase != Phase::Ouvert { return; }
        self.lit_activites(cx);
        self.dessine(g, cx);
        if self.entre { if let Some(s) = &self.s { s.montre(self.x, self.y, 255); } }
    }
    /// Pendant que le panneau est ouvert : les activités avancent.
    pub unsafe fn anime(&mut self, g: &mut Gfx, cx: &Contexte) {
        if self.phase != Phase::Ouvert || !self.entre || self.vif.elapsed().as_millis() < 110 { return; }
        if !self.l.iter().any(|c| c.bande && c.act.as_ref().is_some_and(vif)) { return; }
        self.vif = Instant::now();
        self.rafraichit(g, cx);
    }

    // ---- animation ----
    /// Une image de l'animation. Vrai quand l'envol est fini : il reste à fermer.
    pub unsafe fn tic(&mut self) -> bool {
        METRO.recu();
        match self.phase {
            Phase::Ouvert => self.tic_ouvert(),
            Phase::Vol => {
                let Some((d, f, t)) = self.vol else { return true };
                let q = t.elapsed().as_secs_f32() / 0.18;
                if q >= 1.0 { return true; }
                // on agrandit d'abord la découpe, puis l'image dedans
                let r = rect(entre(d, f, sortie_cubique(q)));
                self.decoupe(&r);
                if let Some(x) = self.l.get(self.sel) { regle(x.t, Some(r), 255); }
            }
            _ => METRO.arrete(),
        }
        false
    }
    unsafe fn decoupe(&self, r: &RECT) { SetWindowRgn(self.vign, Some(rond(r, (14.0 * self.ech) as i32)), false); }
    unsafe fn tic_ouvert(&mut self) {
        let vite = if anime() { 1.0 } else { 1000.0 };
        let e = sortie_cubique(vite * self.debut.elapsed().as_secs_f32().max(0.0001) / 0.15);
        let dy = ((1.0 - e) * 14.0 * self.ech).round() as i32;
        if !self.entre {
            if let Some(s) = &self.s { s.montre(self.x, self.y + dy, (e * 255.0) as u8); }
            let _ = SetWindowPos(self.vign, None, self.ox, self.oy + dy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            self.entre = e >= 1.0;
        }
        let m = sortie_cubique(vite * self.mouv.elapsed().as_secs_f32().max(0.0002) / 0.14);
        let c = self.l[self.sel].r;
        self.pos = (self.de.0 + (c.x - self.de.0) * m, self.de.1 + (c.y - self.de.1) * m);
        if let Some(s) = &self.sc {
            s.montre(self.x + (self.pos.0 * self.ech).round() as i32, self.y + dy + (self.pos.1 * self.ech).round() as i32, (e * 255.0) as u8);
        }
        // la fenêtre visée s'éclaire, les autres s'effacent un peu
        let q = 1.0 - (-self.tic.elapsed().as_secs_f32() / 0.045).exp();
        self.tic = Instant::now();
        let mut fini = self.entre && m >= 1.0;
        for (i, c) in self.l.iter_mut().enumerate().filter(|c| c.1.t != 0) {
            let but = if i == self.sel { 255.0 } else { 150.0 };
            c.op += (but - c.op) * q;
            if (but - c.op).abs() < 1.5 { c.op = but; } else { fini = false; }
            let o = (c.op * e) as u8;
            if o != c.posee { c.posee = o; regle(c.t, None, o); }
        }
        if fini { METRO.arrete(); }
    }

    // ---- fin ----
    /// Alt relâché : la fenêtre à mettre devant, et s'il faut fermer tout de suite ; sinon son envol commence.
    pub unsafe fn fin(&mut self) -> Option<(HWND, bool)> {
        if !self.ouvert() { return None; }
        let c = self.l.get(self.sel)?;
        let (h, t, v) = (hw(c.f.h), c.t, c.v);
        let mut r = RECT::default();
        let vole = self.phase == Phase::Ouvert && anime() && t != 0 && self.entre && GetForegroundWindow() != h && !IsIconic(h).as_bool()
            && DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, 16).is_ok() && r.right - r.left > 40;
        if !vole { return Some((h, true)); }
        self.oublie_apercus(Some(self.sel));
        let e = self.ech;
        let de = R::new(v.x * e + (self.x - self.ox) as f32, v.y * e + (self.y - self.oy) as f32, v.w * e, v.h * e);
        let vers = R::new((r.left - self.ox) as f32, (r.top - self.oy) as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
        self.vol = Some((de, vers, Instant::now()));
        self.phase = Phase::Vol;
        self.decoupe(&rect(de));
        for h in [self.hwnd, self.cadre] { let _ = ShowWindow(h, SW_HIDE); }
        let _ = KillTimer(Some(self.hwnd), T_GARDE);
        METRO.lance(self.hwnd);
        Some((h, false))
    }
    unsafe fn oublie_apercus(&mut self, sauf: Option<usize>) {
        for (i, c) in self.l.iter_mut().enumerate() { if c.t != 0 && sauf != Some(i) { oublie(std::mem::take(&mut c.t)); } }
    }
    /// Suppr, ou clic du milieu : la fenêtre choisie se ferme, le panneau reste. Rend la fenêtre à fermer.
    pub unsafe fn retire(&mut self, g: &mut Gfx, cx: &Contexte, ecran: (RECT, f32)) -> Option<isize> {
        if self.phase != Phase::Ouvert || self.sel >= self.l.len() { return None; }
        self.oublie_apercus(None);
        let h = self.l.remove(self.sel).f.h;
        if self.l.is_empty() { self.ferme(g); return Some(h); }
        self.sel = self.sel.min(self.l.len() - 1);
        self.phase = Phase::Attente;
        self.montre(g, cx, ecran);
        // le panneau est déjà là : il change de taille sans refaire son entrée
        self.debut = Instant::now() - Duration::from_secs(1);
        Some(h)
    }
    pub unsafe fn ferme(&mut self, g: &mut Gfx) {
        METRO.arrete();
        if self.phase == Phase::Repos { return; }
        self.phase = Phase::Repos;
        self.vol = None;
        for t in [T_ATTENTE, T_GARDE] { let _ = KillTimer(Some(self.hwnd), t); }
        for h in [self.vign, self.cadre, self.hwnd] { let _ = ShowWindow(h, SW_HIDE); }
        self.oublie_apercus(None);
        self.l.clear();
        self.zones.vide();
        (self.s, self.sc) = (None, None); // rend la mémoire
        g.allege();
        let _ = SetWindowPos(self.vign, None, 0, 0, 1, 1, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}
impl Case {
    unsafe fn dessine(&self, toile: &mut Toile<'_, usize>, cx: &Contexte) {
        let (r, v, ech) = (self.r, self.v, toile.ech);
        if self.t != 0 { toile.g.rr(v, 7.0, gris(0.0, 1.0)); }
        else {
            // fenêtre réduite : pas d'image à montrer, la pochette ou l'icône la remplace
            toile.g.rr(v, 9.0, bl(0.055));
            match &self.act {
                Some(Act::Media(m)) if m.pochette.is_some() => grande_pochette(toile.g, m, v),
                _ => grande_icone(toile, cx, &self.a, v, 44.0f32.min(v.h * 0.6), false),
            }
        }
        let y = r.bottom() - 32.0;
        // l'activité a pu s'arrêter depuis l'ouverture : la place reste, vide
        if let Some(a) = self.act.as_ref().filter(|_| self.bande) { bande(toile.g, cx, R::new(r.x + 10.0, y - BANDE - 4.0, r.w - 20.0, BANDE), &self.a, a); }
        let lt = toile.g.largeur(&self.f.titre, 12.0, 500).min(r.w - 52.0);
        let x = r.cx() - (lt + 25.0) / 2.0;
        toile.icone(cx, &self.a, R::new((x * ech).round() / ech, ((y + 2.0) * ech).round() / ech, 18.0, 18.0), true, 1.0);
        toile.g.txt(&self.f.titre, R::new(x + 25.0, y, lt + 2.0, 22.0), 12.0, 500, Al::G, bl(0.92));
    }
}
