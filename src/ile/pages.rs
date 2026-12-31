//! Pages de l'île après l'accueil : météo, Pomodoro, notifications, fond animé et réglages.
use super::*;
use crate::releves::notifs::Notif;
use crate::fond::biblio::vignette;

/// Notifications montrées à la fois.
pub const LIGNES: usize = 4;
pub fn degres(cx: &Contexte, c: f64) -> String {
    let v = if cx.cfg.fahrenheit { c * 1.8 + 32.0 } else { c }.round();
    format!("{}°", if v == 0.0 { 0.0 } else { v }).replace('-', "\u{2212}")
}
unsafe fn titre(g: &mut Gfx, r: R, t: &str) { g.txt(t, R::new(r.x + 18.0, r.y + 12.0, 200.0, 24.0), 14.5, 650, Al::G, bl(0.98)); }
unsafe fn sous_titre(g: &mut Gfx, x: f32, y: f32, w: f32, t: &str) { g.txt(t, R::new(x, y, w, 20.0), 12.0, 600, Al::G, bl(0.6)); }

impl Ile {
    pub fn haut_autre(&self, cx: &Contexte, p: usize) -> f32 {
        match p {
            METEO => {
                let m = cx.releves.meteo.lock().unwrap();
                if self.saisie.is_some() || m.ville.is_none() { 134.0 + 34.0 * m.villes.len() as f32 } else { 262.0 }
            }
            NOTIFS => 52.0 + 54.0 * cx.releves.notifs.lock().unwrap().l.len().clamp(1, LIGNES) as f32,
            FOND => 188.0,
            POMO => 240.0,
            _ => 278.0,
        }
    }
    pub unsafe fn autre_page(&mut self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R, p: usize) {
        match p {
            METEO if self.saisie.is_some() || cx.releves.meteo.lock().unwrap().ville.is_none() => self.villes(toile, cx, r),
            METEO => page_meteo(toile, cx, r),
            POMO => self.page_pomo(toile, cx, r),
            NOTIFS => self.page_notifs(toile, cx, r),
            FOND => self.page_fond(toile, cx, r),
            _ => page_reglages(toile, cx, r),
        }
    }

    // ---- météo ----
    unsafe fn villes(&self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let (x0, w) = (r.x + 18.0, r.w - 36.0);
        let (erreur, occupe, villes) = { let m = cx.releves.meteo.lock().unwrap(); (m.erreur, m.occupe, m.villes.clone()) };
        titre(toile.g, r, "Météo");
        let c = R::new(x0, r.y + 44.0, w, 36.0);
        let s = self.saisie.is_some();
        let t = self.saisie.as_ref().map(|s| s.texte.as_str()).unwrap_or("");
        toile.g.rr(c, 12.0, bl(if s { 0.16 } else { 0.11 }));
        if s { toile.g.bord(c.inset(0.5), 11.5, bl(0.4), 1.0); }
        toile.g.txt(
            if t.is_empty() { "Écris le nom de ta ville" } else { t }, R::new(c.x + 13.0, c.y, c.w - 26.0, c.h), 13.0, 500, Al::G,
            bl(if t.is_empty() { 0.45 } else { 0.97 })
        );
        if s {
            let l = if t.is_empty() { 0.0 } else { toile.g.largeur(t, 13.0, 500) + 1.0 };
            toile.g.rr(R::new(c.x + 12.0 + l, c.y + 10.0, 1.6, 16.0), 0.8, bl(0.9));
        } else { toile.pose(c, Geste::Ville); }
        let mut y = r.y + 86.0;
        for (i, v) in villes.iter().enumerate() {
            let l = R::new(x0, y, w, 32.0);
            let vise = toile.vise(l);
            if vise || i == 0 { toile.g.rr(l, 10.0, bl(if vise { 0.16 } else { 0.07 })); }
            let q = toile.g.largeur(&v.nom, 13.0, 600).min(w * 0.55);
            toile.g.txt(&v.nom, R::new(l.x + 13.0, l.y, q + 2.0, l.h), 13.0, 600, Al::G, bl(0.97));
            toile.g.txt(&v.detail, R::new(l.x + q + 23.0, l.y, l.w - q - 34.0, l.h), 11.5, 500, Al::G, bl(0.5));
            toile.pose(l, Geste::Prend(i));
            y += 34.0;
        }
        toile.bouton(R::new(x0, y + 6.0, 150.0, 30.0), if occupe { "Recherche…" } else { "Utiliser ma position" }, &ILE, false, Geste::Position);
        if let Some(e) = erreur { toile.g.txt(e, R::new(x0 + 162.0, y + 6.0, w - 162.0, 30.0), 11.5, 500, Al::G, bl(0.6)); }
    }

