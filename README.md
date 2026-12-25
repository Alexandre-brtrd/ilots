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

> Version 0.5.2, projet jeune : testé sur un seul PC portable. L'affichage sur deux écrans n'a pas encore été vérifié en conditions réelles. L'exécutable n'est pas signé.

## Utilisation
- Lancer `ilots.exe` : « Oui » installe, « Non » fait un simple essai.
- Clic droit sur l'heure : réglages, dossier des IA, brancher Claude Code, quitter, désinstaller.
- Clic droit sur une appli : épingler, détacher, déplacer, fermer. Clic du milieu : nouvelle fenêtre.
- Molette sur le son : volume.
- Secours si la barre Windows ne revient pas : `ilots.exe --restaurer`.

## Applis
- « + » : chercher une appli, cliquer pour l'ajouter ou la retirer. On peut aussi glisser un raccourci sur la barre.
- Logo en couleur : l'appli tourne. Noir et blanc : elle est fermée.

- Survoler une appli en couleur : aperçu de ses fenêtres et bouton « Quitter ».

## Groupes et ordre
- Glisser une icône entre deux autres : la déplacer. Glisser une appli ouverte dans les épingles l'épingle.
- La déposer sur une autre : créer un groupe, qui s'ouvre au survol.
- Clic droit sur un groupe : renommer ou dissocier. Clic droit sur une appli du groupe : la sortir.

## Nettoyer l'arrière-plan
En bas du menu des performances : liste des applis sans fenêtre. Îlots ferme celles qui sont cochées et retient les choix.

## Recherche
Loupe ou Win+S : applis, paramètres de Windows, fichiers et dossiers du dossier personnel. Flèches et Entrée pour ouvrir, clic droit sur un fichier pour voir où il est rangé. Seuls les noms sont lus, et oubliés deux minutes après. Pour revenir à celle de Windows : `recherche` à `false` dans les réglages.

## Menu Démarrer
Bouton ou touche Windows : épingles, puis applis, dossiers et fichiers récents. « Toutes les applis » donne la liste complète. Taper cherche, flèches et Entrée lancent. Pour revenir à celui de Windows : `menu_demarrer` à `false` dans les réglages.

## Usages Claude
Toutes les 10 minutes, Îlots lance `claude -p /usage` et en lit les pourcentages. `releve_claude_min` à `0` l'arrête.

## Ajouter une IA
Dans le dossier `ia` (clic droit sur l'heure), copier `exemple.json`, passer `actif` à `true`, puis indiquer
soit un `fichier` JSON à lire, soit une `commande` qui écrit du JSON. `limites` dit où trouver chaque pourcentage.

## Compiler
Avec Rust installé : `cargo build --release`. Les versions sont produites pour la cible `x86_64-pc-windows-gnu` ; `windres` (MinGW) ajoute l'icône et le manifeste.

## Composants tiers
Voir [LICENCES-TIERS.md](LICENCES-TIERS.md).
