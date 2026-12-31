//! Icônes des applis, chargées à part pour ne jamais faire attendre la barre.
use super::*;
use crate::socle::formats::*;
use crate::systeme::image::Img;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Icône en couleurs et sa version noir et blanc.
pub type Paire = Arc<(Img, Img)>;
pub type Demande = (String, i32, Vec<String>, isize, Option<&'static [[f32; 3]; 3]>);
/// Logos sans couleur d'origine : teintes données par Îlots (haut à gauche, bas à droite, fond).
pub const TEINTES: &[(&[&str], [[f32; 3]; 3])] = &[(&["zen", "zen browser"], [[95.0, 227.0, 210.0], [165.0, 125.0, 255.0], [27.0, 22.0, 64.0]])];
pub fn teinte(a: &Appli) -> Option<&'static [[f32; 3]; 3]> {
    if a.cle.starts_with("type:") { return None; }
    let n = [
        a.nom.to_lowercase(), a.epingle.as_ref().map(|e| radical(&e.exe).to_lowercase()).unwrap_or_default(),
        a.fens.first().map(|f| radical(&f.exe).to_lowercase()).unwrap_or_default()
    ];
    TEINTES.iter().find(|t| n.iter().any(|x| t.0.contains(&x.as_str()))).map(|t| &t.1)
}
pub unsafe fn icone_shell(nom: &str, t: i32) -> Option<Img> {
    let f: IShellItemImageFactory = SHCreateItemFromParsingName(&hs(nom), None).ok()?;
    let b = f.GetImage(SIZE { cx: t, cy: t }, SIIGBF_ICONONLY | SIIGBF_RESIZETOFIT).ok()?;
    let r = hbitmap_img(b, true);
    let _ = DeleteObject(b.into());
    // un carré plein signifie que la transparence a été perdue : mieux vaut l'autre méthode
    r.filter(|i| i.px.chunks_exact(4).any(|c| c[3] < 255))
}
pub unsafe fn icone_fichier(f: &str, t: i32) -> Option<Img> {
    let mut i = SHFILEINFOW::default();
    SHGetFileInfoW(&hs(f), Default::default(), Some(&mut i), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
    let r = hicon_img(i.hIcon, t);
    if !i.hIcon.is_invalid() { let _ = DestroyIcon(i.hIcon); }
    r
}
pub unsafe fn icone_fenetre(h: HWND, t: i32) -> Option<Img> {
    for w in [ICON_BIG as usize, 2, ICON_SMALL as usize] {
        let mut r = 0usize;
        SendMessageTimeoutW(h, WM_GETICON, WPARAM(w), LPARAM(0), SMTO_ABORTIFHUNG, 200, Some(&mut r));
        if r != 0 { return hicon_img(HICON(r as *mut _), t); }
    }
    let c = GetClassLongPtrW(h, GCLP_HICON);
    if c != 0 { hicon_img(HICON(c as *mut _), t) } else { None }
}
/// Chargées sur un autre fil, pour ne jamais bloquer l'affichage.
pub struct Icones { pub cache: Arc<Mutex<HashMap<(String, i32), Option<Paire>>>>, pub tx: Sender<Demande> }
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
        if let Some(e) = &a.epingle {
            s.push(e.chemin.clone());
            if !e.aumid.is_empty() { s.push(format!("shell:AppsFolder\\{}", e.aumid)); }
            if e.exe.contains('\\') { s.push(e.exe.clone()); }
        }
        let f = a.fens.first();
        if let Some(f) = f {
            if !f.aumid.is_empty() { s.push(format!("shell:AppsFolder\\{}", f.aumid)); }
            if !f.exe.to_lowercase().ends_with("applicationframehost.exe") { s.push(f.exe.clone()); }
        }
        let _ = self.tx.send((a.cle.clone(), t, s, f.map(|f| f.h).unwrap_or(0), teinte(a)));
        None
    }
}
