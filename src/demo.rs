//! Rendu d'essai avec des données factices : `ilots.exe --demo dossier`.
//! Chaque état devient une image ; avec `ILOTS_SURVOLS`, la souris passe aussi sur chaque zone.
use crate::socle::{config::*, formats::*};
use crate::systeme::image::Img;
use crate::applis::*;
use crate::releves::{
    activites, ia::*, lien_fond::Cout, media::Morceau, menage::Ligne, meteo, notifs::Notif, pc::Batterie, perf::*, presse, rapides,
    recherche::Recents, sansfil, Contexte
};
use crate::dessin::{controles::*, essais::*, gfx::*};
use crate::barre::{Prise, Zone};
use crate::menus::{Action, Contenu, Etape, Lanceur, Menage};
use crate::ile::{Bilan, Decompte, FOND, METEO, NOTIFS, POMO, Phase, Pomo, REGLAGES, Signe, Vue};
use crate::app::Ui;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::{Foundation::HWND, Graphics::Gdi::GdiFlush};

/// Une icône colorée, différente pour chaque `n`.
fn icone(t: i32, n: usize) -> Img {
    let c = [(74, 144, 226), (240, 90, 60), (120, 200, 90), (250, 190, 40), (150, 90, 230), (30, 30, 34), (240, 240, 245), (20, 170, 160)][n % 8];
    let mut px = vec![0u8; (t * t * 4) as usize];
    let r = t as f32 / 2.0;
    for y in 0..t { for x in 0..t {
        let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
        let d = if n % 3 == 0 { (dx * dx + dy * dy).sqrt() - r + 0.5 } else {
            let q = (dx.abs() - r * 0.55).max(0.0).hypot((dy.abs() - r * 0.55).max(0.0));
            q - r * 0.42
        };
        let a = (0.5 - d).clamp(0.0, 1.0);
        let dedans = match n % 4 {
            0 => dx.abs() < r * 0.18 || dy.abs() < r * 0.18,
            1 => dx * dx + dy * dy < r * r * 0.2,
            2 => (dx + dy).abs() < r * 0.3,
            _ => dy > dx.abs() - r * 0.4 && dy < r * 0.35
        };
        let q = if dedans { (255, 255, 255) } else { c };
        let q = if dedans && n % 8 == 6 { (40, 40, 40) } else { q };
        let i = ((y * t + x) * 4) as usize;
        for (k, v) in [q.2, q.1, q.0].into_iter().enumerate() { px[i + k] = (v as f32 * a) as u8; }
        px[i + 3] = (a * 255.0) as u8;
    } }
    Img { w: t as u32, h: t as u32, px }
}
const GO: f64 = 1.0737e9;
fn mesures() -> Mesures {
    let signal = std::env::var("ILOTS_SIGNAL").ok().and_then(|s| s.parse().ok()).or(Some(2));
    let mut m = Mesures {
        cpu: 23.0, ram: 46.0, ram_util: 14.7 * GO, ram_tot: 32.0 * GO, gpu: Some(8.0), vram: Some(2.1 * GO), gpu_w: Some(34.0), gpu_deg: Some(41.0),
        cpu_w: Some(38.0), disque: Some(3.0), recu: 2.4e6, envoye: 180e3, reseau: Reseau::Wifi, signal, ..Default::default()
    };
    for i in 0..60 {
        let x = i as f32;
        m.h_cpu.push_back(22.0 + 14.0 * (x * 0.31).sin() * (x * 0.13).cos() + if i == 41 { 38.0 } else { 0.0 });
        m.h_ram.push_back(43.0 + x * 0.05);
        m.h_gpu.push_back(8.0 + 6.0 * (x * 0.5).sin().abs());
    }
    m.top = [
        ("opera.exe", 6.2, 1900), ("Code.exe", 4.1, 1240), ("Discord.exe", 1.3, 610), ("Spotify.exe", 0.8, 390), ("obs64.exe", 0.4, 320)
    ].iter().map(|x| (x.0.to_string(), x.1, x.2 * 1048576)).collect();
    m
}
fn usages() -> Vec<Usage> {
    let t = epoch();
    let f = |n: &str, p: f32, r: i64| Fenetre { nom: n.into(), pct: Some(p), raz: Some(t + r) };
    let u = |nom: &str, fenetres, il_y_a, tokens, note: &str| Usage {
        nom: nom.into(), fenetres, releve: Some(t - il_y_a), tokens, ouvrir: "x".into(), aide: String::new(), note: note.into()
    };
    vec![
        u("Claude", vec![f("5 heures", 42.0, 8040), f("7 jours", 63.0, 260_000)], 340, Some((1_840_000, 96_000)), "Chat, Cowork et Code réunis"),
        u("Autre IA", vec![f("Aujourd’hui", 17.0, 30_000)], 20, None, ""),
    ]
}
/// Applis épinglées, puis ouvertes.
fn applis() -> (Vec<Appli>, Vec<Appli>) {
    let a = |n: &str, e: bool, g: &str, f: &[(isize, &str)]| Appli {
        cle: n.into(), nom: n.into(), epingle: e.then(|| Epingle { nom: n.into(), groupe: g.into(), ..Default::default() }),
        fens: f.iter().map(|(i, t)| Fen { h: 90000 + i, titre: t.to_string(), exe: format!("C:\\{n}.exe"), aumid: String::new(), ecran: 0 }).collect(),
    };
    (
        vec![
            a("Opera", true, "", &[(1, "Accueil")]), a("Explorateur", true, "", &[]), a("VS Code", true, "", &[(2, "main.rs"), (3, "ui.rs")]),
            a("Discord", true, "Jeux", &[(4, "Discord")]), a("Steam", true, "Jeux", &[])
        ],
        vec![
            a("Bloc-notes", false, "", &[(5, "Notes de cours"), (6, "45 % terminé - photos.zip")]), a("Spotify", false, "", &[(7, "Midnight City")]),
            a("OBS", false, "", &[(8, "OBS")])
        ],
    )
}
fn copies() -> Vec<presse::Item> {
    use presse::{Genre, Item};
    let it = |id: u64, genre: Genre, t: &str, d: &str, s: i64, mini: Option<Img>| Item {
        id, genre, titre: t.into(), detail: d.into(), quand: epoch() - s, mini: mini.map(Arc::new),
        fichier: if genre == Genre::Fichiers { format!("C:\\{t}") } else { String::new() },
    };
    let mut px = vec![];
    for y in 0..99u32 { for x in 0..176u32 { px.extend([(90 + y) as u8, (40 + x / 2) as u8, (x + y / 2).min(255) as u8, 255]); } }
    vec![
        it(1, Genre::Texte, "https://github.com/exemple/projet", "Lien", 20, None),
        it(2, Genre::Image, "Image", "1920 × 1080", 190, Some(Img { w: 176, h: 99, px })),
        it(3, Genre::Texte, "Bonjour, voici le compte rendu de la réunion de mardi avec les points à revoir", "4 lignes", 900, None),
        it(4, Genre::Fichiers, "Rapport robot marin.docx", "Fichier", 4000, None),
    ]
}
fn sans_fil(e: &mut sansfil::Etat) {
    use sansfil::{Appareil as A, Genre::*, Reseau as N};
    e.appareils = vec![
        A::essai("WH-1000XM5", Casque, true, Some(80), true), A::essai("MX Master 3S", Souris, true, Some(55), false),
        A::essai("Enceinte JBL Flip", Casque, false, None, true),
        A::essai("Manette sans fil Xbox", Manette, false, None, false), A::essai("Clavier Keychron", Clavier, false, None, false),
        A::essai("iPhone", Telephone, false, None, false),
    ];
    e.proches = vec![("x".into(), "Galaxy Buds".into())];
    e.reseaux = vec![
        N::essai("Réseau maison", 92, true, true, true), N::essai("Livebox-4F20", 71, true, false, false), N::essai("eduroam", 48, true, false, true),
        N::essai("Café gratuit", 30, false, false, false), N::essai("Freebox-A1", 12, true, false, false),
    ];
}
fn temps() -> meteo::Temps {
    let heures = [(0, true), (2, true), (3, true), (45, true), (63, false), (95, false), (0, false)];
    let jours = [3, 2, 0, 80, 85, 95];
    meteo::Temps {
        temp: -4.2, ressenti: -9.6, humidite: 80, vent: 18.0, code: 73, jour: true,
        heures: heures.iter().enumerate().map(|(i, c)| meteo::Heure {
            h: format!("{} h", 12 + i * 2), temp: -4.0 + i as f64, code: c.0, jour: c.1, pluie: i as i64 * 12
        }).collect(),
        jours: jours.iter().enumerate().map(|(i, c)| meteo::Jour { date: (2026, 12, 27 + i as i32), code: *c, max: i as f64, min: i as f64 - 7.0 }).collect(),
    }
}
/// Remplit l'état de données factices.
unsafe fn garnit(u: &mut Ui) {
    let titre = std::env::var("ILOTS_TITRE").map(|t| t.replace('_', " ")).unwrap_or("Midnight City".into());
    let r = &mut u.releves;
    *r.perf.lock().unwrap() = mesures();
    *r.ia.lock().unwrap() = usages();
    *r.media.lock().unwrap() = Some(Morceau {
        titre, artiste: "M83".into(), appli: "Spotify.exe".into(), joue: true, pos: 97.0, duree: 243.0, releve: None,
        pochette: Some((77, Arc::new(icone(128, 4))))
    });
    *r.rapides.lock().unwrap() = rapides::Etat { wifi: Some(true), bluetooth: Some(true), sombre: true, luminosite: Some(70), reseau: "Réseau maison".into() };
    r.son = Some((0.64, false));
    r.batterie = Some(Batterie { pct: 78, secteur: true, charge: true, watts: Some(46.3), temps: Some(2460) });
    let noms = [
        "Bloc-notes", "Calculatrice", "Discord", "Éditeur vidéo", "Excel", "Horloge", "Microsoft Store", "Opera", "Outlook", "Paint", "Photos",
        "Steam"
    ];
    let c: Vec<Epingle> = noms.iter().map(|n| Epingle { nom: n.to_string(), aumid: format!("{n}!x"), ..Default::default() }).collect();
    let f = |n: &str, h: i64| (Epingle { nom: n.into(), chemin: format!("C:\\{n}"), ..Default::default() }, epoch() - h * 60);
    *r.recents.lock().unwrap() = Recents {
        applis: c.iter().skip(1).take(8).cloned().collect(),
        dossiers: vec![f("Téléchargements", 4), f("INF1040", 70), f("Projets", 1500), f("Captures", 4000)],
        fichiers: vec![f("Rapport robot marin.docx", 4), f("plan.pdf", 70), f("notes.txt", 1600), f("budget.xlsx", 9000)], lu: true,
    };
    *r.catalogue.lock().unwrap() = c;
    u.cfg.epingles = Some(vec![Epingle { nom: "Opera".into(), aumid: "Opera!x".into(), ..Default::default() }]);
    (u.applis.ep, u.applis.ouv) = applis();
    u.applis.actif = 90002;
    u.applis.tourne.insert("Steam".into());
    u.applis.clignote.insert(90004);
    let px = (24.0 * u.cfg.hauteur / 48.0 * u.barres[0].ech).round() as i32;
    for (i, x) in u.applis.toutes().enumerate() { u.icones.impose(&x.cle, px, icone(px, i)); }
    presse::impose(copies());
    activites::impose("discord", "discord", 3);
}

