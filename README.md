# Îlots

Barre des tâches pour Windows 11, écrite en Rust : des îlots de verre sombre, des widgets et des menus au survol.

![Aperçu](docs/apercu.png)

- Widgets : performances, usages d'IA, musique, réseau, son, batterie, agenda
- Icônes en noir et blanc, en couleur quand l'appli tourne
- Groupes d'applis, glisser-déposer
- Menu Démarrer avec applis, dossiers et fichiers récents
- Recherche d'applis, de fichiers et de paramètres (Win+S)
- Disparaît pendant les jeux en plein écran
- La barre de Windows revient si Îlots s'arrête ou plante

> Version 1.0.0, projet jeune : testé sur un seul PC portable. L'affichage sur deux écrans n'a pas encore été vérifié en conditions réelles. L'exécutable n'est pas signé.

## Utilisation
- Lancer `ilots.exe` : « Oui » installe, « Non » fait un simple essai.
- Les deux curseurs, près de l'heure : le panneau de contrôle. L'île, les fonds animés, le menu Démarrer, la recherche, Alt+Tab, le presse-papiers, les applis cachées et les activités en direct s'y allument et s'y éteignent d'un clic. On y trouve aussi tous les réglages, et de quoi quitter.
- « Îlots » dans le menu Démarrer de Windows, pendant qu'elle tourne : ouvre les réglages.
- Clic droit sur l'heure : réglages, dossier des IA, brancher Claude Code, quitter, désinstaller.
- Clic droit sur une appli : épingler, détacher, déplacer, fermer. Clic du milieu : nouvelle fenêtre.
- Molette sur le son : volume.
- Secours si la barre Windows ne revient pas : `ilots.exe --restaurer`.

## Applis
- « + » : chercher une appli, cliquer pour l'ajouter ou la retirer. On peut aussi glisser un raccourci sur la barre.
- Logo en couleur : l'appli tourne. Noir et blanc : elle est fermée.

- Survoler une appli en couleur : aperçu de ses fenêtres et bouton « Quitter ».
- Activités en direct, dans cet aperçu et dans Alt+Tab : musique (pochette, commandes, avancement), appel en cours et sa durée, téléchargement du navigateur, avancement écrit dans le titre de la fenêtre, dernière notification, son de l'appli avec son propre volume. Rien n'est relevé quand aucun aperçu n'est ouvert. Pour les couper : `"activites": false` dans les réglages.
- La bande unie sous la barre, quand une fenêtre est agrandie, arrive et repart en fondu. La barre aussi, avant et après le plein écran.

## Groupes et ordre
- Glisser une icône entre deux autres : la déplacer. Glisser une appli ouverte dans les épingles l'épingle.
- La déposer sur une autre : créer un groupe, qui s'ouvre au survol.
- Clic droit sur un groupe : renommer ou dissocier. Clic droit sur une appli du groupe : la sortir.

## Nettoyer l'arrière-plan
En bas du menu des performances : liste des applis sans fenêtre. Îlots ferme celles qui sont cochées et retient les choix.

## Applis désinstallées
Îlots vérifie que chaque épingle vise un programme encore présent. Déplacé ou réinstallé, il est raccroché à la même place. Désinstallé, son icône s'en va au bout d'une à deux minutes, ou dès qu'on clique dessus ; l'île le signale. Si son raccourci reste dans le menu Démarrer (mise à jour en cours), elle attend dix minutes.

## Options du clic droit
Dans la recherche et dans Démarrer, sur une appli ou un fichier : exécuter en tant qu'administrateur, ouvrir l'emplacement, ouvrir avec, épingler, copier le chemin, désinstaller, propriétés. « Toutes les options de Windows » ouvre le menu complet, avec les ajouts des autres logiciels ; il tourne dans un processus à part, fermé avec lui. Ctrl+Maj+Entrée ou Ctrl+Maj+clic lance en administrateur.

## Recherche
Loupe ou Win+S : applis, paramètres de Windows, fichiers et dossiers du dossier personnel. Flèches et Entrée pour ouvrir, clic droit pour les options. Seuls les noms sont lus, et oubliés deux minutes après. Pour revenir à celle de Windows : `recherche` à `false` dans les réglages.

## L'île

Une pilule noire en haut au centre de l'écran principal.

