//! Fenêtres ouvertes, épingles importées de Windows et icônes.
use crate::config::Epingle;
use crate::gfx::Img;
use crate::util::*;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Fen { pub h: isize, pub titre: String, pub exe: String, pub aumid: String, pub ecran: isize }
#[derive(Clone, Debug, PartialEq)]
pub struct Appli { pub cle: String, pub nom: String, pub epingle: Option<Epingle>, pub fens: Vec<Fen> }

pub fn hw(h: isize) -> HWND { HWND(h as *mut _) }
unsafe fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as _, 4).is_ok() && c != 0
}
unsafe extern "system" fn enumere(h: HWND, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<HWND>)).push(h); TRUE }
/// Fenêtres de premier niveau, de la plus haute à la plus basse.
pub unsafe fn toutes() -> Vec<HWND> { let mut v: Vec<HWND> = vec![]; let _ = EnumWindows(Some(enumere), LPARAM(&mut v as *mut _ as isize)); v }

/// Vraie fenêtre d'appli, à l'écran ou réduite.
pub unsafe fn fenetre_visible(h: HWND) -> bool {
    let mut r = RECT::default();
    let mut c = [0u16; 64];
    let n = GetClassNameW(h, &mut c) as usize;
    let c = String::from_utf16_lossy(&c[..n]);
    // une fenêtre rangée sur un autre bureau virtuel compte ; une appli du Store suspendue, non
    let store = c == "ApplicationFrameWindow" || c == "Windows.UI.Core.CoreWindow";
    IsWindowVisible(h).as_bool() && !(store && cloaked(h)) && (IsIconic(h).as_bool() || (GetWindowRect(h, &mut r).is_ok() && r.right - r.left > 20 && r.bottom - r.top > 20))
}
unsafe fn montrable(h: HWND) -> bool {
    if !IsWindowVisible(h).as_bool() { return false; }
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW.0 != 0 { return false; }
    let app = ex & WS_EX_APPWINDOW.0 != 0;
    if !app && (ex & WS_EX_NOACTIVATE.0 != 0 || GetWindow(h, GW_OWNER).map(|o| !o.is_invalid()).unwrap_or(false)) { return false; }
    GetWindowTextLengthW(h) > 0 && !cloaked(h) && !matches!(classe(h).as_str(), "Progman" | "WorkerW" | "Windows.UI.Core.CoreWindow")
}
/// Un jeu ou une vidéo couvre-t-il cet écran ? (`f` = fenêtre la plus haute de l'écran)
pub unsafe fn plein_ecran(ecran: isize, rc: RECT, liste: &[HWND]) -> bool {
    let moi = std::process::id();
    for &h in liste {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked(h) { continue; }
        if MonitorFromWindow(h, MONITOR_DEFAULTTONULL).0 as isize != ecran { continue; }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == moi { continue; }
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        if r.right - r.left < 8 || r.bottom - r.top < 8 { continue; }
        let st = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        // superpositions transparentes (Discord, Adrenalin, OBS...) et fenêtres d'outil : on regarde dessous
        if ex & (WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 { continue; }
        if matches!(classe(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow") { continue; }
        let couvre = r.left <= rc.left && r.top <= rc.top && r.right >= rc.right && r.bottom >= rc.bottom;
        // une fenêtre agrandie normale garde sa barre de titre : ce n'est pas du plein écran
        return couvre && !(st & WS_MAXIMIZE.0 != 0 && st & WS_CAPTION.0 == WS_CAPTION.0);
    }
    false
}

/// Fenêtre agrandie de cet écran, même si une petite fenêtre est posée dessus.
pub unsafe fn agrandie(ecran: isize, liste: &[HWND]) -> Option<HWND> {
    liste.iter().copied().find(|&h| IsWindowVisible(h).as_bool() && IsZoomed(h).as_bool() && !IsIconic(h).as_bool() && MonitorFromWindow(h, MONITOR_DEFAULTTONULL).0 as isize == ecran && montrable(h))
}
/// Couleur dominante d'une bande de l'écran, en (r, v, b).
pub unsafe fn couleur_bande(x: i32, y: i32, w: i32) -> Option<(u8, u8, u8)> {
    if w <= 0 { return None; }
    let ec = GetDC(None);
    let dc = CreateCompatibleDC(Some(ec));
    let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -1, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut p = std::ptr::null_mut();
    let mut r = None;
    if let Ok(b) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut p, None, 0) {
        let v = SelectObject(dc, b.into());
        if BitBlt(dc, 0, 0, w, 1, Some(ec), x, y, SRCCOPY).is_ok() {
            let _ = GdiFlush();
            let s = std::slice::from_raw_parts(p as *const u8, (w * 4) as usize);
            // la teinte la plus fréquente, pas la moyenne : du texte ou une barre de défilement ne la salit pas
            let mut n: HashMap<(u8, u8, u8), (u32, [u32; 3])> = HashMap::new();
            for c in s.chunks_exact(4) { let e = n.entry((c[2] >> 3, c[1] >> 3, c[0] >> 3)).or_default(); e.0 += 1; for k in 0..3 { e.1[k] += c[2 - k] as u32; } }
            r = n.values().max_by_key(|e| e.0).map(|e| ((e.1[0] / e.0) as u8, (e.1[1] / e.0) as u8, (e.1[2] / e.0) as u8));
        }
        SelectObject(dc, v);
        let _ = DeleteObject(b.into());
    }
    let _ = DeleteDC(dc);
    ReleaseDC(None, ec);
    r
}

/// Garde en mémoire l'identité des fenêtres : elle ne change pas, inutile de la relire chaque fois.
#[derive(Default)]
pub struct Suivi { ident: HashMap<isize, (u32, String, String, std::time::Instant)>, noms: HashMap<String, String> }
impl Suivi {
    pub unsafe fn fenetres(&mut self) -> Vec<Fen> {
        let mut v = vec![];
        for h in toutes() {
            if !montrable(h) { continue; }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == std::process::id() { continue; }
            let k = h.0 as isize;
            if self.ident.get(&k).map(|i| i.0 != pid).unwrap_or(true) {
                let exe = crate::windows_bar::nom_exe(pid).unwrap_or_default();
                self.ident.insert(k, (pid, exe, aumid_fenetre(h), std::time::Instant::now()));
            // certaines applis web ne donnent leur identifiant qu'un instant après leur fenêtre
            } else if let Some(i) = self.ident.get_mut(&k).filter(|i| i.2.is_empty() && i.3.elapsed().as_secs() < 10) { i.2 = aumid_fenetre(h); }
            let i = &self.ident[&k];
            let mut b = [0u16; 512];
            let n = GetWindowTextW(h, &mut b);
            v.push(Fen { h: k, titre: String::from_utf16_lossy(&b[..n.max(0) as usize]), exe: i.1.clone(), aumid: i.2.clone(), ecran: MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize });
        }
        if self.ident.len() > 500 { self.ident.retain(|k, _| unsafe { IsWindow(Some(hw(*k))).as_bool() }); }
        // ordre stable, indépendant de la fenêtre active
        v.sort_by_key(|f| f.h);
        v
    }
    /// Épinglées d'abord, dans leur ordre, puis les autres par ordre d'apparition (`avant`).
    pub unsafe fn applis(&mut self, ep: &[Epingle], avant: &[Appli]) -> (Vec<Appli>, Vec<Appli>) {
        let mut e: Vec<Appli> = ep.iter().map(|p| Appli { cle: cle_epingle(p), nom: p.nom.clone(), epingle: Some(p.clone()), fens: vec![] }).collect();
        let mut o: Vec<Appli> = vec![];
        for f in self.fenetres() {
            if let Some(a) = e.iter_mut().find(|a| correspond(a.epingle.as_ref().unwrap(), &f)) { a.fens.push(f); continue; }
            let cle = if f.aumid.is_empty() { f.exe.to_lowercase() } else { f.aumid.to_lowercase() };
            match o.iter_mut().find(|a| a.cle == cle) {
                Some(a) => a.fens.push(f),
                None => { let nom = self.nom(&f); o.push(Appli { cle, nom, epingle: None, fens: vec![f] }) }
            }
        }
        let rang = |c: &str| avant.iter().position(|a| a.cle == c).unwrap_or(usize::MAX);
        o.sort_by_key(|a| rang(&a.cle));
        (e, o)
    }
    unsafe fn nom(&mut self, f: &Fen) -> String {
        let hote = f.exe.to_lowercase().ends_with("applicationframehost.exe");
        if hote || f.exe.is_empty() { return f.titre.clone(); }
        if let Some(n) = self.noms.get(&f.exe) { return n.clone(); }
        // la description se lit sur le disque : le nom du fichier en attendant, le vrai nom dès qu'il arrive
        static LUS: std::sync::Mutex<Option<HashMap<String, Option<String>>>> = std::sync::Mutex::new(None);
        let mut l = LUS.lock().unwrap();
        let l = l.get_or_insert_with(HashMap::new);
        match l.get(&f.exe) {
            Some(Some(n)) => { self.noms.insert(f.exe.clone(), n.clone()); return n.clone(); }
            Some(None) => {}
            None => {
                l.insert(f.exe.clone(), None);
                let e = f.exe.clone();
                std::thread::spawn(move || { let n = unsafe { description(&e) }.unwrap_or_else(|| radical(&e)); if let Some(l) = LUS.lock().unwrap().as_mut() { l.insert(e, Some(n)); } });
            }
        }
        radical(&f.exe)
    }
}
pub fn radical(p: &str) -> String { let n = p.rsplit(['\\', '/']).next().unwrap_or(p); n.rsplit_once('.').map(|x| x.0).unwrap_or(n).to_string() }
pub fn cle_epingle(p: &Epingle) -> String { format!("ep:{}", if !p.chemin.is_empty() { &p.chemin } else if !p.aumid.is_empty() { &p.aumid } else { &p.exe }.to_lowercase()) }
/// « Claude_pzs8sxrjxfjjc!Claude » et « C:\\Program Files\\WindowsApps\\Claude_1.2_x64__pzs8sxrjxfjjc\\... » : même paquet du Store ?
fn meme_paquet(aumid: &str, exe: &str) -> bool {
    let Some((nom, h)) = aumid.split_once('!').and_then(|(f, _)| f.rsplit_once('_')) else { return false };
    let bas = exe.to_lowercase();
    let Some(d) = bas.split_once("\\windowsapps\\").and_then(|x| x.1.split('\\').next()) else { return false };
    d.starts_with(&format!("{}_", nom.to_lowercase())) && d.ends_with(&format!("_{}", h.to_lowercase()))
}
/// L'épingle (Store) correspond-elle à un programme en cours, d'après son chemin complet ?
pub fn paquet_tourne(p: &Epingle, chemins: &[String]) -> bool { p.aumid.contains('!') && chemins.iter().any(|c| meme_paquet(&p.aumid, c)) }
fn correspond(p: &Epingle, f: &Fen) -> bool {
    // un paquet peut contenir plusieurs applis : on ne s'y fie que si la fenêtre ne se dit pas être une autre appli du Store
    if !f.aumid.contains('!') && meme_paquet(&p.aumid, &f.exe) { return true; }
    if !p.aumid.is_empty() && !f.aumid.is_empty() {
        if p.aumid.eq_ignore_ascii_case(&f.aumid) { return true; }
        // une appli web de navigateur ou une appli du Store n'est pas son programme hôte
        if [&p.aumid, &f.aumid].iter().any(|a| a.contains('!') || a.contains("_crx_")) { return false; }
    }
    if p.exe.is_empty() || f.exe.is_empty() { return false; }
    if p.exe.contains('\\') { p.exe.eq_ignore_ascii_case(&f.exe) } else { p.exe.trim_end_matches(".exe").eq_ignore_ascii_case(&radical(&f.exe)) }
}
pub unsafe fn description(exe: &str) -> Option<String> {
    let mut i = SHFILEINFOW::default();
    let r = SHGetFileInfoW(&hs(exe), Default::default(), Some(&mut i), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_DISPLAYNAME);
    // nom affiché = nom du fichier : la description de version est meilleure quand elle existe
    if let Ok(it) = SHCreateItemFromParsingName::<_, _, IShellItem2>(&hs(exe), None) {
        if let Ok(p) = it.GetString(&PKEY_FileDescription) { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); if !s.trim().is_empty() { return Some(s.trim().into()); } }
    }
    (r != 0).then(|| radical(&wz(&i.szDisplayName)))
}
unsafe fn aumid_fenetre(h: HWND) -> String {
    SHGetPropertyStoreForWindow::<IPropertyStore>(h).ok().and_then(|s| s.GetValue(&PKEY_AppUserModel_ID).ok()).map(|v| v.to_string()).unwrap_or_default()
}

/// Lit un raccourci .lnk.
unsafe fn raccourci(p: &std::path::Path) -> Option<Epingle> {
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
    if exe.is_empty() && nom.to_lowercase().contains("explor") { exe = format!("{}\\explorer.exe", std::env::var("WINDIR").unwrap_or("C:\\Windows".into())); }
    Some(Epingle { nom, chemin: p.display().to_string(), exe, aumid, groupe: String::new() })
}
/// Position d'un identifiant entier (pas un morceau d'un plus long) en UTF-16 dans le bloc du registre.
fn cherche_ident(b: &[u8], id: &str) -> Option<usize> {
    let m: Vec<u8> = id.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    if m.len() < 8 { return None; }
    let lettre = |p: Option<&[u8]>| p.map(|c| c[1] == 0 && (c[0].is_ascii_alphanumeric() || b"._-!".contains(&c[0]))).unwrap_or(false);
    b.windows(m.len()).enumerate().find(|(i, w)| *w == &m[..] && !lettre(b.get(i + m.len()..i + m.len() + 2)) && !(*i >= 2 && lettre(b.get(i - 2..*i)))).map(|x| x.0)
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
        let (Ok(nom), Ok(aumid)) = (it.GetDisplayName(SIGDN_NORMALDISPLAY).map(texte), it.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).map(texte)) else { continue };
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
fn processus_lance(a: &str) -> Option<String> {
    let i = a.find("--processStart")?;
    a[i + 14..].trim_start_matches(['=', ' ', '"']).split(['"', ' ']).next().filter(|s| !s.is_empty()).map(|s| s.into())
}
/// Ce que vise un raccourci, sans chercher à le réparer.
pub unsafe fn hs_chemin(p: &HSTRING) -> Option<String> {
    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    l.cast::<IPersistFile>().ok()?.Load(p, STGM_READ).ok()?;
    let mut b = [0u16; 1024];
    l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
    Some(wz(&b)).filter(|s| !s.is_empty())
}
/// Même appli, quelle que soit la façon dont elle a été épinglée.
pub fn meme_appli(a: &Epingle, b: &Epingle) -> bool {
    (!a.aumid.is_empty() && a.aumid.eq_ignore_ascii_case(&b.aumid)) || (!a.exe.is_empty() && a.exe.eq_ignore_ascii_case(&b.exe) && !a.aumid.contains("_crx_") && !b.aumid.contains("_crx_"))
}
/// Raccourci ou programme déposé sur la barre.
pub unsafe fn epingle_fichier(p: &str) -> Option<Epingle> {
    let q = std::path::Path::new(p);
    match q.extension()?.to_string_lossy().to_lowercase().as_str() {
        "lnk" => { let ici = crate::config::dossier().join("epingles"); let _ = std::fs::create_dir_all(&ici); let c = ici.join(q.file_name()?); std::fs::copy(q, &c).ok()?; raccourci(&c) }
        "exe" => Some(Epingle { nom: radical(p), chemin: String::new(), exe: p.into(), aumid: String::new(), groupe: String::new() }),
        _ => None,
    }
}
/// Reprend les épingles de la barre Windows, dans le même ordre. Les raccourcis sont copiés chez nous,
/// pour qu'ils survivent si on désépingle l'appli dans Windows.
pub unsafe fn importe_epingles() -> Vec<Epingle> {
    let d = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let ici = crate::config::dossier().join("epingles");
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

// ---- icônes ----
pub unsafe fn hbitmap_img(b: HBITMAP) -> Option<Img> {
    let mut m = BITMAP::default();
    GetObjectW(b.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _));
    let (w, h) = (m.bmWidth, m.bmHeight.abs());
    if w <= 0 || h <= 0 || w > 1024 || h > 1024 { return None; }
    let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut px = vec![0u8; (w * h * 4) as usize];
    let dc = CreateCompatibleDC(None);
    let n = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
    let _ = DeleteDC(dc);
    if n == 0 { return None; }
    if px.chunks_exact(4).all(|c| c[3] == 0) { for c in px.chunks_exact_mut(4) { c[3] = 255; } }
    // certaines sources ne sont pas prémultipliées
    if px.chunks_exact(4).any(|c| c[0].max(c[1]).max(c[2]) > c[3]) {
        for c in px.chunks_exact_mut(4) { let a = c[3] as u32; for k in 0..3 { c[k] = (c[k] as u32 * a / 255) as u8; } }
    }
    Some(Img { w: w as u32, h: h as u32, px })
}
pub unsafe fn hicon_img(ic: HICON, t: i32) -> Option<Img> {
    if ic.is_invalid() { return None; }
    // dessinée sur noir puis sur blanc : la différence donne la transparence, même pour les vieilles icônes à masque
    let dc = CreateCompatibleDC(None);
    let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: t, biHeight: -t, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut res = vec![];
    for fond in [0u8, 255] {
        let mut p = std::ptr::null_mut();
        let Ok(b) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut p, None, 0) else { break };
        let v = SelectObject(dc, b.into());
        let s = std::slice::from_raw_parts_mut(p as *mut u8, (t * t * 4) as usize);
        s.fill(fond);
        let _ = DrawIconEx(dc, 0, 0, ic, t, t, 0, None, DI_NORMAL);
        let _ = GdiFlush();
        res.push(s.to_vec());
        SelectObject(dc, v);
        let _ = DeleteObject(b.into());
    }
    let _ = DeleteDC(dc);
    if res.len() < 2 { return None; }
    let mut px = vec![0u8; (t * t * 4) as usize];
    for i in 0..(t * t) as usize {
        let (n, b) = (&res[0][i * 4..i * 4 + 4], &res[1][i * 4..i * 4 + 4]);
        let a = 255 - (0..3).map(|k| (b[k] as i32 - n[k] as i32).clamp(0, 255)).min().unwrap();
        for k in 0..3 { px[i * 4 + k] = (n[k] as i32).min(a) as u8; }
        px[i * 4 + 3] = a as u8;
    }
    Some(Img { w: t as u32, h: t as u32, px })
}
unsafe fn icone_shell(nom: &str, t: i32) -> Option<Img> {
    let f: IShellItemImageFactory = SHCreateItemFromParsingName(&hs(nom), None).ok()?;
    let b = f.GetImage(SIZE { cx: t, cy: t }, SIIGBF_ICONONLY | SIIGBF_RESIZETOFIT).ok()?;
    let r = hbitmap_img(b);
    let _ = DeleteObject(b.into());
    // un carré plein signifie que la transparence a été perdue : mieux vaut l'autre méthode
    r.filter(|i| i.px.chunks_exact(4).any(|c| c[3] < 255))
}
unsafe fn icone_fichier(f: &str, t: i32) -> Option<Img> {
    let mut i = SHFILEINFOW::default();
    SHGetFileInfoW(&hs(f), Default::default(), Some(&mut i), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
    let r = hicon_img(i.hIcon, t);
    if !i.hIcon.is_invalid() { let _ = DestroyIcon(i.hIcon); }
    r
}
unsafe fn icone_fenetre(h: HWND, t: i32) -> Option<Img> {
    for w in [ICON_BIG as usize, 2, ICON_SMALL as usize] {
        let mut r = 0usize;
        SendMessageTimeoutW(h, WM_GETICON, WPARAM(w), LPARAM(0), SMTO_ABORTIFHUNG, 200, Some(&mut r));
        if r != 0 { return hicon_img(HICON(r as *mut _), t); }
    }
    let c = GetClassLongPtrW(h, GCLP_HICON);
    if c != 0 { hicon_img(HICON(c as *mut _), t) } else { None }
}

/// Icône en couleurs et sa version noir et blanc.
pub type Paire = Arc<(Img, Img)>;
type Demande = (String, i32, Vec<String>, isize, Option<&'static [[f32; 3]; 3]>);
/// Logos sans couleur d'origine : teintes données par Îlots (haut à gauche, bas à droite, fond).
const TEINTES: &[(&[&str], [[f32; 3]; 3])] = &[(&["zen", "zen browser"], [[95.0, 227.0, 210.0], [165.0, 125.0, 255.0], [27.0, 22.0, 64.0]])];
fn teinte(a: &Appli) -> Option<&'static [[f32; 3]; 3]> {
    if a.cle.starts_with("type:") { return None; }
    let n = [a.nom.to_lowercase(), a.epingle.as_ref().map(|e| radical(&e.exe).to_lowercase()).unwrap_or_default(), a.fens.first().map(|f| radical(&f.exe).to_lowercase()).unwrap_or_default()];
    TEINTES.iter().find(|t| n.iter().any(|x| t.0.contains(&x.as_str()))).map(|t| &t.1)
}
/// Chargées sur un autre fil, pour ne jamais bloquer l'affichage.
pub struct Icones { cache: Arc<Mutex<HashMap<(String, i32), Option<Paire>>>>, tx: Sender<Demande> }
impl Icones {
    pub fn new(reveil: impl Fn() + Send + 'static) -> Icones {
        let cache: Arc<Mutex<HashMap<(String, i32), Option<Paire>>>> = Default::default();
        let (tx, rx) = channel::<Demande>();
        let c = cache.clone();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            while let Ok((cle, t, src, h, teinte)) = rx.recv() {
                let i = src.iter().filter(|s| !s.is_empty()).find_map(|s| icone_shell(s, t)).or_else(|| if h != 0 { icone_fenetre(hw(h), t) } else { None })
                    .or_else(|| src.iter().filter(|s| s.contains(":\\")).find_map(|s| icone_fichier(s, t)));
                c.lock().unwrap().insert((cle, t), i.map(|i| Arc::new((teinte.map(|c| i.teinte(c)).unwrap_or_else(|| i.clone()), i.nb()))));
                reveil();
            }
        });
        Icones { cache, tx }
    }
    pub fn impose(&self, cle: &str, t: i32, i: Img) { let n = i.nb(); self.cache.lock().unwrap().insert((cle.into(), t), Some(Arc::new((i, n)))); }
    pub fn prend(&self, a: &Appli, t: i32) -> Option<Paire> {
        let k = (a.cle.clone(), t);
        let mut c = self.cache.lock().unwrap();
        if let Some(x) = c.get(&k) { return x.clone(); }
        c.insert(k, None);
        let mut s = vec![];
        if let Some(e) = &a.epingle { s.push(e.chemin.clone()); if !e.aumid.is_empty() { s.push(format!("shell:AppsFolder\\{}", e.aumid)); } if e.exe.contains('\\') { s.push(e.exe.clone()); } }
        let f = a.fens.first();
        if let Some(f) = f {
            if !f.aumid.is_empty() { s.push(format!("shell:AppsFolder\\{}", f.aumid)); }
            if !f.exe.to_lowercase().ends_with("applicationframehost.exe") { s.push(f.exe.clone()); }
        }
        let _ = self.tx.send((a.cle.clone(), t, s, f.map(|f| f.h).unwrap_or(0), teinte(a)));
        None
    }
}

