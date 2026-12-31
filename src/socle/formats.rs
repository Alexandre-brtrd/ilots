//! Chaînes, nombres, durées et dates. Rien ici ne touche à l'écran ni au disque.
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::HSTRING;

/// Essais : heure, ondes et comptes à rebours immobiles, pour comparer deux images au pixel près.
pub fn fige() -> bool { static F: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *F.get_or_init(|| std::env::var_os("ILOTS_FIGE").is_some()) }
/// Secondes écoulées depuis `d`, pour ce qui ondule.
pub fn onde(d: std::time::Instant) -> f32 { if fige() { 1.0 } else { d.elapsed().as_secs_f32() } }
/// Temps restant ; pendant un essai, arrondi pour ne pas bouger d'une image à l'autre.
pub fn restant(d: std::time::Duration) -> std::time::Duration { if fige() { std::time::Duration::from_secs(d.as_secs().div_ceil(10) * 10) } else { d } }
pub fn epoch() -> i64 { if fige() { return 1798636020; } SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }
pub fn heure() -> SYSTEMTIME {
    if fige() { return SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 30, wDayOfWeek: 3, wHour: 14, wMinute: 7, ..Default::default() }; }
    unsafe { GetLocalTime() }
}
pub fn heure_locale() -> (i64, i32, i32, i32, i32, i32, i32) {
    let t = heure();
    (epoch(), t.wYear as i32, t.wMonth as i32, t.wDay as i32, t.wHour as i32, t.wMinute as i32, t.wSecond as i32)
}
pub fn maintenant() -> String {
    let t = heure();
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}
pub fn wz(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]) }
pub fn hs(s: &str) -> HSTRING { HSTRING::from(s) }
pub const JOURS: [&str; 7] = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];
pub const MOIS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
/// Jours écoulés depuis le 1er janvier 1970.
pub fn jours_civils(a: i32, m: i32, j: i32) -> i64 {
    // l'année commence en mars : le jour ajouté des années bissextiles tombe à la fin
    let y = if m <= 2 { a - 1 } else { a } as i64;
    let (siecles, an) = (y.div_euclid(400), y.rem_euclid(400));
    let jour = (153 * ((m as i64 + 9) % 12) + 2) / 5 + j as i64 - 1;
    siecles * 146097 + an * 365 + an / 4 - an / 100 + jour - 719468
}
/// 0 = lundi.
pub fn jour_semaine(a: i32, m: i32, j: i32) -> i32 { (jours_civils(a, m, j) + 3).rem_euclid(7) as i32 }
pub fn jours_du_mois(a: i32, m: i32) -> i32 {
    match m { 2 => if (a % 4 == 0 && a % 100 != 0) || a % 400 == 0 { 29 } else { 28 }, 4 | 6 | 9 | 11 => 30, _ => 31 }
}
pub fn duree(s: i64) -> String {
    let s = s.max(0);
    if s >= 86400 { format!("{} j {} h", s / 86400, s % 86400 / 3600) }
    else if s >= 3600 { format!("{} h {:02}", s / 3600, s % 3600 / 60) }
    else if s >= 60 { format!("{} min", s / 60) } else { "moins d’une minute".into() }
}
pub fn chrono(s: f64) -> String {
    let s = s.max(0.0) as i64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
pub fn virg(v: f64, d: usize) -> String { format!("{:.*}", d, v).replace('.', ",") }
pub fn debit(o: f64) -> String {
    if o >= 1e6 { format!("{} Mo/s", virg(o / 1e6, 1)) } else { format!("{} Ko/s", virg(o / 1e3, 0)) }
}
pub fn milliers(n: u64) -> String {
    if n >= 1_000_000 { format!("{} M", virg(n as f64 / 1e6, 1)) } else if n >= 1000 { format!("{} k", virg(n as f64 / 1e3, 0)) } else { n.to_string() }
}
/// Minuscules sans accents, pour comparer ce qu'on tape.
pub fn sans_accent(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c {
        'à' | 'â' | 'ä' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'î' | 'ï' => 'i', 'ô' | 'ö' => 'o', 'ù' | 'û' | 'ü' => 'u', 'ç' => 'c', c => c
    }).collect()
}
pub fn radical(p: &str) -> String { let n = p.rsplit(['\\', '/']).next().unwrap_or(p); n.rsplit_once('.').map(|x| x.0).unwrap_or(n).to_string() }
/// Heure de Windows (centaines de nanosecondes depuis 1601) en unix_de_windows depuis 1970.
pub fn unix_de_windows(t: u64) -> i64 { (t / 10_000_000) as i64 - 11_644_473_600 }
/// « à l'instant », « 12 min », « hier », « 3 j »…
pub fn depuis(t: i64) -> String {
    let s = (epoch() - t).max(0);
    if s < 60 { "à l'instant".into() } else if s < 3600 { format!("{} min", s / 60) } else if s < 86400 { format!("{} h", s / 3600) }
        else if s < 172_800 { "hier".into() } else if s < 30 * 86400 { format!("{} j", s / 86400) }
        else { format!("{} mois", s / (30 * 86400)) }
}
pub fn filetime(f: FILETIME) -> u64 { (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64 }
pub fn ext(p: impl AsRef<Path>) -> String { p.as_ref().extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }
// ---- en ligne ----
pub fn code_url(t: &str) -> String {
    t.trim().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// Janvier = 1.
pub fn mois_court(m: u16) -> &'static str {
    ["janv.", "févr.", "mars", "avril", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."][(m.clamp(1, 12) - 1) as usize]
}
/// Dans l'ordre de `jour_semaine`.
pub const JOURS_COURTS: [&str; 7] = ["Lun.", "Mar.", "Mer.", "Jeu.", "Ven.", "Sam.", "Dim."];
pub fn date_du_jour() -> String { let t = heure(); format!("{}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay) }
/// Compte à rebours, arrondi à la seconde supérieure : il montre 0:00 au moment où il sonne, pas une seconde avant.
pub fn decompte(d: std::time::Duration) -> String { chrono((d.as_millis() as u64).div_ceil(1000) as f64) }
/// Mémoire et fichiers, comme Windows : 1 Mo = 1024 × 1024 octets.
pub fn poids(o: u64) -> String { let mo = o as f64 / 1048576.0; if mo >= 1000.0 { format!("{} Go", virg(mo / 1024.0, 1)) } else { format!("{mo:.0} Mo") } }
/// Téléchargement, comme les navigateurs : 1 Mo = un million d'octets.
pub fn taille_et_debit(octets: u64, vitesse: f64) -> String {
    let mo = octets as f64 / 1e6;
    let p = if mo >= 1000.0 { format!("{} Go", virg(mo / 1000.0, 2)) } else { format!("{mo:.0} Mo") };
    if vitesse > 1000.0 { format!("{p} · {}", debit(vitesse)) } else { p }
}
/// « 5 heures » devient « 5 h » dans la barre.
pub fn abrege_limite(n: &str) -> String {
    let mut m = n.split_whitespace();
    match (m.next(), m.next()) {
        (Some(a), Some(b)) if a.parse::<u32>().is_ok() => format!("{a} {}", b.chars().next().unwrap_or(' ')),
        _ => n.chars().take(5).collect()
    }
}
/// Clé de cache, en mémoire seulement : elle peut changer d'une version de Rust à l'autre.
pub fn graine(s: &str) -> u64 { use std::hash::*; let mut h = std::collections::hash_map::DefaultHasher::new(); s.hash(&mut h); h.finish() }
/// Empreinte stable (FNV-1a) : elle nomme les vignettes et les shaders sur le disque. La changer les rendrait orphelins.
pub fn graine_px(px: &[u8]) -> u64 { px.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3)) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendrier() {
        assert_eq!(jours_civils(1970, 1, 1), 0);
        assert_eq!(jours_civils(2026, 12, 31), 20818);
        // un jour à la fois, de 1970 à 2100 : le compte et le jour de la semaine avancent ensemble
        let (mut n, mut s) = (0, 3);
        for a in 1970..=2100 { for m in 1..=12 { for j in 1..=jours_du_mois(a, m) {
            assert_eq!((jours_civils(a, m, j), jour_semaine(a, m, j)), (n, s), "{a}-{m}-{j}");
            n += 1; s = (s + 1) % 7;
        } } }
    }
    #[test]
    fn durees() {
        assert_eq!((duree(59), duree(3600), duree(90_000)), ("moins d’une minute".into(), "1 h 00".into(), "1 j 1 h".into()));
        assert_eq!((chrono(61.9), chrono(3661.0)), ("1:01".into(), "1:01:01".into()));
        assert_eq!(sans_accent("Éditeur"), "editeur");
    }
}
