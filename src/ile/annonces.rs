//! Ce que l'île annonce : changements repérés d'une seconde à l'autre, et le message bref qui les montre.
use super::*;
use crate::releves::{activites, perf::Reseau, presse, rapides};

/// Clé dans les réglages, et nom.
pub const ANNONCES: [(&str, &str); 8] = [
    ("son", "Volume"), ("copie", "Copies"), ("musique", "Musique"), ("notifs", "Notifs"),
    ("batterie", "Batterie"), ("reseau", "Réseau"), ("majuscules", "Majuscules"), ("claude", "Claude"),
];
#[derive(Clone, PartialEq, Debug)]
pub enum Signe {
    /// Volume, et muet.
    Son(f32, bool),
    /// Pourcentage, et sur secteur.
    Batterie(u8, bool),
    Copie, Reseau(Reseau), Majuscules(bool), Claude(f32), Musique, Notif,
    /// Minuteur terminé, ou message important.
    Fini,
    /// Fin d'une phase du Pomodoro.
    Pomo,
}
impl Signe {
    /// Nom dans les réglages ; vide si l'annonce ne se coupe pas.
    fn cle(&self) -> &'static str {
        match self {
            Signe::Son(..) => "son", Signe::Batterie(..) => "batterie", Signe::Copie => "copie", Signe::Reseau(_) => "reseau",
            Signe::Majuscules(_) => "majuscules", Signe::Claude(_) => "claude", Signe::Musique => "musique", Signe::Notif => "notifs",
            Signe::Fini | Signe::Pomo => "",
        }
    }
}
/// Image et sa clé de cache.
pub type Vignette = Option<(u64, Arc<Img>)>;
/// Message bref. `duree` en secondes.
#[derive(Clone)]
pub struct Eclair { pub signe: Signe, titre: String, detail: String, image: Vignette, duree: f32, debut: Instant }
/// Derniers états connus : seul un changement déclenche un message.
#[derive(Default)]
pub struct Vus {
    pub son: Option<(f32, bool)>, secteur: Option<bool>, pct: Option<u8>, reseau: Option<Reseau>, copie: Option<u64>, titre: Option<String>,
    claude: Option<f32>
}
#[derive(Default)]
pub struct Annonces {
    pub eclair: Option<Eclair>, pub vus: Vus,
    /// Le minuteur vient de finir : un clic l'arrête, et rien ne le recouvre.
    pub sonne: bool,
    /// Réseau d'avant : son nom est relu, l'annonce part à la seconde suivante.
    reseau_du: Option<Reseau>,
    /// Message important arrivé île cachée : il attend qu'elle revienne.
    attente: Option<(String, String)>,
}
impl Annonces {
    /// Retire le message quand son temps est passé.
    pub fn expire(&mut self) { if self.eclair.as_ref().is_some_and(|e| e.debut.elapsed().as_secs_f32() > e.duree) { self.eclair = None; self.sonne = false; } }
}
impl Vus {
    /// Île cachée : on retient sans rien dire, pour ne pas annoncer du vieux à son retour.
    /// Batterie faible et limite proche restent vraies au retour : elles ne sont pas notées ici.
    fn note(&mut self, cx: &Contexte) {
        self.son = cx.releves.son;
        self.secteur = cx.releves.batterie.map(|b| b.secteur);
        self.reseau = Some(cx.releves.perf.lock().unwrap().reseau);
        self.titre = Some(titre(cx));
        self.copie = Some(presse::courant());
        cx.releves.notifs.lock().unwrap().neuves.clear();
    }
}
fn titre(cx: &Contexte) -> String { cx.releves.media.lock().unwrap().as_ref().map(|m| m.titre.clone()).unwrap_or_default() }