pub unsafe fn joue(mut u: Ui, d: &str) {
    u.ajuste_ecrans();
    garnit(&mut u);
    u.demo_barres(d);
    sans_fil(&mut u.releves.sansfil.lock().unwrap());
    u.demo_menus(d);
    u.demo_alt(&format!("{d}/menu_alt.bgra"));
    u.demo_reseau(d);
    if survols() { u.demo_etats(d); }
    u.demo_ile(d);
    u.demo_repos(d);
}
impl Ui {
    unsafe fn image_barre(&mut self, i: usize, f: &str) {
        self.barres[i].empreinte = 0;
        self.dessine_barre(i);
        ecrit_image(self.barres[i].s.as_mut().unwrap(), f);
    }
    unsafe fn demo_barres(&mut self, d: &str) {
        for i in 0..self.barres.len() {
            self.barres[i].visible = true;
            for (teinte, n) in [(None, "barre"), (Some((31, 31, 31)), "barre_assortie")] {
                self.barres[i].bande.impose(teinte);
                self.image_barre(i, &format!("{d}/{n}{i}.bgra"));
            }
            self.barres[i].bande.impose(None);
        }
    }

    // ---- menus ----
    /// Une image du menu ouvert, et de chaque zone survolée.
    unsafe fn image_menu(&mut self, d: &str, n: &str) {
        self.dessine_menu(true);
        ecrit_image(self.menu.s.as_mut().unwrap(), &format!("{d}/menu_{n}.bgra"));
        self.survole_menu(d, n);
    }
    /// La souris passe sur chaque zone du menu. Une image par zone, et la liste de ce que chacune fait.
    unsafe fn survole_menu(&mut self, d: &str, n: &str) {
        if !survols() { return; }
        let avant = self.survol.souris;
        ecrit_zones(d, &format!("menu_{n}"), &self.menu.zones.0, R::new(OMBRE, OMBRE, self.menu.w - 2.0 * OMBRE, self.menu.h - 2.0 * OMBRE));
        let mut l: Vec<R> = self.menu.zones.0.iter().map(|z| z.0).collect();
        let mut i = 0;
        while i < l.len() {
            let c = l[i];
            i += 1;
            self.vise_menu(c.cx(), c.cy());
            self.dessine_menu(true);
            ecrit_image(self.menu.s.as_mut().unwrap(), &format!("{d}/survols/menu_{n}_{:.0}_{:.0}.bgra", c.cx(), c.cy()));
            // des zones n'apparaissent qu'au survol
            for (r, a) in self.menu.zones.0.clone() {
                if !l.iter().any(|x| (x.cx(), x.cy()) == (r.cx(), r.cy())) { println!("survol menu_{n} {:.1} {:.1} {a:?}", r.cx(), r.cy()); l.push(r); }
            }
        }
        self.survol.souris = avant;
        self.dessine_menu(true);
    }
    fn vise_menu(&mut self, x: f32, y: f32) { self.survol.souris = (self.menu.x + (x * self.menu.ech) as i32, self.menu.y + (y * self.menu.ech) as i32); }
    fn vise_barre(&mut self, x: f32, y: f32) { let b = &self.barres[0]; self.survol.souris = (b.x + (x * b.ech) as i32, b.y + (y * b.ech) as i32); }
    unsafe fn demo_menus(&mut self, d: &str) {
        let mut l = vec![
            Zone::Groupe("Jeux".into()), Zone::Demarrer, Zone::Recherche, Zone::Ajouter, Zone::Perf, Zone::Ia, Zone::Musique, Zone::Presse,
            Zone::Heure, Zone::Son,
            Zone::Reseau, Zone::Batterie, Zone::Cachees, Zone::Controle, Zone::Reglages,
        ];
        l.extend(self.applis.ouv.first().map(|a| Zone::Ouverte(a.cle.clone())));
        for z in l {
            let n = format!("{z:?}").split('(').next().unwrap().to_lowercase();
            self.survol.sur = Some((0, z.clone(), Instant::now()));
            if let Some(r) = self.barres[0].zones.place(&z) { self.vise_barre(r.cx(), r.cy() - 8.0); }
            self.image_barre(0, &format!("{d}/barre_{n}.bgra"));
            self.ouvre_menu(0, z);
            let _ = GdiFlush();
            if n == "musique" {
                let t = Instant::now();
                for _ in 0..60 { self.dessine_menu(true); }
                println!("menu musique : {:.2} ms par image", t.elapsed().as_secs_f64() * 1000.0 / 60.0);
            }
            println!("{n} x={} y={}", self.menu.x, self.menu.y);
            self.image_menu(d, &n);
            self.ferme_menu();
        }
        for (z, n) in [(Zone::Ouverte("Spotify".into()), "a_musique"), (Zone::Epinglee("Discord".into()), "a_appel"), (Zone::Epinglee("Opera".into()), "a_tel"), (Zone::Ouverte("Bloc-notes".into()), "a_avance")] {
            self.ouvre_menu(0, z);
            self.image_menu(d, n);
            self.ferme_menu();
        }
    }
    unsafe fn demo_reseau(&mut self, d: &str) {
        self.ouvre_menu(0, Zone::Reseau);
        let choisi = self.releves.sansfil.lock().unwrap().reseaux.get(1).cloned().unwrap();
        for (v, n) in [(1u8, "wifi"), (2, "bt"), (1, "mdp"), (1, "mdpvu")] {
            if let Some(Contenu::Reseau(r)) = self.menu.contenu() {
                r.va(v);
                if v == 1 && n != "wifi" { r.demande(choisi.clone()); if let Some(m) = &mut r.mdp { m.1.texte = "azertyuiop".into(); } }
                r.mdp_vu = n == "mdpvu";
            }
            self.vise_menu(200.0, 180.0);
            self.dessine_menu(true);
            ecrit_image(self.menu.s.as_mut().unwrap(), &format!("{d}/menu_{n}.bgra"));
            if n != "mdpvu" { self.survole_menu(d, n); }
        }
        self.ferme_menu();
        self.survol.sur = None;
    }
    /// Ouvre un lanceur, le met dans un état et en prend l'image.
    unsafe fn etat_lanceur(&mut self, d: &str, z: Zone, n: &str, f: impl FnOnce(&mut Lanceur)) {
        self.ouvre_menu(0, z);
        self.lanceur(|l, cx| { f(l); if l.page == crate::menus::Page::Recherche { l.cherche(cx); l.choix = Some(1); } });
        self.image_menu(d, n);
        self.ferme_menu();
    }
    /// Les états qu'on n'atteint qu'en tapant ou en cliquant.
    unsafe fn demo_etats(&mut self, d: &str) {
        ecrit_zones(d, "barre0", &self.barres[0].zones.0, R::new(0.0, 0.0, 9999.0, 99.0));
        let tape = |l: &mut Lanceur, t: &str| { l.saisie.texte = t.into(); l.choix = Some(1); };
        self.etat_lanceur(d, Zone::Demarrer, "e_toutes", |l| l.toutes = true);
        self.etat_lanceur(d, Zone::Demarrer, "e_arme", |l| l.arme = Some(4));
        self.etat_lanceur(d, Zone::Demarrer, "e_cherche", |l| tape(l, "o"));
        self.etat_lanceur(d, Zone::Demarrer, "e_rien", |l| tape(l, "zzz"));
        self.etat_lanceur(d, Zone::Recherche, "e_recherche", |l| tape(l, "o"));
        self.etat_lanceur(d, Zone::Ajouter, "e_ajouter", |l| tape(l, "o"));
        self.etat_lanceur(d, Zone::Ajouter, "e_defile", |l| l.defile = 2);
        self.ouvre_menu(0, Zone::Heure);
        if let Some(Contenu::Heure { mois }) = self.menu.contenu() { *mois = 2; }
        self.image_menu(d, "e_mois");
        self.cfg.fond = true;
        self.releves.lien.cout = COUT;
        self.ouvre_menu(0, Zone::Perf);
        self.image_menu(d, "e_perf");
        self.cfg.fond = false;
        let l = |n: &str, c: bool| Ligne { nom: n.into(), cle: n.into(), coche: c, mem: 220 << 20, pids: vec![] };
        for (n, lignes, etape) in [
            (
                "e_menage", vec![l("Steam", true), l("Epic Games", false), l("Spotify", true)], Etape::Choix
            ), ("e_menage0", vec![l("Steam", false)], Etape::Choix),
            ("e_bilan", vec![], Etape::Bilan("2 applis fermées · 440 Mo libérés".into())),
        ] {
            if let Some(Contenu::Perf(p)) = self.menu.contenu() { p.menage = Some(Menage { lignes, etape, rx: None }); }
            self.image_menu(d, n);
        }
        for (c, n) in [("Steam", "e_arriere"), ("VS Code", "e_deux")] {
            self.ferme_menu();
            self.ouvre_menu(0, Zone::Epinglee(c.into()));
            self.image_menu(d, n);
        }
        for (t, z, n) in [(Action::Position, Zone::Musique, "e_position"), (Action::Volume, Zone::Son, "e_volume"), (Action::Regle(1), Zone::Reglages, "e_regle")] {
            self.ferme_menu();
            self.ouvre_menu(0, z);
            self.menu.traine = Some(t);
            self.vise_menu(150.0, 95.0);
            self.dessine_menu(true);
            ecrit_image(self.menu.s.as_mut().unwrap(), &format!("{d}/menu_{n}.bgra"));
        }
        self.ferme_menu();
        // une icône qu'on déplace, au milieu d'une autre puis entre deux
        let c = self.barres[0].zones.place(&Zone::Epinglee("VS Code".into())).unwrap();
        for (k, part) in [0.5f32, 0.95].into_iter().enumerate() {
            self.survol.prise = Some(Prise { barre: 0, cle: "Opera".into(), x0: 0, actif: true });
            self.vise_barre(c.x + c.w * part, c.cy());
            self.image_barre(0, &format!("{d}/barre_prise{k}.bgra"));
        }
        self.survol.prise = None;
        self.barres[0].empreinte = 0;
    }
    /// L'écran de veille dans tous ses styles, puis sa page de réglages.
    unsafe fn demo_repos(&mut self, d: &str) {
        use crate::repos::*;
        garnit(self);
        let depart = self.cfg.repos.clone();
        let m = Some(("Concentration".to_string(), "18:42".to_string()));
        let mut l: Vec<(String, Repos, (i32, i32), bool)> = vec![];
        for h in 0..HORLOGES.len() as u8 { for p in 0..DISPOSITIONS.len() as u8 {
            l.push((format!("{h}{p}"), Repos { horloge: h, disposition: p, couleur: h, secondes: p == 1, contenu: p == 1, ..depart.clone() }, (1920, 1080), false));
        } }
        l.push(("etroit".into(), depart.clone(), (1080, 1920), false));
        l.push(("petit".into(), Repos { taille: 1.5, ..depart.clone() }, (1366, 768), false));
        l.push(("second".into(), depart.clone(), (1920, 1080), true));
        for (n, c, (w, h), seconde) in l {
            self.cfg.repos = c.clone();
            let src = Source::default();
            let fond = crate::systeme::image::Img { w: w as u32, h: h as u32, px: src.clone().floute(c.flou).rend(w as usize, h as usize, c.sombre) };
            let mut s = Surface::new(HWND::default(), w, h);
            let (pw, ph, k) = page(w as f32, h as f32);
            let Ui { cfg, g, icones, applis, releves, .. } = self;
            g.debut(&s, k);
            let cle = crate::socle::formats::graine(&format!("demo {n}"));
            g.image(cle, &fond, R::new(0.0, 0.0, pw, ph), 1.0);
            dessine(g, &Contexte { cfg, applis, icones, releves }, pw, ph, &Scene { teinte: src.teinte(), minuteur: m.clone(), seconde });
            g.fin(&mut s);
            g.oublie(cle);
            ecrit_image(&mut s, &format!("{d}/repos_{n}.bgra"));
        }
        self.cfg.repos = depart;
        self.survol.souris = (0, 0);
        self.ouvre_menu(0, Zone::Repos);
        self.image_menu(d, "repos");
        self.ferme_menu();
    }
    unsafe fn demo_alt(&mut self, f: &str) {
        let l: Vec<Fen> = self.applis.toutes().flat_map(|a| a.fens.clone()).collect();
        let e = (self.barres[0].rc, self.barres[0].ech);
        let (a, g, cx) = self.vue_alt();
        a.pose_cases(&cx, l);
        a.montre(g, &cx, e);
        let t = Instant::now();
        for _ in 0..20 { a.dessine(g, &cx); }
        println!("alt+tab : {:.1} ms par image", t.elapsed().as_secs_f64() * 50.0);
        ecrit_image(a.s.as_mut().unwrap(), f);
        a.ferme(g);
    }

