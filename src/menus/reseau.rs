//! Réseau, Bluetooth, réglages rapides, luminosité et volume.
use super::*;
use crate::socle::formats::*;
use crate::releves::{perf::Reseau as Liaison, rapides::{self, TUILES}, sansfil::{self, Appareil}};
use crate::dessin::pictos::*;

/// Une clé WPA fait au moins 8 caractères.
const CLE_MINI: usize = 8;

/// `volet` : 0 accueil, 1 Wi-Fi, 2 Bluetooth. `mdp` : réseau choisi, et clé en cours de frappe.
#[derive(Default)]
pub struct Reseau { pub volet: u8, pub mdp: Option<(sansfil::Reseau, Saisie)>, pub mdp_vu: bool, pub defile: usize }
impl Reseau {
    pub fn taille(&self, cx: &Contexte) -> (f32, f32) {
        let n = cx.releves.sansfil.lock().unwrap().appareils.len().min(3);
        let lum = cx.releves.rapides.lock().unwrap().luminosite.is_some();
        (384.0, 300.0 + if lum { 38.0 } else { 0.0 } + if n > 0 { 32.0 + n as f32 * 44.0 } else { 0.0 })
    }
    pub fn va(&mut self, volet: u8) { *self = Reseau { volet, ..Default::default() }; }
    pub fn demande(&mut self, n: sansfil::Reseau) { self.mdp = Some((n, Saisie::neuve(63))); self.mdp_vu = false; }
    /// La clé tapée, si elle peut être bonne.
    pub fn valide(&mut self) -> Option<(sansfil::Reseau, String)> {
        self.mdp.take_if(|m| m.1.texte.chars().count() >= CLE_MINI).map(|(n, m)| (n, m.texte))
    }
    pub fn tape(&mut self, c: char) -> Frappe {
        let Some((_, m)) = &mut self.mdp else { return Frappe::Rien };
        if c == '\u{1b}' { self.mdp = None; } else if !m.tape(c) { return Frappe::Rien; }
        Frappe::Redessine
    }
    pub unsafe fn dessine(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        if self.volet > 0 { self.volet(toile, cx, r); } else { accueil(toile, cx, r); }
    }
    /// Listes des réseaux ou des appareils, à la place de l'accueil du menu.
    unsafe fn volet(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        let wifi = self.volet == 1;
        let ret = R::new(r.x + 10.0, r.y + 9.0, 150.0, 30.0);
        if toile.vise(ret) { toile.g.rr(R::new(ret.x, ret.y, 34.0, ret.h), 10.0, bl(0.12)); }
        pointe(toile.g, ret.x + 16.5, ret.cy(), -2.5, 5.0, bl(0.9), 1.7);
        toile.g.txt(if wifi { "Wi-Fi" } else { "Bluetooth" }, R::new(ret.x + 38.0, ret.y, 110.0, ret.h), 14.0, 600, Al::G, bl(0.96));
        toile.pose(ret, Action::Volet(0));
        let etat = { let e = cx.releves.rapides.lock().unwrap(); if wifi { e.wifi } else { e.bluetooth } };
        if let Some(on) = etat {
            let c = R::new(r.right() - 58.0, r.y + 14.0, 40.0, 21.0);
            interrupteur(toile.g, c, on, &INTER_VOLET);
            toile.pose(c, Action::Tuile(if wifi { 0 } else { 1 }));
        }
        let (dit, cherche) = { let e = cx.releves.sansfil.lock().unwrap(); (e.dit().map(str::to_string), e.cherche) };
        let pied = r.bottom() - 42.0;
        let a = R::new(r.x + 16.0, pied + 2.0, 158.0, 28.0);
        let (t, act) = if wifi { ("Actualiser", Action::Volet(1)) } else if cherche { ("Recherche en cours…", Action::Rien) } else {
            ("Ajouter un appareil", Action::Decouvre)
        };
        let vise = toile.vise(a) && !cherche;
        toile.bouton(a, t, &PASTILLE, vise, act);
        pastille(
            toile, R::new(r.right() - 134.0, pied + 2.0, 118.0, 28.0), "Plus d'options",
            Action::Ouvre(if wifi { "ms-settings:network-wifi" } else { "ms-settings:bluetooth" }.into())
        );
        let mut y = r.y + 46.0;
        if let Some(t) = &dit { toile.g.txt(t, R::new(r.x + 20.0, y, r.w - 40.0, 22.0), 11.5, 500, Al::G, bl(0.75)); y += 24.0; }
        if etat == Some(false) {
            toile.g.txt(if wifi { "Le Wi-Fi est coupé" } else { "Le Bluetooth est coupé" }, R::new(r.x, y + 30.0, r.w, 30.0), 12.5, 500, Al::C, bl(0.55));
        } else if let Some((n, m)) = &self.mdp { mot_de_passe(toile, r, y, &n.ssid, &m.texte, self.mdp_vu); }
        else { self.liste(toile, cx, r, y, pied - 4.0); }
    }
    /// Réseaux, ou appareils connus puis appareils à portée.
    unsafe fn liste(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, haut: f32, bas: f32) {
        let wifi = self.volet == 1;
        let (connus, proches, reseaux, refus, absent) = {
            let e = cx.releves.sansfil.lock().unwrap();
            (e.appareils.clone(), e.proches.clone(), e.reseaux.clone(), e.wifi_refuse, e.wifi_absent)
        };
        let place = (((bas - haut) / 44.0) as usize).max(1);
        let total = if wifi { reseaux.len() } else { connus.len() + proches.len() };
        self.defile = self.defile.min(total.saturating_sub(place));
        if total == 0 {
            let t = match (wifi, refus, absent) {
                (true, true, _) => "Windows demande d'activer la localisation pour lister les réseaux",
                (true, _, true) => "Pas de carte Wi-Fi sur ce PC",
                (true, ..) => "Recherche des réseaux…",
                _ => "Aucun appareil enregistré",
            };
            toile.g.txt(t, R::new(r.x + 20.0, haut + 30.0, r.w - 40.0, 30.0), 12.0, 500, Al::C, bl(0.6));
            if wifi && refus {
                pastille(toile, R::new(r.cx() - 60.0, haut + 70.0, 120.0, 30.0), "Autoriser", Action::Ouvre("ms-settings:privacy-location".into()));
            }
            return;
        }
        for (k, i) in (self.defile..total.min(self.defile + place)).enumerate() {
            let c = R::new(r.x + 12.0, haut + k as f32 * 44.0, r.w - 24.0, 42.0);
            if wifi { ligne_reseau(toile, cx, c, &reseaux[i]); }
            else if let Some(a) = connus.get(i) { ligne_appareil(toile, cx, c, a); }
            else { let (id, nom) = &proches[i - connus.len()]; ligne_proche(toile, cx, c, id, nom); }
        }
        ascenseur(toile.g, R::new(r.right() - 7.0, haut, 3.0, place as f32 * 44.0), self.defile as f32, place as f32, total as f32, 18.0, 0.3);
    }
}
/// Petit bouton blanc au survol.
unsafe fn pastille(toile: &mut Toile<'_, Action>, c: R, t: &str, a: Action) { let v = toile.vise(c); toile.bouton(c, t, &PASTILLE, v, a); }

/// Rond, deux lignes de texte et bouton, communs aux réseaux et aux appareils. Rend le centre du rond et la couleur de ce qu'on y dessine.
unsafe fn ligne(toile: &mut Toile<'_, Action>, c: R, relie: bool, nom: &str, sous: &str, bouton: Option<&str>, a: Action) -> (f32, f32, Couleur) {
    let s = toile.vise(c);
    if s { toile.g.rr(c, 12.0, bl(0.10)); }
    toile.g.rond(c.x + 23.0, c.cy(), 15.0, bl(if relie { 0.92 } else { 0.12 }));
    toile.g.txt(nom, R::new(c.x + 48.0, c.y + 4.0, c.w - 150.0, 19.0), 12.5, 600, Al::G, bl(0.96));
    toile.g.txt(sous, R::new(c.x + 48.0, c.y + 22.0, c.w - 150.0, 16.0), 10.5, 500, Al::G, bl(0.55));
    if let Some(t) = bouton { peint_bouton(toile.g, R::new(c.right() - 96.0, c.cy() - 13.0, 88.0, 26.0), t, &PASTILLE, s, s); }
    toile.pose(c, if bouton.is_some() { a } else { Action::Rien });
    (c.x + 23.0, c.cy(), if relie { gris(0.05, 1.0) } else { bl(0.9) })
}
unsafe fn en_cours(cx: &Contexte, id: &str) -> bool { cx.releves.sansfil.lock().unwrap().actif(id) }
unsafe fn ligne_reseau(toile: &mut Toile<'_, Action>, cx: &Contexte, c: R, n: &sansfil::Reseau) {
    let cours = en_cours(cx, &n.ssid);
    let sous = if cours { "Connexion…" } else if n.connecte { "Connecté" } else if !n.profil.is_empty() { "Enregistré" }
        else if n.entreprise() { "Identifiants demandés" } else if n.protege { "Protégé" } else { "Ouvert, sans protection" };
    let (x, y, co) = ligne(
        toile, c, n.connecte, &n.ssid, sous, (!cours).then_some(if n.connecte { "Déconnecter" } else { "Connecter" }), Action::Wifi(n.ssid.clone())
    );
    ondes_wifi(toile.g, x, y + 6.0, 16.0, co, n.signal);
}
unsafe fn ligne_proche(toile: &mut Toile<'_, Action>, cx: &Contexte, c: R, id: &str, nom: &str) {
    let cours = en_cours(cx, id);
    let (x, y, co) = ligne(
        toile, c, false, nom, if cours { "Connexion…" } else { "À portée, pas encore ajouté" }, (!cours).then_some("Ajouter"),
        Action::Associe(id.into())
    );
    appareil(toile.g, sansfil::Genre::Autre, x, y, 17.0, co);
}
/// Cliquer un appareil le connecte ou le déconnecte.
unsafe fn ligne_appareil(toile: &mut Toile<'_, Action>, cx: &Contexte, c: R, a: &Appareil) {
    let cours = en_cours(cx, &a.id);
    let sous = match (cours, a.connecte) {
        (true, true) => "Déconnexion…".into(),
        (true, false) => "Connexion…".into(),
        (_, true) => a.pile.map(|v| format!("Connecté · {v} %")).unwrap_or("Connecté".into()),
        _ if a.audio => "Déconnecté".into(),
        _ => "Allume-le pour le connecter".to_string(),
    };
    let bouton = (a.agit() && !cours).then_some(if a.connecte { "Déconnecter" } else { "Connecter" });
    let (x, y, co) = ligne(toile, c, a.connecte, &a.nom, &sous, bouton, Action::Appareil(a.id.clone()));
    appareil(toile.g, a.genre, x, y, 17.0, co);
}
unsafe fn mot_de_passe(toile: &mut Toile<'_, Action>, r: R, y: f32, ssid: &str, m: &str, vu: bool) {
    toile.g.txt(&format!("Mot de passe de « {ssid} »"), R::new(r.x + 20.0, y + 8.0, r.w - 40.0, 22.0), 13.0, 600, Al::G, bl(0.95));
    let c = R::new(r.x + 20.0, y + 38.0, r.w - 40.0, 38.0);
    toile.g.rr(c, 12.0, bl(0.12));
    toile.g.bord(c.inset(0.5), 11.5, bl(0.35), 1.0);
    let place = c.w - 66.0;
    let zone = R::new(c.x + 14.0, c.y, c.w - 58.0, c.h);
    let mut l = 0.0;
    if m.is_empty() { toile.g.txt("8 caractères au moins", zone, 12.5, 500, Al::G, bl(0.4)); }
    else {
        let (t, gras) = if vu { (13.5, 500) } else { (15.0, 600) };
        let mut pts: String = if vu { m.into() } else { "•".repeat(m.chars().count()) };
        // trop long : on garde la fin, là où l'on tape
        l = toile.g.largeur(&pts, t, gras);
        while l > place { pts.remove(0); l = toile.g.largeur(&pts, t, gras); }
        toile.g.txt(&pts, zone, t, gras, Al::G, bl(0.97));
    }
    toile.g.rr(R::new(c.x + 13.0 + l, c.y + 11.0, 1.5, 16.0), 0.7, bl(0.9));
    let o = R::new(c.right() - 38.0, c.y + 3.0, 34.0, c.h - 6.0);
    let so = toile.vise(o);
    if so { toile.g.rr(o, 9.0, bl(0.14)); }
    oeil(toile.g, o.cx(), o.cy(), 17.0, bl(if so || vu { 0.95 } else { 0.6 }), vu);
    toile.pose(o, Action::Oeil);
    let v = R::new(c.right() - 120.0, c.bottom() + 12.0, 120.0, 30.0);
    toile.bouton(v, "Se connecter", &PASTILLE, m.chars().count() >= CLE_MINI, Action::Valide);
    pastille(toile, R::new(v.x - 98.0, v.y, 90.0, 30.0), "Annuler", Action::Volet(1));
}
/// Tuiles Wi-Fi et Bluetooth, appareils, raccourcis vers Windows, luminosité et volume.
unsafe fn accueil(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
    let m = cx.releves.perf.lock().unwrap().clone();
    let e = cx.releves.rapides.lock().unwrap().clone();
    let nom = match m.reseau {
        Liaison::Aucun => "Hors ligne".into(),
        _ if !e.reseau.is_empty() => e.reseau.clone(),
        Liaison::Wifi => "Wi-Fi".to_string(),
        Liaison::Cable => "Câble réseau".into(),
    };
    toile.g.txt(&nom, R::new(r.x + 20.0, r.y + 12.0, 170.0, 24.0), 14.0, 600, Al::G, bl(0.96));
    toile.g.txt(&format!("↓ {}   ↑ {}", debit(m.recu), debit(m.envoye)), R::new(r.x + 180.0, r.y + 12.0, r.w - 200.0, 24.0), 11.5, 500, Al::D, bl(0.55));
    toile.pose(R::new(r.x, r.y, r.w, 44.0), Action::Clic(Zone::Reseau));
    let (appareils, dit) = { let s = cx.releves.sansfil.lock().unwrap(); (s.appareils.clone(), s.dit().map(str::to_string)) };
    let relies: Vec<&str> = appareils.iter().filter(|a| a.connecte).map(|a| a.nom.as_str()).collect();
    let wifi = match (e.wifi, m.reseau, m.signal) {
        (Some(false), ..) => "Désactivé".into(),
        (_, Liaison::Wifi, Some(0 | 1)) => "Signal faible".into(),
        (_, Liaison::Wifi, Some(2)) => "Signal moyen".into(),
        (_, Liaison::Wifi, Some(_)) => "Signal excellent".into(),
        (_, Liaison::Wifi, None) => nom,
        _ => "Voir les réseaux".to_string(),
    };
    let bt = match (e.bluetooth, &relies[..]) {
        (Some(false), _) => "Désactivé".into(),
        (_, []) => "Voir les appareils".into(),
        (_, [un]) => un.to_string(),
        (_, l) => format!("{} appareils reliés", l.len()),
    };
    let w = (r.w - 32.0 - 8.0) / 2.0;
    for (i, (etat, sous, coupe)) in [(e.wifi, wifi, 17), (e.bluetooth, bt, 16)].into_iter().enumerate() {
        // l'icône allume ou éteint, le reste de la tuile ouvre la liste
        let c = R::new(r.x + 16.0 + i as f32 * (w + 8.0), r.y + 46.0, w, 58.0);
        let rond = R::new(c.x, c.y, 52.0, c.h);
        let (s, sr, on) = (toile.vise(c), toile.vise(rond), etat == Some(true));
        toile.g.rr(c, 15.0, bl(if s && !sr { 0.16 } else { 0.08 }));
        toile.g.rond(c.x + 29.0, c.cy(), 18.0, bl(match (on, sr) { (true, true) => 1.0, (true, _) => 0.92, (_, true) => 0.28, _ => 0.14 }));
        pictogramme(toile.g, if etat == Some(false) { coupe } else { i }, R::new(c.x + 19.0, c.cy() - 10.0, 20.0, 20.0), on, 1.0);
        toile.g.txt(TUILES[i].0, R::new(c.x + 55.0, c.y + 10.0, c.w - 78.0, 20.0), 12.5, 600, Al::G, bl(0.96));
        toile.g.txt(&sous, R::new(c.x + 55.0, c.y + 29.0, c.w - 78.0, 17.0), 10.5, 500, Al::G, bl(0.55));
        chevron(toile.g, c.right() - 15.0, c.cy(), bl(if s { 0.9 } else { 0.4 }));
        toile.pose(c, Action::Volet(i as u8 + 1));
        toile.pose(rond, Action::Tuile(i));
    }
    let mut y = r.y + 112.0;
    if !appareils.is_empty() {
        toile.g.txt("Appareils Bluetooth", R::new(r.x + 20.0, y, 200.0, 24.0), 11.0, 600, Al::G, bl(0.5));
        if let Some(t) = dit { toile.g.txt(&t, R::new(r.x + 140.0, y, r.w - 160.0, 24.0), 10.5, 500, Al::D, bl(0.7)); }
        y += 26.0;
        for a in appareils.iter().take(3) { ligne_appareil(toile, cx, R::new(r.x + 12.0, y, r.w - 24.0, 42.0), a); y += 44.0; }
        y += 6.0;
    }
    let (w, h) = ((r.w - 32.0 - 4.0 * 6.0) / 5.0, 58.0);
    for (k, i) in (2..TUILES.len()).enumerate() {
        let c = R::new(r.x + 16.0 + (k % 5) as f32 * (w + 6.0), y + (k / 5) as f32 * (h + 6.0), w, h);
        tuile(toile, c, i, i == rapides::SOMBRE && e.sombre);
    }
    y += 2.0 * (h + 6.0) + 6.0;
    let volume = cx.releves.son.unwrap_or((0.0, true)).0;
    for (ic, v, a) in [(12, e.luminosite.map(|l| l as f32 / 100.0), Action::Luminosite), (13, Some(volume), Action::Volume)] {
        let Some(v) = v else { continue };
        let c = R::new(r.x + 50.0, y + 6.0, r.w - 104.0, 22.0);
        pictogramme(toile.g, ic, R::new(r.x + 20.0, y + 8.0, 18.0, 18.0), false, 0.85);
        glissiere(toile.g, c, v, toile.vise(c) || toile.tire(&a), true);
        toile.g.txt(&format!("{:.0}", v * 100.0), R::new(r.right() - 50.0, y + 6.0, 30.0, 22.0), 12.0, 600, Al::D, bl(0.8));
        toile.pose(c, a);
        y += 38.0;
    }
}
unsafe fn tuile(toile: &mut Toile<'_, Action>, c: R, i: usize, active: bool) {
    let s = toile.vise(c);
    toile.g.rr(c, 13.0, bl(match (active, s) { (true, true) => 1.0, (true, _) => 0.92, (_, true) => 0.16, _ => 0.08 }));
    pictogramme(toile.g, TUILES[i].1, R::new(c.cx() - 10.0, c.y + 9.0, 20.0, 20.0), active, if active { 1.0 } else { 0.92 });
    let court = match i { 2 => "Sombre", 3 => "Avion", 4 => "Partage", 6 => "Nuit", 8 => "Notifs", 11 => "Accès", _ => TUILES[i].0 };
    toile.g.txt(court, R::new(c.x, c.y + 34.0, c.w, 18.0), 10.5, 600, Al::C, gris(if active { 0.05 } else { 1.0 }, 0.9));
    toile.pose(c, Action::Tuile(i));
}