/// Une fenêtre bloquée par sa boîte de dialogue ne répond pas : c'est la boîte qu'il faut montrer.
pub unsafe fn dialogue(h: HWND) -> HWND { let p = GetLastActivePopup(h); if p != h && IsWindowVisible(p).as_bool() { p } else { h } }
pub unsafe fn active(h: HWND) {
    if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
    let h = dialogue(h);
    if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
    if !SetForegroundWindow(h).as_bool() { SwitchToThisWindow(h, true); }
}
pub fn demarre(e: &Epingle) {
    if !e.chemin.is_empty() { lance(e.chemin.clone(), String::new()) }
    else if !e.aumid.is_empty() { lance(format!("shell:AppsFolder\\{}", e.aumid), String::new()) }
    else { lance(e.exe.clone(), String::new()) }
}
/// Épingle fabriquée à partir d'une appli ouverte.
pub fn epingle_de(a: &Appli) -> Option<Epingle> {
    let f = a.fens.first()?;
    // l'identifiant « AUMID » seul suffit pour les applis du Store ; ailleurs l'exe est plus sûr
    let store = f.aumid.contains('!');
    Some(Epingle { nom: a.nom.clone(), chemin: String::new(), exe: if store { String::new() } else { f.exe.clone() }, aumid: if store { f.aumid.clone() } else { String::new() }, groupe: String::new() })
}
