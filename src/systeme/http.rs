//! Lecture d'une page ou d'un fichier par HTTPS, morceau par morceau et avec une taille maximale.
use windows::Win32::Networking::WinHttp::*;
use windows::core::*;

pub struct Client {
    pub agent: String,
    /// Résolution, connexion, envoi et réception, en millisecondes.
    pub delais: [i32; 4],
    /// Variable d'environnement qui donne le port d'un faux serveur local, pour les essais.
    pub essai: &'static str,
    /// En essai, le chemin commence par le nom du vrai serveur.
    pub prefixe: bool,
}
pub enum Echec { Code(u32), Autre(String) }
impl std::fmt::Display for Echec {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self { Echec::Code(c) => write!(f, "Le site a répondu {c}"), Echec::Autre(t) => f.write_str(t) }
    }
}
impl From<&str> for Echec { fn from(t: &str) -> Echec { Echec::Autre(t.into()) } }
impl From<Error> for Echec { fn from(e: Error) -> Echec { Echec::Autre(e.message()) } }
impl From<String> for Echec { fn from(t: String) -> Echec { Echec::Autre(t) } }

impl Client {
    /// `f` reçoit chaque morceau, et la taille annoncée (0 si le serveur ne la donne pas).
    pub fn lit(&self, hote: &str, chemin: &str, max: usize, mut f: impl FnMut(&[u8], usize) -> std::result::Result<(), String>) -> std::result::Result<(), Echec> {
        let port = std::env::var(self.essai).ok().and_then(|p| p.parse::<u16>().ok());
        let chemin = if port.is_some() && self.prefixe { format!("/{hote}{chemin}") } else { chemin.into() };
        unsafe {
            let s = WinHttpOpen(&HSTRING::from(&self.agent), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
            if s.is_null() { return Err("Réseau indisponible".into()); }
            let [a, b, c, d] = self.delais;
            let _ = WinHttpSetTimeouts(s, a, b, c, d);
            let c = match port { Some(p) => WinHttpConnect(s, w!("127.0.0.1"), p, 0), None => WinHttpConnect(s, &HSTRING::from(hote), 443, 0) };
            let sur = if port.is_some() { WINHTTP_OPEN_REQUEST_FLAGS(0) } else { WINHTTP_FLAG_SECURE };
            let q = WinHttpOpenRequest(c, w!("GET"), &HSTRING::from(chemin), None, None, std::ptr::null(), sur);
            let r = recoit(q, max, &mut f);
            for h in [q, c, s] { if !h.is_null() { let _ = WinHttpCloseHandle(h); } }
            r
        }
    }
    pub fn octets(&self, hote: &str, chemin: &str, max: usize) -> std::result::Result<Vec<u8>, Echec> {
        let mut v = vec![];
        self.lit(hote, chemin, max, |b, _| { v.extend_from_slice(b); Ok(()) })?;
        Ok(v)
    }
}
unsafe fn recoit(q: *mut core::ffi::c_void, max: usize, f: &mut dyn FnMut(&[u8], usize) -> std::result::Result<(), String>) -> std::result::Result<(), Echec> {
    WinHttpSendRequest(q, None, None, 0, 0, 0)?;
    WinHttpReceiveResponse(q, std::ptr::null_mut())?;
    let nombre = |k: u32| {
        let (mut v, mut l) = (0u32, 4u32);
        WinHttpQueryHeaders(q, k | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut v as *mut _ as *mut _), &mut l, std::ptr::null_mut()).ok().map(|_| v)
    };
    let etat = nombre(WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
    if etat != 200 { return Err(Echec::Code(etat)); }
    let total = nombre(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0) as usize;
    if total > max { return Err("Fichier trop gros".into()); }
    let (mut b, mut lus) = (vec![0u8; 65536], 0usize);
    loop {
        let mut n = 0u32;
        WinHttpReadData(q, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
        if n == 0 { break; }
        lus += n as usize;
        if lus > max { return Err("Fichier trop gros".into()); }
        f(&b[..n as usize], total)?;
    }
    if total > 0 && lus < total { return Err("Téléchargement interrompu".into()); }
    Ok(())
}
