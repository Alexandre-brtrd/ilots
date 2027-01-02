//! Raccourcis `.lnk`, menu Démarrer et épingles de Windows.
use crate::socle::{config::Epingle, fichiers::*, formats::*};
use crate::systeme::processus::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_ACTIVATE};
use windows::core::*;

pub unsafe fn description(exe: &str) -> Option<String> {
    let mut i = SHFILEINFOW::default();
    let r = SHGetFileInfoW(&hs(exe), Default::default(), Some(&mut i), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_DISPLAYNAME);
    // nom affiché = nom du fichier : la description de version est meilleure quand elle existe
    if let Ok(it) = SHCreateItemFromParsingName::<_, _, IShellItem2>(&hs(exe), None) {
        if let Ok(p) = it.GetString(&PKEY_FileDescription) {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            if !s.trim().is_empty() { return Some(s.trim().into()); }
        }
    }
    (r != 0).then(|| radical(&wz(&i.szDisplayName)))
}
pub unsafe fn aumid_fenetre(h: HWND) -> String {
    SHGetPropertyStoreForWindow::<IPropertyStore>(h).ok().and_then(|s| s.GetValue(&PKEY_AppUserModel_ID).ok()).map(|v| v.to_string()).unwrap_or_default()
}
/// Lit un raccourci .lnk.
pub unsafe fn raccourci(p: &std::path::Path) -> Option<Epingle> {
    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let f: IPersistFile = l.cast().ok()?;
    f.Load(&hs(&p.display().to_string()), STGM_READ).ok()?;
    let mut b = [0u16; 1024];
    let _ = l.GetPath(&mut b, &mut WIN32_FIND_DATAW::default(), 0);
    let mut exe = wz(&b);
    let mut a = [0u16; 1024];
    let _ = l.GetArguments(&mut a);
    let a = wz(&a);
    if let Some(x) = processus_lance(&a) { exe = x; }
    let aumid = l.cast::<IPropertyStore>().ok().and_then(|s| s.GetValue(&PKEY_AppUserModel_ID).ok()).map(|v| v.to_string()).unwrap_or_default();
    let nom = p.file_stem()?.to_string_lossy().to_string();
    let nom = if nom == "File Explorer" { "Explorateur de fichiers".into() } else { nom };
    if exe.is_empty() && nom.to_lowercase().contains("explor") { exe = format!("{}\\explorer.exe", windir()); }
    Some(Epingle { nom, chemin: p.display().to_string(), exe, aumid, groupe: String::new() })
}
/// Position d'un identifiant entier (pas un morceau d'un plus long) en UTF-16 dans le bloc du registre.
pub fn cherche_ident(b: &[u8], id: &str) -> Option<usize> {
    let m: Vec<u8> = id.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    if m.len() < 8 { return None; }
    let lettre = |p: Option<&[u8]>| p.map(|c| c[1] == 0 && (c[0].is_ascii_alphanumeric() || b"._-!".contains(&c[0]))).unwrap_or(false);
    b.windows(m.len()).enumerate()
        .find(|(i, w)| *w == &m[..] && !lettre(b.get(i + m.len()..i + m.len() + 2)) && !(*i >= 2 && lettre(b.get(i - 2..*i)))).map(|x| x.0)
}
/// Toutes les applis du menu Démarrer, y compris celles du Store, par ordre alphabétique.
pub unsafe fn catalogue() -> Vec<Epingle> {
    let texte = |p: PWSTR| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s };
    let mut v: Vec<Epingle> = vec![];
    let Ok(d) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return v };
    let Ok(e) = d.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return v };
    loop {
        let mut o = [None];
        let _ = e.Next(&mut o, None);
        let Some(it) = o[0].take() else { break };
        let (Ok(nom), Ok(aumid)) = (
            it.GetDisplayName(SIGDN_NORMALDISPLAY).map(texte), it.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).map(texte)
        ) else { continue };
        // liens web, aides et désinstalleurs rangés dans le menu Démarrer
        let bas = nom.to_lowercase();
        if aumid.starts_with("http") || bas.contains("uninstall") || bas.contains("désinstaller") { continue; }
        let mut exe = String::new();
        if !aumid.contains('!') { if let Ok(i) = it.cast::<IShellItem2>() {
            exe = i.GetString(&PKEY_Link_TargetParsingPath).map(texte).unwrap_or_default();
            if !exe.is_empty() && !exe.to_lowercase().ends_with(".exe") { if exe.contains(":\\") { continue; } exe.clear(); }
            if let Ok(a) = i.GetString(&PKEY_Link_Arguments).map(texte) { if let Some(x) = processus_lance(&a) { exe = x; } }
        } }
        v.push(Epingle { nom, chemin: String::new(), exe, aumid, groupe: String::new() });
    }
    v.sort_by_key(|x| x.nom.to_lowercase());
    v.dedup_by(|a, b| a.aumid == b.aumid);
    v
}
/// Discord et consorts passent par « Update.exe --processStart Discord.exe ».
pub fn processus_lance(a: &str) -> Option<String> {
    let i = a.find("--processStart")?;
    a[i + 14..].trim_start_matches(['=', ' ', '"']).split(['"', ' ']).next().filter(|s| !s.is_empty()).map(|s| s.into())
}
/// Ce que vise un raccourci, sans chercher à le réparer.
pub unsafe fn cible_raccourci(p: &HSTRING) -> Option<String> {
    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    l.cast::<IPersistFile>().ok()?.Load(p, STGM_READ).ok()?;
    let mut b = [0u16; 1024];
    l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
    Some(wz(&b)).filter(|s| !s.is_empty())
}
/// Même appli, quelle que soit la façon dont elle a été épinglée.
pub fn meme_appli(a: &Epingle, b: &Epingle) -> bool {
    (!a.aumid.is_empty() && a.aumid.eq_ignore_ascii_case(&b.aumid))
        || (!a.exe.is_empty() && a.exe.eq_ignore_ascii_case(&b.exe) && !a.aumid.contains("_crx_") && !b.aumid.contains("_crx_"))
}
/// Raccourci ou programme déposé sur la barre.
pub unsafe fn epingle_fichier(p: &str) -> Option<Epingle> {
    let q = std::path::Path::new(p);
    match q.extension()?.to_string_lossy().to_lowercase().as_str() {
        "lnk" => {
            let ici = dossier().join("epingles");
            let _ = std::fs::create_dir_all(&ici);
            let c = ici.join(q.file_name()?);
            std::fs::copy(q, &c).ok()?;
            raccourci(&c)
        }
        "exe" => Some(Epingle { nom: radical(p), chemin: String::new(), exe: p.into(), aumid: String::new(), groupe: String::new() }),
        _ => None,
    }
}
/// Reprend les épingles de la barre Windows, dans le même ordre. Les raccourcis sont copiés chez nous,
/// pour qu'ils survivent si on désépingle l'appli dans Windows.
pub unsafe fn importe_epingles() -> Vec<Epingle> {
    let d = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let ici = dossier().join("epingles");
    let _ = std::fs::create_dir_all(&ici);
    // l'ordre est dans le registre, dans un bloc binaire qui cite les noms de fichiers
    let mut n = 0u32;
    let k = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband");
    let mut blob = vec![];
    if RegGetValueW(HKEY_CURRENT_USER, k, w!("Favorites"), RRF_RT_REG_BINARY, None, None, Some(&mut n)).is_ok() {
        blob = vec![0u8; n as usize];
        let _ = RegGetValueW(HKEY_CURRENT_USER, k, w!("Favorites"), RRF_RT_REG_BINARY, None, Some(blob.as_mut_ptr() as _), Some(&mut n));
    }
    let mut v: Vec<(usize, Epingle)> = vec![];
    // raccourcis ordinaires, puis ceux que Windows range à part (Steam par exemple), un sous-dossier par appli
    let part = d.parent().map(|p| p.join("ImplicitAppShortcuts")).unwrap_or_default();
    let mut dossiers = vec![(d, false)];
    for e in std::fs::read_dir(part).into_iter().flatten().flatten() { if e.path().is_dir() { dossiers.push((e.path(), true)); } }
    for (d, implicite) in dossiers {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().map(|x| !x.eq_ignore_ascii_case("lnk")).unwrap_or(true) { continue; }
            let motif: Vec<u8> = e.file_name().to_string_lossy().encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
            let rang = blob.windows(motif.len().max(1)).position(|w| w == motif);
            // ce dossier garde aussi des applis détachées depuis : seules celles citées comptent
            if implicite && (rang.is_none() || v.iter().any(|x| Some(x.0) == rang)) { continue; }
            let q = ici.join(e.file_name());
            if std::fs::copy(&p, &q).is_err() { continue; }
            if let Some(l) = raccourci(&q) { v.push((rang.unwrap_or(usize::MAX), l)); }
        }
    }
    // le reste (Store, Steam...) n'a pas de raccourci : on le reconnaît à son identifiant
    for c in catalogue() {
        if v.iter().any(|x| meme_appli(&x.1, &c) || x.1.nom.eq_ignore_ascii_case(&c.nom)) { continue; }
        if let Some(r) = cherche_ident(&blob, &c.aumid) { v.push((r, c)); }
    }
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}
/// Sur un disque branché, le fichier manque vraiment. Réseau, clé retirée, accès refusé : on ne sait pas, donc il est là.
pub fn manque(p: &str) -> bool {
    p.get(1..3) == Some(":\\") && std::path::Path::new(&p[..3]).exists() && matches!(std::path::Path::new(p).try_exists(), Ok(false))
}
/// Ce qu'on demande à Windows d'ouvrir.
pub fn cible(e: &Epingle) -> String {
    if !e.chemin.is_empty() { e.chemin.clone() } else if !e.aumid.is_empty() { format!("shell:AppsFolder\\{}", e.aumid) } else { e.exe.clone() }
}
/// Programme disparu : Windows proposerait seulement de supprimer le raccourci.
pub fn demarre(e: &Epingle) { if !manque(&e.exe) { lance(cible(e), String::new()); } }