    // ---- Pomodoro ----
    unsafe fn page_pomo(&self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let (x0, w, p) = (r.x + 18.0, r.w - 36.0, self.pomo.as_ref());
        let (phase, serie, cycle) = (p.map(|p| p.phase).unwrap_or(Phase::Travail), p.map(|p| p.serie).unwrap_or(0), cx.cfg.pomo_cycle);
        let marche = p.is_some_and(|p| p.d.marche());
        // le grand cadran
        let (x, y) = (x0 + 54.0, r.y + 72.0);
        anneau(toile.g, x, y, 48.0, 6.5, Some(p.map(|p| p.d.part()).unwrap_or(1.0) * 100.0));
        let t = decompte(p.map(|p| p.d.reste()).unwrap_or(Phase::Travail.duree(cx.cfg)));
        toile.g.txt(
            &t, R::new(x - 46.0, y - 19.0, 92.0, 38.0), if t.len() > 5 { 18.0 } else { 25.0 }, 650, Al::C,
            bl(if p.is_some() && !marche { 0.6 } else { 0.99 })
        );
        // la phase, le cycle, et ce qui suit
        let x = x0 + 126.0;
        let l = r.right() - 18.0 - x;
        toile.g.txt(if p.is_some() { phase.nom() } else { "Pomodoro" }, R::new(x, r.y + 17.0, l - 100.0, 24.0), 16.0, 650, Al::G, bl(0.99));
        for k in 0..cycle {
            let q = r.right() - 22.0 - (cycle - 1 - k) as f32 * 12.0;
            let ici = p.is_some() && phase == Phase::Travail && k == serie;
            toile.g.rond(q, r.y + 29.0, 3.6, bl(if k < serie { 0.96 } else if ici { 0.5 } else { 0.18 }));
        }
        let (q, _) = phase.suite(serie, cycle);
        let m = q.minutes(cx.cfg);
        let d = match q {
            Phase::Travail => format!("Ensuite : {m} min de travail"),
            Phase::Court => format!("Ensuite : {m} min de pause"),
            Phase::Long => format!("Ensuite : longue pause de {m} min")
        };
        toile.g.txt(&d, R::new(x, r.y + 41.0, l, 18.0), 12.0, 500, Al::G, bl(0.6));
        let b = self.bilan.du_jour();
        let temps = if b.minutes >= 60 { format!("{} h {:02}", b.minutes / 60, b.minutes % 60) } else { format!("{} min", b.minutes) };
        let d = if b.faits == 0 { "Aucune session aujourd'hui".to_string() } else {
            format!("Aujourd'hui : {} session{}, {temps}", b.faits, if b.faits > 1 { "s" } else { "" })
        };
        toile.g.txt(&d, R::new(x, r.y + 59.0, l, 18.0), 12.0, 500, Al::G, bl(0.6));
        let y = r.y + 89.0;
        if let Some(p) = p {
            let c = (l - 12.0) / 3.0;
            toile.bouton(R::new(x, y, c, 32.0), if marche { "Pause" } else if p.d.neuve() { "Lancer" } else { "Reprendre" }, &ILE, !marche, Geste::PomoMarche);
            toile.bouton(R::new(x + c + 6.0, y, c, 32.0), "Passer", &ILE, false, Geste::PomoPasse);
            toile.bouton(R::new(x + 2.0 * (c + 6.0), y, c, 32.0), "Arrêter", &ILE, false, Geste::PomoArrete);
        } else { toile.bouton(R::new(x, y, l, 32.0), "Commencer", &ILE, true, Geste::PomoMarche); }
        let y = r.y + 141.0;
        toile.g.trait_((x0, y - 5.0), (r.right() - 18.0, y - 5.0), bl(0.10), 1.0);
        // durées : − et +, ou la molette
        let c = (w - 18.0) / 4.0;
        for (k, (n, v)) in [("Travail", cx.cfg.pomo_travail), ("Pause", cx.cfg.pomo_court), ("Longue", cx.cfg.pomo_long), ("Sessions", cycle)].into_iter().enumerate() {
            let q = R::new(x0 + k as f32 * (c + 6.0), y + 22.0, c, 30.0);
            toile.g.txt(n, R::new(q.x, y + 1.0, c, 18.0), 11.0, 600, Al::C, bl(0.6));
            toile.g.rr(q, 15.0, bl(0.10));
            toile.pose(q, Geste::PomoDuree(k));
            for (en_plus, zx) in [(false, q.x), (true, q.right() - 28.0)] {
                let z = R::new(zx, q.y, 28.0, q.h);
                let s = toile.vise(z);
                if s { toile.g.rond(z.cx(), z.cy(), 12.0, bl(0.2)); }
                let co = bl(if s { 1.0 } else { 0.7 });
                if en_plus { plus(toile.g, z.cx(), z.cy(), 4.0, co, 1.6); } else { toile.g.trait_((z.cx() - 4.0, z.cy()), (z.cx() + 4.0, z.cy()), co, 1.6); }
                toile.pose(z, Geste::PomoRegle(k, en_plus));
            }
            toile.g.txt(&v.to_string(), q, 13.0, 650, Al::C, bl(0.97));
        }
        let c = (w - 6.0) / 2.0;
        toile.bouton(R::new(x0, y + 62.0, c, 30.0), "Enchaîner tout seul", &ILE, cx.cfg.pomo_auto, Geste::PomoAuto);
        toile.bouton(R::new(x0 + c + 6.0, y + 62.0, c, 30.0), "Île muette au travail", &ILE, cx.cfg.pomo_silence, Geste::PomoSilence);
    }

