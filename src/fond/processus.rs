//! Boucle du sous-processus des fonds, et ses essais.
use super::{atelier::*, galerie, moteur::*, source::*};
use super::biblio::*;
use crate::socle::fichiers::*;
use crate::systeme::nos_fenetres::*;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Fichiers reçus d'Îlots, ouverts juste après avoir répondu.
pub static RECUS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
pub unsafe extern "system" fn p_lien(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_FOND => ordre(w.0),
        WM_COPYDATA => {
            let d = &*(l.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT);
            if d.cbData < 2 || d.cbData > 1 << 16 || d.lpData.is_null() { return LRESULT(0); }
            RECUS.lock().unwrap().push(String::from_utf16_lossy(std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2)));
            // on répond d'abord : ouvrir une vidéo prend du temps, et la barre attend
            let _ = PostMessageW(Some(h), WM_FOND, WPARAM(DEPOSE), LPARAM(0));
            return LRESULT(1);
        }
        WM_TIMER => {
            let (p, i) = atelier(|a| if a.actif { (a.pause, a.ips) } else { (4, 0) }).unwrap_or((0, 0));
            poste(CLASSE_CENTRE, WM_FOND_ETAT, p as usize, i as isize);
        }
        WM_POWERBROADCAST => {
            if w.0 as u32 == PBT_POWERSETTINGCHANGE && l.0 != 0 {
                let s = &*(l.0 as *const windows::Win32::System::Power::POWERBROADCAST_SETTING);
                if s.PowerSetting == windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE {
                    let e = s.Data[0] == 0;
                    atelier(|a| { a.eteint = e; a.vu = Instant::now() - Duration::from_secs(5); });
                }
            }
            return LRESULT(1);
        }
        WM_CLOSE => quitte(),
        // annulée (w vaut 0), la fermeture de session ne nous concerne plus
        WM_ENDSESSION if w.0 != 0 => quitte(),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