// ---- options du clic droit ----
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Nature { Appli, Fichier, Dossier, Reglage }
fn complet(p: &str) -> bool { p.get(1..3) == Some(":\\") }
fn extension(p: &str) -> String { std::path::Path::new(p).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default() }
pub fn nature(e: &Epingle) -> Nature {
    if !e.exe.is_empty() || !e.aumid.is_empty() || extension(&e.chemin) == "lnk" { Nature::Appli }
    else if !complet(&e.chemin) { Nature::Reglage }
    else if std::path::Path::new(&e.chemin).is_dir() { Nature::Dossier } else { Nature::Fichier }
}
/// Où l'élément est vraiment rangé ; une appli du Store n'a pas d'emplacement.
pub fn emplacement(e: &Epingle) -> Option<String> { [&e.exe, &e.chemin].into_iter().find(|p| complet(p)).cloned() }
/// Les applis du Store tournent toujours sans ces droits, sauf les terminaux.
pub fn admin_possible(e: &Epingle) -> bool {
    match nature(e) {
        Nature::Appli => !e.aumid.contains('!') || ["microsoft.windowsterminal", "microsoft.powershell"].iter().any(|t| e.aumid.to_lowercase().starts_with(t)),
        Nature::Fichier => matches!(extension(&e.chemin).as_str(), "exe" | "bat" | "cmd" | "msc"),
        Nature::Reglage => matches!(extension(&e.chemin).as_str(), "exe" | "msc" | "cpl"),
        Nature::Dossier => false,
    }
}
/// `h` : notre fenêtre au premier plan. Sans elle, la demande d'autorisation s'ouvrirait réduite dans la barre.
pub fn demarre_admin(e: &Epingle, h: HWND) {
    let (mut c, mut args, exe, h) = (cible(e), String::new(), e.exe.clone(), h.0 as isize);
    if extension(&c) == "cpl" { args = std::mem::replace(&mut c, "control.exe".into()); }
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let f = HWND(h as *mut _);
        let essai = |c: &str| ShellExecuteW(Some(f), w!("runas"), &hs(c), &hs(&args), None, SW_SHOWNORMAL).0 as isize;
        let mut r = essai(&c);
        // 5 : l'autorisation a été refusée, ce n'est pas une panne
        if r <= 32 && r != 5 && complet(&exe) { r = essai(&exe); }
        if r <= 32 && r != 5 { journal(&format!("lancement en administrateur impossible ({r}) : {c}")); }
        // le menu était resté ouvert pour porter la demande
        let _ = PostMessageW(Some(HWND(h as *mut _)), WM_ACTIVATE, WPARAM(0), LPARAM(0));
        CoUninitialize();
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn options() {
        let e = |chemin: &str, exe: &str, aumid: &str| Epingle { chemin: chemin.into(), exe: exe.into(), aumid: aumid.into(), ..Default::default() };
        let (steam, calc) = (e("", "C:\\Steam\\steam.exe", "Valve.Steam"), e("", "", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
        assert!(admin_possible(&steam) && emplacement(&steam).is_some());
        assert!(!admin_possible(&calc) && emplacement(&calc).is_none());
        assert!(admin_possible(&e("", "", "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App")));
        let (page, outil) = (e("ms-settings:sound", "", ""), e("devmgmt.msc", "", ""));
        assert!(nature(&page) == Nature::Reglage && !admin_possible(&page) && admin_possible(&outil));
        assert!(!admin_possible(&e("C:\\a\\b.pdf", "", "")) && admin_possible(&e("C:\\a\\b.bat", "", "")));
        // Discord : le nom du programme n'est pas un chemin
        assert!(emplacement(&e("", "Discord.exe", "com.squirrel.Discord.Discord")).is_none());
    }
}