impl Ile {
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn annonce(&mut self, g: &mut Gfx, cx: &Contexte, signe: Signe, titre: &str, detail: &str, image: Vignette, duree: f32) {
        // sessions silencieuses : les annonces qui déconcentrent attendent la pause
        let tait = cx.cfg.pomo_silence && matches!(signe, Signe::Notif | Signe::Musique | Signe::Copie) && self.pomo.as_ref().is_some_and(|p| p.travaille());
        if !self.visible || tait || cx.cfg.ile_silences.iter().any(|s| s == signe.cle()) { return; }
        // ouverte, l'île montre déjà tout ; et rien ne recouvre un minuteur qui sonne
        if (self.forme.vue == Vue::Ouvert || self.annonces.sonne) && signe != Signe::Fini { return; }
        let meme = self.forme.vue == Vue::Eclair && self.annonces.eclair.as_ref()
            .is_some_and(|e| std::mem::discriminant(&e.signe) == std::mem::discriminant(&signe));
        self.annonces.eclair = Some(Eclair { signe, titre: titre.into(), detail: detail.into(), image, duree, debut: Instant::now() });
        if !meme { self.forme.fondu = Instant::now(); }
        self.montre(g, cx);
    }
    /// Prévient de ce qu'Îlots a dû abandonner, plutôt que de le dire seulement au journal. Cachée, elle le dira en revenant.
    pub unsafe fn previent(&mut self, g: &mut Gfx, cx: &Contexte, titre: &str, detail: &str) {
        if self.visible { self.annonce(g, cx, Signe::Fini, titre, detail, None, 6.0); }
        else if cx.cfg.ile { self.annonces.attente = Some((titre.into(), detail.into())); }
    }
    pub unsafe fn annonce_son(&mut self, g: &mut Gfx, cx: &Contexte) {
        self.annonces.vus.son = cx.releves.son;
        if let Some((v, m)) = cx.releves.son { self.annonce(g, cx, Signe::Son(v, m), "", "", None, 1.5); }
    }
    /// Une fois par seconde, même en jeu : le minuteur doit sonner.
    pub unsafe fn seconde(&mut self, g: &mut Gfx, cx: &Contexte, n: u32, menu_ouvert: bool) {
        if let Some(f) = avance_pomo(&mut self.pomo, &mut self.bilan, cx.cfg) {
            joue_son(f.son, false);
            self.annonce(g, cx, Signe::Pomo, &f.titre, &f.detail, None, if f.marche { 8.0 } else { 20.0 });
        }
        if self.minuteur.as_ref().is_some_and(|m| m.fini()) {
            self.minuteur = None;
            garde_minuteur(&None);
            joue_son("Alarm01.wav", true);
            self.annonces.sonne = self.visible;
            self.annonce(g, cx, Signe::Fini, "Minuteur terminé", "Clique pour arrêter", None, 30.0);
        }
        if !self.visible { self.annonces.vus.note(cx); self.annonces.reseau_du = None; return; }
        if self.annonces.eclair.is_none() { if let Some((t, d)) = self.annonces.attente.take() { self.previent(g, cx, &t, &d); } }
        if n % 3 == 0 && activites::usage_change() {
            self.micro_actif = !activites::en_usage("microphone").is_empty();
            self.camera_active = !activites::en_usage("webcam").is_empty();
        }
        // les premiers relevés ne sont pas des changements
        let neuf = cx.releves.depart.elapsed().as_secs() < 6;
        self.regarde_son(g, cx, neuf || menu_ouvert);
        self.regarde_batterie(g, cx);
        self.regarde_reseau(g, cx, neuf);
        self.regarde_claude(g, cx);
        self.montre_si_utile(g, cx);
    }
    /// Volume changé ailleurs (casque, appli, molette).
    unsafe fn regarde_son(&mut self, g: &mut Gfx, cx: &Contexte, muette: bool) {
        let bouge = matches!((self.annonces.vus.son, cx.releves.son), (Some(a), Some(b)) if (a.0 - b.0).abs() > 0.004 || a.1 != b.1);
        if bouge && !muette { self.annonce_son(g, cx); }
        self.annonces.vus.son = cx.releves.son;
    }
    unsafe fn regarde_batterie(&mut self, g: &mut Gfx, cx: &Contexte) {
        let Some(b) = cx.releves.batterie else { return };
        let (s, p) = (self.annonces.vus.secteur.replace(b.secteur), self.annonces.vus.pct.replace(b.pct));
        if s.is_some_and(|s| s != b.secteur) {
            let d = match (b.secteur, b.temps) {
                (true, Some(t)) => format!("Pleine dans {}", duree(t)),
                (false, Some(t)) => format!("Il reste {}", duree(t)),
                _ => format!("{} %", b.pct)
            };
            self.annonce(g, cx, Signe::Batterie(b.pct, b.secteur), if b.secteur { "En charge" } else { "Sur batterie" }, &d, None, 3.0);
        } else if let Some(p) = p.filter(|_| !b.secteur) {
            if [20, 10, 5].iter().any(|s| p > *s && b.pct <= *s) {
                self.annonce(g, cx, Signe::Batterie(b.pct, false), "Batterie faible", &format!("{} % restants", b.pct), None, 5.0);
            }
        }
    }
    unsafe fn regarde_reseau(&mut self, g: &mut Gfx, cx: &Contexte, neuf: bool) {
        let r = cx.releves.perf.lock().unwrap().reseau;
        let avant = self.annonces.vus.reseau.replace(r);
        if neuf { return; }
        if avant.is_some_and(|a| a != r) { let _ = cx.releves.ordres_rapides.send(rapides::Ordre::Lit); self.annonces.reseau_du = avant; return; }
        if self.annonces.reseau_du.take().is_none_or(|a| a == r) { return; }
        let nom = cx.releves.rapides.lock().unwrap().reseau.clone();
        let (t, d) = match r {
            Reseau::Aucun => ("Hors ligne", String::new()),
            Reseau::Cable => ("Connecté", "Câble réseau".into()),
            _ => ("Connecté", if nom.is_empty() { "Wi-Fi".into() } else { nom }),
        };
        self.annonce(g, cx, Signe::Reseau(r), t, &d, None, 2.6);
    }
    unsafe fn regarde_claude(&mut self, g: &mut Gfx, cx: &Contexte) {
        let Some(p) = cx.releves.ia.lock().unwrap().iter().find(|u| u.nom == "Claude").and_then(|u| u.pire()) else { return };
        let Some(a) = self.annonces.vus.claude.replace(p) else { return };
        if [80.0, 95.0].iter().any(|s| a < *s && p >= *s) {
            self.annonce(g, cx, Signe::Claude(p), "Limite Claude proche", &format!("{p:.0} % utilisés"), None, 5.0);
        }
    }
    /// Dès qu'un relevé change : nouveau morceau, nouvelle copie, nouvelle notification.
    pub unsafe fn nouvelles(&mut self, g: &mut Gfx, cx: &Contexte) {
        if !self.visible { return; }
        let m = cx.releves.media.lock().unwrap().clone();
        let t = titre(cx);
        let avant = self.annonces.vus.titre.replace(t.clone());
        if let Some(m) = m.filter(|m| m.joue && avant.is_some_and(|a| a != t)) {
            self.annonce(g, cx, Signe::Musique, &m.titre, &m.artiste, m.pochette.clone(), 2.8);
        }
        let c = presse::courant();
        let avant = self.annonces.vus.copie.replace(c);
        if let Some(i) = avant.filter(|a| *a != c).and_then(|_| presse::tete().1) {
            let im = i.mini.map(|m| (graine(&format!("ilec{}", i.id)), m));
            self.annonce(g, cx, Signe::Copie, "Copié", &i.titre, im, 1.5);
        }
        let n = cx.releves.notifs.lock().unwrap().neuves.drain(..).max_by_key(|n| (n.quand, n.id));
        if let Some(n) = n { self.annonce(g, cx, Signe::Notif, &n.titre, if n.texte.is_empty() { &n.appli } else { &n.texte }, n.logo.clone(), 5.0); }
        self.montre_si_utile(g, cx);
    }

