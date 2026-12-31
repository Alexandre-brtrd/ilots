//! Appareils Bluetooth et réseaux Wi-Fi : les lister et s'y connecter sans passer par les Paramètres.
use crate::socle::{fichiers::*, formats::wz};
use std::collections::HashMap;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::System::Com::*;
use windows::core::*;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Genre { Casque, Clavier, Souris, Manette, Telephone, Ordi, #[default] Autre }
#[derive(Clone, Default, Debug)]
pub struct Appareil {
    pub id: String, pub nom: String, pub genre: Genre, pub connecte: bool, pub pile: Option<u8>, groupe: GUID, adresse: u64,
    /// Windows sait le connecter à la demande : casques et enceintes. Les autres se connectent quand on les allume.
    pub audio: bool,
    /// Bluetooth classique : peut être déconnecté d'ici.
    classique: bool,
}
impl Appareil { pub fn agit(&self) -> bool { self.audio || (self.connecte && self.classique) } }
#[derive(Clone, Default, Debug)]
pub struct Reseau { pub ssid: String, pub signal: u32, pub protege: bool, pub connecte: bool, pub profil: String, auth: i32 }
impl Reseau {
    /// Réseau d'entreprise ou d'école (identifiant et mot de passe) : c'est Windows qui sait faire.
    pub fn entreprise(&self) -> bool { self.protege && !matches!(self.auth, 4 | 7 | 9) }
}
#[derive(Default)]
pub struct Etat {
    pub appareils: Vec<Appareil>, pub proches: Vec<(String, String)>, pub cherche: bool, pub reseaux: Vec<Reseau>, pub wifi_refuse: bool, pub wifi_absent: bool,
    /// Élément dont la connexion est en cours, et dernier message.
    pub occupe: Option<(String, Instant)>, pub message: Option<(String, Instant)>,
}
impl Etat {
    pub fn actif(&self, id: &str) -> bool { self.occupe.as_ref().map(|o| o.0 == id && o.1.elapsed().as_secs() < 25).unwrap_or(false) }
    pub fn dit(&self) -> Option<&str> { self.message.as_ref().filter(|m| m.1.elapsed().as_secs() < 9).map(|m| m.0.as_str()) }
}
pub type Partage = Arc<Mutex<Etat>>;
pub enum OrdreBt { Lit, Bascule(String), Decouvre, Associe(String) }
pub enum OrdreWifi { Lit, Connecte(Reseau, Option<String>), Deconnecte }
pub struct Ordres { pub bt: Sender<OrdreBt>, pub wifi: Sender<OrdreWifi> }
fn dit(p: &Partage, m: &str) { p.lock().unwrap().message = Some((m.into(), Instant::now())); }
pub fn demarre(reveil: impl Fn() + Send + Clone + 'static) -> (Partage, Ordres) {
    let p: Partage = Default::default();
    let (tb, rb) = channel();
    let (tw, rw) = channel();
    let (q, r) = (p.clone(), reveil.clone());
    std::thread::spawn(move || unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        // après une bascule, on relit quelques fois : la liaison met un moment à s'établir
        let mut relances = 0;
        loop {
            let o = if relances > 0 {
                match rb.recv_timeout(Duration::from_millis(1300)) {
                    Ok(o) => o,
                    Err(RecvTimeoutError::Timeout) => { relances -= 1; OrdreBt::Lit }
                    Err(_) => return
                }
            } else { match rb.recv() { Ok(o) => o, Err(_) => return } };
            match o {
                OrdreBt::Lit => {
                    match appareils() { Ok(l) => {
                        let mut e = q.lock().unwrap();
                        // l'état a changé : c'est fini
                        if let Some((id, _)) = &e.occupe {
                            let avant = e.appareils.iter().find(|a| &a.id == id).map(|a| a.connecte);
                            let apres = l.iter().find(|a| &a.id == id).map(|a| a.connecte);
                            if avant.is_some() && avant != apres { e.occupe = None; relances = relances.min(1); } else if relances == 0 && avant.is_some() {
                                e.occupe = None;
                                e.message = Some(("Pas de réponse : l'appareil est-il allumé et à portée ?".into(), Instant::now()));
                            }
                        }
                        e.appareils = l;
                    } Err(x) => journal(&format!("appareils Bluetooth illisibles : {x:?}")) }
                    r();
                }
                OrdreBt::Bascule(id) => {
                    let Some(a) = q.lock().unwrap().appareils.iter().find(|a| a.id == id).cloned() else { continue };
                    q.lock().unwrap().occupe = Some((id, Instant::now()));
                    r();
                    if let Err(x) = bascule(&a) { journal(&format!("Bluetooth « {} » : {x:?}", a.nom)); }
                    relances = 7;
                }
                OrdreBt::Decouvre => {
                    { let mut e = q.lock().unwrap(); if e.cherche { continue; } e.cherche = true; e.proches.clear(); }
                    r();
                    // la recherche dure une dizaine de secondes ou plus : à part, pour ne pas bloquer le reste
                    let (q, r) = (q.clone(), r.clone());
                    std::thread::spawn(move || {
                        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
                        for le in [false, true] {
                            let l = (|| -> Result<Vec<(String, String)>> {
                                let s = if le {
                                    BluetoothLEDevice::GetDeviceSelectorFromPairingState(false)?
                                } else { BluetoothDevice::GetDeviceSelectorFromPairingState(false)? };
                                Ok(DeviceInformation::FindAllAsyncAqsFilter(&s)?.join()?.into_iter().filter_map(|d| Some((
                                    d.Id().ok()?.to_string(), d.Name().ok()?.to_string()
                                ))).filter(|d| !d.1.trim().is_empty()).collect())
                            })();
                            match l {
                                Ok(l) => { let mut e = q.lock().unwrap(); for d in l { if !e.proches.iter().any(|x| x.1 == d.1) { e.proches.push(d); } } }
                                Err(x) => journal(&format!("recherche Bluetooth : {x:?}"))
                            }
                            r();
                        }
                        q.lock().unwrap().cherche = false;
                        r();
                    });
                }
                OrdreBt::Associe(id) => {
                    q.lock().unwrap().occupe = Some((id.clone(), Instant::now()));
                    r();
                    match associe(&id) {
                        Ok(true) => { let mut e = q.lock().unwrap(); e.proches.retain(|d| d.0 != id); drop(e); dit(&q, "Appareil ajouté"); relances = 2; }
                        x => {
                            if let Err(x) = x { journal(&format!("association Bluetooth : {x:?}")); }
                            dit(&q, "À ajouter depuis Windows : un code est peut-être demandé");
                        }
                    }
                    q.lock().unwrap().occupe = None;
                    r();
                }
            }
        }
    });
    let q = p.clone();
    std::thread::spawn(move || unsafe {
        while let Ok(o) = rw.recv() {
            let r = (|| -> std::result::Result<(), u32> {
                let w = Wlan::new()?;
                match o {
                    OrdreWifi::Lit => {
                        lit_wifi(&w, &q)?; reveil();
                        WlanScan(w.h, &w.i, None, None, None);
                        std::thread::sleep(Duration::from_millis(3500));
                        lit_wifi(&w, &q)?;
                    }
                    OrdreWifi::Deconnecte => { WlanDisconnect(w.h, &w.i, None); std::thread::sleep(Duration::from_millis(900)); lit_wifi(&w, &q)?; }
                    OrdreWifi::Connecte(n, mdp) => {
                        q.lock().unwrap().occupe = Some((n.ssid.clone(), Instant::now()));
                        reveil();
                        let neuf = n.profil.is_empty();
                        let ok = w.connecte(&n, mdp.as_deref());
                        let mut relie = false;
                        if ok {
                            for _ in 0..12 {
                                std::thread::sleep(Duration::from_millis(1000));
                                lit_wifi(&w, &q)?;
                                relie = q.lock().unwrap().reseaux.iter().any(|x| x.ssid == n.ssid && x.connecte);
                                if relie { break; }
                            }
                        }
                        q.lock().unwrap().occupe = None;
                        if !relie {
                            // un mot de passe faux ne doit pas rester enregistré
                            if neuf { WlanDeleteProfile(w.h, &w.i, &HSTRING::from(&n.ssid), None); }
                            dit(&q, if mdp.is_some() { "Connexion impossible : mot de passe à vérifier" } else { "Connexion impossible" });
                            lit_wifi(&w, &q)?;
                        }
                    }
                }
                Ok(())
            })();
            match r {
                // Windows 11 exige l'autorisation de localisation pour lister les réseaux
                Err(5) => q.lock().unwrap().wifi_refuse = true,
                // pas de carte, ou service Wi-Fi arrêté
                Err(1168 | 1062) => q.lock().unwrap().wifi_absent = true,
                Err(e) => { journal(&format!("Wi-Fi : erreur {e}")); }
                _ => {}
            }
            reveil();
        }
    });
    (p, Ordres { bt: tb, wifi: tw })
}
// ---- Bluetooth ----
const PILE: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
const GROUPE: &str = "System.Devices.Aep.ContainerId";
fn props(p: &str) -> windows_collections::IIterable<HSTRING> { vec![HSTRING::from(p)].into() }
unsafe fn appareils() -> Result<Vec<Appareil>> {
    let mut l: Vec<Appareil> = vec![];
    let lit_groupe = |d: &DeviceInformation| -> GUID {
        d.Properties().and_then(|p| p.Lookup(&HSTRING::from(GROUPE))).and_then(|v| v.cast::<windows::Foundation::IReference<GUID>>())
            .and_then(|v| v.Value()).unwrap_or_default()
    };
    for d in DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&BluetoothDevice::GetDeviceSelectorFromPairingState(true)?, &props(GROUPE))?.join()? {
        let Ok(b) = d.Id().and_then(|i| BluetoothDevice::FromIdAsync(&i)).and_then(|a| a.join()) else { continue };
        let genre = b.ClassOfDevice().and_then(|c| Ok(match (c.MajorClass()?, c.MinorClass()?.0)  {
            (BluetoothMajorClass::AudioVideo, _) => Genre::Casque, (BluetoothMajorClass::Phone, _) => Genre::Telephone,
            (BluetoothMajorClass::Computer, _) => Genre::Ordi,
            (BluetoothMajorClass::Peripheral, m) => if m & 15 == 1 || m & 15 == 2 { Genre::Manette } else if m & 32 != 0 { Genre::Souris } else if m & 16 != 0 { Genre::Clavier } else { Genre::Autre }, _ => Genre::Autre })).unwrap_or_default();
        l.push(Appareil {
            id: d.Id()?.to_string(), nom: d.Name()?.to_string(), genre,
            connecte: b.ConnectionStatus().map(|s| s == BluetoothConnectionStatus::Connected).unwrap_or(false), groupe: lit_groupe(&d),
            adresse: b.BluetoothAddress().unwrap_or(0), classique: true, ..Default::default()
        });
    }
    for d in DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?, &props(GROUPE))?.join()? {
        let g = lit_groupe(&d);
        let Ok(b) = d.Id().and_then(|i| BluetoothLEDevice::FromIdAsync(&i)).and_then(|a| a.join()) else { continue };
        let con = b.ConnectionStatus().map(|s| s == BluetoothConnectionStatus::Connected).unwrap_or(false);
        // un même appareil peut parler les deux
        if g != GUID::zeroed() { if let Some(a) = l.iter_mut().find(|a| a.groupe == g) { a.connecte |= con; continue; } }
        let genre = match b.Appearance().and_then(|a| a.RawValue()).unwrap_or(0) {
            961 => Genre::Clavier,
            962 => Genre::Souris,
            963 | 964 => Genre::Manette,
            64..=127 => Genre::Telephone,
            128..=191 => Genre::Ordi,
            0x0840..=0x087F | 0x0940..=0x097F => Genre::Casque,
            _ => Genre::Autre
        };
        l.push(Appareil { id: d.Id()?.to_string(), nom: d.Name()?.to_string(), genre, connecte: con, groupe: g, ..Default::default() });
    }
    let son = sorties();
    for a in &mut l {
        a.audio = son.contains_key(&a.groupe);
        if a.connecte && a.groupe != GUID::zeroed() { a.pile = pile(&a.groupe); }
        if a.audio && a.genre == Genre::Autre { a.genre = Genre::Casque; }
    }
    l.retain(|a| !a.nom.trim().is_empty());
    l.sort_by_key(|a| (!a.connecte, !a.audio, a.nom.to_lowercase()));
    Ok(l)
}
/// Batterie annoncée par l'appareil, comme dans les Paramètres.
fn pile(g: &GUID) -> Option<u8> {
    let q = HSTRING::from(format!("System.Devices.ContainerId:=\"{{{g:?}}}\""));
    let l = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&q, &props(PILE), DeviceInformationKind::Device).ok()?.join().ok()?;
    l.into_iter()
        .filter_map(|d| d.Properties().ok()?.Lookup(&HSTRING::from(PILE)).ok()?.cast::<windows::Foundation::IReference<u8>>().ok()?.Value().ok())
        .find(|v| *v <= 100)
}
/// Sorties et micros Bluetooth, même débranchés : appareil → commandes du pilote.
unsafe fn sorties() -> HashMap<GUID, Vec<IKsControl>> {
    let mut m: HashMap<GUID, Vec<IKsControl>> = HashMap::new();
    let Ok(e) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return m };
    let Ok(l) = e.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0)) else { return m };
    for i in 0..l.GetCount().unwrap_or(0) {
        let _ = (|| -> Result<()> {
            let d = l.Item(i)?;
            let c = d.Activate::<IDeviceTopology>(CLSCTX_ALL, None)?.GetConnector(0)?.GetDeviceIdConnectedTo()?;
            let id = c.to_string().unwrap_or_default();
            let k = e.GetDevice(c);
            CoTaskMemFree(Some(c.0 as _));
            if !id.to_lowercase().contains("bth") { return Ok(()); }
            let v = d.OpenPropertyStore(STGM_READ)?.GetValue(&windows::Win32::Devices::FunctionDiscovery::PKEY_Device_ContainerId)?;
            let g = windows::Win32::System::Com::StructuredStorage::PropVariantToGUID(&v)?;
            m.entry(g).or_default().push(k?.Activate(CLSCTX_ALL, None)?);
            Ok(())
        })();
    }
    m
}
unsafe fn bascule(a: &Appareil) -> Result<()> {
    if a.audio {
        let mut r = Ok(());
        for k in sorties().remove(&a.groupe).unwrap_or_default() {
            let p = KSIDENTIFIER {
                Anonymous: KSIDENTIFIER_0 {
                    Anonymous: KSIDENTIFIER_0_0 {
                        Set: KSPROPSETID_BtAudio,
                        Id: if a.connecte { KSPROPERTY_ONESHOT_DISCONNECT.0 } else { KSPROPERTY_ONESHOT_RECONNECT.0 } as u32,
                        Flags: KSPROPERTY_TYPE_GET
                    }
                }
            };
            let mut n = 0;
            r = k.KsProperty(&p, std::mem::size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut n);
        }
        return r;
    }
    if a.connecte && a.classique {
        use windows::Win32::Devices::Bluetooth::*;
        let q = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut h = HANDLE::default();
        let f = BluetoothFindFirstRadio(&q, &mut h)?;
        const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x41000C;
        let (ad, mut n) = (a.adresse, 0);
        let r = windows::Win32::System::IO::DeviceIoControl(h, IOCTL_BTH_DISCONNECT_DEVICE, Some(&ad as *const _ as _), 8, None, 0, Some(&mut n), None);
        let _ = BluetoothFindRadioClose(f);
        let _ = CloseHandle(h);
        return r;
    }
    Ok(())
}
fn associe(id: &str) -> Result<bool> {
    let c = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))?.join()?.Pairing()?.Custom()?;
    // sans code à comparer : on vient de choisir l'appareil dans la liste, c'est la confirmation
    let j = c.PairingRequested(&windows::Foundation::TypedEventHandler::new(|_, a: Ref<DevicePairingRequestedEventArgs>| {
        if let Some(a) = &*a { if a.PairingKind()? == DevicePairingKinds::ConfirmOnly { a.Accept()?; } }
        Ok(())
    }))?;
    let s = c.PairAsync(DevicePairingKinds::ConfirmOnly)?.join()?.Status()?;
    let _ = c.RemovePairingRequested(j);
    if s != DevicePairingResultStatus::Paired { journal(&format!("association Bluetooth : {s:?}")); }
    Ok(matches!(s, DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired))
}
// ---- Wi-Fi ----
struct Wlan { h: HANDLE, i: GUID }
impl Drop for Wlan { fn drop(&mut self) { unsafe { WlanCloseHandle(self.h, None); } } }
impl Wlan {
    unsafe fn new() -> std::result::Result<Wlan, u32> {
        let (mut v, mut w) = (0, Wlan { h: HANDLE::default(), i: GUID::zeroed() });
        let e = WlanOpenHandle(2, None, &mut v, &mut w.h);
        if e != 0 { std::mem::forget(w); return Err(e); }
        let mut l = std::ptr::null_mut();
        let e = WlanEnumInterfaces(w.h, None, &mut l);
        if e != 0 { return Err(e); }
        let n = (*l).dwNumberOfItems;
        if n > 0 { w.i = (*l).InterfaceInfo[0].InterfaceGuid; }
        WlanFreeMemory(l as _);
        if n == 0 { return Err(1168); }
        Ok(w)
    }
    unsafe fn connecte(&self, n: &Reseau, mdp: Option<&str>) -> bool {
        let mut nom = n.profil.clone();
        if nom.is_empty() {
            let mut r = 0;
            let e = WlanSetProfile(self.h, &self.i, 0, &HSTRING::from(profil(n, mdp)), PCWSTR::null(), true, None, &mut r);
            if e != 0 { journal(&format!("profil Wi-Fi refusé : {e}, raison {r}")); return false; }
            nom = n.ssid.clone();
        }
        let nom = HSTRING::from(nom);
        let p = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(nom.as_ptr()), dot11BssType: dot11_BSS_type_infrastructure,
            ..Default::default()
        };
        let e = WlanConnect(self.h, &self.i, &p, None);
        if e != 0 { journal(&format!("connexion Wi-Fi refusée : {e}")); }
        e == 0
    }
}
fn xml(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;") }
fn profil(n: &Reseau, mdp: Option<&str>) -> String {
    let (auth, chiffre) = match (n.protege, n.auth) {
        (false, 10) => ("OWE", "AES"),
        (false, _) => ("open", "none"),
        (_, 9) => ("WPA3SAE", "AES"),
        (_, 4) => ("WPAPSK", "AES"),
        _ => ("WPA2PSK", "AES")
    };
    let cle = mdp.map(|m| format!(
        "<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", xml(m)
    )).unwrap_or_default();
    let s = xml(&n.ssid);
    format!("<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{s}</name><SSIDConfig><SSID><name>{s}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{chiffre}</encryption><useOneX>false</useOneX></authEncryption>{cle}</security></MSM></WLANProfile>")
}
unsafe fn lit_wifi(w: &Wlan, p: &Partage) -> std::result::Result<(), u32> {
    let mut l = std::ptr::null_mut();
    let e = WlanGetAvailableNetworkList(w.h, &w.i, 0, None, &mut l);
    if e != 0 { return Err(e); }
    let mut v: Vec<Reseau> = vec![];
    for n in std::slice::from_raw_parts((*l).Network.as_ptr(), (*l).dwNumberOfItems as usize) {
        let ssid = String::from_utf8_lossy(&n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)]).to_string();
        if ssid.trim().is_empty() { continue; }
        let r = Reseau {
            ssid, signal: n.wlanSignalQuality, protege: n.bSecurityEnabled.as_bool(), connecte: n.dwFlags & 1 != 0,
            profil: if n.dwFlags & 2 != 0 { wz(&n.strProfileName) } else { String::new() }, auth: n.dot11DefaultAuthAlgorithm.0
        };
        match v.iter_mut().find(|x| x.ssid == r.ssid) {
            Some(x) => { x.connecte |= r.connecte; x.signal = x.signal.max(r.signal); if x.profil.is_empty() { x.profil = r.profil; } }
            None => v.push(r),
        }
    }
    WlanFreeMemory(l as _);
    v.sort_by_key(|r| (!r.connecte, r.profil.is_empty(), std::cmp::Reverse(r.signal)));
    let mut e = p.lock().unwrap();
    e.reseaux = v; e.wifi_refuse = false; e.wifi_absent = false;
    Ok(())
}
impl Appareil {
    pub fn essai(nom: &str, genre: Genre, connecte: bool, pile: Option<u8>, audio: bool) -> Appareil {
        Appareil { id: nom.into(), nom: nom.into(), genre, connecte, pile, audio, classique: true, ..Default::default() }
    }
}
impl Reseau {
    pub fn essai(s: &str, signal: u32, protege: bool, connecte: bool, connu: bool) -> Reseau {
        Reseau { ssid: s.into(), signal, protege, connecte, profil: if connu { s.into() } else { String::new() }, auth: 7 }
    }
}
