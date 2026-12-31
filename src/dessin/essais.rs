//! Images des essais : une surface écrite telle quelle, et la liste de ses zones cliquables.
use super::gfx::*;

/// `ILOTS_SURVOLS` : passer aussi la souris sur chaque zone.
pub fn survols() -> bool { std::env::var_os("ILOTS_SURVOLS").is_some() }
pub fn ecrit_image(s: &mut Surface, f: &str) {
    let mut b = vec![];
    b.extend((s.w as u32).to_le_bytes());
    b.extend((s.h as u32).to_le_bytes());
    b.extend_from_slice(s.pixels());
    let _ = std::fs::write(f, b);
}
/// Rectangle et action de chaque zone, dans l'ordre où elles sont posées.
pub fn ecrit_zones<T: std::fmt::Debug>(dossier: &str, nom: &str, l: &[(R, T)], cadre: R) {
    let _ = std::fs::create_dir_all(format!("{dossier}/survols"));
    let deborde = |r: &R| r.x < cadre.x - 0.5 || r.y < cadre.y - 0.5 || r.right() > cadre.right() + 0.5 || r.bottom() > cadre.bottom() + 0.5;
    let t: String = l.iter().map(|(r, a)| format!("{:.1} {:.1} {:.1} {:.1} {a:?}{}\n", r.x, r.y, r.w, r.h, if deborde(r) { " DEBORDE" } else { "" })).collect();
    let _ = std::fs::write(format!("{dossier}/survols/zones_{nom}.txt"), t);
}
