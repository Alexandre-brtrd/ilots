//! Météo d'Open-Meteo (gratuite, sans compte). Rien n'est demandé tant qu'aucune ville n'est choisie.
use crate::config::{journal, Ville};
use serde_json::Value;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::core::*;
use windows::Win32::Networking::WinHttp::*;

#[derive(Clone, Default, Debug)]
pub struct Heure { pub h: String, pub temp: f64, pub code: i64, pub jour: bool, pub pluie: i64 }
#[derive(Clone, Default, Debug)]
pub struct Jour { pub date: (i32, i32, i32), pub code: i64, pub max: f64, pub min: f64 }
#[derive(Clone, Default, Debug)]
pub struct Temps { pub temp: f64, pub ressenti: f64, pub humidite: i64, pub vent: f64, pub code: i64, pub jour: bool, pub heures: Vec<Heure>, pub jours: Vec<Jour> }
#[derive(Default)]
pub struct Etat {
    pub ville: Option<Ville>, pub temps: Option<Temps>, pub releve: Option<Instant>, pub erreur: Option<&'static str>, pub occupe: bool,
    /// Villes proposées pendant la saisie.
    pub villes: Vec<Ville>,
}
pub type Partage = Arc<Mutex<Etat>>;
pub enum Demande { Cherche(String), Ville(Ville), Position, Rafraichit }