    /// Le message : un signe ou une image, un titre et un détail. Le volume et les majuscules ont leur propre forme.
    pub unsafe fn eclair(&mut self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let Some(e) = self.annonces.eclair.clone() else { return };
        let y = r.cy();
        match e.signe {
            Signe::Son(v, m) => {
                haut_parleur(toile.g, r.x + 27.0, y, 18.0, bl(0.95), Some((v, m)));
                avancement(toile.g, R::new(r.x + 50.0, y - 3.0, r.w - 104.0, 6.0), v, 0.18, if m { 0.35 } else { 1.0 });
                let t = if m { "Muet".to_string() } else { format!("{:.0}", v * 100.0) };
                toile.g.txt(&t, R::new(r.right() - 50.0, r.y, 38.0, r.h), 12.5, 600, Al::D, bl(0.9));
                return;
            }
            Signe::Majuscules(on) => {
                let (x, c) = (r.x + 28.0, bl(if on { 1.0 } else { 0.55 }));
                toile.g.poly(
                    &[
                        (x, y - 8.0), (x + 8.0, y + 0.5), (x + 4.0, y + 0.5), (x + 4.0, y + 4.5), (x - 4.0, y + 4.5), (x - 4.0, y + 0.5),
                        (x - 8.0, y + 0.5), (x, y - 8.0)
                    ],
                    on, c, 1.6
                );
                if on { toile.g.rr(R::new(x - 4.0, y + 6.5, 8.0, 2.0), 1.0, c); }
                toile.g.txt(&e.titre, R::new(r.x + 50.0, r.y, r.w - 64.0, r.h), 13.5, 600, Al::G, bl(0.96));
                return;
            }
            _ => {}
        }
        let q = R::new(r.x + 10.0, r.y + 9.0, 36.0, 36.0);
        match &e.image { Some((k, i)) => image_dans(toile.g, *k, i, q, 1.0), None => self.signe(toile.g, cx, &e.signe, q) }
        let d = if e.detail.is_empty() { 0.0 } else { 8.5 };
        let musique = e.signe == Signe::Musique;
        let l = r.w - 58.0 - if musique { 46.0 } else { 18.0 };
        toile.g.txt(&e.titre, R::new(r.x + 58.0, y - d - 11.0, l, 22.0), 13.5, 600, Al::G, bl(0.98));
        if d > 0.0 { toile.g.txt(&e.detail, R::new(r.x + 58.0, y - 1.0, l, 19.0), 11.5, 500, Al::G, bl(0.6)); }
        if musique { ondes(toile.g, cx.releves.depart, r.right() - 40.0, y, true); }
    }
    unsafe fn signe(&self, g: &mut Gfx, cx: &Contexte, s: &Signe, q: R) {
        let (x, y, c) = (q.cx(), q.cy(), bl(0.96));
        g.rond(x, y, 18.0, bl(0.13));
        match s {
            Signe::Batterie(p, ch) => batterie(g, x, y + if *ch { 1.5 } else { 0.0 }, 21.0, c, *p, *ch),
            Signe::Copie => presse_papiers(g, x, y, 17.0, c),
            Signe::Reseau(n) => reseau(g, x, y, 18.0, c, *n, None),
            Signe::Claude(p) => anneau(g, x, y, 10.0, 3.4, Some(*p)),
            Signe::Fini => {
                // un réveil
                g.cercle(x, y + 1.0, 8.5, c, 1.8);
                for (a, b) in [
                    ((x, y + 1.0), (x, y - 4.0)), ((x, y + 1.0), (x + 3.5, y + 3.0)), ((x - 3.0, y - 10.5), (x + 3.0, y - 10.5))
                ] { g.trait_(a, b, c, 1.8); }
            }
            Signe::Pomo if self.pomo.as_ref().is_some_and(|p| p.phase != Phase::Travail) => dessine_geste(g, 2, x, y, 19.0, c),
            Signe::Pomo => { anneau(g, x, y, 9.0, 2.8, Some(75.0)); g.rond(x, y, 3.0, c); }
            Signe::Notif => cloche(g, x, y, 18.0, c),
            _ => pochette(g, cx.releves.media.lock().unwrap().as_ref(), q, 9.0, true),
        }
    }
}
