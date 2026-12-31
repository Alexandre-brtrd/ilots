//! Minuteur et Pomodoro : deux comptes à rebours qui survivent à un redémarrage. Rien ici ne dessine.
use super::*;
use crate::socle::{config::Config, fichiers::*};
use std::path::PathBuf;
use serde_json::{json, Value};

/// `fin` : instant d'arrivée. En pause, `pause` garde le temps restant.
#[derive(Clone, PartialEq, Debug)]
pub struct Decompte { pub fin: Instant, pub total: Duration, pub pause: Option<Duration> }
/// Au-delà, un compte à rebours fini pendant l'absence est oublié plutôt que de sonner.
const PERIME: i64 = 600;
impl Decompte {
    pub fn neuf(total: Duration, marche: bool) -> Decompte { Decompte { fin: Instant::now() + total, total, pause: (!marche).then_some(total) } }
    pub fn reste(&self) -> Duration { self.pause.unwrap_or_else(|| restant(self.fin.saturating_duration_since(Instant::now()))) }
    /// Part restante, de 1 à 0.
    pub fn part(&self) -> f32 { (self.reste().as_secs_f32() / self.total.as_secs_f32().max(1.0)).clamp(0.0, 1.0) }
    pub fn marche(&self) -> bool { self.pause.is_none() }
    pub fn fini(&self) -> bool { self.marche() && self.reste().is_zero() }
    /// Prêt, mais pas encore lancé.
    pub fn neuve(&self) -> bool { self.pause == Some(self.total) }
    /// Pause ou reprise.
    pub fn bascule(&mut self) { match self.pause.take() { Some(r) => self.fin = Instant::now() + r, None => self.pause = Some(self.reste()) } }
    pub fn ajoute(&mut self, d: Duration) { self.total += d; self.fin += d; if let Some(p) = &mut self.pause { *p += d; } }
    fn ecrit(&self, v: &mut Value) {
        v["fin"] = (epoch() + self.reste().as_secs() as i64).into();
        v["total"] = self.total.as_secs().into();
        v["pause"] = self.pause.map(|p| p.as_secs()).into();
    }
    fn lit(v: &Value) -> Option<Decompte> {
        let s = |n: u64| Duration::from_secs(n.min(86400));
        let (total, pause) = (s(v["total"].as_u64()?), v["pause"].as_u64().map(s));
        let reste = v["fin"].as_i64()? - epoch();
        if pause.is_none() && reste < -PERIME { return None; }
        Some(Decompte { fin: Instant::now() + s(reste.max(0) as u64), total, pause })
    }
}

// ---- minuteur ----
fn fichier_minuteur() -> PathBuf { dossier().join("minuteur.json") }
pub fn garde_minuteur(m: &Option<Decompte>) {
    match m {
        Some(m) => { let mut v = json!({}); m.ecrit(&mut v); ecrit_atomique(&fichier_minuteur(), v.to_string().as_bytes()); }
        None => { let _ = std::fs::remove_file(fichier_minuteur()); }
    }
}
/// Terminé pendant l'absence, il sonne tout de suite, sauf s'il est vraiment ancien.
pub fn reprend_minuteur() -> Option<Decompte> {
    let r = Decompte::lit(&lit_json(&fichier_minuteur())?);
    if r.is_none() { garde_minuteur(&None); }
    r
}

