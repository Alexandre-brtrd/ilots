//! Alt+Tab : aperçus en direct, cadre qui glisse d'une fenêtre à l'autre, et envol vers la fenêtre choisie.
//! Le panneau n'est dessiné qu'une fois ; ensuite seuls bougent un petit cadre et des réglages confiés à la carte graphique.
use crate::applis::*;
use crate::gfx::*;
use crate::ui::*;
use crate::metronome::Metronome;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 0 suivante, 1 précédente, 2 annuler, 3 gauche, 4 droite, 5 haut, 6 bas.
pub const WM_ALT: u32 = WM_APP + 17;
pub const WM_ALT_FIN: u32 = WM_APP + 18;
pub const WM_ALT_TIC: u32 = WM_APP + 19;
pub const T_ATTENTE: usize = 1;
pub const T_GARDE: usize = 2;
/// Un appui bref change de fenêtre sans montrer le panneau.
const PATIENCE: u32 = 90;
const OMBRE: f32 = 8.0;
const MARGE: f32 = 18.0;
const BANDE: f32 = 28.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase { Repos, Attente, Ouvert, Vol }
struct Case { f: Fen, a: Appli, r: R, v: R, t: isize, op: f32, posee: u8, /// Activité en direct, et place gardée pour elle sous l'image.
    act: Option<crate::activites::Act>, bande: bool }
pub struct Alt {
    pub hwnd: HWND, pub cadre: HWND, pub vign: HWND, s: Option<Surface>, sc: Option<Surface>, phase: Phase, l: Vec<Case>, sel: usize, cols: usize,
    ech: f32, x: i32, y: i32, ox: i32, oy: i32, debut: Instant, entre: bool, de: (f32, f32), pos: (f32, f32), mouv: Instant, tic: Instant, souris: (i32, i32), vol: Option<(R, R, Instant)>, vif: Instant,
}
impl Alt {
    pub fn new(hwnd: HWND, cadre: HWND, vign: HWND) -> Alt {
        let n = Instant::now();
        Alt { hwnd, cadre, vign, s: None, sc: None, phase: Phase::Repos, l: vec![], sel: 0, cols: 1, ech: 1.0, x: 0, y: 0, ox: 0, oy: 0, debut: n, entre: false, de: (0.0, 0.0), pos: (0.0, 0.0), mouv: n, tic: n, souris: (0, 0), vol: None, vif: n }
    }
    pub fn contient(&self, h: HWND) -> bool { h == self.hwnd || h == self.cadre || h == self.vign }
}

pub static METRO: Metronome = Metronome::new(WM_ALT_TIC);
fn doux(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
fn entre(a: R, b: R, t: f32) -> R { let m = |x: f32, y: f32| x + (y - x) * t; R::new(m(a.x, b.x), m(a.y, b.y), m(a.w, b.w), m(a.h, b.h)) }
unsafe fn regle(t: isize, rc: Option<RECT>, op: u8) {
    let mut p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_OPACITY, opacity: op, fVisible: TRUE, ..Default::default() };
    if let Some(r) = rc { p.dwFlags |= DWM_TNP_RECTDESTINATION; p.rcDestination = r; }
    let _ = DwmUpdateThumbnailProperties(t, &p);
}
fn rect(r: R) -> RECT { RECT { left: r.x.round() as i32, top: r.y.round() as i32, right: r.right().round() as i32, bottom: r.bottom().round() as i32 } }

