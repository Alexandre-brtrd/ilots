//! Ce qu'Îlots mesure ou écoute : un fil ou un lecteur par source, et l'affichage lit le dernier résultat.
pub mod activites;
pub mod ia;
pub mod lien_fond;
pub mod liens;
pub mod media;
pub mod menage;
pub mod meteo;
pub mod notifs;
pub mod pc;
pub mod perf;
pub mod presse;
pub mod rapides;
pub mod recherche;
pub mod sansfil;
use crate::socle::config::{Config, Epingle};
use crate::applis::{Applis, Icones};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Ce qui arrête les relevés, et ce que l'affichage leur demande. Écrit par le fil d'affichage seulement.
pub struct Veille {
    /// Une appli en plein écran masque la barre partout.
    pub jeu: AtomicBool,
    /// Session verrouillée ou écran éteint.
    pub absent: AtomicBool,
    /// L'île est visible : les notifications servent.
    pub ile: AtomicBool,
    /// L'historique du presse-papiers est voulu.
    pub presse: AtomicBool,
    /// Un aperçu est ouvert : les activités en direct servent.
    pub apercu: AtomicBool,
    /// Le menu des mesures est ouvert : il lui faut le détail.
    pub details: AtomicBool,
}
pub static VEILLE: Veille = Veille {
    jeu: AtomicBool::new(false), absent: AtomicBool::new(false), ile: AtomicBool::new(false),
    presse: AtomicBool::new(false), apercu: AtomicBool::new(false), details: AtomicBool::new(false),
};
impl Veille {
    pub fn mesures(&self) -> bool { !self.jeu.load(Relaxed) && !self.absent.load(Relaxed) }
    pub fn musique(&self) -> bool { !self.absent.load(Relaxed) }
    pub fn notifs(&self) -> bool { self.ile.load(Relaxed) && !self.absent.load(Relaxed) }
}

/// Le dernier résultat de chaque relevé, et de quoi leur donner des ordres.
pub struct Releves {
    /// Lancement d'Îlots : horloge des ondes, et des premières secondes où l'île se tait.
    pub depart: Instant,
    pub perf: perf::Partage, pub ia: ia::Partage,
    pub media: media::Partage, pub ordres: Sender<media::Ordre>,
    pub rapides: rapides::Partage, pub ordres_rapides: Sender<rapides::Ordre>,
    // absents pendant les essais
    pub sansfil: sansfil::Partage, pub ordres_sansfil: Option<sansfil::Ordres>,
    pub meteo: meteo::Partage, pub ordres_meteo: Option<Sender<meteo::Demande>>,
    pub notifs: notifs::Partage, pub ordres_notifs: Option<Sender<notifs::Ordre>>,
    /// Applis du menu Démarrer, éléments récents et noms de fichiers.
    pub catalogue: Arc<Mutex<Vec<Epingle>>>, pub recents: Arc<Mutex<recherche::Recents>>, pub index: recherche::Partage,
    pub audio: pc::Audio, pub son: Option<(f32, bool)>, tic_son: u32,
    pub batterie: Option<pc::Batterie>,
    /// Les programmes des épingles sont-ils toujours là ? Absent pendant les essais.
    pub liens: Option<liens::Liens>,
    /// Le sous-processus des fonds animés.
    pub lien: lien_fond::Lien,
}
impl Releves {
    /// Lance tous les fils. `reveil` prévient l'affichage qu'un résultat a changé.
    pub fn demarre(cfg: &Config, reveil: impl Fn() + Send + Copy + 'static) -> Releves {
        let perf = perf::demarre(reveil);
        ia::cadence(cfg.releve_claude_min);
        let ia = ia::demarre(reveil);
        let (media, ordres) = media::demarre(reveil);
        let (rapides, ordres_rapides) = rapides::demarre(reveil);
        VEILLE.presse.store(cfg.presse_papiers, Relaxed);
        presse::demarre(reveil);
        activites::demarre(reveil);
        let (meteo, tm) = meteo::demarre(cfg.ville.clone(), reveil);
        let (sansfil, ts) = sansfil::demarre(reveil);
        let (notifs, tn) = notifs::demarre(reveil);
        Releves {
            perf, ia, media, ordres, rapides, ordres_rapides, sansfil, ordres_sansfil: Some(ts), meteo, ordres_meteo: Some(tm), notifs,
            ordres_notifs: Some(tn), liens: Some(liens::demarre(reveil)), ..Releves::muets()
        }
    }
    /// Sans aucun fil : pour les essais, qui posent leurs propres données.
    pub fn muets() -> Releves {
        Releves {
            depart: Instant::now(), perf: Default::default(), ia: Default::default(), media: Default::default(), ordres: std::sync::mpsc::channel().0,
            rapides: Default::default(), ordres_rapides: std::sync::mpsc::channel().0, sansfil: Default::default(), ordres_sansfil: None,
            meteo: Default::default(), ordres_meteo: None, notifs: Default::default(), ordres_notifs: None,
            catalogue: Default::default(), recents: Default::default(), index: Default::default(),
            audio: Default::default(), son: None, tic_son: 0, batterie: None, liens: None, lien: Default::default(),
        }
    }
    /// Commande de lecture. L'affichage change tout de suite ; le relevé suivant corrige si l'appli a refusé.
    pub fn ordonne(&self, o: media::Ordre) {
        if let Some(m) = self.media.lock().unwrap().as_mut() {
            match &o {
                media::Ordre::Pause => { m.pos = m.position(); m.releve = Some(Instant::now()); m.joue = !m.joue; }
                media::Ordre::Va(x) => { m.pos = *x; m.releve = Some(Instant::now()); }
                _ => {}
            }
        }
        let _ = self.ordres.send(o);
    }
    /// Place la lecture, de 0 à 1.
    pub fn avance(&self, part: f32) {
        let duree = self.media.lock().unwrap().as_ref().map(|m| m.duree).unwrap_or(0.0);
        if duree > 0.0 { self.ordonne(media::Ordre::Va(part as f64 * duree)); }
    }
    pub fn musique_joue(&self) -> bool { self.media.lock().unwrap().as_ref().is_some_and(|m| m.joue) }
    pub fn bt(&self, o: sansfil::OrdreBt) { if let Some(s) = &self.ordres_sansfil { let _ = s.bt.send(o); } }
    pub fn wifi(&self, o: sansfil::OrdreWifi) { if let Some(s) = &self.ordres_sansfil { let _ = s.wifi.send(o); } }
    pub fn meteo(&self, o: meteo::Demande) { if let Some(t) = &self.ordres_meteo { let _ = t.send(o); } }
    pub fn notifs(&self, o: notifs::Ordre) { if let Some(t) = &self.ordres_notifs { let _ = t.send(o); } }
    /// Batterie et volume, chaque seconde. La sortie par défaut, toutes les trois, ou dès qu'elle ne répond plus.
    pub unsafe fn maj_pc(&mut self) {
        self.batterie = pc::Batterie::releve(self.batterie);
        self.tic_son = self.tic_son.wrapping_add(1);
        self.son = if self.tic_son % 3 == 1 { None } else { self.audio.volume() };
        if self.son.is_none() { self.audio.suit(); self.son = self.audio.volume(); }
    }
    pub unsafe fn volume(&mut self, v: f32) {
        self.audio.fixe(v);
        self.son = self.audio.volume().or(self.son.map(|_| (v, false)));
    }
}
/// Tout ce qu'une vue peut lire pour se dessiner.
#[derive(Clone, Copy)]
pub struct Contexte<'a> { pub cfg: &'a Config, pub applis: &'a Applis, pub icones: &'a Icones, pub releves: &'a Releves }