// ---- Pomodoro ----
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase { Travail, Court, Long }
impl Phase {
    pub fn nom(self) -> &'static str { match self { Phase::Travail => "Concentration", Phase::Court => "Pause courte", Phase::Long => "Longue pause" } }
    pub fn minutes(self, c: &Config) -> u64 { match self { Phase::Travail => c.pomo_travail, Phase::Court => c.pomo_court, Phase::Long => c.pomo_long } }
    pub fn duree(self, c: &Config) -> Duration { Duration::from_secs(60 * self.minutes(c)) }
    /// Phase suivante, et sessions comptées dans le cycle.
    pub fn suite(self, serie: u64, cycle: u64) -> (Phase, u64) {
        match self {
            Phase::Travail if serie + 1 >= cycle => (Phase::Long, cycle),
            Phase::Travail => (Phase::Court, serie + 1),
            Phase::Court => (Phase::Travail, serie),
            Phase::Long => (Phase::Travail, 0),
        }
    }
}
/// `serie` : sessions finies dans le cycle en cours.
#[derive(Clone, PartialEq, Debug)]
pub struct Pomo { pub phase: Phase, pub d: Decompte, pub serie: u64 }
/// Bilan du jour, remis à zéro à minuit.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Bilan { pub jour: String, pub faits: u64, pub minutes: u64 }
impl Bilan {
    pub fn du_jour(&self) -> Bilan { if self.jour == date_du_jour() { self.clone() } else { Bilan { jour: date_du_jour(), ..Default::default() } } }
}
impl Pomo {
    pub fn neuf(c: &Config, phase: Phase, serie: u64, marche: bool) -> Pomo { Pomo { phase, d: Decompte::neuf(phase.duree(c), marche), serie } }
    pub fn travaille(&self) -> bool { self.phase == Phase::Travail && self.d.marche() }
}
fn fichier_pomo() -> PathBuf { dossier().join("pomodoro.json") }
pub fn garde_pomo(p: &Option<Pomo>, b: &Bilan) {
    let mut v = json!({ "jour": b.jour, "faits": b.faits, "minutes": b.minutes });
    if let Some(p) = p {
        v["phase"] = match p.phase { Phase::Travail => 0, Phase::Court => 1, Phase::Long => 2 }.into();
        p.d.ecrit(&mut v);
        v["serie"] = p.serie.into();
    }
    ecrit_atomique(&fichier_pomo(), v.to_string().as_bytes());
}
pub fn reprend_pomo() -> (Option<Pomo>, Bilan) {
    let v = lit_json(&fichier_pomo()).unwrap_or_default();
    let b = Bilan {
        jour: v["jour"].as_str().unwrap_or("").into(), faits: v["faits"].as_u64().unwrap_or(0), minutes: v["minutes"].as_u64().unwrap_or(0)
    }.du_jour();
    let p = (|| {
        let phase = match v["phase"].as_u64()? { 0 => Phase::Travail, 1 => Phase::Court, _ => Phase::Long };
        // finie depuis longtemps, PC éteint : la session est perdue, on ne la compte pas
        let mut d = Decompte::lit(&v)?;
        d.total = d.total.max(Duration::from_secs(60));
        d.pause = d.pause.map(|p| p.min(d.total));
        Some(Pomo { phase, d, serie: v["serie"].as_u64().unwrap_or(0).min(12) })
    })();
    (p, b)
}
/// Ce que la fin d'une phase fait annoncer.
pub struct Fin { pub son: &'static str, pub titre: String, pub detail: String, pub marche: bool }
/// Une fois par seconde : passe à la phase suivante si celle-ci est finie.
pub fn avance_pomo(pomo: &mut Option<Pomo>, bilan: &mut Bilan, c: &Config) -> Option<Fin> {
    let p = pomo.clone().filter(|p| p.d.fini())?;
    if p.phase == Phase::Travail { *bilan = bilan.du_jour(); bilan.faits += 1; bilan.minutes += p.d.total.as_secs() / 60; }
    let (q, serie) = p.phase.suite(p.serie, c.pomo_cycle);
    // la fin est passée depuis longtemps : le PC dormait, la phase suivante attendra qu'on la lance
    let marche = c.pomo_auto && p.d.fin.elapsed().as_secs() < 60;
    *pomo = Some(Pomo::neuf(c, q, serie, marche));
    garde_pomo(pomo, bilan);
    let m = q.minutes(c);
    Some(Fin {
        son: if q == Phase::Travail { "notify.wav" } else { "chimes.wav" },
        titre: match q {
            Phase::Travail => "Au travail".into(),
            Phase::Court => format!("Pause de {m} min"),
            Phase::Long => format!("Longue pause de {m} min")
        },
        detail: match (marche, q) {
            (false, _) => "Clique pour commencer".into(),
            (_, Phase::Travail) => format!("Session {} sur {}, {m} min", serie + 1, c.pomo_cycle),
            _ => format!("Session {serie} sur {} terminée", c.pomo_cycle),
        },
        marche,
    })
}
/// Règle une durée d'un cran. `k` : 0 travail, 1 pause, 2 longue pause, 3 sessions par cycle.
pub fn regle_pomo(c: &mut Config, k: usize, plus: bool) {
    let (v, min, max, pas) = match k {
        0 => (&mut c.pomo_travail, 5, 120, 5),
        1 => (&mut c.pomo_court, 1, 30, 1),
        2 => (&mut c.pomo_long, 5, 60, 5),
        _ => (&mut c.pomo_cycle, 2, 8, 1)
    };
    *v = if plus { (*v / pas + 1) * pas } else { v.saturating_sub(1) / pas * pas }.clamp(min, max);
}
/// Durée du minuteur, un cran plus haut ou plus bas : une minute jusqu'à 5, puis de 5 en 5.
pub fn cran(m: u64, plus: bool) -> u64 {
    if plus { if m < 5 { m + 1 } else { (m / 5 + 1) * 5 } } else if m <= 5 { m.saturating_sub(1) } else { (m - 1) / 5 * 5 }.clamp(1, 180)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cycle() {
        let (mut p, mut s, mut l) = (Phase::Travail, 0, vec![]);
        for _ in 0..9 { l.push(p); (p, s) = p.suite(s, 4); }
        use Phase::*;
        assert_eq!(l, vec![Travail, Court, Travail, Court, Travail, Court, Travail, Long, Travail]);
        assert_eq!(s, 1);
    }
    #[test]
    fn garde_et_reprend() {
        // en pause, tout revient à l'identique ; le fichier garde les mêmes champs qu'avant
        let mut d = Decompte::neuf(Duration::from_secs(600), true);
        d.bascule();
        let mut v = json!({});
        d.ecrit(&mut v);
        assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["fin", "total", "pause"]);
        let r = Decompte::lit(&v).unwrap();
        assert_eq!((r.total, r.pause.map(|p| p.as_secs())), (d.total, d.pause.map(|p| p.as_secs())));
        // fini depuis une minute : il sonne. Depuis une heure : oublié
        assert!(Decompte::lit(&json!({ "fin": epoch() - 60, "total": 300, "pause": null })).unwrap().fini());
        assert!(Decompte::lit(&json!({ "fin": epoch() - 3600, "total": 300, "pause": null })).is_none());
    }
    #[test]
    fn crans() {
        assert_eq!([1, 4, 5, 25].map(|m| cran(m, true)), [2, 5, 10, 30]);
        assert_eq!([1, 5, 10, 30, 180].map(|m| cran(m, false)), [1, 4, 5, 25, 175]);
        let mut c = Config::default();
        regle_pomo(&mut c, 0, true); regle_pomo(&mut c, 1, false); regle_pomo(&mut c, 3, true);
        assert_eq!((c.pomo_travail, c.pomo_court, c.pomo_cycle), (30, 4, 5));
    }
}
