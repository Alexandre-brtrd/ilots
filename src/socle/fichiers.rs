//! Dossiers d'Îlots, lecture patiente, écriture atomique et journal.
use std::path::Path;
use std::path::PathBuf;
use windows::Win32::System::Com::CoTaskMemFree;

pub fn dossier() -> PathBuf {
    let d = std::env::var_os("ILOTS_DOSSIER").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Ilots"));
    let _ = std::fs::create_dir_all(d.join("ia").join("donnees"));
    d
}
/// Contenu d'un fichier de réglages ; None s'il n'existe pas. Insiste un peu s'il est occupé.
pub fn lit_fichier(p: &std::path::Path) -> std::io::Result<Option<String>> {
    let mut n = 0;
    loop {
        match std::fs::read_to_string(p) {
            Ok(s) => return Ok(Some(s.trim_start_matches('\u{feff}').to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) if n >= 3 || e.kind() == std::io::ErrorKind::InvalidData => return Err(e),
            Err(_) => { n += 1; std::thread::sleep(std::time::Duration::from_millis(100)); }
        }
    }
}
pub fn ecrit_atomique(p: &std::path::Path, o: &[u8]) {
    let t = p.with_extension(format!("tmp{}", std::process::id()));
    // sur le disque pour de bon avant de remplacer l'ancien : une coupure de courant ne laisse pas un fichier vide
    let ok = std::fs::File::create(&t).and_then(|mut f| { use std::io::Write; f.write_all(o)?; f.sync_all() }).is_ok();
    if ok && std::fs::rename(&t, p).is_err() { let _ = std::fs::remove_file(&t); }
}
pub fn journal(m: &str) {
    use std::io::Write;
    let p = dossier().join("journal.txt");
    if std::fs::metadata(&p).map(|m| m.len() > 300_000).unwrap_or(false) { let _ = std::fs::remove_file(&p); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{} [{}] {}", crate::socle::formats::maintenant(), std::process::id(), m);
    }
}
pub fn telechargements() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::*;
    if let Some(d) = std::env::var_os("ILOTS_TELECHARGEMENTS") { return Some(d.into()); }
    unsafe {
        let b = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = b.to_string().ok();
        CoTaskMemFree(Some(b.0 as _));
        s.map(PathBuf::from)
    }
}

/// JSON d'un fichier d'Îlots ; None s'il manque ou ne se lit pas. Un fichier occupé est réessayé, pas pris pour absent.
pub fn lit_json(p: &Path) -> Option<serde_json::Value> {
    match lit_fichier(p) {
        Ok(s) => serde_json::from_str(&s?).ok(),
        Err(e) => { journal(&format!("{} illisible : {e}", p.display())); None }
    }
}
pub fn windir() -> String { std::env::var("WINDIR").unwrap_or("C:\\Windows".into()) }
fn profil() -> PathBuf { PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()) }
/// Réglages et historique de Claude Code.
pub fn dossier_claude_code() -> PathBuf { std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| profil().join(".claude")) }
pub fn claude_exe() -> PathBuf { profil().join(".local\\bin\\claude.exe") }
