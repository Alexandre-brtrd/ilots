//! Notifications reçues par Windows, relevées par l'interface prévue pour ça. Rien n'est gardé sur le disque.
use super::VEILLE;
use crate::socle::{fichiers::*, formats::*};
use crate::systeme::image::Img;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::UI::Notifications::*;
use windows::UI::Notifications::Management::*;
use windows::core::*;

#[derive(Clone, Default)]
pub struct Notif { pub id: u32, pub appli: String, pub aumid: String, pub titre: String, pub texte: String, pub quand: i64, pub logo: Option<(u64, Arc<Img>)> }
#[derive(Default)]
pub struct Etat { pub l: Vec<Notif>, pub refus: bool,
    /// Arrivées depuis le dernier passage, à annoncer.
    pub neuves: Vec<Notif>,
    /// Effacées par toi : elles ne reviennent pas, même si Windows tarde ou refuse de les retirer.
    masques: HashSet<u32> }
impl Etat {
    pub fn efface(&mut self, id: u32) { self.masques.insert(id); self.l.retain(|n| n.id != id); }
    /// Rend ce qu'il faut retirer du côté de Windows : (numéro, appli).
    pub fn vide(&mut self) -> Vec<(u32, String)> { self.masques.extend(self.l.iter().map(|n| n.id)); self.l.drain(..).map(|n| (n.id, n.aumid)).collect() }
}
pub type Partage = Arc<Mutex<Etat>>;
pub enum Ordre { Efface(u32), Vide(Vec<(u32, String)>) }
pub fn demarre(reveil: impl Fn() + Send + 'static) -> (Partage, Sender<Ordre>) {
    let p: Partage = Default::default();
    let (tx, rx) = channel();
    let q = p.clone();
    std::thread::spawn(move || {
        unsafe { let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED); }
        let refuse = |m: String| { journal(&format!("notifications illisibles : {m}")); q.lock().unwrap().refus = true; reveil(); };
        let e = match UserNotificationListener::Current() { Ok(e) => e, Err(x) => return refuse(format!("{x:?}")) };
        let mut dit = false;
        loop {
            let a = e.RequestAccessAsync().and_then(|a| a.join());
            if matches!(a, Ok(UserNotificationListenerAccessStatus::Allowed)) { break; }
            // l'accès peut être donné plus tard dans les réglages de Windows
            if !dit { dit = true; refuse(format!("{a:?}")); }
            std::thread::sleep(Duration::from_secs(30));
        }
        if dit { q.lock().unwrap().refus = false; reveil(); }
        let mut logos: HashMap<String, Option<(u64, Arc<Img>)>> = HashMap::new();
        let mut signale = false;
        loop {
            if VEILLE.notifs() {
                match releve(&e, &q, &mut logos) {
                    Ok(change) => { if signale { signale = false; q.lock().unwrap().refus = false; reveil(); } else if change { reveil(); } }
                    Err(x) => if !signale { signale = true; refuse(format!("{x:?}")); }
                }
            }
            match rx.recv_timeout(Duration::from_millis(if crate::systeme::processus::sur_pile() { 3000 } else { 1500 })) {
                Ok(Ordre::Efface(i)) => if let Err(x) = e.RemoveNotification(i) { journal(&format!("notification non retirée : {x:?}")); },
                // la demande groupée n'agit pas toujours : une par une, puis appli par appli pour ce qui résiste
                Ok(Ordre::Vide(l)) => {
                    let mut rate: HashSet<String> = HashSet::new();
                    for (i, a) in l { if e.RemoveNotification(i).is_err() { rate.insert(a); } }
                    let _ = e.ClearNotifications();
                    if !rate.is_empty() {
                        journal(&format!("notifications retirées par appli : {}", rate.len()));
                        if let Ok(h) = ToastNotificationManager::History() {
                            for a in rate.iter().filter(|a| !a.is_empty()) {
                                if let Err(x) = h.ClearWithId(&HSTRING::from(a)) { journal(&format!("notifications de {a} non retirées : {x:?}")); }
                            }
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
                _ => {}
            }
        }
    });
    (p, tx)
}
fn releve(e: &UserNotificationListener, p: &Partage, logos: &mut HashMap<String, Option<(u64, Arc<Img>)>>) -> Result<bool> {
    let l = e.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let (avant, masques): (HashMap<u32, Notif>, HashSet<u32>) = {
        let s = p.lock().unwrap();
        (s.l.iter().map(|n| (n.id, n.clone())).collect(), s.masques.clone())
    };
    let mut la = HashSet::new();
    let (mut tout, mut neuves) = (vec![], vec![]);
    for n in &l {
        let Ok(id) = n.Id() else { continue };
        la.insert(id);
        if masques.contains(&id) { continue; }
        if let Some(v) = avant.get(&id) { tout.push(v.clone()); continue; }
        if let Ok(v) = lit(&n, id, logos) {
            // celles qui dormaient déjà là ne s'annoncent pas
            if crate::socle::formats::epoch() - v.quand < 12 { neuves.push(v.clone()); }
            tout.push(v);
        }
    }
    tout.sort_by_key(|n| std::cmp::Reverse((n.quand, n.id)));
    let mut s = p.lock().unwrap();
    // les numéros disparus de Windows n'ont plus besoin d'être retenus
    s.masques.retain(|i| la.contains(i));
    tout.retain(|n| !s.masques.contains(&n.id));
    neuves.retain(|n| !s.masques.contains(&n.id));
    let change = !neuves.is_empty() || tout.len() != avant.len() || tout.iter().any(|n| !avant.contains_key(&n.id));
    s.l = tout;
    s.neuves.extend(neuves);
    Ok(change)
}
fn lit(n: &UserNotification, id: u32, logos: &mut HashMap<String, Option<(u64, Arc<Img>)>>) -> Result<Notif> {
    let mut o = Notif { id, quand: unix_de_windows(n.CreationTime()?.UniversalTime as u64), ..Default::default() };
    if let Ok(a) = n.AppInfo() {
        o.aumid = a.AppUserModelId().map(|s| s.to_string()).unwrap_or_default();
        if let Ok(d) = a.DisplayInfo() {
            o.appli = d.DisplayName().map(|s| s.to_string()).unwrap_or_default();
            o.logo = logos.entry(o.aumid.clone()).or_insert_with(|| {
                let f = d.GetLogo(windows::Foundation::Size { Width: 64.0, Height: 64.0 }).ok()?.OpenReadAsync().ok()?.join().ok()?;
                let i = unsafe { crate::systeme::image::decode(&f.cast().ok()?, 72, 0.0) }?;
                Some((crate::socle::formats::graine_px(&i.px), Arc::new(i)))
            }).clone();
        }
    }
    let b = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    let t: Vec<String> = b.GetTextElements()?.into_iter().filter_map(|t| t.Text().ok())
        .map(|t| t.to_string().split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty()).collect();
    o.titre = t.first().cloned().unwrap_or_else(|| o.appli.clone());
    o.texte = t.get(1..).map(|r| r.join(" · ")).unwrap_or_default();
    Ok(o)
}
