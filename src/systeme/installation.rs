//! Copie installée d'Îlots, et lancement avec Windows.
use super::nos_fenetres::*;
use crate::socle::{fichiers::journal, formats::*};
use std::time::Duration;
use windows::Win32::System::{Com::*, Registry::*};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub fn dossier_installe() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("Ilots")
}
/// Lancée depuis un autre dossier (Téléchargements...) : propose de s'installer. Vrai si la copie installée prend le relais.
pub unsafe fn propose_installation() -> bool {
    let Ok(moi) = std::env::current_exe() else { return false };
    let d = dossier_installe();
    if moi.parent() == Some(d.as_path()) || std::env::var_os("ILOTS_DOSSIER").is_some() { return false; }
    let r = MessageBoxW(
        None,
        w!("Installer Îlots et le lancer à chaque démarrage de Windows ?\n\nOui : installe et lance.\nNon : simple essai, sans rien installer.\n\nPour revenir à la barre Windows : clic droit sur l’heure, puis Quitter."),
        w!("Îlots"), MB_YESNOCANCEL | MB_ICONQUESTION | MB_SETFOREGROUND
    );
    if r == IDNO { return false; }
    if r != IDYES { return true; }
    // une version déjà lancée laisse la place
    poste(CLASSE_CENTRE, WM_CLOSE, 0, 0);
    let cible = d.join("ilots.exe");
    let _ = std::fs::create_dir_all(&d);
    let mut res = std::fs::copy(&moi, &cible);
    for _ in 0..20 { if res.is_ok() { break; } std::thread::sleep(Duration::from_millis(300)); res = std::fs::copy(&moi, &cible); }
    if let Err(e) = res { MessageBoxW(None, &hs(&format!("L’installation a échoué : {e}")), w!("Îlots"), MB_ICONERROR | MB_SETFOREGROUND); return true; }
    ecrit_demarrage(&cible);
    pose_raccourci(&cible);
    let _ = std::process::Command::new(&cible).spawn();
    true
}
/// « Îlots » dans le menu Démarrer de Windows : l'ouvrir pendant qu'elle tourne montre les réglages.
unsafe fn fichier_raccourci() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft\\Windows\\Start Menu\\Programs\\Îlots.lnk")
}
unsafe fn pose_raccourci(cible: &std::path::Path) {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    if let Err(e) = cree_raccourci(&fichier_raccourci(), &cible.display().to_string(), "", "Barre des tâches Îlots", None) { journal(&format!("raccourci Îlots non créé : {e}")); }
}
pub unsafe fn retire_raccourci() { let _ = std::fs::remove_file(fichier_raccourci()); }
pub unsafe fn cree_raccourci(f: &std::path::Path, exe: &str, args: &str, dit: &str, icone: Option<&str>) -> Result<()> {
    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    l.SetPath(&hs(exe))?;
    l.SetArguments(&hs(args))?;
    l.SetDescription(&hs(dit))?;
    if let Some(i) = icone { l.SetIconLocation(&hs(i), 0)?; }
    l.cast::<IPersistFile>()?.Save(&hs(&f.display().to_string()), true)
}
pub const DEMARRAGE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Interrupteur du Gestionnaire des tâches et des Paramètres : Windows y note les applis de démarrage désactivées.
pub const APPROUVE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
pub unsafe fn demarrage_bloque() -> bool {
    let (mut v, mut n) = ([0u8; 32], 32u32);
    RegGetValueW(HKEY_CURRENT_USER, APPROUVE, w!("Ilots"), RRF_RT_REG_BINARY, None, Some(v.as_mut_ptr() as _), Some(&mut n)).is_ok() && n > 0 && v[0] & 1 == 1
}
pub unsafe fn inscrit() -> bool { RegGetValueW(HKEY_CURRENT_USER, DEMARRAGE, w!("Ilots"), RRF_RT_REG_SZ, None, None, None).is_ok() }
/// Inscrite, et pas désactivée ailleurs : Windows la lancera vraiment.
pub unsafe fn au_demarrage() -> bool { inscrit() && !demarrage_bloque() }
pub unsafe fn bascule_demarrage() {
    if au_demarrage() { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, DEMARRAGE, w!("Ilots")); return; }
    if let Ok(e) = std::env::current_exe() { ecrit_demarrage(&e); }
}
pub unsafe fn ecrit_demarrage(e: &std::path::Path) {
    let v: Vec<u16> = format!("\"{}\" --auto", e.display()).encode_utf16().chain([0]).collect();
    let _ = RegSetKeyValueW(HKEY_CURRENT_USER, DEMARRAGE, w!("Ilots"), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2);
    // demandé ici : l'ancienne désactivation ne compte plus
    let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROUVE, w!("Ilots"));
}