    // ---- île ----
    /// Ce que montre l'île à cet instant, animations finies.
    unsafe fn image_ile(&mut self, d: &str, n: &str) {
        let (i, g, cx) = self.vue_ile();
        i.vise(&cx);
        (i.forme.w, i.forme.h, i.forme.fondu) = (i.forme.fw, i.forme.fh, Instant::now() - Duration::from_secs(1));
        i.dessine(g, &cx);
        ecrit_image(i.s.as_mut().unwrap(), &format!("{d}/ile_{n}.bgra"));
        if !survols() || i.zones.0.is_empty() { return; }
        let avant = i.souris;
        ecrit_zones(d, &format!("ile_{n}"), &i.zones.0, i.pilule());
        let mut l: Vec<R> = i.zones.0.iter().map(|z| z.0).collect();
        let mut k = 0;
        while k < l.len() {
            let c = l[k];
            k += 1;
            i.souris = (c.cx(), c.cy());
            i.dessine(g, &cx);
            ecrit_image(i.s.as_mut().unwrap(), &format!("{d}/survols/ile_{n}_{:.0}_{:.0}.bgra", c.cx(), c.cy()));
            for (r, a) in i.zones.0.clone() {
                if !l.iter().any(|x| (x.cx(), x.cy()) == (r.cx(), r.cy())) { println!("survol ile_{n} {:.1} {:.1} {a:?}", r.cx(), r.cy()); l.push(r); }
            }
        }
        i.souris = avant;
        i.dessine(g, &cx);
    }
    unsafe fn image_page(&mut self, d: &str, p: usize, n: &str) { (self.ile.pages.page, self.ile.pages.pos) = (p, p as f32); self.image_ile(d, n); }
    unsafe fn image_annonce(&mut self, d: &str, n: &str, s: Signe, t: &str, detail: &str) {
        (self.ile.annonces.eclair, self.ile.forme.vue) = (None, Vue::Repos);
        let (i, g, cx) = self.vue_ile();
        i.annonce(g, &cx, s, t, detail, None, 9.0);
        self.image_ile(d, n);
        self.ile.annonces.eclair = None;
    }
    /// 1 : au travail ; 2 : en pause.
    fn pomo_demo(&mut self, k: usize) {
        let p = |phase, reste, total, serie| Pomo {
            phase, d: Decompte { fin: Instant::now() + Duration::from_secs(reste), total: Duration::from_secs(total), pause: None }, serie
        };
        self.ile.bilan = Bilan { jour: date_du_jour(), faits: 3, minutes: 75 };
        self.ile.pomo = match k { 0 => None, 1 => Some(p(Phase::Travail, 1043, 1500, 2)), _ => Some(p(Phase::Court, 200, 300, 3)) };
    }
    unsafe fn demo_ile(&mut self, d: &str) {
        let e = (self.barres[0].rc, self.barres[0].ech);
        { let (i, g, cx) = self.vue_ile(); i.place(g, &cx, Some(e)); }
        let m = self.releves.media.lock().unwrap().take();
        self.image_ile(d, "repos");
        self.ile.minuteur = Some(Decompte { fin: Instant::now() + Duration::from_secs(272), total: Duration::from_secs(600), pause: None });
        self.image_ile(d, "minuteur");
        *self.releves.media.lock().unwrap() = m;
        self.ile.micro_actif = true;
        self.image_ile(d, "compact");
        for (n, s, t, x) in [
            ("son", Signe::Son(0.64, false), "", ""), ("batterie", Signe::Batterie(78, true), "En charge", "Pleine dans 41 min"),
            ("majuscules", Signe::Majuscules(true), "Majuscules", ""),
            ("musique", Signe::Musique, "Midnight City", "M83"), ("copie", Signe::Copie, "Copié", "https://github.com/exemple"),
            ("fini", Signe::Fini, "Minuteur terminé", "Clique pour arrêter"),
        ] { self.image_annonce(d, n, s, t, x); }
        self.ile.survol = Some(Instant::now() - Duration::from_secs(1));
        self.image_ile(d, "ouvert");
        self.ile.minuteur = None;
        self.releves.media.lock().unwrap().take();
        self.ile.eveil = true;
        self.image_ile(d, "ouvert2");
        self.ile.eveil = false;
        for k in 0..3 { self.pomo_demo(k); self.image_page(d, POMO, &format!("pomo{k}")); }
        let v = self.ile.survol.take();
        for (k, t, x) in [(1, "Au travail", "Session 3 sur 4, 25 min"), (2, "Pause de 5 min", "Session 3 sur 4 terminée")] {
            self.pomo_demo(k);
            self.ile.forme.vue = Vue::Repos;
            self.image_ile(d, &format!("pomoc{k}"));
            self.image_annonce(d, &format!("pomoe{k}"), Signe::Pomo, t, x);
        }
        (self.ile.survol, self.ile.pomo) = (v, None);
        self.image_ile(d, "ouvert3");
        self.image_page(d, METEO, "meteo0");
        let v = |n: &str, x: &str| Ville { nom: n.into(), detail: x.into(), ..Default::default() };
        self.releves.meteo.lock().unwrap().villes = vec![v("Paris", "Île-de-France, France"), v("Paris", "Texas, États-Unis")];
        self.ile.saisie = Some(Saisie { texte: "pari".into(), max: 40 });
        self.image_ile(d, "meteo1");
        self.ile.saisie = None;
        { let mut m = self.releves.meteo.lock().unwrap(); (m.ville, m.temps) = (Some(v("Montréal", "")), Some(temps())); }
        self.image_ile(d, "meteo2");
        self.image_page(d, NOTIFS, "notifs0");
        let n = |id: u32, t: &str, x: &str, a: i64| Notif {
            id, titre: t.into(), texte: x.into(), quand: epoch() - a, appli: "Discord".into(), ..Default::default()
        };
        self.releves.notifs.lock().unwrap().l = vec![
            n(1, "Yassine", "On se voit demain à 10 h pour l'atelier ?", 20), n(2, "Discord", "Nouveau message dans #général", 300),
            n(3, "Outlook", "Compte rendu de la réunion de mardi", 7300),
        ];
        self.image_ile(d, "notifs");
        (self.cfg.fond, self.releves.lien.cout) = (true, COUT);
        self.image_page(d, FOND, "fond");
        self.cfg.fond = false;
        self.image_page(d, REGLAGES, "reglages");
        (self.ile.pages.page, self.ile.pages.pos) = (METEO, 1.4);
        self.image_ile(d, "glisse");
    }
}
const COUT: Cout = Cout { cpu: 0.6, ram: 74 << 20, images_s: 30, pause: 0 };
