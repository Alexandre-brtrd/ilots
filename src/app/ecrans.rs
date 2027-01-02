//! Une barre par écran : les créer, réserver leur place, les masquer pendant un plein écran, et suivre Windows.
use super::*;
use crate::systeme::{barre_windows, fenetres::*, nos_fenetres::*, zone_cachee};
use crate::releves::{ia, lien_fond, meteo};
use crate::barre;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::*;
use windows::core::*;

impl Ui {
    /// Barres à créer pour coller aux écrans branchés, le principal d'abord, puis de gauche à droite. Rend les fenêtres à détruire.
    pub unsafe fn ajuste_ecrans(&mut self) -> Vec<HWND> {
        let mut e = ecrans();
        e.sort_by_key(|e| (!e.principal, e.rc.left, e.rc.top));
        if !self.cfg.tous_les_ecrans { e.truncate(1); }
        if e.is_empty() { return vec![]; } // écran en veille : on garde tout tel quel
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_ACCEPTFILES;
        while self.barres.len() < e.len() { self.barres.push(Barre::neuve(cree(CLASSE_BARRE, w!("Îlots"), style))); }
        let trop: Vec<_> = self.barres.drain(e.len()..).map(|b| b.hwnd).collect();
        // la barre qui suivait la souris a pu partir avec son écran
        if !trop.is_empty() { (self.survol.suivi, self.survol.sur, self.survol.prise) = (false, None, None); }
        for (b, e) in self.barres.iter_mut().zip(&e) { b.installe(e, self.cfg.hauteur); }
        trop
    }
    /// Barre de l'écran où se trouve la souris, sinon la première visible.
    pub unsafe fn barre_du_curseur(&self) -> Option<usize> {
        let p = souris();
        self.barres.iter().position(|b| b.visible && dedans(&b.rc, p)).or_else(|| self.barres.iter().position(|b| b.visible))
    }
    /// Masque tout pendant un plein écran, et suit la fenêtre agrandie.
    pub unsafe fn verifie_jeu(&mut self) {
        let l = toutes();
        let pe: Vec<bool> = self.barres.iter().map(|b| plein_ecran(b.ecran, b.rc, &l)).collect();
        // l'écran du jeu reste masqué ; les autres suivent si le jeu est au premier plan
        let em = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST).0 as isize;
        let premier = self.cfg.jeu_masque_tout && self.barres.iter().zip(&pe).any(|(b, p)| *p && b.ecran == em);
        let mut change = false;
        for (b, p) in self.barres.iter_mut().zip(&pe) {
            let vis = !*p && !premier;
            if b.visible == vis { continue; }
            change = true;
            (b.visible, b.empreinte) = (vis, 0);
            // elle apparaît et disparaît en fondu ; une fois transparente, elle est vraiment cachée
            if vis { let _ = ShowWindow(b.hwnd, SW_SHOWNOACTIVATE); }
        }
        for i in 0..self.barres.len() { if self.barres[i].visible { self.maj_teinte(i, &l); } }
        barre::lance(&mut self.barres);
        self.en_jeu = !self.barres.is_empty() && self.barres.iter().all(|b| !b.visible);
        VEILLE.jeu.store(self.en_jeu, Relaxed);
        // l'île s'efface dès qu'une appli occupe tout son écran
        let cede = |b: &&Barre| self.cfg.ile_agrandie || agrandie(b.ecran, &l).is_none();
        let ecran = self.barres.first().filter(|b| b.visible && !pe[0] && !self.repos.ouverte()).filter(cede).map(|b| (b.rc, b.ech));
        let (i, g, cx) = self.vue_ile();
        i.place(g, &cx, ecran);
        if change { self.ferme_menu(); }
    }
    /// Couleur à prendre sous la barre `i`, si une fenêtre agrandie la touche.
    unsafe fn maj_teinte(&mut self, i: usize, l: &[HWND]) {
        let (actif, menu) = (self.applis.actif, self.menu.ouvert.is_some());
        let b = &mut self.barres[i];
        let Some(a) = agrandie(b.ecran, l).filter(|_| self.cfg.fond_assorti) else {
            b.bande.lache();
            b.bande.note(actif);
            b.teinte = None;
            return;
        };
        if !b.bande.prete(a.0 as isize) { SetTimer(Some(b.hwnd), T_TEINTE, 180, None); return; }
        if b.bande.age() < 400 { SetTimer(Some(b.hwnd), T_TEINTE, 260, None); }
        // teinte stable : lire l'écran coûte, on y revient toutes les trois secondes ou dès que la fenêtre active change
        else if b.teinte.is_some() && !b.bande.perimee(actif) { return; }
        let mut r = RECT::default();
        let _ = GetWindowRect(a, &mut r);
        // quelques pixels au-dessus de la place réservée : la dernière ligne visible de la fenêtre
        let y = (b.rc.bottom - b.hauteur_reservee() - (3.0 * b.ech).ceil() as i32).min(r.bottom - (12.0 * b.ech) as i32);
        let f = couleur_bande(b.rc.left, y, b.rc.right - b.rc.left).or(b.teinte);
        b.bande.note(actif);
        // un menu ouvert cache une partie de la fenêtre : on garde la teinte d'avant
        if !(menu && f.is_some() && b.teinte.is_some()) { b.teinte = f; }
    }
    pub unsafe fn au_dessus(&self) {
        if self.repos.ouverte() { return; }
        if self.ile.visible { au_dessus(self.ile.hwnd, SET_WINDOW_POS_FLAGS(0)); }
        for b in self.barres.iter().filter(|b| b.visible) { au_dessus(b.hwnd, SET_WINDOW_POS_FLAGS(0)); }
    }
    pub unsafe fn dessine_barre(&mut self, i: usize) {
        let Ui { cfg, g, icones, applis, releves, barres, menu, survol, .. } = self;
        let du_menu = || menu.zone().filter(|_| menu.barre == i).cloned();
        let sur = survol.sur.as_ref().filter(|x| x.0 == i).map(|x| x.1.clone()).or_else(du_menu);
        let vise = barre::Vise { sur, prise: survol.prise.as_ref().filter(|p| p.actif && p.barre == i), souris: survol.souris };
        barres[i].dessine(g, &Contexte { cfg, applis, icones, releves }, &vise);
    }
    pub unsafe fn dessine_barres(&mut self) { for i in 0..self.barres.len() { if self.barres[i].visible { self.dessine_barre(i); } } }
    /// Même si rien de ce que surveille l'empreinte n'a changé : opacité, disposition...
    pub unsafe fn redessine_tout(&mut self) { for b in &mut self.barres { b.empreinte = 0; } self.dessine_barres(); }
}