    // ---- notifications ----
    unsafe fn page_notifs(&self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let (x0, w) = (r.x + 18.0, r.w - 36.0);
        let (l, refus) = { let n = cx.releves.notifs.lock().unwrap(); (n.l.clone(), n.refus) };
        titre(toile.g, r, "Notifications");
        if l.is_empty() {
            let t = if refus { "Windows ne laisse pas Îlots lire les notifications" } else { "Rien de nouveau" };
            toile.g.txt(t, R::new(x0, r.y + 50.0, w, 40.0), 12.5, 500, Al::C, bl(0.55));
            if refus { toile.bouton(R::new(r.right() - 18.0 - 110.0, r.y + 11.0, 110.0, 26.0), "Autoriser", &ILE, false, Geste::Autorise); }
            return;
        }
        toile.bouton(R::new(r.right() - 18.0 - 96.0, r.y + 11.0, 96.0, 26.0), "Tout effacer", &ILE, false, Geste::Vide);
        let d = self.pages.defile.min(l.len().saturating_sub(LIGNES));
        for (k, n) in l.iter().skip(d).take(LIGNES).enumerate() { ligne_notif(toile, R::new(x0 - 6.0, r.y + 46.0 + k as f32 * 54.0, w + 12.0, 51.0), n); }
    }

