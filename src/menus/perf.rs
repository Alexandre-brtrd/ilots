//! Mesures de l'ordinateur, et ménage des applis en arrière-plan à la même place.
use super::*;
use crate::socle::formats::*;
use crate::releves::menage::{self, Ligne, Rendu};
use std::collections::VecDeque;
use std::sync::mpsc::Receiver;

/// Applis montrées dans le ménage.
const LIGNES: usize = 12;
const LARGEUR: f32 = 372.0;
/// Hauteur d'une mesure avec sa courbe, de la rangée disque et réseau, d'un programme, et du bouton du bas.
const MESURE: f32 = 58.0;
const RANGEE: f32 = 48.0;
const PROGRAMME: f32 = 24.0;
const BOUTON: f32 = 48.0;

#[derive(Default)]
pub struct Perf { pub menage: Option<Menage> }
/// Liste en cours. Le menu refermé, elle disparaît, et le résultat attendu avec elle.
pub struct Menage { pub lignes: Vec<Ligne>, pub etape: Etape, pub rx: Option<Receiver<Rendu>> }
#[derive(PartialEq)]
pub enum Etape { Lecture, Choix, Fermeture, Bilan(String) }

impl Perf {
    pub fn taille(&self, cx: &Contexte) -> (f32, f32) {
        if let Some(m) = &self.menage { return (LARGEUR, 114.0 + m.lignes.len().clamp(1, LIGNES) as f32 * 32.0); }
        let m = cx.releves.perf.lock().unwrap();
        let top = if m.top.is_empty() { 0.0 } else { 14.0 + m.top.len() as f32 * PROGRAMME };
        (LARGEUR, 28.0 + if m.gpu.is_some() { 3.0 } else { 2.0 } * MESURE + RANGEE + top + BOUTON + if cx.cfg.fond { 30.0 } else { 0.0 })
    }
    pub unsafe fn dessine(&self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        match &self.menage { Some(m) => m.dessine(toile, r), None => mesures(toile, cx, r) }
    }
}
unsafe fn mesures(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
    let m = cx.releves.perf.lock().unwrap().clone();
    let go = 1024.0f64.powi(3);
    let mut l: Vec<(&str, f32, String, &VecDeque<f32>)> = vec![
        ("Processeur", m.cpu, m.cpu_w.map(|w| format!("{w:.0} W")).unwrap_or_default(), &m.h_cpu),
        ("Mémoire", m.ram, format!("{} sur {} Go", virg(m.ram_util / go, 1), virg(m.ram_tot / go, 0)), &m.h_ram),
    ];
    if let Some(g) = m.gpu {
        let vram = m.vram.filter(|v| *v > 0.05 * go).map(|v| format!("{} Go", virg(v / go, 1)));
        let d: Vec<String> = [m.gpu_w.map(|w| format!("{w:.0} W")), m.gpu_deg.map(|t| format!("{t:.0} °C")), vram].into_iter().flatten().collect();
        l.push(("Carte graphique", g, d.join("  ·  "), &m.h_gpu));
    }
    toile.pose(r, Action::Gestionnaire);
    let mut y = r.y + 14.0;
    for (n, v, d, h) in l {
        toile.g.txt(n, R::new(r.x + 20.0, y, 170.0, 20.0), 13.0, 600, Al::G, bl(0.92));
        toile.g.txt(&d, R::new(r.x + 20.0, y + 20.0, 170.0, 18.0), 11.5, 500, Al::G, bl(0.55));
        toile.g.txt(&format!("{v:.0} %"), R::new(r.right() - 82.0, y + 2.0, 62.0, 36.0), 21.0, 600, Al::D, bl(0.97));
        courbe(toile.g, R::new(r.x + 178.0, y + 4.0, 100.0, 34.0), h);
        y += MESURE;
    }
    trait_plein(toile.g, r, y);
    let c = (r.w - 40.0) / 3.0;
    let inf = [("Disque", m.disque.map(|d| format!("{d:.0} %")).unwrap_or("–".into())), ("Réception", debit(m.recu)), ("Envoi", debit(m.envoye))];
    for (i, (n, v)) in inf.iter().enumerate() {
        let x = r.x + 20.0 + i as f32 * c;
        toile.g.txt(n, R::new(x, y + 8.0, c, 15.0), 11.0, 500, Al::G, bl(0.5));
        toile.g.txt(v, R::new(x, y + 23.0, c, 18.0), 12.5, 600, Al::G, bl(0.9));
    }
    y += RANGEE;
    if !m.top.is_empty() {
        trait_plein(toile.g, r, y);
        y += 7.0;
        for (n, c, b) in &m.top {
            toile.g.txt(n.trim_end_matches(".exe"), R::new(r.x + 20.0, y, 178.0, PROGRAMME), 12.0, 500, Al::G, bl(0.82));
            toile.g.txt(&format!("{} %", virg(*c as f64, 1)), R::new(r.x + 196.0, y, 66.0, PROGRAMME), 12.0, 500, Al::D, bl(0.65));
            toile.g.txt(&poids(*b), R::new(r.x + 262.0, y, 90.0, PROGRAMME), 12.0, 500, Al::D, bl(0.65));
            y += PROGRAMME;
        }
    }
    if cx.cfg.fond {
        let c = cx.releves.lien.cout;
        let y = r.bottom() - 86.0;
        let t = if c.pause > 0 { "en pause".into() } else { format!("{} % · GPU {:.0} % · {} Mo", virg(c.cpu as f64, 1), m.gpu_fond, c.ram / 1048576) };
        toile.g.txt("Fond animé", R::new(r.x + 20.0, y, 100.0, 26.0), 12.0, 600, Al::G, bl(0.9));
        toile.g.txt(&t, R::new(r.x + 120.0, y, r.w - 140.0, 26.0), 12.0, 500, Al::D, bl(0.65));
    }
    toile.bouton(R::new(r.x + 14.0, r.bottom() - 52.0, r.w - 28.0, 38.0), "Nettoyer l'arrière-plan", &LARGE, false, Action::Menage);
}
unsafe fn trait_plein(g: &Gfx, r: R, y: f32) { g.trait_((r.x + 20.0, y), (r.right() - 20.0, y), bl(0.09), 1.0); }
/// La dernière minute, la mesure la plus récente à droite.
unsafe fn courbe(g: &Gfx, c: R, h: &VecDeque<f32>) {
    if h.len() < 2 { return; }
    let q: Vec<_> = h.iter().enumerate().map(|(i, v)| (c.right() - (h.len() - 1 - i) as f32 * c.w / 59.0, c.bottom() - v / 100.0 * c.h)).collect();
    let mut f = q.clone();
    f.extend([(c.right(), c.bottom()), (q[0].0, c.bottom())]);
    g.poly(&f, true, bl(0.10), 0.0);
    g.poly(&q, false, bl(0.85), 1.4);
    g.rond(c.right(), q[q.len() - 1].1, 2.4, bl(1.0));
}