unsafe fn quitte() { atelier(|a| a.active(false)); PostQuitMessage(0); }
pub unsafe fn ordre(o: usize) {
    match o {
        ACTIVE => { atelier(|a| a.active(true)); }
        ARRETE => { atelier(|a| a.active(false)); if !galerie::ouverte() { PostQuitMessage(0); } }
        SUIVANT | PRECEDENT => { atelier(|a| { a.b.avance(if o == SUIVANT { 1 } else { -1 }); a.b.ecrit(); a.choisit(); a.sale = true; }); }
        GALERIE => galerie::ouvre(),
        REPEINT => { recolte(); galerie::rafraichit(); return; }
        DEPOSE => { let l = std::mem::take(&mut *RECUS.lock().unwrap()); if !l.is_empty() { depose(&l); } return; }
        // une fenêtre a changé de forme : on regarde tout de suite s'il faut s'arrêter ou repartir
        REGARDE => { atelier(|a| a.vu = Instant::now() - Duration::from_secs(5)); return; }
        SOURIS => { atelier(|a| { a.b.souris = !a.b.souris; a.b.ecrit(); a.repeint(); }); }
        _ => {}
    }
    galerie::rafraichit();
}
/// Téléchargements terminés : ils entrent dans la bibliothèque, et le dernier devient le fond.
pub unsafe fn recolte() {
    for (f, nom, credit, v) in galerie::finis() { adopte(&f, &nom, &credit, v.as_ref()); }
}
/// Le processus enfant : `--fond <pid du parent> <ordre> [fichiers]`.
pub unsafe fn processus(args: &[String]) {
    let verrou = CreateMutexW(None, true, w!("Local\\IlotsFondUnique"));
    // Îlots vient d'être relancé : les fonds d'avant finissent de se fermer, on prend la suite
    if GetLastError() == ERROR_ALREADY_EXISTS && !verrou.is_ok_and(|v| matches!(WaitForSingleObject(v, 15_000), WAIT_OBJECT_0 | WAIT_ABANDONED)) { return; }
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    // le fond passe après tout le reste
    let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    let hi: HINSTANCE = GetModuleHandleW(None).unwrap().into();
    for (n, p) in [(CLASSE_TOILE, p_toile as unsafe extern "system" fn(_, _, _, _) -> _), (CLASSE_FOND, p_lien), (CLASSE_GALERIE, galerie::p_galerie)] {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(p), hInstance: hi, lpszClassName: n, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), style: CS_DBLCLKS,
            ..Default::default()
        });
    }
    let m = match Moteur::new() { Ok(m) => m, Err(e) => { journal(&format!("fonds animés : Direct3D indisponible : {e}")); return; } };
    let parent = args.first().and_then(|p| p.parse().ok()).and_then(|p| OpenProcess(PROCESS_SYNCHRONIZE, false, p).ok()).unwrap_or_default();
    pose_atelier(Atelier::neuf(Biblio::lit(), m, parent));
    if let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASSE_FOND, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi), None) {
        SetTimer(Some(h), T_SEUL, 1000, None);
        let _ = windows::Win32::System::Power::RegisterPowerSettingNotification(
            HANDLE(h.0), &windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE
        );
    }
    if args.len() > 2 { depose(&args[2..]); } else { ordre(args.get(1).and_then(|o| o.parse().ok()).unwrap_or(ACTIVE)); }
    let reveil = CreateWaitableTimerExW(
        None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0
    ).or_else(|_| CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0)).unwrap_or_default();
    let mut msg = MSG::default();
    loop {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT { atelier(|a| a.active(false)); let _ = MFShutdown(); return; }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let attente = atelier(|a| {
            if !a.parent_proc.is_invalid() && WaitForSingleObject(a.parent_proc, 0) == WAIT_OBJECT_0 { a.active(false); PostQuitMessage(0); return 0.0; }
            if a.vu.elapsed().as_millis() > if a.pause > 0 { 950 } else { 450 } { a.vu = Instant::now(); a.surveille(); }
            if a.depuis.elapsed().as_millis() >= 1000 {
                a.ips = (a.images as f32 / a.depuis.elapsed().as_secs_f32()).round() as u32;
                a.images = 0;
                a.depuis = Instant::now();
            }
            // en pause : on ne se réveille que pour regarder si la voie est libre
            if !a.actif || a.pause > 0 { a.der = Instant::now(); a.anime = a.der; return if a.vu.elapsed().as_secs() >= 4 { 0.001 } else { 0.5 }; }
            let pas = a.cadence();
            let e = a.der.elapsed().as_secs_f64();
            if e + 0.0008 >= pas {
                // l'échéance avance d'un pas exact : les petits retards de réveil ne s'additionnent plus
                let prevue = a.der + Duration::from_secs_f64(pas);
                a.der = if e < 2.0 * pas { prevue } else { Instant::now() };
                let dt = a.anime.elapsed().as_secs_f64().min(0.25);
                a.anime = Instant::now();
                a.image(dt);
            }
            (pas - a.der.elapsed().as_secs_f64()).max(0.0005)
        }).unwrap_or(0.01);
        if atelier(|a| std::mem::take(&mut a.sale)).unwrap_or(false) { galerie::rafraichit(); }
        galerie::travaille();
        let q = -((attente * 1e7) as i64).max(1);
        let _ = SetWaitableTimer(reveil, &q, 0, None, None, false);
        MsgWaitForMultipleObjects(Some(&[reveil]), false, 600, QS_ALLINPUT);
    }
}
/// Essais : chaque fond rendu dans un fichier.
pub unsafe fn essai(dossier: &str, fichiers: &[String]) {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let mut m = match Moteur::new() { Ok(m) => m, Err(e) => { println!("moteur : {e}"); return; } };
    let mut b = Biblio { liste: vec![], ..Default::default() };
    for (c, n) in ASCII.iter().map(|a| (a.cle, a.nom)).chain(SCENES) {
        b.liste.push(Fond { chemin: format!("scene:{c}"), nom: n.into(), ondes: false, parallaxe: false, ..Default::default() });
    }
    for f in fichiers { println!("ajout {f} : {:?}", b.ajoute(f)); }
    let mut so = Souris { x: 0.62, y: 0.45, la: 1.0, ..Default::default() };
    so.gouttes[0] = [0.8, 0.5, 0.45, 1.9]; so.gouttes[1] = [1.3, 0.35, 0.25, 0.7];
    for i in 0..16 { let a = i as f32 * 0.12; so.queue[i] = [1.1 + a.cos() * 0.3, 0.45 + a.sin() * 0.3, 0.01 + i as f32 * 0.05, 0.0]; }
    for (i, f) in b.liste.iter().enumerate() {
        let mut s = match m.ouvre(f) { Ok(s) => s, Err(e) => { println!("{i} {} : {e}", f.nom); continue; } };
        let t0 = Instant::now();
        let mut n = 0;
        while t0.elapsed().as_secs_f32() < 1.2 {
            match m.anime(&mut s, f, 0.033, 0.0) { Ok(true) => n += 1, Ok(false) => {} Err(e) => { println!("{i} {} : {e}", f.nom); break; } }
            std::thread::sleep(Duration::from_millis(33));
        }
        s.t = 21.0;
        let f = Fond { trainee: i > 11, ..f.clone() };
        match m.cliche(&s, &f, 960, 540, &so) {
            Ok(px) => {
                let mut o = 960u32.to_le_bytes().to_vec();
                o.extend(540u32.to_le_bytes());
                o.extend(px);
                let _ = std::fs::write(format!("{dossier}/fond{i}.bgra"), o);
                println!("{i} {} : ok, {n} images", f.nom);
            }
            Err(e) => println!("{i} {} : {e}", f.nom)
        }
    }
    if crate::dessin::essais::survols() { galerie::demo(dossier, &mut Atelier::neuf(b, m, HANDLE::default())); }
}
/// Essais d'un fond ASCII en cours d'écriture. Le fichier commence par `//@palette r g b r g b r g b halo`.
pub unsafe fn essai_ascii(fichier: &str, dossier: &str, l: u32, h: u32, instants: &[f64]) {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let Ok(corps) = std::fs::read_to_string(fichier) else { println!("fichier introuvable"); return };
    let p: Vec<f32> = corps.lines().find_map(|l| l.strip_prefix("//@palette")).unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if p.len() != 10 { println!("palette : 10 nombres attendus, {} lus", p.len()); return; }
    let m = match Moteur::new() { Ok(m) => m, Err(e) => { println!("moteur : {e}"); return; } };
    let code = format!(
        "{ASCII_BASE}\n{}\n#line 1\n{corps}\nfloat4 ps(E e) : SV_Target {{ ici = e.pos.xy; o = 0; dessin(); return o; }}",
        morceau(include_str!("../ascii.hlsl"), "commun").unwrap()
    );
    let b = match compile(
        &code, s!("ps"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL1 | D3DCOMPILE_IEEE_STRICTNESS
    ) { Ok(b) => b, Err(e) => { println!("ERREUR HLSL : {e}"); return; } };
    let n = std::path::Path::new(fichier).file_stem().unwrap().to_string_lossy().to_string();
    let _ = std::fs::write(format!("{dossier}/{n}.cso"), &b);
    let mut ps = None;
    if let Err(e) = m.d.CreatePixelShader(&b, None, Some(&mut ps)) { println!("refusé : {e}"); return; }
    let a: &'static Ascii = Box::leak(Box::new(Ascii {
        cle: "", nom: "", c: [[p[0], p[1], p[2]], [p[3], p[4], p[5]], [p[6], p[7], p[8]]], halo: p[9], vignette: &[], pret: &[]
    }));
    let f = Fond { parallaxe: false, ondes: false, ..Default::default() };
    let mut s = Source {
        chemin: String::new(), g: Genre::Ascii(ps.unwrap(), a), tex: None, arretee: false, t: 0.0, mur: 0.0, pas: -1.0, fige: 0.0, neuve: true,
        vit: -1.0, vol: -1.0, vue: true
    };
    for t in instants {
        s.t = t - 20.0;
        let d = Instant::now();
        match m.cliche(&s, &f, l, h, &Souris::default()) {
            Ok(px) => {
                let mut o = l.to_le_bytes().to_vec();
                o.extend(h.to_le_bytes());
                o.extend(px);
                let _ = std::fs::write(format!("{dossier}/{n}_{t}.bgra"), o);
                println!("{n} à {t} s : ok ({} ms, processeur seul)", d.elapsed().as_millis());
            }
            Err(e) => println!("{t} : {e}")
        }
    }
}