impl Ui {
    /// Fenêtre passée au premier plan : elle devient la première de la liste.
    pub unsafe fn note_active(&mut self, h: HWND) {
        let r = GetAncestor(h, GA_ROOTOWNER);
        let h = if r.is_invalid() { h } else { r }.0 as isize;
        self.mru.retain(|x| *x != h);
        self.mru.insert(0, h);
        self.mru.truncate(80);
    }
    /// Rend la fenêtre à activer quand le choix est fait.
    pub unsafe fn alt_touche(&mut self, k: usize) {
        match self.alt.phase {
            Phase::Repos | Phase::Vol => if k < 2 { self.alt_prepare(k == 1) },
            _ => {
                let (n, c, s) = (self.alt.l.len(), self.alt.cols.max(1), self.alt.sel);
                let v = match k { 0 | 4 => (s + 1) % n, 1 | 3 => (s + n - 1) % n, 5 => if s >= c { s - c } else { s }, 6 => if s + c < n { s + c } else { n - 1 }, _ => { self.alt_ferme(); return; } };
                self.alt_choisit(v);
            }
        }
    }
    unsafe fn alt_prepare(&mut self, arriere: bool) {
        self.alt_ferme();
        self.ferme_menu();
        if self.en_jeu || self.barres.is_empty() { return; }
        let fg = GetForegroundWindow();
        if !fg.is_invalid() { self.note_active(fg); }
        let mut l: Vec<Fen> = self.suivi.fenetres();
        l.retain(|f| !self.fermees.contains_key(&f.h));
        // les dernières utilisées d'abord ; à défaut, l'ordre de la pile
        let rang = |h: isize| self.mru.iter().position(|x| *x == h).unwrap_or(usize::MAX);
        let pile = toutes();
        l.sort_by_cached_key(|f| (rang(f.h), pile.iter().position(|x| x.0 as isize == f.h)));
        l.truncate(24);
        let n = l.len();
        if n == 0 { return; }
        // depuis le bureau, la première fenêtre est déjà la bonne
        let courante = self.mru.first() == Some(&l[0].h) && !IsIconic(hw(l[0].h)).as_bool();
        self.alt.sel = if arriere { n - 1 } else if courante { 1 % n } else { 0 };
        let app = |f: &Fen| self.ep.iter().chain(&self.ouv).find(|a| a.fens.iter().any(|x| x.h == f.h)).cloned()
            .unwrap_or_else(|| Appli { cle: format!("alt:{}", f.exe.to_lowercase()), nom: radical(&f.exe).to_string(), epingle: None, fens: vec![f.clone()] });
        let c: Vec<Case> = l.into_iter().map(|f| Case { a: app(&f), f, r: R::new(0.0, 0.0, 0.0, 0.0), v: R::new(0.0, 0.0, 0.0, 0.0), t: 0, op: 0.0, posee: 0, act: None, bande: false }).collect();
        self.alt.l = c;
        self.alt.cols = n;
        self.alt.phase = Phase::Attente;
        if self.cfg.activites { crate::activites::regarde(true); let _ = self.ordres.send(crate::media::Ordre::Regarde); }
        SetTimer(Some(self.alt.hwnd), T_ATTENTE, PATIENCE, None);
        SetTimer(Some(self.alt.hwnd), T_GARDE, 60, None);
    }
    /// Le relâchement d'Alt peut se perdre (demande d'administrateur, verrouillage) : on vérifie soi-même.
    pub unsafe fn alt_perdu(&self) -> bool {
        matches!(self.alt.phase, Phase::Attente | Phase::Ouvert) && GetAsyncKeyState(VK_MENU.0 as i32) >= 0 && std::env::var_os("ILOTS_ESSAI").is_none()
    }
    /// Place, dessine et montre le panneau.
    pub unsafe fn alt_montre(&mut self) {
        let _ = KillTimer(Some(self.alt.hwnd), T_ATTENTE);
        if self.alt.phase != Phase::Attente { return; }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let b = self.barres.iter().find(|b| p.x >= b.rc.left && p.x < b.rc.right && p.y >= b.rc.top && p.y < b.rc.bottom).unwrap_or(&self.barres[0]);
        let (rc, ech) = (b.rc, b.ech);
        let (le, he) = ((rc.right - rc.left) as f32 / ech, (rc.bottom - rc.top) as f32 / ech);
        let n = self.alt.l.len();
        // la plus grande taille d'aperçu qui fait tenir tout le monde
        let (mut k, mut cols, mut rangs) = (1.0f32, n, 1);
        for q in [1.12f32, 1.0, 0.88, 0.76, 0.64, 0.52, 0.42] {
            k = q;
            let maxc = (((le * 0.92 - 2.0 * MARGE) / (244.0 * q)) as usize).clamp(1, 6);
            rangs = n.div_ceil(maxc);
            cols = n.div_ceil(rangs);
            if rangs as f32 * 180.0 * q + 2.0 * MARGE <= he * 0.80 { break; }
        }
        let (tw, th) = (244.0 * k, 180.0 * k);
        let (w, h) = (cols as f32 * tw + 2.0 * MARGE, rangs as f32 * th + 2.0 * MARGE);
        let (pw, ph) = (((w + 2.0 * OMBRE) * ech).round() as i32, ((h + 2.0 * OMBRE) * ech).round() as i32);
        self.alt_activites();
        let a = &mut self.alt;
        a.cols = cols; a.ech = ech;
        a.x = rc.left + ((rc.right - rc.left) - pw) / 2;
        a.y = rc.top + (((rc.bottom - rc.top) - ph) as f32 * 0.46) as i32;
        // la couche des aperçus couvre tous les écrans : la fenêtre choisie peut s'envoler vers n'importe lequel
        a.ox = GetSystemMetrics(SM_XVIRTUALSCREEN); a.oy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let (vw, vh) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        let rg = CreateRectRgn(0, 0, 0, 0);
        for (i, c) in a.l.iter_mut().enumerate() {
            let (li, co) = (i / cols, i % cols);
            // dernière ligne centrée
            let reste = if li == rangs - 1 { n - li * cols } else { cols };
            let x = OMBRE + MARGE + (cols - reste) as f32 * tw / 2.0 + co as f32 * tw;
            c.r = R::new(x, OMBRE + MARGE + li as f32 * th, tw, th);
            // trop petites, les cases gardent toute la place pour l'image
            c.bande = c.act.is_some() && k >= 0.7;
            let z = R::new(c.r.x + 10.0 * k, c.r.y + 10.0 * k, tw - 20.0 * k, th - 20.0 * k - 26.0 - if c.bande { BANDE + 5.0 } else { 0.0 });
            c.v = z; c.op = 0.0; c.t = 0; c.posee = 0;
            if IsIconic(hw(c.f.h)).as_bool() { continue; }
            let Ok(t) = DwmRegisterThumbnail(a.vign, hw(c.f.h)) else { continue };
            let sz = DwmQueryThumbnailSourceSize(t).unwrap_or_default();
            if sz.cx <= 0 || sz.cy <= 0 { let _ = DwmUnregisterThumbnail(t); continue; }
            let q = (z.w / sz.cx as f32).min(z.h / sz.cy as f32);
            let (lw, lh) = (sz.cx as f32 * q, sz.cy as f32 * q);
            c.v = R::new(z.cx() - lw / 2.0, z.cy() - lh / 2.0, lw, lh);
            c.t = t;
            let v = rect(R::new(c.v.x * ech + (a.x - a.ox) as f32, c.v.y * ech + (a.y - a.oy) as f32, lw * ech, lh * ech));
            regle(t, Some(v), 0);
            let d = (14.0 * ech) as i32;
            let q = CreateRoundRectRgn(v.left, v.top, v.right + 1, v.bottom + 1, d, d);
            CombineRgn(Some(rg), Some(rg), Some(q), RGN_OR);
            let _ = DeleteObject(q.into());
        }
        SetWindowRgn(a.vign, Some(rg), false);
        a.s = Some(Surface::new(a.hwnd, pw, ph));
        // cadre de sélection, dessiné une seule fois puis déplacé
        let mut sc = Surface::new(a.cadre, (tw * ech).round() as i32, (th * ech).round() as i32);
        self.g.debut(&sc, ech);
        let q = R::new(0.0, 0.0, tw, th).inset(2.0);
        self.g.rr(q, 16.0, bl(0.13));
        self.g.bord(q, 16.0, bl(0.90), 2.0);
        self.g.fin(&mut sc);
        self.alt.sc = Some(sc);
        self.alt_dessine();
        let a = &mut self.alt;
        a.phase = Phase::Ouvert;
        a.debut = Instant::now(); a.tic = a.debut; a.entre = false;
        a.pos = (a.l[a.sel].r.x, a.l[a.sel].r.y); a.de = a.pos;
        a.souris = (p.x, p.y);
        a.s.as_ref().unwrap().montre(a.x, a.y, 0);
        a.sc.as_ref().unwrap().montre(a.x, a.y, 0);
        let f = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = SetWindowPos(a.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, f | SWP_NOMOVE | SWP_NOSIZE);
        let _ = SetWindowPos(a.cadre, Some(HWND_TOPMOST), 0, 0, 0, 0, f | SWP_NOMOVE | SWP_NOSIZE);
        let _ = SetWindowPos(a.vign, Some(HWND_TOPMOST), a.ox, a.oy, vw, vh, if a.l.iter().any(|c| c.t != 0) { f } else { SWP_NOACTIVATE });
        METRO.lance(a.hwnd);
    }
    /// Ce que fait chaque fenêtre en ce moment.
    unsafe fn alt_activites(&mut self) {
        for i in 0..self.alt.l.len() {
            let v = { let c = &self.alt.l[i]; self.activites(&c.a, Some(&c.f)).into_iter().next() };
            self.alt.l[i].act = v;
        }
    }
    /// Pendant que le panneau est ouvert : les activités avancent.
    pub unsafe fn alt_vif(&mut self) {
        if self.alt.phase != Phase::Ouvert || !self.alt.entre || self.alt.vif.elapsed().as_millis() < 110 { return; }
        if !self.alt.l.iter().any(|c| c.bande && c.act.as_ref().map(crate::activites::vif).unwrap_or(false)) { return; }
        self.alt.vif = Instant::now();
        self.alt_rafraichit();
    }
    /// Panneau, titres, icônes et activités.
    unsafe fn alt_dessine(&mut self) {
        let Some(mut s) = self.alt.s.take() else { return };
        let ech = self.alt.ech;
        self.g.debut(&s, ech);
        self.g.verre(R::new(OMBRE, OMBRE, s.w as f32 / ech - 2.0 * OMBRE, s.h as f32 / ech - 2.0 * OMBRE), 24.0, (self.cfg.opacite + 0.12).min(0.96));
        let (pp, pg) = ((18.0 * ech).round() as i32, (44.0 * ech).round() as i32);
        for i in 0..self.alt.l.len() {
            let (a, titre, r, v, t) = { let c = &self.alt.l[i]; (c.a.clone(), c.f.titre.clone(), c.r, c.v, c.t) };
            if t == 0 {
                // fenêtre réduite : pas d'image à montrer, son icône la remplace
                self.g.rr(v, 9.0, bl(0.055));
                let m = match &self.alt.l[i].act { Some(crate::activites::Act::Media(m)) => Some(m.clone()), _ => None };
                if m.map(|m| self.grande_pochette(&m, v)).unwrap_or(false) {} else if let Some(im) = self.ic.prend(&a, pg) { let d = 44.0f32.min(v.h * 0.6); self.g.image(graine(&format!("alt{}", a.cle)) | 1, &im.0, R::new(v.cx() - d / 2.0, v.cy() - d / 2.0, d, d), 0.9); }
            } else { self.g.rr(v, 7.0, gris(0.0, 1.0)); }
            let y = r.bottom() - 32.0;
            if self.alt.l[i].bande {
                let q = R::new(r.x + 10.0, y - BANDE - 4.0, r.w - 20.0, BANDE);
                // l'activité a pu s'arrêter depuis l'ouverture : la place reste, vide
                if let Some(x) = self.alt.l[i].act.clone() { self.bande_activite(q, &a, &x); }
            }
            let lt = self.g.largeur(&titre, 12.0, 500).min(r.w - 52.0);
            let x = r.cx() - (lt + 25.0) / 2.0;
            match self.ic.prend(&a, pp) {
                Some(im) => self.g.image(graine(&format!("altp{}", a.cle)) | 1, &im.0, R::new((x * ech).round() / ech, ((y + 2.0) * ech).round() / ech, 18.0, 18.0), 1.0),
                None => self.g.rr(R::new(x, y + 2.0, 18.0, 18.0), 5.0, bl(0.12)),
            }
            self.g.txt(&titre, R::new(x + 25.0, y, lt + 2.0, 22.0), 12.0, 500, Al::G, bl(0.92));
        }
        self.g.fin(&mut s);
        self.alt.s = Some(s);
    }
    pub unsafe fn alt_rafraichit(&mut self) {
        if self.alt.phase != Phase::Ouvert { return; }
        self.alt_activites();
        self.alt_dessine();
        if self.alt.entre { if let Some(s) = &self.alt.s { s.montre(self.alt.x, self.alt.y, 255); } }
    }
    unsafe fn alt_choisit(&mut self, i: usize) {
        let a = &mut self.alt;
        if i == a.sel || i >= a.l.len() { return; }
        a.sel = i;
        if a.phase != Phase::Ouvert { return; }
        a.de = a.pos;
        a.mouv = Instant::now();
        METRO.lance(a.hwnd);
    }
    pub unsafe fn alt_souris(&mut self, clic: bool) -> bool {
        if self.alt.phase != Phase::Ouvert { return false; }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // le panneau s'ouvre parfois sous la souris : elle ne choisit que si elle bouge
        if !clic && (p.x - self.alt.souris.0).abs() + (p.y - self.alt.souris.1).abs() < 4 { return false; }
        self.alt.souris = (i32::MIN / 4, 0);
        let (x, y) = ((p.x - self.alt.x) as f32 / self.alt.ech, (p.y - self.alt.y) as f32 / self.alt.ech);
        let Some(i) = self.alt.l.iter().position(|c| c.r.has(x, y)) else { return false };
        self.alt_choisit(i);
        clic
    }
    /// Une image de l'animation.
    pub unsafe fn alt_tic(&mut self) {
        METRO.recu();
        let a = &mut self.alt;
        match a.phase {
            Phase::Ouvert => {
                let vite = if crate::util::anime() { 1.0 } else { 1000.0 };
                let e = doux(vite * a.debut.elapsed().as_secs_f32().max(0.0001) / 0.15);
                let dy = ((1.0 - e) * 14.0 * a.ech).round() as i32;
                if !a.entre {
                    if let Some(s) = &a.s { s.montre(a.x, a.y + dy, (e * 255.0) as u8); }
                    let _ = SetWindowPos(a.vign, None, a.ox, a.oy + dy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    a.entre = e >= 1.0;
                }
                let m = doux(vite * a.mouv.elapsed().as_secs_f32().max(0.0002) / 0.14);
                let c = a.l[a.sel].r;
                a.pos = (a.de.0 + (c.x - a.de.0) * m, a.de.1 + (c.y - a.de.1) * m);
                if let Some(s) = &a.sc { s.montre(a.x + (a.pos.0 * a.ech).round() as i32, a.y + dy + (a.pos.1 * a.ech).round() as i32, (e * 255.0) as u8); }
                // la fenêtre visée s'éclaire, les autres s'effacent un peu
                let q = 1.0 - (-a.tic.elapsed().as_secs_f32() / 0.045).exp();
                a.tic = Instant::now();
                let mut fini = a.entre && m >= 1.0;
                for (i, c) in a.l.iter_mut().enumerate() {
                    if c.t == 0 { continue; }
                    let but = if i == a.sel { 255.0 } else { 150.0 };
                    c.op += (but - c.op) * q;
                    if (but - c.op).abs() < 1.5 { c.op = but; } else { fini = false; }
                    let o = (c.op * e) as u8;
                    if o != c.posee { c.posee = o; regle(c.t, None, o); }
                }
                if fini { METRO.arrete(); }
            }
            Phase::Vol => {
                let Some((d, f, t)) = a.vol else { self.alt_ferme(); return };
                let q = t.elapsed().as_secs_f32() / 0.18;
                if q >= 1.0 { self.alt_ferme(); return; }
                let r = rect(entre(d, f, doux(q)));
                let c = (14.0 * a.ech) as i32;
                // on agrandit d'abord la découpe, puis l'image dedans
                SetWindowRgn(a.vign, Some(CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, c, c)), false);
                if let Some(x) = a.l.get(a.sel) { regle(x.t, Some(r), 255); }
            }
            _ => METRO.arrete(),
        }
    }
    /// Alt relâché : rend la fenêtre à mettre devant, et lance son envol.
    pub unsafe fn alt_fin(&mut self) -> Option<HWND> {
        if !matches!(self.alt.phase, Phase::Attente | Phase::Ouvert) { return None; }
        let ouvert = self.alt.phase == Phase::Ouvert;
        let a = &mut self.alt;
        let c = a.l.get(a.sel)?;
        let (h, t, v) = (hw(c.f.h), c.t, c.v);
        let sel = a.sel;
        let mut r = RECT::default();
        let vole = ouvert && crate::util::anime() && t != 0 && a.entre && GetForegroundWindow() != h && !IsIconic(h).as_bool()
            && DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, 16).is_ok() && r.right - r.left > 40;
        if !vole { self.alt_ferme(); return Some(h); }
        for (i, c) in a.l.iter_mut().enumerate() { if i != sel && c.t != 0 { let _ = DwmUnregisterThumbnail(c.t); c.t = 0; } }
        let de = R::new(v.x * a.ech + (a.x - a.ox) as f32, v.y * a.ech + (a.y - a.oy) as f32, v.w * a.ech, v.h * a.ech);
        let vers = R::new((r.left - a.ox) as f32, (r.top - a.oy) as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
        a.vol = Some((de, vers, Instant::now()));
        a.phase = Phase::Vol;
        let q = rect(de);
        let d = (14.0 * a.ech) as i32;
        SetWindowRgn(a.vign, Some(CreateRoundRectRgn(q.left, q.top, q.right + 1, q.bottom + 1, d, d)), false);
        let _ = ShowWindow(a.hwnd, SW_HIDE);
        let _ = ShowWindow(a.cadre, SW_HIDE);
        let _ = KillTimer(Some(a.hwnd), T_GARDE);
        METRO.lance(a.hwnd);
        Some(h)
    }
    /// Suppr, ou clic du milieu : la fenêtre choisie se ferme, le panneau reste. Rend la fenêtre à fermer.
    pub unsafe fn alt_retire(&mut self) -> Option<isize> {
        let a = &mut self.alt;
        if a.phase != Phase::Ouvert || a.sel >= a.l.len() { return None; }
        let c = a.l.remove(a.sel);
        if c.t != 0 { let _ = DwmUnregisterThumbnail(c.t); }
        for c in &mut a.l { if c.t != 0 { let _ = DwmUnregisterThumbnail(c.t); c.t = 0; } }
        if a.l.is_empty() { self.alt_ferme(); return Some(c.f.h); }
        a.sel = a.sel.min(a.l.len() - 1);
        a.phase = Phase::Attente;
        self.alt_montre();
        // le panneau est déjà là : il change de taille sans refaire son entrée
        self.alt.debut = Instant::now() - std::time::Duration::from_secs(1);
        Some(c.f.h)
    }
    pub unsafe fn alt_demo(&mut self, f: &str) {
        let l: Vec<(Appli, Fen)> = self.ep.iter().chain(&self.ouv).flat_map(|a| a.fens.iter().map(move |f| (a.clone(), f.clone()))).collect();
        self.alt.l = l.into_iter().map(|(a, f)| Case { f, a, r: R::new(0.0, 0.0, 0.0, 0.0), v: R::new(0.0, 0.0, 0.0, 0.0), t: 0, op: 0.0, posee: 0, act: None, bande: false }).collect();
        self.alt.phase = Phase::Attente;
        self.alt_montre();
        let d = Instant::now();
        for _ in 0..20 { self.alt_dessine(); }
        println!("alt+tab : {:.1} ms par image", d.elapsed().as_secs_f64() * 50.0);
        ecrit_image(self.alt.s.as_mut().unwrap(), f);
        self.alt_ferme();
    }
    pub unsafe fn alt_ferme(&mut self) {
        let a = &mut self.alt;
        METRO.arrete();
        if a.phase == Phase::Repos { return; }
        if self.menu.zone.is_none() { crate::activites::regarde(false); }
        a.phase = Phase::Repos;
        a.vol = None;
        for t in [T_ATTENTE, T_GARDE] { let _ = KillTimer(Some(a.hwnd), t); }
        for h in [a.vign, a.cadre, a.hwnd] { let _ = ShowWindow(h, SW_HIDE); }
        for c in a.l.drain(..) { if c.t != 0 { let _ = DwmUnregisterThumbnail(c.t); } }
        a.s = None; a.sc = None; // rend la mémoire
        self.g.allege();
        let a = &mut self.alt;
        let _ = SetWindowPos(a.vign, None, 0, 0, 1, 1, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}