fn s(n: usize) -> &'static str { if n > 1 { "s" } else { "" } }
impl Menage {
    /// La lecture des programmes se fait à part ; `reveil` prévient quand elle est prête.
    pub fn neuf(choix: &std::collections::BTreeMap<String, bool>, reveil: impl Fn() + Send + 'static) -> Menage {
        Menage { lignes: vec![], etape: Etape::Lecture, rx: Some(menage::demande_liste(choix.clone(), reveil)) }
    }
    /// Prend le résultat s'il est arrivé.
    pub fn recolte(&mut self) {
        let Some(r) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) else { return };
        self.rx = None;
        match r {
            Rendu::Liste(mut l) => { l.truncate(LIGNES); self.lignes = l; self.etape = Etape::Choix; }
            Rendu::Bilan(l, n, mem, refus) => {
                let mut t = if n == 0 { "Rien n'a pu être fermé".to_string() } else { format!("{n} appli{0} fermée{0} · {1} libérés", s(n), poids(mem)) };
                if refus > 0 { t += &format!(" · {refus} refus"); }
                // ce qui vient d'être fermé quitte la liste ; ce que Windows relance reviendra à la prochaine ouverture
                self.lignes = l.into_iter().filter(|a| !a.coche).collect();
                self.etape = Etape::Bilan(t);
            }
        }
    }
    /// Rend l'appli et son nouvel état, à retenir dans les réglages.
    pub fn coche(&mut self, i: usize) -> Option<(String, bool)> {
        let l = self.lignes.get_mut(i)?;
        l.coche = !l.coche;
        let r = (l.cle.clone(), l.coche);
        self.etape = Etape::Choix;
        Some(r)
    }
    pub fn ferme(&mut self, reveil: impl Fn() + Send + 'static) {
        if self.etape != Etape::Choix || !self.lignes.iter().any(|a| a.coche) { return; }
        self.etape = Etape::Fermeture;
        self.rx = Some(menage::demande_fermeture(self.lignes.clone(), reveil));
    }
    unsafe fn dessine(&self, toile: &mut Toile<'_, Action>, r: R) {
        toile.pose(r, Action::Rien);
        toile.g.txt("Applis en arrière-plan", R::new(r.x + 20.0, r.y + 14.0, 240.0, 20.0), 13.0, 600, Al::G, bl(0.95));
        toile.g.txt("Coche ce qu'Îlots peut fermer. Il s'en souviendra.", R::new(r.x + 20.0, r.y + 33.0, r.w - 40.0, 16.0), 11.0, 500, Al::G, bl(0.55));
        let mut y = r.y + 56.0;
        if self.lignes.is_empty() && self.etape != Etape::Lecture { toile.g.txt("Plus rien à fermer", R::new(r.x, y, r.w, 32.0), 12.0, 500, Al::C, bl(0.6)); }
        for (i, a) in self.lignes.iter().enumerate() {
            let c = R::new(r.x + 10.0, y, r.w - 20.0, 32.0);
            if toile.vise(c) { toile.g.rr(c, 9.0, bl(0.09)); }
            case(toile.g, R::new(c.x + 11.0, c.cy() - 8.0, 16.0, 16.0), a.coche);
            toile.g.txt(&a.nom, R::new(c.x + 38.0, c.y, c.w - 130.0, c.h), 12.0, 500, Al::G, bl(if a.coche { 0.95 } else { 0.62 }));
            toile.g.txt(&poids(a.mem), R::new(c.right() - 88.0, c.y, 78.0, c.h), 12.0, 500, Al::D, bl(0.6));
            toile.pose(c, Action::Coche(i));
            y += 32.0;
        }
        let c = R::new(r.x + 14.0, r.bottom() - 50.0, r.w - 28.0, 38.0);
        let dit = match &self.etape { Etape::Lecture => "Lecture…", Etape::Fermeture => "Fermeture…", Etape::Bilan(t) => t, Etape::Choix => "" };
        if !dit.is_empty() { toile.g.txt(dit, c, 12.5, 600, Al::C, bl(0.95)); return; }
        let n = self.lignes.iter().filter(|a| a.coche).count();
        if n == 0 { peint_bouton(toile.g, c, "Rien de coché", &FORT, false, false); return; }
        let libere = self.lignes.iter().filter(|a| a.coche).map(|a| a.mem).sum();
        toile.bouton(c, &format!("Fermer {n} appli{} · {}", s(n), poids(libere)), &FORT, true, Action::Balaie);
    }
}
/// Case à cocher.
unsafe fn case(g: &Gfx, q: R, coche: bool) {
    g.rr(q, 5.0, bl(if coche { 0.95 } else { 0.30 }));
    if coche { g.poly(&[(q.x + 4.0, q.cy() + 0.3), (q.x + 7.0, q.cy() + 3.2), (q.x + 12.2, q.cy() - 3.2)], false, gris(0.05, 1.0), 1.8); }
    else { g.rr(q.inset(1.3), 3.8, gris(0.09, 1.0)); }
}