    // ---- fond animé ----
    /// Bibliothèque et vignette, relues seulement si elles ont changé sur le disque.
    unsafe fn relit_fonds(&mut self) {
        let tot = |t: Instant| t.elapsed().as_millis() <= 900;
        if !self.fonds.as_ref().is_some_and(|f| tot(f.1)) {
            let d = std::fs::metadata(crate::socle::fichiers::dossier().join("fonds.json")).and_then(|m| m.modified()).ok();
            match &mut self.fonds {
                Some(f) if d == self.fonds_date => f.1 = Instant::now(),
                f => { *f = Some((Biblio::lit(), Instant::now())); self.fonds_date = d; self.fonds_vig = None; }
            }
        }
        let c = self.fonds.as_ref().and_then(|f| f.0.fond(&f.0.choix)).map(|f| f.chemin.clone()).unwrap_or_default();
        if !self.fonds_vig.as_ref().is_some_and(|v| v.0 == c && (v.1.is_some() || tot(v.2))) {
            let i = vignette(&c).map(|i| (graine_px(&i.px) ^ 7, Arc::new(i)));
            self.fonds_vig = Some((c, i, Instant::now()));
        }
    }
    unsafe fn page_fond(&mut self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        self.relit_fonds();
        let Some((b, _)) = &self.fonds else { return };
        let (x0, w, on) = (r.x + 18.0, r.w - 36.0, cx.cfg.fond);
        titre(toile.g, r, "Fond animé");
        let c = R::new(r.right() - 62.0, r.y + 13.0, 44.0, 23.0);
        interrupteur(toile.g, c, on, &INTER_ILE);
        toile.pose(c.inset(-6.0), Geste::Fond);
        let v = R::new(x0, r.y + 48.0, 144.0, 81.0);
        match self.fonds_vig.as_ref().and_then(|f| f.1.as_ref()) {
            Some((k, i)) => toile.g.image(*k, i, v, if on { 1.0 } else { 0.4 }),
            None => toile.g.rr(v, 6.0, bl(0.08))
        }
        toile.g.bord(v.inset(-0.5), 4.0, bl(0.18), 1.0);
        let (tx, tw) = (x0 + 158.0, w - 158.0);
        toile.g.txt(b.fond(&b.choix).map(|f| f.nom.as_str()).unwrap_or(""), R::new(tx, r.y + 46.0, tw, 22.0), 13.5, 600, Al::G, bl(0.96));
        let k = cx.releves.lien.cout;
        let (l1, l2) = match (on, k.pause) {
            (false, _) => ("Éteint : ne consomme rien".to_string(), String::new()),
            (_, 0) => {
                let gpu = cx.releves.perf.lock().unwrap().gpu_fond;
                (format!("Processeur {} % · GPU {gpu:.0} %", virg(k.cpu as f64, 1)), format!("{} Mo · {} images/s", k.ram / 1048576, k.images_s))
            }
            (_, 1) => ("En pause".into(), "une fenêtre couvre l'écran".into()),
            _ => ("En pause".into(), "pour économiser la batterie".into()),
        };
        toile.g.txt(&l1, R::new(tx, r.y + 67.0, tw, 18.0), 11.5, 500, Al::G, bl(0.6));
        toile.g.txt(&l2, R::new(tx, r.y + 83.0, tw, 18.0), 11.5, 500, Al::G, bl(0.6));
        for (i, avance) in [false, true].into_iter().enumerate() {
            let c = R::new(tx + i as f32 * 40.0, r.y + 103.0, 34.0, 27.0);
            toile.g.rr(c, 13.5, bl(if toile.vise(c) && on { 0.26 } else { 0.13 }));
            pointe(toile.g, c.cx(), c.cy(), if avance { 2.5 } else { -2.5 }, 5.0, bl(if on { 0.92 } else { 0.35 }), 1.7);
            toile.pose(c, Geste::FondAvance(avance));
        }
        let l = (w - 8.0) / 2.0;
        toile.bouton(
            R::new(x0, r.y + 144.0, l, 32.0), if b.souris { "Effets souris : oui" } else { "Effets souris : non" }, &ILE, b.souris && on,
            Geste::FondSouris
        );
        toile.bouton(R::new(x0 + l + 8.0, r.y + 144.0, l, 32.0), "Ouvrir la galerie", &ILE, false, Geste::Galerie);
    }
}
unsafe fn page_meteo(toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
    let (x0, w) = (r.x + 18.0, r.w - 36.0);
    let (ville, temps, erreur, occupe) = {
        let m = cx.releves.meteo.lock().unwrap();
        (m.ville.clone().unwrap_or_default(), m.temps.clone(), m.erreur, m.occupe)
    };
    let l = toile.g.largeur(&ville.nom, 13.5, 600).min(210.0);
    let z = R::new(x0 - 6.0, r.y + 11.0, l + 34.0, 24.0);
    if toile.vise(z) { toile.g.rr(z, 8.0, bl(0.13)); }
    toile.g.txt(&ville.nom, R::new(x0, z.y, l + 4.0, z.h), 13.5, 600, Al::G, bl(0.8));
    let (a, b) = (x0 + l + 14.0, z.cy());
    toile.g.poly(&[(a - 3.5, b - 1.5), (a, b + 2.0), (a + 3.5, b - 1.5)], false, bl(0.6), 1.5);
    toile.pose(z, Geste::Ville);
    toile.g.txt("Open-Meteo", R::new(r.right() - 98.0, r.bottom() - 23.0, 80.0, 20.0), 9.5, 500, Al::D, bl(0.35));
    let Some(t) = temps else {
        toile.g.txt(erreur.filter(|_| !occupe).unwrap_or("Relevé en cours…"), R::new(x0, r.y + 90.0, w, 40.0), 13.0, 500, Al::C, bl(0.6));
        return;
    };
    // maintenant
    let ici = degres(cx, t.temp);
    toile.g.txt(&ici, R::new(x0 - 2.0, r.y + 34.0, 130.0, 54.0), 42.0, 600, Al::G, bl(1.0));
    ciel(toile.g, t.code, t.jour, r.right() - 44.0, r.y + 40.0, 46.0);
    let lt = toile.g.largeur(&ici, 42.0, 600) + 16.0;
    toile.g.txt(meteo::nom(t.code), R::new(x0 + lt, r.y + 41.0, w - lt - 60.0, 20.0), 13.5, 600, Al::G, bl(0.96));
    let d = format!("Ressenti {} · {} km/h · {} % hum.", degres(cx, t.ressenti), t.vent.round(), t.humidite);
    toile.g.txt(&d, R::new(x0 + lt, r.y + 60.0, w - lt - 20.0, 20.0), 11.5, 500, Al::G, bl(0.55));
    // les heures qui viennent
    let y = r.y + 96.0;
    toile.g.trait_((x0, y), (r.right() - 18.0, y), bl(0.10), 1.0);
    let c = w / 7.0;
    for (k, h) in t.heures.iter().take(7).enumerate() {
        let q = R::new(x0 + k as f32 * c, y + 6.0, c, 14.0);
        toile.g.txt(&h.h, q, 10.5, 500, Al::C, bl(0.5));
        ciel(toile.g, h.code, h.jour, q.cx(), y + 34.0, 21.0);
        toile.g.txt(&degres(cx, h.temp), R::new(q.x, y + 48.0, c, 16.0), 12.0, 600, Al::C, bl(0.95));
        if h.pluie >= 20 { toile.g.txt(&format!("{} %", h.pluie), R::new(q.x, y + 62.0, c, 13.0), 9.5, 500, Al::C, bl(0.5)); }
    }
    // les jours suivants
    let y = y + 82.0;
    toile.g.trait_((x0, y), (r.right() - 18.0, y), bl(0.10), 1.0);
    let c = w / 5.0;
    for (k, j) in t.jours.iter().skip(1).take(5).enumerate() {
        let q = R::new(x0 + k as f32 * c, y + 8.0, c, 14.0);
        let n = jour_semaine(j.date.0, j.date.1, j.date.2);
        toile.g.txt(if k == 0 { "Demain" } else { JOURS_COURTS[n as usize % 7] }, q, 10.5, 500, Al::C, bl(0.5));
        ciel(toile.g, j.code, true, q.cx(), y + 37.0, 23.0);
        toile.g.txt(&format!("{}  {}", degres(cx, j.max), degres(cx, j.min)), R::new(q.x, y + 53.0, c, 16.0), 11.5, 600, Al::C, bl(0.9));
    }
}
unsafe fn ligne_notif(toile: &mut Toile<'_, Geste>, q: R, n: &Notif) {
    let s = toile.vise(q);
    toile.g.rr(q, 14.0, bl(if s { 0.15 } else { 0.07 }));
    toile.pose(q, Geste::Notif(n.id));
    let i = R::new(q.x + 10.0, q.cy() - 14.0, 28.0, 28.0);
    match &n.logo {
        Some((k, im)) => toile.g.image(*k, im, i, 1.0),
        None => { toile.g.rond(i.cx(), i.cy(), 14.0, bl(0.15)); cloche(toile.g, i.cx(), i.cy(), 15.0, bl(0.9)); }
    }
    let (tx, tw) = (q.x + 48.0, q.w - 48.0 - 60.0);
    toile.g.txt(&n.titre, R::new(tx, q.y + 6.0, tw, 20.0), 12.5, 600, Al::G, bl(0.97));
    toile.g.txt(
        if n.texte.is_empty() { &n.appli } else { &n.texte }, R::new(tx, q.y + 25.0, tw + if s { 14.0 } else { 46.0 }, 18.0), 11.5, 500, Al::G,
        bl(0.6)
    );
    if !s { toile.g.txt(&depuis(n.quand), R::new(q.right() - 72.0, q.y + 6.0, 60.0, 20.0), 10.5, 500, Al::D, bl(0.45)); return; }
    let c = R::new(q.right() - 36.0, q.cy() - 13.0, 26.0, 26.0);
    let v = toile.vise(c);
    if v { toile.g.rond(c.cx(), c.cy(), 13.0, bl(0.2)); }
    croix(toile.g, c.cx(), c.cy(), 4.0, bl(if v { 1.0 } else { 0.6 }), 1.6);
    toile.pose(c, Geste::Efface(n.id));
}
unsafe fn page_reglages(toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
    let (x0, w) = (r.x + 18.0, r.w - 36.0);
    let c = (w - 18.0) / 4.0;
    let case = |k: usize, y: f32| R::new(x0 + (k % 4) as f32 * (c + 6.0), y + 24.0 + (k / 4) as f32 * 34.0, c, 28.0);
    let y = r.y + 12.0;
    sous_titre(toile.g, x0, y, w, "Ce qu'elle annonce");
    for (k, (cle, nom)) in ANNONCES.into_iter().enumerate() {
        toile.bouton(case(k, y), nom, &ILE, !cx.cfg.ile_silences.iter().any(|s| s == cle), Geste::Annonce(cle));
    }
    let y = y + 100.0;
    sous_titre(toile.g, x0, y, w, "Ses quatre boutons");
    for (k, (cle, nom)) in BOUTONS.into_iter().enumerate() {
        let nom = match cle { "eveil" => "Éveillé", "sombre" => "Sombre", _ => nom };
        toile.bouton(case(k, y), nom, &ILE, cx.cfg.ile_boutons.iter().any(|s| s == cle), Geste::Choix(cle));
    }
    let (y, t) = (y + 100.0, cx.cfg.ile_taille);
    sous_titre(toile.g, x0, y, w, "Affichage");
    let l = [
        (if t < 0.95 { "Petite" } else if t < 1.1 { "Normale" } else { "Grande" }, false, Geste::Taille),
        (if cx.cfg.ile_clic { "Au clic" } else { "Au survol" }, false, Geste::Ouverture),
        ("Si agrandie", cx.cfg.ile_agrandie, Geste::Agrandie),
        (if cx.cfg.fahrenheit { "°F" } else { "°C" }, false, Geste::Unite),
    ];
    for (k, (n, on, g)) in l.into_iter().enumerate() { toile.bouton(case(k, y), n, &ILE, on, g); }
}
