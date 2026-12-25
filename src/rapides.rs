//! Réglages rapides de Windows : Wi-Fi, Bluetooth, thème, luminosité, et raccourcis vers le reste.
use crate::config::journal;
use crate::gfx::Img;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::*;
use windows::Devices::Radios::*;
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::*;
use windows::Win32::System::Wmi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// (nom, pictogramme, action). Les trois premières se basculent sur place, les autres ouvrent l'option de Windows.
pub const TUILES: [(&str, usize, &str); 12] = [
    ("Wi-Fi", 0, "wifi"), ("Bluetooth", 1, "bluetooth"), ("Mode sombre", 2, "sombre"),
    ("Mode avion", 3, "ms-settings:network-airplanemode"), ("Point d’accès", 4, "ms-settings:network-mobilehotspot"), ("VPN", 5, "ms-settings:network-vpn"),
    ("Éclairage nuit", 6, "ms-settings:nightlight"), ("Énergie", 7, "ms-settings:powersleep"), ("Notifications", 8, "ms-settings:notifications"),
    ("Projeter", 9, "projeter"), ("Diffuser", 10, "diffuser"), ("Accessibilité", 11, "ms-settings:easeofaccess"),
];
#[derive(Clone, Default)]
pub struct Etat { pub wifi: Option<bool>, pub bluetooth: Option<bool>, pub sombre: bool, pub luminosite: Option<u8>, pub reseau: String }
pub enum Ordre { Lit, Wifi(bool), Bluetooth(bool), Sombre(bool), Luminosite(u8) }
pub type Partage = Arc<Mutex<Etat>>;

/// Icônes Fluent de Microsoft (licence MIT), 48 × 48, transparence seule.
static PICTOS: &[u8] = include_bytes!("icones.a8");
pub fn pictogramme(i: usize, noir: bool) -> Img {
    let t = 48 * 48;
    let px = PICTOS[i * t..(i + 1) * t].iter().flat_map(|&a| { let c = if noir { 0 } else { a }; [c, c, c, a] }).collect();
    Img { w: 48, h: 48, px }
}
pub fn bascule(p: &Partage, tx: &Sender<Ordre>, i: usize) {
    // l'affichage change tout de suite ; la relecture qui suit corrige si Windows a refusé
    let mut e = p.lock().unwrap();
    let o = match i {
        0 => { let Some(v) = e.wifi else { return crate::util::lance("ms-settings:network-wifi".into(), String::new()) }; e.wifi = Some(!v); Ordre::Wifi(!v) }
        1 => { let Some(v) = e.bluetooth else { return crate::util::lance("ms-settings:bluetooth".into(), String::new()) }; e.bluetooth = Some(!v); Ordre::Bluetooth(!v) }
        _ => { e.sombre = !e.sombre; Ordre::Sombre(e.sombre) }
    };
    let _ = tx.send(o);
}
pub fn demarre(reveil: impl Fn() + Send + 'static) -> (Partage, Sender<Ordre>) {
    let p: Partage = Default::default();
    let (tx, rx) = channel();
    let q = p.clone();
    std::thread::spawn(move || unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        let acces = Radio::RequestAccessAsync().and_then(|a| a.join());
        if !matches!(acces, Ok(RadioAccessStatus::Allowed)) { journal(&format!("commande du Wi-Fi et du Bluetooth indisponible : {acces:?}")); }
        let wmi = Ecran::new();
        relit(&q, &wmi);
        reveil();
        let mut attente = false;
        loop {
            let o = match rx.recv_timeout(Duration::from_millis(if attente { 900 } else { 86_400_000 })) {
                Ok(o) => o,
                // un interrupteur met un moment à prendre effet : on relit une fois le calme revenu
                Err(RecvTimeoutError::Timeout) => { attente = false; relit(&q, &wmi); reveil(); continue }
                Err(_) => return,
            };
            match o {
                Ordre::Lit => { relit(&q, &wmi); reveil(); }
                Ordre::Wifi(v) => { radio(RadioKind::WiFi, v); attente = true; }
                Ordre::Bluetooth(v) => { radio(RadioKind::Bluetooth, v); attente = true; }
                Ordre::Sombre(v) => { theme(v); attente = true; }
                Ordre::Luminosite(mut v) => {
                    // pendant un glissement, seule la dernière valeur compte
                    while let Ok(x) = rx.try_recv() { if let Ordre::Luminosite(n) = x { v = n; } }
                    if let Some(w) = &wmi { w.fixe(v); }
                }
            }
        }
    });
    (p, tx)
}
fn radios() -> Vec<Radio> { Radio::GetRadiosAsync().and_then(|a| a.join()).map(|l| l.into_iter().collect()).unwrap_or_default() }
fn radio(k: RadioKind, v: bool) {
    for r in radios().iter().filter(|r| r.Kind().map(|x| x == k).unwrap_or(false)) {
        let e = r.SetStateAsync(if v { RadioState::On } else { RadioState::Off }).and_then(|a| a.join());
        if !matches!(e, Ok(RadioAccessStatus::Allowed)) { journal(&format!("bascule radio refusée : {e:?}")); }
    }
}
unsafe fn relit(p: &Partage, w: &Option<Ecran>) {
    let l = radios();
    let etat = |k: RadioKind| l.iter().find(|r| r.Kind().map(|x| x == k).unwrap_or(false)).and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
    let e = Etat {
        wifi: etat(RadioKind::WiFi), bluetooth: etat(RadioKind::Bluetooth), sombre: est_sombre(),
        luminosite: w.as_ref().and_then(|w| w.lit()),
        reseau: NetworkInformation::GetInternetConnectionProfile().and_then(|p| p.ProfileName()).map(|s| s.to_string()).unwrap_or_default(),
    };
    *p.lock().unwrap() = e;
}
const THEME: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
unsafe fn est_sombre() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    let _ = RegGetValueW(HKEY_CURRENT_USER, THEME, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n));
    v == 0
}
unsafe fn theme(sombre: bool) {
    let v = (!sombre) as u32;
    for n in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, THEME, n, REG_DWORD.0, Some(&v as *const _ as _), 4); }
    let mut r = 0;
    SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").as_ptr() as isize), SMTO_ABORTIFHUNG, 300, Some(&mut r));
}

