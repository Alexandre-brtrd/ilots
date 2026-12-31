//! Ordre et groupes des épingles. Des fonctions pures : elles reçoivent la liste des réglages et rendent la nouvelle.
use super::*;

/// Où tombe une icône qu'on déplace : entre deux cases, ou sur une autre pour former un groupe.
#[derive(Clone, PartialEq, Debug)]
pub enum Cible { Insere(usize), Groupe(String) }

pub fn cle_groupe(g: &str) -> String { format!("g:{g}") }
/// Les cases de la barre, dans l'ordre : une épingle seule, ou tout un groupe.
fn paquets(l: &[Epingle]) -> Vec<(String, Vec<Epingle>)> {
    let mut v: Vec<(String, Vec<Epingle>)> = vec![];
    for e in l {
        let k = if e.groupe.is_empty() { cle_epingle(e) } else { cle_groupe(&e.groupe) };
        match v.iter_mut().find(|x| x.0 == k && !e.groupe.is_empty()) { Some(x) => x.1.push(e.clone()), None => v.push((k, vec![e.clone()])) }
    }
    v
}
fn aplati(l: Vec<(String, Vec<Epingle>)>) -> Vec<Epingle> { l.into_iter().flat_map(|x| x.1).collect() }
/// Nom d'un nouveau groupe : « Jeux » si tout ce qu'il contient en a l'air, sinon « Groupe », avec un numéro s'il est pris.
fn nom_neuf(l: &[Epingle], dedans: &[&Epingle]) -> String {
    let jeux = ["steam", "epic", "battle", "riot", "ubisoft", "ea ", "ea app", "gog", "xbox", "rockstar", "minecraft", "itch"];
    let jeu = |e: &&Epingle| { let n = e.nom.to_lowercase(); jeux.iter().any(|j| n.starts_with(j)) || n == "ea" };
    let base = if dedans.iter().all(jeu) { "Jeux" } else { "Groupe" };
    (1..).map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") }).find(|n| !l.iter().any(|e| &e.groupe == n)).unwrap()
}
/// Ajoute une appli. Avec `retire`, la retire si elle y est déjà.
pub fn ajoute(l: &mut Vec<Epingle>, e: Epingle, retire: bool) {
    match l.iter().position(|x| meme_appli(x, &e)) { Some(i) => if retire { l.remove(i); }, None => l.push(e) }
}
/// Met une appli dans un groupe ; `None` : un nouveau groupe. Vide : la sort de son groupe.
pub fn regroupe(l: &[Epingle], cle: &str, g: Option<&str>) -> Option<Vec<Epingle>> {
    let mut e = l.iter().find(|e| cle_epingle(e) == cle)?.clone();
    let mut p = paquets(l);
    let ancien = cle_groupe(&e.groupe);
    let pos = p.iter().position(|x| x.0 == cle || x.0 == ancien)?;
    for x in &mut p { x.1.retain(|y| cle_epingle(y) != cle); }
    e.groupe = g.map(str::to_string).unwrap_or_else(|| nom_neuf(l, &[&e]));
    let vise = cle_groupe(&e.groupe);
    match p.iter_mut().find(|x| !e.groupe.is_empty() && x.0 == vise && !x.1.is_empty()) {
        Some(x) => x.1.push(e),
        // à sa place si le groupe a disparu avec elle, sinon juste après
        None => { let i = if p[pos].1.is_empty() { pos } else { pos + 1 }; p.insert(i, (String::new(), vec![e])); }
    }
    Some(aplati(p))
}
/// Renomme un groupe ; nom vide : le dissout.
pub fn renomme(l: &[Epingle], g: &str, neuf: &str) -> Vec<Epingle> {
    let mut p = paquets(l);
    for e in p.iter_mut().flat_map(|x| &mut x.1) { if e.groupe == g { e.groupe = neuf.into(); } }
    aplati(p)
}
/// Dépose la case `cle` à sa cible. `neuve` : l'appli n'était pas encore épinglée.
pub fn deplace(l: &[Epingle], cle: &str, neuve: Option<Epingle>, cible: Cible) -> Option<Vec<Epingle>> {
    let mut p = paquets(l);
    let pos = p.iter().position(|x| x.0 == cle);
    let pris = match pos { Some(i) => p.remove(i).1, None => vec![neuve?] };
    match cible {
        Cible::Insere(i) => { let i = if pos.is_some_and(|q| q < i) { i - 1 } else { i }; p.insert(i.min(p.len()), (cle.into(), pris)); }
        Cible::Groupe(t) => {
            let x = p.iter_mut().find(|x| x.0 == t)?;
            let g = match t.strip_prefix("g:") { Some(g) => g.to_string(), None => nom_neuf(l, &x.1.iter().chain(&pris).collect::<Vec<_>>()) };
            x.1.extend(pris);
            for e in &mut x.1 { e.groupe = g.clone(); }
        }
    }
    Some(aplati(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(t: &str) -> Vec<Epingle> {
        t.split(' ').map(|x| {
            let (n, g) = x.split_once('/').unwrap_or((x, ""));
            Epingle { nom: n.into(), exe: n.into(), groupe: g.into(), ..Default::default() }
        }).collect()
    }
    fn t(l: &[Epingle]) -> String {
        l.iter().map(|e| if e.groupe.is_empty() { e.nom.clone() } else { format!("{}/{}", e.nom, e.groupe) }).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn groupes() {
        assert_eq!(t(&regroupe(&l("a b c"), "ep:b", None).unwrap()), "a b/Groupe c");
        assert_eq!(t(&regroupe(&l("a b/X c"), "ep:c", Some("X")).unwrap()), "a b/X c/X");
        // sortie d'un groupe : juste après lui, ou à sa place s'il était seul
        assert_eq!(t(&regroupe(&l("a b/X c/X d"), "ep:b", Some("")).unwrap()), "a c/X b d");
        assert_eq!(t(&regroupe(&l("a b/X d"), "ep:b", Some("")).unwrap()), "a b d");
        assert_eq!(t(&renomme(&l("a/X b c/X"), "X", "Jeux")), "a/Jeux c/Jeux b");
        assert_eq!(t(&renomme(&l("a/X b/X c"), "X", "")), "a b c");
    }
    #[test]
    fn deplacements() {
        assert_eq!(t(&deplace(&l("a b c"), "ep:a", None, Cible::Insere(3)).unwrap()), "b c a");
        assert_eq!(t(&deplace(&l("a b c"), "ep:c", None, Cible::Insere(0)).unwrap()), "c a b");
        assert_eq!(t(&deplace(&l("a b/X c/X"), "g:X", None, Cible::Insere(0)).unwrap()), "b/X c/X a");
        assert_eq!(t(&deplace(&l("a b"), "ep:z", Some(l("z").remove(0)), Cible::Insere(1)).unwrap()), "a z b");
        assert_eq!(t(&deplace(&l("steam epic b"), "ep:epic", None, Cible::Groupe("ep:steam".into())).unwrap()), "steam/Jeux epic/Jeux b");
        assert_eq!(
            t(&deplace(&l("a/Groupe b c"), "ep:c", None, Cible::Groupe("ep:b".into())).unwrap()),
            "a/Groupe b/Groupe 2 c/Groupe 2".replace(" 2 c", " 2 c")
        );
        assert!(deplace(&l("a b"), "ep:z", None, Cible::Insere(1)).is_none());
    }
}
