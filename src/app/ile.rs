//! Gestes de l'île qui touchent au reste d'Îlots : réglages, musique, fenêtres, fond animé.
use super::*;
use crate::systeme::{nos_fenetres::*, processus::tais_son};
use crate::releves::{lien_fond::Lien, media::Ordre, meteo, notifs, rapides};
use crate::dessin::{controles::part, gfx::R};
use crate::ile::*;
use std::time::Duration;
use windows::Win32::System::Power::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Met `x` dans la liste, ou l'en retire.
fn bascule(l: &mut Vec<String>, x: &str) { if l.iter().any(|y| y == x) { l.retain(|y| y != x); } else { l.push(x.into()); } }

impl Ui {
    unsafe fn montre_ile(&mut self) { let (i, g, cx) = self.vue_ile(); i.montre(g, &cx); }
    unsafe fn page_ile(&mut self, p: usize) { let (i, g, cx) = self.vue_ile(); i.va_page(g, &cx, p); }
    /// Touche du clavier : 1 muet, 2 moins, 3 plus, 4 verrouillage majuscules.
    pub unsafe fn touche_ile(&mut self, k: usize) {
        match k {
            1 => { self.releves.audio.muet(); self.releves.son = self.releves.audio.volume(); }
            2 | 3 => {
                let v = self.releves.audio.volume().map(|s| s.0).unwrap_or(0.0);
                self.volume(((v * 50.0).round() + if k == 3 { 1.0 } else { -1.0 }) / 50.0);
            }
            _ => {
                let on = GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0;
                let (i, g, cx) = self.vue_ile();
                i.annonce(g, &cx, Signe::Majuscules(on), if on { "Majuscules" } else { "Minuscules" }, "", None, 1.2);
                return;
            }
        }
        self.dessine_barres();
        let (i, g, cx) = self.vue_ile();
        i.annonce_son(g, &cx);
    }
    /// Molette ou pavé tactile. `cote` : mouvement horizontal.
    pub unsafe fn roule_ile(&mut self, d: i32, cote: bool) {
        self.ile.pointe();
        if self.ile.forme.vue != Vue::Ouvert { if !cote { self.touche_ile(if d > 0 { 3 } else { 2 }); } return; }
        if !cote && self.regle_ile(d > 0) { return; }
        if let Some(p) = self.ile.roule_vers(if cote { d } else { -d }) { self.page_ile(p); }
    }
    /// Molette sur une durée ou sur la liste des notifications. Faux s'il n'y a rien à régler là.
    unsafe fn regle_ile(&mut self, plus: bool) -> bool {
        match self.ile.zones.sous(self.ile.souris).map(|z| z.1) {
            Some(Geste::Lance(m)) => { let x = cran(m, plus); self.change(|c| if let Some(v) = c.ile_minuteurs.iter_mut().find(|v| **v == m) { *v = x; }); }
            Some(Geste::PomoDuree(k) | Geste::PomoRegle(k, _)) => self.regle_pomo(k, plus),
            _ if self.ile.pages.page == NOTIFS => {
                let n = self.releves.notifs.lock().unwrap().l.len();
                if n <= LIGNES { return false; }
                let d = &mut self.ile.pages.defile;
                *d = if plus { d.saturating_sub(1) } else { (*d + 1).min(n - LIGNES) };
            }
            _ => return false,
        }
        self.montre_ile();
        true
    }
    unsafe fn regle_pomo(&mut self, k: usize, plus: bool) {
        self.change(|c| regle_pomo(c, k, plus));
        // pas encore commencée : la phase prend la nouvelle durée
        if let Some(p) = self.ile.pomo.as_mut().filter(|p| p.d.neuve()) {
            p.d = Decompte::neuf(p.phase.duree(&self.cfg), false);
            garde_pomo(&self.ile.pomo, &self.ile.bilan);
        }
    }
    /// Bouton relâché : fin d'un glissement, ou clic.
    pub unsafe fn lache_ile(&mut self) -> Suite {
        let page = self.ile.glisse_vers();
        let _ = ReleaseCapture();
        if let Some(p) = page { self.page_ile(p); return Suite::Rien; }
        self.ile.pages.prise = None;
        self.clic_ile()
    }
    unsafe fn clic_ile(&mut self) -> Suite {
        self.ile.pointe();
        let i = &mut self.ile;
        // un clic arrête la sonnerie, sans ouvrir l'île
        if std::mem::take(&mut i.annonces.sonne) { i.annonces.eclair = None; tais_son(); self.montre_ile(); return Suite::Rien; }
        // « Clique pour commencer » : la phase qui attend démarre, sans ouvrir l'île non plus
        let attend = i.pomo.as_ref().is_some_and(|p| p.d.neuve()) && i.annonces.eclair.as_ref().is_some_and(|e| e.signe == Signe::Pomo);
        if i.forme.vue == Vue::Eclair && attend {
            (i.annonces.eclair, i.survol) = (None, None);
            self.geste(R::new(0.0, 0.0, 1.0, 1.0), Geste::PomoMarche);
            self.montre_ile();
            return Suite::Rien;
        }
        if i.forme.vue != Vue::Ouvert {
            i.force = true;
            i.survol = Some(Instant::now() - Duration::from_secs(1));
            i.micro_coupe = self.releves.audio.micro();
            self.montre_ile();
            return Suite::Rien;
        }
        let Some((r, g)) = i.zones.sous(i.souris) else { return Suite::Rien };
        if let Geste::Page(p) = g { self.page_ile(p); return Suite::Rien; }
        let galerie = g == Geste::Galerie;
        let suite = self.geste(r, g);
        // on s'en va ailleurs : l'île se referme
        if galerie || matches!(suite, Suite::Capture | Suite::Verrou | Suite::Claude | Suite::Lance(_)) {
            (self.ile.survol, self.ile.sortie) = (None, Some(Instant::now() - Duration::from_secs(1)));
        }
        self.montre_ile();
        suite
    }
    /// `r` : place de la zone cliquée.
    unsafe fn geste(&mut self, r: R, g: Geste) -> Suite {
        match g {
            Geste::Precedent => self.releves.ordonne(Ordre::Precedent),
            Geste::Suivant => self.releves.ordonne(Ordre::Suivant),
            Geste::Pause => self.releves.ordonne(Ordre::Pause),
            Geste::Va => self.releves.avance(part(r, self.ile.souris.0)),
            Geste::Appli => if let Some((Some(h), _)) = crate::menus::activites::fenetre_du_morceau(&self.cx()) { return Suite::Active(h); },
            Geste::Lance(_) | Geste::Suspend | Geste::Ajoute | Geste::Arrete => self.geste_minuteur(g),
            Geste::PomoMarche | Geste::PomoPasse | Geste::PomoArrete => self.geste_pomo(g),
            Geste::PomoRegle(k, plus) => self.regle_pomo(k, plus),
            Geste::PomoDuree(_) | Geste::Page(_) => {}
            Geste::Bouton(cle) => return self.bouton_ile(cle),
            Geste::Ville => {
                self.ile.retour = GetForegroundWindow().0 as isize;
                let (i, _, cx) = self.vue_ile();
                i.demande_ville(&cx);
                return Suite::Clavier;
            }
            Geste::Prend(k) => { let (i, _, cx) = self.vue_ile(); i.prend_ville(&cx, k); return Suite::Rend(i.retour); }
            Geste::Position => {
                self.releves.meteo(meteo::Demande::Position);
                self.releves.meteo.lock().unwrap().occupe = true;
                if self.ile.saisie.take().is_some() { return Suite::Rend(self.ile.retour); }
            }
            Geste::Autorise => return Suite::Lance("ms-settings:privacy-notifications".into()),
            Geste::Notif(id) => return self.ouvre_notif(id),
            Geste::Efface(id) => {
                self.releves.notifs.lock().unwrap().efface(id);
                self.releves.notifs(notifs::Ordre::Efface(id));
                self.ile.pages.defile = self.ile.pages.defile.saturating_sub(1);
            }
            Geste::Vide => { let l = self.releves.notifs.lock().unwrap().vide(); self.releves.notifs(notifs::Ordre::Vide(l)); self.ile.pages.defile = 0; }
            Geste::Fond => {
                self.bascule(|c| c.fond = !c.fond);
            }
            Geste::FondAvance(avance) => { self.fond(if avance { SUIVANT } else { PRECEDENT }); self.ile.fonds = None; }
            // le fichier suivra : en attendant, on montre déjà le nouvel état
            Geste::FondSouris => {
                self.fond(SOURIS);
                if self.cfg.fond { if let Some((b, t)) = &mut self.ile.fonds { b.souris = !b.souris; *t = Instant::now(); } }
            }
            Geste::Galerie => Lien::lance(&mut self.releves.lien, GALERIE, &[]),
            Geste::Annonce(cle) => self.change(|c| bascule(&mut c.ile_silences, cle)),
            Geste::Choix(cle) => self.change(|c| {
                let l = &mut c.ile_boutons;
                // au moins un, quatre au plus : le plus ancien laisse sa place
                if l.len() == 1 && l[0] == cle { return; }
                bascule(l, cle);
                while l.len() > 4 { l.remove(0); }
            }),
            Geste::Taille => {
                let (w, h) = (self.ile.forme.w, self.ile.forme.h);
                self.change(|c| c.ile_taille = if c.ile_taille < 0.95 { 1.0 } else if c.ile_taille < 1.1 { 1.15 } else { 0.88 });
                // déjà ouverte, elle ne refait pas son entrée
                (self.ile.forme.w, self.ile.forme.h) = (w, h);
            }
            Geste::Ouverture => { self.ile.force = true; self.change(|c| c.ile_clic = !c.ile_clic); }
            Geste::Agrandie => self.change(|c| c.ile_agrandie = !c.ile_agrandie),
            Geste::Unite => self.change(|c| c.fahrenheit = !c.fahrenheit),
            Geste::PomoAuto => self.change(|c| c.pomo_auto = !c.pomo_auto),
            Geste::PomoSilence => self.change(|c| c.pomo_silence = !c.pomo_silence),
        }
        Suite::Rien
    }
    unsafe fn fond(&mut self, ordre: usize) { if self.cfg.fond { self.releves.lien.lance(ordre, &[]); } }
    fn geste_minuteur(&mut self, g: Geste) {
        let m = &mut self.ile.minuteur;
        match (g, m.as_mut()) {
            (Geste::Lance(n), _) => *m = Some(Decompte::neuf(Duration::from_secs(n.min(600) * 60), true)),
            (Geste::Suspend, Some(m)) => m.bascule(),
            (Geste::Ajoute, Some(m)) => m.ajoute(Duration::from_secs(60)),
            _ => *m = None,
        }
        garde_minuteur(&self.ile.minuteur);
    }
    fn geste_pomo(&mut self, g: Geste) {
        let (c, p) = (&self.cfg, &mut self.ile.pomo);
        match (g, p.as_mut()) {
            (Geste::PomoMarche, None) => *p = Some(Pomo::neuf(c, Phase::Travail, 0, true)),
            (Geste::PomoMarche, Some(p)) => p.d.bascule(),
            // passer une session ne la compte pas dans le bilan, mais le cycle avance
            (Geste::PomoPasse, Some(x)) => { let (q, s) = x.phase.suite(x.serie, c.pomo_cycle); *x = Pomo::neuf(c, q, s, x.d.marche()); }
            _ => *p = None,
        }
        garde_pomo(&self.ile.pomo, &self.ile.bilan);
    }
    unsafe fn eveille(&mut self, oui: bool) {
        self.ile.eveil = oui;
        SetThreadExecutionState(if oui { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS });
    }
    /// L'île vient d'être éteinte : l'écran peut de nouveau se mettre en veille, et le Pomodoro attend. Un minuteur lancé sonnera quand même.
    pub unsafe fn ile_eteinte(&mut self) {
        if self.ile.eveil { self.eveille(false); }
        if self.ile.pomo.as_ref().is_some_and(|p| p.d.marche()) { self.geste_pomo(Geste::PomoMarche); }
    }
    unsafe fn bouton_ile(&mut self, cle: &str) -> Suite {
        match cle {
            "verrou" => return Suite::Verrou,
            "claude" => return Suite::Claude,
            "calcul" => return Suite::Lance("calc.exe".into()),
            "capture" => return Suite::Capture,
            "bluetooth" => rapides::bascule(&self.releves.rapides, &self.releves.ordres_rapides, rapides::BLUETOOTH),
            "sombre" => rapides::bascule(&self.releves.rapides, &self.releves.ordres_rapides, rapides::SOMBRE),
            "micro" => { self.releves.audio.micro_bascule(); self.ile.micro_coupe = self.releves.audio.micro(); }
            "eveil" => {
                self.eveille(!self.ile.eveil);
            }
            _ => {}
        }
        Suite::Rien
    }
    /// La fenêtre de l'appli si elle est ouverte, sinon l'appli.
    fn ouvre_notif(&self, id: u32) -> Suite {
        let a = self.releves.notifs.lock().unwrap().l.iter().find(|n| n.id == id).map(|n| n.aumid.clone()).unwrap_or_default();
        if a.is_empty() { return Suite::Rien; }
        match self.applis.toutes().flat_map(|a| &a.fens).find(|f| f.aumid.eq_ignore_ascii_case(&a)) {
            Some(f) => Suite::Active(f.h),
            None => Suite::Lance(format!("shell:AppsFolder\\{a}"))
        }
    }
}