- Au repos, une simple barrette. Survolée (ou cliquée), elle s'ouvre : musique avec pochette, avancement et commandes, minuteur (1, 5, 10, 25 ou 50 min), et quatre boutons : couper le micro, capture d'écran, rester éveillé, mode sombre. Sans musique, elle montre l'heure et la date.
- Six pages, qu'on fait défiler en glissant sur le côté (souris, deux doigts sur le pavé tactile, molette, ou les points du bas) :
  1. l'accueil ;
  2. la météo : maintenant, les prochaines heures, les cinq jours suivants. Il faut d'abord choisir une ville ou « Utiliser ma position ». Données [Open-Meteo](https://open-meteo.com) (CC BY 4.0) : la ville cherchée et ses coordonnées lui sont envoyées, rien d'autre. La position de Windows est arrondie à un kilomètre environ avant l'envoi ;
  3. le Pomodoro : 25 min de travail, 5 min de pause, et une longue pause de 15 min après quatre sessions ;
  4. les notifications de Windows : les lire, les effacer, ouvrir l'appli. Rien n'est écrit sur le disque ;
  5. le fond d'écran animé : l'allumer, l'éteindre, en changer, voir ce qu'il consomme ;
  6. les réglages : ce qu'elle annonce, ses quatre boutons, sa taille, ouverture au survol ou au clic, °C ou °F.
- La molette sur une durée du minuteur la change.
- Pomodoro : durées réglables avec − et + ou la molette, enchaînement automatique, bilan du jour. Pendant le travail, l'île retient ses annonces de notifications, de musique et de copies ; les notifications restent dans leur page. Il continue en plein écran et reprend après un redémarrage.
- Elle reste dépliée tant que de la musique joue ou qu'un minuteur tourne, et signale par une icône le micro ou la caméra en cours d'utilisation, et « rester éveillé ».
- Elle s'étire d'elle-même pour annoncer le volume (à la place de la bulle de Windows), le chargeur, la batterie faible, une copie, un nouveau morceau, un changement de réseau, le verrouillage des majuscules, la limite Claude à 80 et 95 %, et la fin du minuteur.
- Elle disparaît dès qu'une appli est en plein écran ou agrandie sur cet écran. Le minuteur continue et sonne quand même.
- Clic droit sur l'heure ou sur l'île : la retirer, ou la garder par-dessus une fenêtre agrandie (`ile`, `ile_agrandie` dans les réglages). Éteinte, elle met le Pomodoro en pause et laisse l'écran se mettre en veille ; un minuteur lancé sonne quand même. La molette sur l'île règle le volume.

## Fonds d'écran animés

Éteints au départ. On les allume depuis l'île (5e page) ; la galerie s'ouvre de là, ou par un clic droit sur l'heure.

