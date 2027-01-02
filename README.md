# Îlots

**La barre des tâches que Windows 11 aurait pu avoir.**

Îlots remplace la barre de Windows par des îlots de verre sombre qui flottent en bas de l'écran. Tes applis, ta musique, ton Wi-Fi, les mesures de ton PC : tu survoles, tout s'ouvre. Tu lances un jeu, tout disparaît.

Un seul fichier d'environ 4 Mo, écrit en Rust, sans droits d'administrateur.

![Îlots : la barre, l'île et trois menus ouverts](docs/apercu.jpg)

<sub>Images produites par Îlots avec des données d'exemple.</sub>

## Pourquoi Îlots

- **Tout au survol.** Régler le son, changer de réseau, connecter un casque ou voir ce qui ralentit le PC se fait sans ouvrir une seule fenêtre de paramètres.
- **Un seul outil.** Barre, menu Démarrer, recherche, Alt+Tab, presse-papiers, île, fonds animés et écran de veille partagent le même style et le même panneau de contrôle.
- **Tu gardes le choix.** Chaque fonction s'éteint d'un clic. Menu Démarrer, recherche, Alt+Tab : celui de Windows reprend alors sa place.
- **Discret.** En plein écran, la barre et l'île s'effacent et les fonds se mettent en pause. Écran éteint ou session verrouillée, les mesures s'arrêtent aussi.
- **Sans risque pour Windows.** Aucun fichier du système n'est modifié. Si Îlots s'arrête ou plante, la barre d'origine revient.

## Ce qu'il sait faire

### La barre
- Icônes en noir et blanc, en couleur quand l'appli tourne.
- Groupes d'applis : dépose une icône sur une autre.
- Aperçu des fenêtres au survol, avec ce qui s'y passe : musique, appel en cours, téléchargement, volume de l'appli.
- Clic droit : lancer en administrateur, ouvrir l'emplacement, épingler, fermer, ou toutes les options de Windows.
- Une appli désinstallée quitte la barre toute seule ; déplacée, elle est raccrochée.

### Les menus
| Îlot | Au survol |
|---|---|
| Performances | processeur, mémoire, carte graphique, disque, réseau, applis les plus gourmandes, nettoyage de l'arrière-plan |
| Usages d'IA | limites Claude sur 5 heures et 7 jours, et d'autres services à brancher soi-même |
| Musique | morceau, avancement, commandes |
| Presse-papiers | les 25 dernières copies : textes, images, fichiers |
| Réseau | Wi-Fi, appareils Bluetooth, mode sombre, luminosité, volume |
| Son | volume général, et un volume par appli |
| Heure | agenda |

### L'île
Une petite pilule en haut de l'écran, qui s'étire pour annoncer un nouveau morceau, le volume, une copie ou une batterie faible. Ouverte, elle a six pages : accueil (musique, minuteur, raccourcis), météo, Pomodoro, notifications, fond d'écran et réglages.

![Trois pages de l'île : accueil, météo et Pomodoro](docs/ile.jpg)

### Démarrer, recherche et Alt+Tab
- **Démarrer** (touche Windows) : épingles, applis, dossiers et fichiers récents.
- **Recherche** (Win+S) : applis, fichiers et paramètres de Windows.
- **Alt+Tab** : aperçus en direct, de la fenêtre la plus récente à la plus ancienne.

![La recherche et la page de réglages](docs/menus.jpg)

### Les fonds d'écran animés
- **17 scènes dessinées en direct**, dont onze en caractères ASCII : vagues, aurore, trou noir, koïs, méduses... Plusieurs réagissent à la souris.
- **Tes vidéos, GIF et images**, et les fonds vidéo et image auxquels tu es abonné dans Wallpaper Engine.
- **Une recherche en ligne** : NASA, Wikimedia Commons et Wallhaven.
- **Ta propre scène** : un fichier `.hlsl`, le langage qui programme la carte graphique pour calculer chaque pixel de l'image.

![Neuf des fonds animés d'Îlots](docs/fonds.jpg)

### L'écran de veille
Après 5 minutes sans toucher au PC, l'écran devient flou et l'heure s'affiche en grand, avec la météo, le calendrier, les notifications et la musique. Cinq horloges, trois dispositions, six couleurs, et un aperçu en direct pour tout régler. Il ne vient pas pendant un jeu ou un film.

![Quatre styles de l'écran de veille](docs/veille.jpg)

Le [guide complet](docs/GUIDE.md) détaille chaque fonction.

## Installation

1. Télécharge `ilots.exe` dans la [page des versions](https://github.com/Alexandre-brtrd/ilots/releases), en haut de la liste.
2. Lance-le. « Oui » l'installe et le démarre avec Windows, « Non » fait un simple essai.

Au premier lancement, Îlots reprend les applis épinglées dans la barre de Windows. L'exécutable n'est pas signé : Windows peut afficher un avertissement. La page de chaque version donne son empreinte SHA-256, pour vérifier le fichier.

**Désinstaller :** clic droit sur l'heure, « Désinstaller ».
**La barre de Windows ne revient pas ?** Lance `ilots.exe --restaurer`.

## Prise en main

| Geste | Effet |
|---|---|
| Survoler un îlot | ouvre son menu |
| Molette sur le son ou sur l'île | règle le volume |
| Clic du milieu sur une appli | ouvre une nouvelle fenêtre |
| Glisser une icône | la déplace, ou crée un groupe |
| Touche Windows, Win+S, Alt+Tab | Démarrer, recherche, fenêtres |
| Win+T | parcourt la barre au clavier |
| Ctrl+Maj+Entrée | lance le résultat choisi en administrateur |
| Clic droit sur l'heure | réglages, gestionnaire des tâches, quitter |

## Options

Le **panneau de contrôle** (les deux curseurs, près de l'heure) allume et éteint l'essentiel. « Tous les réglages » ouvre la page complète, où chaque changement est immédiat.

| Groupe | Réglages |
|---|---|
| Barre | îlots au centre ou sur les côtés, icônes en noir et blanc, fond assorti aux fenêtres agrandies, un ou plusieurs écrans, masquage pendant les jeux |
| Fonctions | menu Démarrer, recherche, Alt+Tab, activités en direct, presse-papiers, applis cachées |
| Île et démarrage | île visible, ouverture au survol ou au clic, maintien sur une fenêtre agrandie, fonds animés, °C ou °F, lancement avec Windows |
| Écran de veille | attente, horloge, disposition, couleur, arrière-plan, flou, et ce qui s'affiche |
| Tailles | hauteur de la barre, opacité du verre, délai des menus, taille de l'île |

Quelques options ne sont que dans `%APPDATA%\Ilots\config.json`, que la page de réglages sait ouvrir :

| Clé | Rôle | Valeur de départ |
|---|---|---|
| `police` | police de la barre | `Segoe UI Variable Text` |
| `gestionnaire_des_taches` | programme ouvert par un clic sur les performances | `taskmgr.exe` |
| `explorateur` | explorateur ouvert par Win+E ; vide : celui de Windows | vide |
| `ile_minuteurs` | durées proposées par le minuteur, en minutes | `[1, 5, 10, 25, 50]` |
| `releve_claude_min` | minutes entre deux relevés des limites Claude ; `0` : jamais | `10` |

## Comment ça marche

- **La barre de Windows est cachée, pas supprimée.** Îlots dessine ses propres fenêtres à la place, avec Direct2D. Un petit processus gardien surveille : si Îlots s'arrête d'un coup, il rend la barre d'origine et relance Îlots.
- **Chaque mesure a son propre fil.** Un réseau lent ou une appli bloquée ne fige pas l'affichage.
- **Les fonds animés vivent dans un processus à part.** Leur coût se lit dans le Gestionnaire des tâches et dans l'île. Éteints, ce processus n'existe pas.
- **Les menus des autres logiciels aussi.** « Toutes les options de Windows » s'ouvre à part : si une extension plante, la barre continue.

### Vie privée
Pas de compte, pas de publicité, pas de statistiques d'usage. Îlots n'utilise Internet que pour :
- la **météo** : la ville ou la position arrondie, envoyée à Open-Meteo, seulement si tu la configures ;
- la **recherche de fonds en ligne** : le mot cherché, envoyé au site choisi ;
- les **limites Claude** : relevées par Claude Code, s'il est installé.

L'historique du presse-papiers reste en mémoire vive et disparaît à l'arrêt.

### Organisation du code
Dans `src/`, chaque dossier ne connaît que ceux qui le précèdent :

| Dossier | Rôle |
|---|---|
| `socle` | textes, dates, fichiers, réglages |
| `systeme` | Windows, un sujet par fichier : fenêtres, clavier, processus, zone cachée, installation |
| `applis` | fenêtres ouvertes, épingles, groupes, icônes |
| `releves` | ce qui se mesure ou s'écoute, un fil par source : performances, IA, musique, météo, Wi-Fi... |
| `dessin` | Direct2D, boutons, curseurs, pictogrammes |
| `fond` | le sous-processus des fonds animés et sa galerie |
| `repos` | l'écran de veille : son fond, son dessin, et quand il apparaît |
| `barre`, `menus`, `bascule`, `ile` | ce qui se voit ; chaque vue reçoit ses données et son propre état, jamais ceux des autres |
| `app` | relie le tout : messages de Windows, clics, survol, écrans |

`ilots.exe --demo dossier` dessine tous les écrans avec des données factices. `cargo test` vérifie les calculs.

### Compiler soi-même
1. Installe [Rust](https://rustup.rs) et MinGW-w64, qui fournit `windres` et l'éditeur de liens.
2. Ajoute la cible : `rustup target add x86_64-pc-windows-gnu`
3. Compile : `cargo build --release --target x86_64-pc-windows-gnu`

Le programme est dans `target\x86_64-pc-windows-gnu\release`.

## Limites connues

- Projet jeune, pensé pour Windows 11 et utilisé au quotidien sur un seul PC portable.
- L'affichage sur deux écrans n'a pas encore été vérifié en conditions réelles.
- L'interface est en français seulement.
- Dans une appli lancée en administrateur, Alt+Tab reste celui de Windows.

## Remerciements

À [frame-rust](https://github.com/aliumutidiz/frame-rust) pour plusieurs idées sur les fonds animés, à leo.code.art pour l'inspiration des vagues ASCII, et à [Open-Meteo](https://open-meteo.com) pour la météo (CC BY 4.0). Composants tiers : [LICENCES-TIERS.md](LICENCES-TIERS.md).

## Licence

[MIT](LICENSE) : tu peux utiliser, modifier et redistribuer Îlots, en gardant la mention de licence.
