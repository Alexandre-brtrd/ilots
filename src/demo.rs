//! Rendu d'essai avec des données factices : `ilots.exe --demo dossier`.
use crate::applis::*;
use crate::config::{Config, Epingle};
use crate::gfx::*;
use crate::ia::*;
use crate::media::Morceau;
use crate::perf::*;
use crate::ui::Ui;
use crate::util::epoch;
use windows::Win32::Foundation::HWND;

fn icone(t: i32, n: usize) -> Img {
    let c = [(74, 144, 226), (240, 90, 60), (120, 200, 90), (250, 190, 40), (150, 90, 230), (30, 30, 34), (240, 240, 245), (20, 170, 160)][n % 8];
    let mut px = vec![0u8; (t * t * 4) as usize];
    let r = t as f32 / 2.0;
    for y in 0..t { for x in 0..t {
        let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
        let d = if n % 3 == 0 { (dx * dx + dy * dy).sqrt() - r + 0.5 } else { let q = (dx.abs() - r * 0.55).max(0.0).hypot((dy.abs() - r * 0.55).max(0.0)); q - r * 0.42 };
        let a = (0.5 - d).clamp(0.0, 1.0);
        let dedans = match n % 4 { 0 => dx.abs() < r * 0.18 || dy.abs() < r * 0.18, 1 => dx * dx + dy * dy < r * r * 0.2, 2 => (dx + dy).abs() < r * 0.3, _ => dy > dx.abs() - r * 0.4 && dy < r * 0.35 };
        let q = if dedans { (255, 255, 255) } else { c };
        let q = if dedans && n % 8 == 6 { (40, 40, 40) } else { q };
        let i = ((y * t + x) * 4) as usize;
        for (k, v) in [q.2, q.1, q.0].into_iter().enumerate() { px[i + k] = (v as f32 * a) as u8; }
        px[i + 3] = (a * 255.0) as u8;
    } }
    Img { w: t as u32, h: t as u32, px }
}
pub unsafe fn joue(cfg: Config, g: Gfx, menu: HWND, vign: HWND, alt: crate::bascule::Alt, ile: crate::ile::Ile, ic: Icones, dossier: &str, cree: unsafe fn() -> HWND) {
    let (tx, _rx) = std::sync::mpsc::channel();
    let mut m = Mesures { cpu: 23.0, ram: 46.0, ram_util: 14.7 * 1.0737e9, ram_tot: 32.0 * 1.0737e9, gpu: Some(8.0), vram: Some(2.1 * 1.0737e9), gpu_w: Some(34.0), gpu_deg: Some(41.0), cpu_w: Some(38.0), disque: Some(3.0), recu: 2.4e6, envoye: 180e3, reseau: Reseau::Wifi, signal: std::env::var("ILOTS_SIGNAL").ok().and_then(|s| s.parse().ok()).or(Some(2)), ..Default::default() };
    for i in 0..60 {
        let x = i as f32;
        m.h_cpu.push_back(22.0 + 14.0 * (x * 0.31).sin() * (x * 0.13).cos() + if i == 41 { 38.0 } else { 0.0 });
        m.h_ram.push_back(43.0 + x * 0.05);
        m.h_gpu.push_back(8.0 + 6.0 * (x * 0.5).sin().abs());
    }
    m.top = [("opera.exe", 6.2, 1900), ("Code.exe", 4.1, 1240), ("Discord.exe", 1.3, 610), ("Spotify.exe", 0.8, 390), ("obs64.exe", 0.4, 320)].iter().map(|x| (x.0.to_string(), x.1, x.2 * 1048576)).collect();
    let t = epoch();
    let f = |n: &str, p: f32, r: i64| Fenetre { nom: n.into(), pct: Some(p), raz: Some(t + r) };
    let ias = vec![
        Usage { nom: "Claude".into(), fenetres: vec![f("5 heures", 42.0, 8040), f("7 jours", 63.0, 260_000)], releve: Some(t - 340), tokens: Some((1_840_000, 96_000)), ouvrir: "x".into(), aide: String::new(), note: "Chat, Cowork et Code réunis".into() },
        Usage { nom: "Autre IA".into(), fenetres: vec![f("Aujourd’hui", 17.0, 30_000)], releve: Some(t - 20), tokens: None, ouvrir: "x".into(), aide: String::new(), note: String::new() },
    ];
    let mo = Morceau { titre: std::env::var("ILOTS_TITRE").map(|t| t.replace("_", " ")).unwrap_or("Midnight City".into()), artiste: "M83".into(), appli: "Spotify.exe".into(), joue: true, pos: 97.0, duree: 243.0, releve: None, pochette: Some((77, std::sync::Arc::new(icone(128, 4)))) };
    let mut u = Ui::new(cfg, false, g, menu, vign, alt, ile, ic, (std::sync::Arc::new(std::sync::Mutex::new(m)), Default::default()), std::sync::Arc::new(std::sync::Mutex::new(ias)), (std::sync::Arc::new(std::sync::Mutex::new(Some(mo))), tx), (std::sync::Arc::new(std::sync::Mutex::new(crate::rapides::Etat { wifi: Some(true), bluetooth: Some(true), sombre: true, luminosite: Some(70), reseau: "Réseau maison".into() })), std::sync::mpsc::channel().0));
    u.son = Some((0.64, false));
    u.batterie = Some(crate::ui::Batterie { pct: 78, secteur: true, charge: true, watts: Some(46.3), temps: Some(2460) });
    u.ajuste_ecrans(cree);
    let fen = |i: isize, t: &str| Fen { h: 90000 + i, titre: t.into(), exe: String::new(), aumid: String::new(), ecran: 0 };
    let a = |n: &str, e: bool, f: Vec<Fen>| Appli { cle: n.into(), nom: n.into(), epingle: e.then(|| Epingle { nom: n.into(), ..Default::default() }), fens: f };
    u.ep = vec![a("Opera", true, vec![fen(1, "Accueil")]), a("Explorateur", true, vec![]), a("VS Code", true, vec![fen(2, "main.rs"), fen(3, "ui.rs")]), a("Discord", true, vec![fen(4, "Discord")]), a("Steam", true, vec![])];
    u.ouv = vec![a("Bloc-notes", false, vec![fen(5, "Notes de cours"), fen(6, "45 % terminé - photos.zip")]), a("Spotify", false, vec![fen(7, "Midnight City")]), a("OBS", false, vec![fen(8, "OBS")])];
    for i in [3, 4] { u.ep[i].epingle.as_mut().unwrap().groupe = "Jeux".into(); }
    for a in u.ep.iter_mut().chain(u.ouv.iter_mut()) { let e = format!("C:\\{}.exe", a.nom); for f in &mut a.fens { f.exe = e.clone(); } }
    u.actif = 90002;
    u.tourne.insert("Steam".into());
    u.clignote.insert(90004);
    let px = (24.0 * u.cfg.hauteur / 48.0 * u.barres[0].ech).round() as i32;
    for (i, x) in u.ep.iter().chain(&u.ouv).enumerate() { u.ic.impose(&x.cle, px, icone(px, i)); }
    *u.catalogue.lock().unwrap() = ["Bloc-notes", "Calculatrice", "Discord", "Éditeur vidéo", "Excel", "Horloge", "Microsoft Store", "Opera", "Outlook", "Paint", "Photos", "Steam"].iter().map(|n| Epingle { nom: n.to_string(), aumid: format!("{n}!x"), ..Default::default() }).collect();
    u.cfg.epingles = Some(vec![Epingle { nom: "Opera".into(), aumid: "Opera!x".into(), ..Default::default() }]);
    let c = u.catalogue.lock().unwrap().clone();
    let r = |n: &str, h: i64| (Epingle { nom: n.into(), chemin: format!("C:\\{n}"), ..Default::default() }, epoch() - h * 60);
    *u.recents.lock().unwrap() = crate::recents::Recents { applis: c.into_iter().skip(1).take(8).collect(), dossiers: vec![r("Téléchargements", 4), r("INF1040", 70), r("Projets", 1500), r("Captures", 4000)], fichiers: vec![r("Rapport robot marin.docx", 4), r("plan.pdf", 70), r("notes.txt", 1600), r("budget.xlsx", 9000)], lu: true };
    use crate::presse::{Genre, Item};
    let it = |id: u64, genre: Genre, t: &str, d: &str, s: i64, mini: Option<Img>| Item { id, genre, titre: t.into(), detail: d.into(), quand: epoch() - s, mini: mini.map(std::sync::Arc::new), fichier: if genre == Genre::Fichiers { format!("C:\\{t}") } else { String::new() } };
    let mut px = vec![];
    for y in 0..99u32 { for x in 0..176u32 { px.extend([(90 + y) as u8, (40 + x / 2) as u8, (x + y / 2).min(255) as u8, 255]); } }
    crate::presse::impose(vec![it(1, Genre::Texte, "https://github.com/exemple/projet", "Lien", 20, None), it(2, Genre::Image, "Image", "1920 × 1080", 190, Some(Img { w: 176, h: 99, px })), it(3, Genre::Texte, "Bonjour, voici le compte rendu de la réunion de mardi avec les points à revoir", "4 lignes", 900, None), it(4, Genre::Fichiers, "Rapport robot marin.docx", "Fichier", 4000, None)]);
    crate::activites::impose("discord", "discord", 3);
    u.demo(dossier);
}
