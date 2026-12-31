//! Le dessin d'une barre : de gauche à droite, Démarrer et recherche, applis épinglées et « + », applis ouvertes, mesures, système.
use super::*;
use crate::socle::formats::*;
use crate::releves::Contexte;
use crate::dessin::pictos::*;
use std::collections::HashMap;

/// Icônes des applis de la barre, déjà à la bonne taille.
type Jeu = HashMap<String, Option<Paire>>;

impl Barre {
    /// Ne redessine que si quelque chose de visible a changé.
    pub unsafe fn dessine(&mut self, g: &mut Gfx, cx: &Contexte, vise: &Vise) {
        let Some(mut s) = self.s.take() else { return };
        if self.peint(g, &s, cx, vise) {
            g.fin(&mut s);
            self.bande.memorise(&mut s);
            self.s = Some(s);
            self.pose();
        } else { self.s = Some(s); }
    }
    unsafe fn peint(&mut self, g: &mut Gfx, s: &Surface, cx: &Contexte, vise: &Vise) -> bool {
        let (ech, ecran) = (self.ech, self.ecran);
        let larg = s.w as f32 / ech;
        let (y, h) = (OMBRE, self.hauteur);
        let k = h / 48.0;
        let m = cx.releves.perf.lock().unwrap().clone();
        let ias = cx.releves.ia.lock().unwrap().clone();
        let mus = cx.releves.media.lock().unwrap().clone();
        let t = heure();
        let fens = |a: &'_ Appli| cx.applis.fens_de(a, ecran, cx.cfg.fenetres_par_ecran).len();
        let ouv: Vec<Appli> = cx.applis.ouv.iter().filter(|a| fens(a) > 0).cloned().collect();
        let ep = cx.applis.cases();
        let hh = format!("{:02}:{:02}", t.wHour, t.wMinute);
        let dd = format!("{}. {} {}", &JOURS[t.wDayOfWeek as usize][..3], t.wDay, mois_court(t.wMonth));
        let px = (24.0 * k * ech).round() as i32;
        let ics: Jeu = cx.applis.ep.iter().chain(&ouv).map(|a| (a.cle.clone(), cx.icones.prend(a, px))).collect();

        // --- a-t-elle changé ? ---
        let etat = |a: &Appli| (
            a.cle.clone(), fens(a), a.fens.len(), cx.applis.tourne.contains(&a.cle), a.fens.iter().any(|f| cx.applis.clignote.contains(&f.h)),
            a.epingle.as_ref().map(|e| e.groupe.clone())
        );
        let e = graine(&format!("{:.0}|{:.0}|{:?}|{:?}|{ias:?}|{:?}|{hh}|{dd}|{:?}|{:?}|{}|{}|{:?}|{:?}|{}|{:?}|{:?}",
            m.cpu, m.ram, m.gpu.map(|x| x as i32), (m.reseau, m.signal), mus.as_ref().map(|m| (&m.titre, m.joue)), vise.sur, cx.releves.son,
            cx.applis.actif, g.generation,
            ep.iter().chain(&ouv).map(etat).collect::<Vec<_>>(), cx.applis.ep.iter().map(etat).collect::<Vec<_>>(),
            ics.values().filter(|x| x.is_some()).count(), cx.releves.batterie.map(|b| (b.pct, b.secteur)), vise.prise.map(|p| (&p.cle, vise.souris))));
        if e == self.empreinte { return false; }
        self.empreinte = e;

        // --- mesures : qui tient où ---
        let ray = (h * 0.34).min(18.0);
        let op = cx.cfg.opacite;
        let pas = 42.0 * k;
        g.debut(s, ech);
        let mut z = Zones(vec![]);
        let sel = |x: &Zone| vise.sur.as_ref() == Some(x);
        let lh = g.largeur(&dd, 11.0 * k, 500).max(g.largeur(&hh, 13.0 * k, 600)) + 22.0 * k;
        let mut el: Vec<(Zone, f32)> = vec![];
        if mus.is_some() { el.push((Zone::Musique, 40.0 * k)); }
        if cx.cfg.presse_papiers { el.push((Zone::Presse, 36.0 * k)); }
        if cx.cfg.applis_cachees { el.push((Zone::Cachees, 34.0 * k)); }
        el.push((Zone::Controle, 36.0 * k));
        el.push((Zone::Reseau, 38.0 * k));
        el.push((Zone::Son, 38.0 * k));
        if cx.releves.batterie.is_some() { el.push((Zone::Batterie, 66.0 * k)); }
        el.push((Zone::Heure, lh));
        let ld: f32 = el.iter().map(|x| x.1).sum::<f32>() + 8.0 * k;
        let lg = 2.0 * pas + 8.0 * k;
        let sobre = larg < 1250.0;
        let lp = if sobre { 140.0 } else { 212.0 } * k;
        let li = if sobre { 84.0 } else { 150.0 } * k;
        let plus_l = 30.0 * k;
        let (ne, no) = (ep.len() as f32, ouv.len() as f32);
        let eo = if no > 0.0 { 8.0 + 8.0 * k } else { 0.0 };
        let fixe = lg + lp + li + ld + 32.0 + 8.0 * k + plus_l + eo;
        let pg = ((larg - 2.0 * MARGE - fixe) / (ne + no).max(1.0)).clamp(26.0 * k, pas);
        // trop d'applis pour l'écran : les dernières ouvertes sont laissées de côté
        let nb_max = (((larg - 2.0 * MARGE - fixe) / pg + 0.02).max(0.0)) as usize;
        let nbe = ep.len().min(nb_max);
        let nbo = ouv.len().min(nb_max - nbe);
        let we = nbe as f32 * pg + plus_l + 8.0 * k;
        let wo = if nbo > 0 { nbo as f32 * pg + 8.0 * k } else { 0.0 };
        let total = lg + 8.0 + we + if nbo > 0 { 8.0 + wo } else { 0.0 } + 8.0 + lp + 8.0 + li + 8.0 + ld;
        let xg = if cx.cfg.centree { ((larg - total) / 2.0).max(MARGE) } else { MARGE };
        let xe = xg + lg + 8.0;
        let xo = xe + we + 8.0;
        let xd = if cx.cfg.centree { xg + total - ld } else { larg - MARGE - ld };
        let xp = xd - 8.0 - li - 8.0 - lp;

        // --- Démarrer et recherche ---
        let r = R::new(xg, y, lg, h);
        g.verre(r, ray, op);
        for (i, zo) in [Zone::Demarrer, Zone::Recherche].into_iter().enumerate() {
            let c = R::new(r.x + 4.0 * k + i as f32 * pas, y, pas, h);
            let a = sel(&zo);
            if a { surbrille(g, c, k, 0.10); }
            if i == 0 { logo(g, c.cx(), c.cy(), 17.0 * k, a); } else { loupe(g, c.cx(), c.cy(), 15.0 * k, a); }
            z.pose(c, zo);
        }
        // --- système ---
        let r = R::new(xd, y, ld, h);
        g.verre(r, ray, op);
        let mut x = r.x + 4.0 * k;
        for (zo, l) in el {
            let c = R::new(x, y, l, h);
            let a = sel(&zo);
            if a { surbrille(g, c, k, 0.10); }
            let co = bl(if a { 1.0 } else { 0.88 });
            match zo {
                Zone::Musique => note(g, c.cx(), c.cy(), 15.0 * k, co, mus.as_ref().is_some_and(|m| m.joue)),
                Zone::Cachees => {
                    let (cx, cy, d) = (c.cx(), c.cy(), 4.5 * k);
                    g.poly(&[(cx - d, cy + d * 0.5), (cx, cy - d * 0.5), (cx + d, cy + d * 0.5)], false, co, 1.6 * k);
                }
                Zone::Controle => curseurs(g, c.cx(), c.cy(), 16.0 * k, co),
                Zone::Presse => presse_papiers(g, c.cx(), c.cy(), 16.0 * k, co),
                Zone::Reseau => reseau(g, c.cx(), c.cy(), 17.0 * k, co, m.reseau, m.signal),
                Zone::Son => haut_parleur(g, c.cx(), c.cy(), 16.0 * k, co, cx.releves.son),
                Zone::Batterie => {
                    let b = cx.releves.batterie.unwrap_or_default();
                    batterie(g, c.x + 17.0 * k, c.cy(), 18.0 * k, co, b.pct, b.secteur);
                    g.txt(&b.pct.to_string(), R::new(c.x + 32.0 * k, c.y, 28.0 * k, c.h), 12.5 * k, 600, Al::G, co);
                }
                _ => {
                    g.txt(&hh, R::new(c.x, y + 7.0 * k, c.w, 18.0 * k), 13.0 * k, 600, Al::C, bl(0.96));
                    g.txt(&dd, R::new(c.x, y + 24.0 * k, c.w, 16.0 * k), 11.0 * k, 500, Al::C, bl(0.62));
                }
            }
            z.pose(c, zo);
            x += l;
        }
        // --- mesures de l'ordinateur ---
        let rp = R::new(xp, y, lp, h);
        g.verre(rp, ray, op);
        if sel(&Zone::Perf) { g.rr(rp.inset(1.0), ray - 1.0, bl(0.055)); }
        let mut cols = vec![("CPU", Some(m.cpu)), ("RAM", Some(m.ram))];
        if !sobre { cols.push(("GPU", m.gpu)); }
        let cl = (lp - 16.0 * k) / cols.len() as f32;
        for (i, (nom, val)) in cols.iter().enumerate() {
            let x = rp.x + 8.0 * k + i as f32 * cl;
            g.txt(nom, R::new(x + 6.0 * k, y + 8.0 * k, cl, 14.0 * k), 10.0 * k, 600, Al::G, bl(0.52));
            g.txt(&nombre(*val), R::new(x, y + 7.0 * k, cl - 7.0 * k, 15.0 * k), 13.0 * k, 600, Al::D, bl(0.96));
            jauge(g, R::new(x + 6.0 * k, y + 31.0 * k, cl - 13.0 * k, 4.0 * k), val.unwrap_or(0.0));
        }
        z.pose(rp, Zone::Perf);
        // --- limites des IA : les deux premières de la première qui en donne ---
        let ri = R::new(rp.right() + 8.0, y, li, h);
        g.verre(ri, ray, op);
        if sel(&Zone::Ia) { g.rr(ri.inset(1.0), ray - 1.0, bl(0.055)); }
        let f = ias.iter().find(|u| u.pire().is_some()).or(ias.first()).map(|u| u.fenetres.clone()).unwrap_or_default();
        for i in 0..2 {
            let v = f.get(i).and_then(|f| f.pct);
            let nom = f.get(i).map(|f| abrege_limite(&f.nom)).unwrap_or(["5 h", "7 j"][i].into());
            let cl = (li - 12.0 * k) / 2.0;
            let x = ri.x + 6.0 * k + i as f32 * cl;
            let cx = if sobre { x + cl / 2.0 } else { x + 21.0 * k };
            anneau(g, cx, ri.cy(), 14.5 * k, 3.0 * k, v);
            g.txt(&nombre(v), R::new(cx - 16.0 * k, y, 32.0 * k, h), 11.0 * k, 700, Al::C, bl(0.97));
            if !sobre { g.txt(&nom, R::new(cx + 20.0 * k, y, cl - 38.0 * k, h), 11.0 * k, 600, Al::G, bl(0.6)); }
        }
        z.pose(ri, Zone::Ia);
        // --- applis : épinglées, puis celles ouvertes en plus ---
        for (epinglees, l, nb, x, w) in [(true, &ep, nbe, xe, we), (false, &ouv, nbo, xo, wo)] {
            if !epinglees && nb == 0 { continue; }
            let r = R::new(x, y, w, h);
            g.verre(r, ray, op);
            if epinglees {
                let c = R::new(r.right() - 4.0 * k - plus_l, y, plus_l, h);
                let a = sel(&Zone::Ajouter);
                if a { surbrille(g, c, k, 0.10); }
                plus(g, c.cx(), c.cy(), 4.8 * k, bl(if a { 1.0 } else { 0.5 }), 1.5 * k);
                z.pose(c, Zone::Ajouter);
            }
            for (i, a) in l.iter().take(nb).enumerate() {
                let c = R::new(r.x + 4.0 * k + i as f32 * pg, y, pg, h);
                let groupe = a.cle.strip_prefix("g:").filter(|_| epinglees);
                let zo = match groupe {
                    Some(g) => Zone::Groupe(g.into()),
                    None if epinglees => Zone::Epinglee(a.cle.clone()),
                    None => Zone::Ouverte(a.cle.clone())
                };
                self.case(g, cx, a, groupe, &ics, c, k, px, sel(&zo), vise.prise.is_some_and(|p| p.cle == a.cle));
                z.pose(c, zo);
            }
        }
        self.zones = z;
        if let Some(p) = vise.prise { self.deplacee(g, cx, &ics, p, vise.souris, xe, k); }
        true
    }
    /// Une appli ou un groupe. `ici` : c'est elle qu'on déplace, il n'en reste qu'une trace pâle.
    #[allow(clippy::too_many_arguments)]
    unsafe fn case(&self, g: &mut Gfx, cx: &Contexte, a: &Appli, groupe: Option<&str>, ics: &Jeu, c: R, k: f32, px: i32, sel: bool, ici: bool) {
        let fs = cx.applis.fens_de(a, self.ecran, cx.cfg.fenetres_par_ecran);
        let active = fs.iter().any(|f| f.h == cx.applis.actif);
        let appel = fs.iter().any(|f| cx.applis.clignote.contains(&f.h));
        if active { surbrille(g, c, k, 0.12); }
        if sel { surbrille(g, c, k, 0.10); }
        let t = px as f32 / self.ech;
        // calée sur les pixels réels de l'écran, sans quoi l'icône devient floue
        let cale = |v: f32| (v * self.ech).round() / self.ech;
        let ir = R::new(cale(c.cx() - t / 2.0), cale(c.cy() - t / 2.0 - 1.5 * k), t, t);
        if let Some(n) = groupe {
            dessine_groupe(g, cx, &cx.applis.membres(n), ics, R::new(ir.cx() - 17.0 * k, ir.cy() - 17.0 * k, 34.0 * k, 34.0 * k), if ici { 0.2 } else { 1.0 });
        } else {
            // en couleur dès que l'appli tourne : franche avec une fenêtre, un peu adoucie en arrière-plan
            let fond = fs.is_empty() && cx.applis.tourne.contains(&a.cle);
            let al = if ici { 0.2 } else if sel || !fs.is_empty() { 1.0 } else if fond { 0.80 } else { 0.55 };
            icone(g, cx, ics, a, ir, sel || !fs.is_empty() || fond, al);
        }
        // trait : fenêtre active, ou qui réclame ton attention
        if active || appel { g.rr(R::new(c.cx() - 7.0 * k, c.bottom() - 6.5 * k, 14.0 * k, 2.6 * k), 1.3 * k, bl(if appel { 1.0 } else { 0.9 })); }
        if appel { g.rond(ir.right(), ir.y + 1.0, 3.6 * k, bl(1.0)); }
    }
    /// L'icône qui suit la souris, et l'endroit où elle tomberait.
    #[allow(clippy::too_many_arguments)]
    unsafe fn deplacee(&self, g: &mut Gfx, cx: &Contexte, ics: &Jeu, p: &Prise, souris: (i32, i32), xe: f32, k: f32) {
        let (y, h) = (OMBRE, self.hauteur);
        let l = self.cases();
        match self.cible(p, souris) {
            Some(Cible::Groupe(t)) => if let Some((r, _)) = l.iter().find(|c| c.1 == t) {
                g.bord(R::new(r.x + 2.0, r.y + 5.0 * k, r.w - 4.0, r.h - 10.0 * k), 11.0 * k, bl(0.9), 1.6);
            },
            Some(Cible::Insere(i)) => {
                let x = l.get(i).map(|c| c.0.x).or(l.last().map(|c| c.0.right())).unwrap_or(xe + 4.0 * k);
                g.rr(R::new(x - 1.2, y + 9.0 * k, 2.4, h - 18.0 * k), 1.2, bl(0.95));
            }
            None => {}
        }
        let x = (souris.0 - self.x) as f32 / self.ech;
        if let Some(n) = p.cle.strip_prefix("g:") {
            dessine_groupe(g, cx, &cx.applis.membres(n), ics, R::new(x - 17.0 * k, y + h / 2.0 - 17.0 * k, 34.0 * k, 34.0 * k), 1.0);
        } else if let Some(a) = cx.applis.appli(&p.cle) {
            let t = 26.0 * k;
            icone(g, cx, ics, a, R::new(x - t / 2.0, y + h / 2.0 - t / 2.0 - 1.0, t, t), true, 1.0);
        }
    }
}
fn nombre(v: Option<f32>) -> String { v.map(|v| format!("{v:.0}")).unwrap_or("–".into()) }
unsafe fn surbrille(g: &Gfx, c: R, k: f32, a: f32) { g.rr(R::new(c.x + 1.0, c.y + 5.0 * k, c.w - 2.0, c.h - 10.0 * k), 10.0 * k, bl(a)); }
unsafe fn icone(g: &mut Gfx, cx: &Contexte, ics: &Jeu, a: &Appli, r: R, vive: bool, al: f32) {
    peint_icone(g, cx.cfg.icones_noir_et_blanc && !vive, ics.get(&a.cle).and_then(|i| i.as_ref()), &a.cle, &a.nom, r, al);
}
/// Les quatre premières applis d'un groupe, en petit dans une case.
unsafe fn dessine_groupe(g: &mut Gfx, cx: &Contexte, l: &[Appli], ics: &Jeu, r: R, al: f32) {
    g.rr(r, r.w * 0.28, bl(0.13));
    let (e, t) = (r.w * 0.075, r.w * 0.40);
    for (i, a) in l.iter().take(4).enumerate() {
        let c = R::new(r.x + e + (i % 2) as f32 * (t + e * 0.67), r.y + e + (i / 2) as f32 * (t + e * 0.67), t, t);
        let vive = cx.applis.vivante(a);
        icone(g, cx, ics, a, c, vive, if vive { al } else { al * 0.7 });
    }
}