// ---- place réservée ----
/// Réserve la place des barres pour que les fenêtres agrandies s'arrêtent au-dessus.
pub unsafe fn reserve() {
    let Some(l) = avec(|u| u.barres.iter().map(|b| (b.hwnd.0 as isize, b.rc, b.hauteur_reservee())).collect::<Vec<_>>()) else { return };
    let avant = hors(|h| h.reserves.replace(l.clone()));
    for (h, rc, n) in l {
        let mut a = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: hw(h), uCallbackMessage: WM_BARRE_APPLI, uEdge: ABE_BOTTOM, ..Default::default()
        };
        if !avant.iter().any(|x| x.0 == h) { SHAppBarMessage(ABM_NEW, &mut a); }
        a.rc = RECT { top: rc.bottom - n, ..rc };
        SHAppBarMessage(ABM_QUERYPOS, &mut a);
        a.rc.top = a.rc.bottom - n;
        SHAppBarMessage(ABM_SETPOS, &mut a);
    }
}
pub unsafe fn libere(h: HWND) {
    let mut a = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() };
    SHAppBarMessage(ABM_REMOVE, &mut a);
    hors(|x| x.reserves.borrow_mut().retain(|x| x.0 != h.0 as isize));
}
pub unsafe fn refait_ecrans() {
    let Some(trop) = avec(|u| { u.ferme_menu(); let t = u.ajuste_ecrans(); u.verifie_jeu(); u.dessine_barres(); t }) else { return };
    for h in trop { libere(h); let _ = DestroyWindow(h); }
    reserve();
}