- Fichiers : MP4, MOV, MKV, WebM, AVI, WMV, MPEG, 3GP, GIF, images, ou un dossier entier, déposés dans la galerie ou sur l'île. C'est Windows qui décode : HEVC, AV1 et VP9 peuvent demander une extension gratuite du Microsoft Store. Les fichiers restent où ils sont, rien n'est copié.
- Onze fonds en caractères colorés : Vagues ASCII, Aurore boréale, Coulée de lave, Trou noir, Néon sous la pluie, Lune et cerisier, Bassin de koïs, Méduses, Phare dans la brume, Sous-bois aux lucioles, Dunes au crépuscule. Réglages : intensité, taille des caractères, vitesse, teinte. « Vagues ASCII » s'inspire du reel « ASCII Waves » de leo.code.art.
- Six autres scènes, calculées en direct et réactives à la souris : Caractères, Encre, Points, Étoiles, Relief, Pluie de code.
- Effets de souris sur n'importe quel fond : profondeur, ondes d'eau, lampe, traînée. Réglages par fond : force, luminosité, couleurs, flou, vitesse, cadrage ou teinte.
- Les effets de souris se coupent d'un coup pour tous les fonds, dans la galerie ou depuis l'île.
- Un fond par écran, changement automatique, son des vidéos (coupé au départ).
- En pause dès qu'une fenêtre est en plein écran, et aussi quand elle est agrandie (réglable), session verrouillée ou économiseur de batterie. Chaque écran est jugé séparément.
- Tout tourne dans un processus à part, enfant d'Îlots : son coût se lit dans le Gestionnaire des tâches, dans l'île et dans le menu des performances. Éteint, il n'existe pas.
- Onglet « Workshop » : les fonds vidéo et image auxquels tu es abonné dans Wallpaper Engine, lus là où Steam les range. Les scènes, pages web et applis ne sont pas lues.
- Onglet « En ligne » : recherche dans la médiathèque de la NASA (domaine public), Wikimedia Commons (licences libres, auteur et licence gardés avec le fond) et Wallhaven (images fixes, usage personnel). Le mot cherché est envoyé au site choisi, rien d'autre. Les fichiers vont dans `%APPDATA%\Ilots\fonds`.
- Des boutons ouvrent MoeWalls, MotionBGs et DesktopHut dans le navigateur ; tant que la galerie est ouverte, une vidéo qui arrive dans Téléchargements est proposée.
- Les fonds ASCII tournent à 60 images par seconde ; la galerie permet de les limiter à 30 ou 15 pour soulager la carte graphique. Une vidéo qui se fige est relancée sans la carte graphique. Sur un portable à deux cartes graphiques, la plus sobre est utilisée.
- Merci à [frame-rust](https://github.com/aliumutidiz/frame-rust) (MIT / Apache-2.0), dont viennent plusieurs idées : la recherche de Steam, les banques sans clé, la carte graphique sobre.
- Fond maison : un fichier `.hlsl` avec une seule fonction, `float3 fond(float2 uv, float2 p, float t, float2 m)` (position de 0 à 1, position en hauteurs d'écran, secondes, souris).

## Wi-Fi et Bluetooth

L'icône de la barre montre la force du Wi-Fi. La survoler ouvre le menu. Sur les deux grandes tuiles, le rond allume ou éteint, le reste ouvre la liste.

- Bluetooth : les appareils enregistrés, leur batterie quand ils l'annoncent, connexion et déconnexion en un clic, et l'ajout d'un nouvel appareil. Windows ne permet de connecter à la demande que les casques et enceintes ; souris, claviers et manettes se connectent quand on les allume.
- Wi-Fi : les réseaux à portée, connexion en un clic, mot de passe tapé sur place, affichable avec l'œil (enregistré par Windows, jamais par Îlots). Les réseaux d'entreprise ou d'école qui demandent un identifiant passent par Windows.
- Windows 11 peut exiger que la localisation soit activée pour lister les réseaux Wi-Fi.

## Alt+Tab
Aperçus en direct, de la fenêtre la plus récente à la plus ancienne. Tab, Maj+Tab, flèches ou souris pour choisir ; relâcher Alt pour ouvrir, Échap pour annuler. Un appui bref passe à la fenêtre précédente sans rien afficher. Celui de Windows reste en jeu, et quand l'appli au premier plan est lancée en administrateur. Pour le garder partout : `alt_tab` à `false` dans les réglages.

## Presse-papiers
Survoler l'icône : les 25 dernières copies (textes, images, fichiers). Un clic recopie l'élément, la croix l'efface. L'historique reste en mémoire vive, disparaît à l'arrêt, et ignore ce que les gestionnaires de mots de passe marquent comme secret. Pour s'en passer : `presse_papiers` à `false`.

## Menu Démarrer
Bouton ou touche Windows : épingles, puis applis, dossiers et fichiers récents. « Toutes les applis » donne la liste complète. Taper cherche, flèches et Entrée lancent. Pour revenir à celui de Windows : `menu_demarrer` à `false` dans les réglages.

## Usages Claude
Toutes les 10 minutes, Îlots lance `claude -p /usage` et en lit les pourcentages. `releve_claude_min` à `0` l'arrête.

## Ajouter une IA
Dans le dossier `ia` (clic droit sur l'heure), copier `exemple.json`, passer `actif` à `true`, puis indiquer
soit un `fichier` JSON à lire, soit une `commande` qui écrit du JSON. `limites` dit où trouver chaque pourcentage.

## Organisation du code
Dans `src/`, chaque dossier ne connaît que ceux qui le précèdent :

| Dossier | Rôle |
|---|---|
| `socle` | textes, dates, fichiers, réglages |
| `systeme` | Windows, un sujet par fichier : fenêtres, clavier, processus, zone cachée, installation |
| `applis` | fenêtres ouvertes, épingles, groupes, icônes |
| `releves` | ce qui se mesure ou s'écoute, un fil par source : performances, IA, musique, météo, Wi-Fi... |
| `dessin` | Direct2D, boutons, curseurs, pictogrammes |
| `fond` | le sous-processus des fonds animés et sa galerie |
| `barre`, `menus`, `bascule`, `ile` | ce qui se voit ; chaque vue reçoit ses données et son propre état, jamais ceux des autres |
| `app` | relie le tout : messages de Windows, clics, survol, écrans |

`ilots.exe --demo dossier` dessine tous les écrans avec des données factices. `cargo test` vérifie les calculs.

## Compiler
Avec Rust installé : `cargo build --release`. Les versions sont produites pour la cible `x86_64-pc-windows-gnu` ; `windres` (MinGW) ajoute l'icône et le manifeste.

## Composants tiers
Voir [LICENCES-TIERS.md](LICENCES-TIERS.md).

## Réglages, clavier et reprise
- Panneau de contrôle, « Tous les réglages », ou clic droit sur l'heure : interrupteurs et curseurs, appliqués tout de suite. Le fichier `config.json` reste accessible depuis cette page.
- « Lancer au démarrage de Windows » est dans cette page. L'état affiché tient compte du Gestionnaire des tâches.
- Win+T : parcourir la barre avec les flèches, Entrée pour ouvrir, Échap pour sortir.
- Alt+Tab : Suppr ou clic du milieu ferme la fenêtre choisie sans quitter le panneau.
- Menu du son : un volume par appli.
- Galerie des fonds : filtres par genre, et recherche en tapant directement.
- Si les effets d'animation sont coupés dans Windows, Îlots se place d'un coup.
- Après un plantage, Îlots se relance (deux fois au plus en dix minutes). Le minuteur reprend où il en était.
- Session verrouillée ou écran éteint : les relevés et les fonds s'arrêtent.