pub fn demarre(ville: Option<Ville>, reveil: impl Fn() + Send + 'static) -> (Partage, Sender<Demande>) {
    let p: Partage = Arc::new(Mutex::new(Etat { ville: ville.clone(), ..Default::default() }));
    let (tx, rx) = channel();
    if ville.is_some() { let _ = tx.send(Demande::Rafraichit); }
    let q = p.clone();
    std::thread::spawn(move || {
        unsafe { let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED); }
        while let Ok(mut d) = rx.recv() {
            // pendant la frappe, seule la dernière demande compte
            if matches!(d, Demande::Cherche(_)) { std::thread::sleep(std::time::Duration::from_millis(250)); }
            while matches!(d, Demande::Cherche(_)) { match rx.try_recv() { Ok(n) => d = n, Err(_) => break } }
            if let Demande::Cherche(t) = d {
                let v = cherche(&t);
                let mut e = q.lock().unwrap();
                match v { Some(v) => { e.erreur = v.is_empty().then_some("Aucune ville de ce nom"); e.villes = v; } None => { e.villes.clear(); e.erreur = Some("Pas de réponse, vérifie ta connexion"); } }
                drop(e); reveil(); continue;
            }
            let auto = matches!(d, Demande::Position) || matches!(d, Demande::Rafraichit) && q.lock().unwrap().ville.as_ref().map(|v| v.auto).unwrap_or(false);
            q.lock().unwrap().occupe = true;
            let mut echec = None;
            let v = if auto { match position() { Ok(v) => Some(v), Err(e) => { journal(&format!("position indisponible : {e:?}")); echec = Some("Windows ne donne pas ta position"); q.lock().unwrap().ville.clone() } } } else if let Demande::Ville(v) = d { Some(v) } else { q.lock().unwrap().ville.clone() };
            let t = v.as_ref().and_then(releve);
            let mut e = q.lock().unwrap();
            e.occupe = false; e.villes.clear();
            if e.ville != v { e.temps = None; e.releve = None; }
            if v.is_some() && t.is_none() { echec = Some("Météo indisponible pour le moment"); }
            e.erreur = if v.is_some() && t.is_some() { None } else { echec };
            e.ville = v;
            if t.is_some() { e.temps = t; e.releve = Some(Instant::now()); }
            drop(e); reveil();
        }
    });
    (p, tx)
}
/// Position donnée par Windows, arrondie à un kilomètre environ avant d'être envoyée où que ce soit.
fn position() -> Result<Ville> {
    use windows::Devices::Geolocation::*;
    let a = Geolocator::RequestAccessAsync()?.join()?;
    if a != GeolocationAccessStatus::Allowed { return Err(Error::new(windows::Win32::Foundation::E_ACCESSDENIED, "refusée")); }
    let p = Geolocator::new()?.GetGeopositionAsync()?.join()?.Coordinate()?.Point()?.Position()?;
    let r = |v: f64| (v * 100.0).round() / 100.0;
    Ok(Ville { nom: "Ma position".into(), detail: String::new(), lat: r(p.Latitude), lon: r(p.Longitude), auto: true })
}
fn cherche(t: &str) -> Option<Vec<Ville>> {
    let enc: String = t.trim().bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let v: Value = serde_json::from_str(&http("geocoding-api.open-meteo.com", &format!("/v1/search?name={enc}&count=4&language=fr&format=json"))?).ok()?;
    Some(v["results"].as_array().map(|l| l.iter().filter_map(|r| {
        let d: Vec<&str> = ["admin1", "country"].iter().filter_map(|k| r[*k].as_str()).collect();
        Some(Ville { nom: r["name"].as_str()?.into(), detail: d.join(", "), lat: r["latitude"].as_f64()?, lon: r["longitude"].as_f64()?, auto: false })
    }).collect()).unwrap_or_default())
}
fn releve(v: &Ville) -> Option<Temps> {
    lit(&http("api.open-meteo.com", &format!("/v1/forecast?latitude={}&longitude={}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day&hourly=temperature_2m,weather_code,precipitation_probability,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=6", v.lat, v.lon))?)
}
/// Températures en °C, vent en km/h.
pub fn lit(s: &str) -> Option<Temps> {
    let v: Value = serde_json::from_str(s).ok()?;
    let (c, h, d) = (&v["current"], &v["hourly"], &v["daily"]);
    let ici = c["time"].as_str()?;
    let heures = h["time"].as_array()?.iter().enumerate().filter(|(_, t)| t.as_str().map(|t| t > ici).unwrap_or(false)).step_by(2).take(7).filter_map(|(i, t)| {
        Some(Heure { h: format!("{} h", t.as_str()?.get(11..13)?.parse::<u32>().ok()?), temp: h["temperature_2m"][i].as_f64()?, code: h["weather_code"][i].as_i64()?, jour: h["is_day"][i].as_i64() != Some(0), pluie: h["precipitation_probability"][i].as_i64().unwrap_or(0) })
    }).collect();
    let jours = d["time"].as_array()?.iter().enumerate().filter_map(|(i, t)| {
        let mut p = t.as_str()?.split('-').map(|x| x.parse::<i32>().ok());
        Some(Jour { date: (p.next()??, p.next()??, p.next()??), code: d["weather_code"][i].as_i64()?, max: d["temperature_2m_max"][i].as_f64()?, min: d["temperature_2m_min"][i].as_f64()? })
    }).collect();
    Some(Temps { temp: c["temperature_2m"].as_f64()?, ressenti: c["apparent_temperature"].as_f64()?, humidite: c["relative_humidity_2m"].as_i64().unwrap_or(0), vent: c["wind_speed_10m"].as_f64().unwrap_or(0.0), code: c["weather_code"].as_i64()?, jour: c["is_day"].as_i64() != Some(0), heures, jours })
}
/// Codes météo de l'OMM.
pub fn nom(c: i64) -> &'static str {
    match c { 0 => "Ciel dégagé", 1 => "Plutôt dégagé", 2 => "Éclaircies", 3 => "Couvert", 45 | 48 => "Brouillard", 51..=57 => "Bruine", 61 => "Pluie faible", 63 => "Pluie", 65 => "Forte pluie", 66 | 67 => "Pluie verglaçante", 71 => "Neige faible", 73 | 77 => "Neige", 75 => "Forte neige", 80..=82 => "Averses", 85 | 86 => "Averses de neige", 95..=99 => "Orage", _ => "Temps variable" }
}
fn http(hote: &str, chemin: &str) -> Option<String> {
    // essais : un faux serveur local
    let essai = std::env::var("ILOTS_METEO").ok().and_then(|p| p.parse::<u16>().ok());
    unsafe {
        let s = WinHttpOpen(w!("Ilots"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
        if s.is_null() { return None; }
        let _ = WinHttpSetTimeouts(s, 5000, 5000, 8000, 8000);
        let c = match essai { Some(p) => WinHttpConnect(s, w!("127.0.0.1"), p, 0), None => WinHttpConnect(s, &HSTRING::from(hote), 443, 0) };
        let r = WinHttpOpenRequest(c, w!("GET"), &HSTRING::from(chemin), None, None, std::ptr::null(), if essai.is_some() { WINHTTP_OPEN_REQUEST_FLAGS(0) } else { WINHTTP_FLAG_SECURE });
        let o = (|| {
            WinHttpSendRequest(r, None, None, 0, 0, 0).ok()?;
            WinHttpReceiveResponse(r, std::ptr::null_mut()).ok()?;
            let (mut code, mut l) = (0u32, 4u32);
            WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as *mut _), &mut l, std::ptr::null_mut()).ok()?;
            if code != 200 { journal(&format!("météo : réponse {code}")); return None; }
            let mut t = vec![];
            loop {
                let (mut b, mut n) = ([0u8; 8192], 0u32);
                WinHttpReadData(r, b.as_mut_ptr() as *mut _, b.len() as u32, &mut n).ok()?;
                if n == 0 { break; }
                t.extend_from_slice(&b[..n as usize]);
                if t.len() > 2_000_000 { return None; }
            }
            String::from_utf8(t).ok()
        })();
        for h in [r, c, s] { if !h.is_null() { let _ = WinHttpCloseHandle(h); } }
        o
    }
}