/// Luminosité de l'écran intégré, par WMI. Absente sur un PC fixe.
struct Ecran { s: IWbemServices }
impl Ecran {
    unsafe fn new() -> Option<Ecran> {
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let s = l.ConnectServer(&BSTR::from("ROOT\\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
        CoSetProxyBlanket(&s, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).ok()?;
        Some(Ecran { s })
    }
    unsafe fn premier(&self, q: &str) -> Option<IWbemClassObject> {
        let e = self.s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(q), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).ok()?;
        let mut o = [None];
        let mut n = 0;
        let _ = e.Next(3000, &mut o, &mut n);
        o[0].take()
    }
    unsafe fn lit(&self) -> Option<u8> {
        let o = self.premier("SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
        let mut v = VARIANT::default();
        o.Get(w!("CurrentBrightness"), 0, &mut v, None, None).ok()?;
        VariantToUInt32(&v).ok().map(|x| x.min(100) as u8)
    }
    unsafe fn fixe(&self, n: u8) {
        let r = (|| -> Option<()> {
            let o = self.premier("SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
            let mut chemin = VARIANT::default();
            o.Get(w!("__PATH"), 0, &mut chemin, None, None).ok()?;
            let chemin = BSTR::try_from(&chemin).ok()?;
            let mut c = None;
            self.s.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut c), None).ok()?;
            let (mut e, mut s) = (None, None);
            c?.GetMethod(w!("WmiSetBrightness"), 0, &mut e, &mut s).ok()?;
            let i = e?.SpawnInstance(0).ok()?;
            i.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0).ok()?;
            i.Put(w!("Brightness"), 0, &VARIANT::from(n), 0).ok()?;
            self.s.ExecMethod(&chemin, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &i, None, None).ok()
        })();
        if r.is_none() { journal("la luminosité n'a pas pu être changée"); }
    }
}

/// Programme et arguments qui ouvrent un terminal avec Claude Code dedans.
pub fn commande_claude(dossier: &str) -> (String, String) {
    let v = |n: &str| std::env::var(n).unwrap_or_default();
    let d = if dossier.is_empty() || !std::path::Path::new(dossier).is_dir() { v("USERPROFILE") } else { dossier.trim_end_matches('\\').to_string() };
    let cmd = format!("{}\\System32\\cmd.exe", v("WINDIR"));
    let wt = format!("{}\\Microsoft\\WindowsApps\\wt.exe", v("LOCALAPPDATA"));
    // passe par cmd : PowerShell refuse parfois les scripts installés par npm. Le terminal reste ouvert à la sortie.
    if std::fs::symlink_metadata(&wt).is_ok() { (wt, format!("-d \"{d}\" \"{cmd}\" /k claude")) } else { (cmd, format!("/k cd /d \"{d}\" && claude")) }
}
/// Pose « Claude Code » sur le Bureau.
pub unsafe fn raccourci_claude(dossier: &str) {
    let r = (|| -> Result<()> {
        let b = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
        let f = std::path::PathBuf::from(b.to_string().unwrap_or_default()).join("Claude Code.lnk");
        CoTaskMemFree(Some(b.0 as _));
        if f.exists() { return Ok(()); }
        let (e, a) = commande_claude(dossier);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(e))?;
        l.SetArguments(&HSTRING::from(a))?;
        l.SetDescription(w!("Ouvre un terminal et lance Claude Code"))?;
        // l'icône de Claude Code si on la trouve, sinon celle du terminal
        let ic = std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".local\\bin\\claude.exe");
        if ic.exists() { l.SetIconLocation(&HSTRING::from(ic.display().to_string()), 0)?; }
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(f.display().to_string()), true)
    })();
    if let Err(e) = r { journal(&format!("raccourci Claude Code non créé : {e}")); }
}