// ---- réglages qui touchent à l'installation ----
/// Met Windows en accord avec les réglages. Ne fait rien si tout est posé, ou tant qu'un menu est ouvert.
pub unsafe fn accorde(force: bool) {
    let r = avec(|u| {
        let neuf = Pose::de(&u.cfg);
        if !force && (u.menu.ouvert.is_some() || neuf == u.pose) { return None; }
        let avant = std::mem::replace(&mut u.pose, neuf.clone());
        if avant.police != neuf.police { if let Ok(mut g) = Gfx::new(&neuf.police) { g.generation = u.g.generation + 1; u.g = g; } }
        for b in &mut u.barres { b.s = None; b.bande.oublie(); b.visible = false; }
        u.maj_applis();
        Some((avant.cachees, neuf.cachees))
    });
    let Some(Some((avant, neuf))) = r else { return };
    if neuf && !avant { hors(|h| h.depart.set(Some(Instant::now()))); zone_cachee::cree(centre()); }
    if !neuf && avant { zone_cachee::detruit(); }
    refait_ecrans();
}
/// Reprend config.json, modifié à la main.
pub unsafe fn relit() {
    let (c, ok) = config::lit();
    if !ok {
        let t = w!("Le fichier config.json contient une erreur. Les réglages actuels sont conservés.");
        MessageBoxW(None, t, w!("Îlots"), MB_ICONWARNING | MB_SETFOREGROUND);
        return;
    }
    avec(|u| {
        ia::cadence(c.releve_claude_min);
        if c.ville != u.cfg.ville {
            { let mut m = u.releves.meteo.lock().unwrap(); (m.ville, m.temps, m.releve) = (c.ville.clone(), None, None); }
            if let Some(v) = c.ville.clone() { u.releves.meteo(meteo::Demande::Ville(v)); }
        }
        (u.cfg, u.cfg_ok) = (c, true);
    });
    accorde(true);
}

// ---- écoute de Windows ----
/// Explorer remontre parfois sa barre : on veut le savoir tout de suite.
pub unsafe fn surveille_explorer() {
    let Some(h) = barre_windows::vraie_barre() else { return };
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    let k = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(evenement), pid, 0, WINEVENT_OUTOFCONTEXT);
    decroche(hors(|h| h.crochet.replace(k.0 as isize)));
}
unsafe fn decroche(k: isize) { if k != 0 { let _ = UnhookWinEvent(HWINEVENTHOOK(k as *mut _)); } }
/// Écoute les changements de forme de la seule appli de devant : écouter tout Windows coûterait à chaque mouvement de souris.
pub unsafe fn suit_premier(h: HWND) {
    let mut pid = 0;
    // un fil précis : une appli à plusieurs fils en enverrait dix fois plus
    let fil = GetWindowThreadProcessId(h, Some(&mut pid));
    let (avant, k) = hors(|h| h.suivi.get());
    if fil == avant || pid == 0 || pid == std::process::id() { return; }
    decroche(k);
    let k = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(evenement), pid, fil, WINEVENT_OUTOFCONTEXT);
    hors(|h| h.suivi.set((fil, k.0 as isize)));
}
/// Agrandie, réduite, ou couvrant tout son écran.
unsafe fn forme(h: HWND) -> (isize, bool, bool, bool) {
    let (mut r, mut i) = (RECT::default(), MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() });
    let _ = GetWindowRect(h, &mut r);
    let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
    let m = i.rcMonitor;
    (h.0 as isize, IsZoomed(h).as_bool(), IsIconic(h).as_bool(), r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom)
}
pub unsafe extern "system" fn evenement(_: HWINEVENTHOOK, e: u32, h: HWND, objet: i32, _: i32, _: u32, _: u32) {
    if hors(|h| h.fin.get()) { return; }
    match e {
        EVENT_SYSTEM_FOREGROUND => {
            suit_premier(h);
            // les fonds en pause guettent moins souvent : c'est nous qui les prévenons
            lien_fond::envoie(REGARDE);
            avec(|u| {
                u.fin_clavier();
                u.applis.note_active(h);
                u.verifie_jeu();
                if !u.en_jeu { u.maj_applis(); u.dessine_barres(); }
            });
        }
        _ if objet != 0 => {}
        // Windows essaie de remontrer sa barre (menu Démarrer, notification...) : on la recache
        EVENT_OBJECT_SHOW => if matches!(classe(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { barre_windows::recache(); },
        // la fenêtre de devant s'agrandit, se réduit ou passe en plein écran : la barre suit tout de suite
        EVENT_OBJECT_LOCATIONCHANGE | EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND => {
            if e == EVENT_OBJECT_LOCATIONCHANGE {
                if h != GetForegroundWindow() { return; }
                let f = forme(h);
                if hors(|x| x.forme.replace(f)) == f { return; }
            }
            avec(|u| { u.verifie_jeu(); if !u.en_jeu { u.dessine_barres(); } });
            lien_fond::envoie(REGARDE);
        }
        _ => {}
    }
}
