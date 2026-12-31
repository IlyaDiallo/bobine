# Bobine

Un logiciel de montage vidéo simple à prendre en main : on commence avec l'essentiel
(importer, placer sur la frise, couper, titrer, exporter) et on active les outils avancés
au fur et à mesure (niveaux Débutant, Intermédiaire, Expert, ou outil par outil).

## Télécharger

Les versions prêtes à l'emploi pour **Linux** et **Windows** se trouvent dans l'onglet
**Releases** du dépôt.

- **Windows** : téléchargez `bobine-installation-windows-x86_64.exe` et double-cliquez
  dessus. Bobine s'installe sans mot de passe administrateur, avec son icône dans le menu
  Démarrer (et sur le bureau si vous le souhaitez). Il se désinstalle depuis les Paramètres.
- **Ubuntu, Debian, Linux Mint, Pop!_OS** : téléchargez `bobine-installation-linux-x86_64.deb`
  et ouvrez-le (double-clic) : Bobine s'installe avec son icône, et FFmpeg avec lui.
- Sans installation : décompressez `bobine-linux-x86_64.tar.gz` ou
  `bobine-windows-x86_64.zip` puis lancez `bobine` (sous Linux, Bobine s'ajoute alors
  au menu des applications).

Si FFmpeg (nécessaire pour lire les vidéos, le son et exporter) n'est pas sur l'ordinateur,
Bobine le télécharge tout seul au premier lancement, sans rien demander.

Bobine se met ensuite à jour tout seul : une fois par jour il regarde si une nouvelle version
est publiée, la télécharge en arrière-plan et l'installe quand on le ferme (ou tout de suite
avec le bouton « 🔄 Mettre à jour » en bas à droite). Réglage dans Aide → Mises à jour.

## Fonctions principales

- Frise de montage aimantée, pistes vidéo, titres et son, option « Toutes les pistes »
  pour couper et supprimer sans désynchroniser le son et l'image
- Insertion d'un fichier n'importe où (à la ligne rouge, au début, entre deux clips) sans décaler le son
- Trous noirs laissés par une suppression faciles à remplir : une image glissée dessus en prend la place
- Bibliothèque : fichiers communs à tous les projets (logo, musique, générique…)
- Aperçu des fichiers avant de les placer, écoute des sons, enregistrement au micro
- Son d'une vidéo séparable sur une piste dédiée, voix plus grave ou plus aiguë
- Zooms progressifs enchaînés vers des points choisis dans l'image (par exemple un visage)
- Coupure automatique des blancs (passages sans son), montrés en rouge avant de couper
- Sous-titres automatiques : ce qui est dit est écrit en titres au bon moment, sur l'ordinateur
  même (reconnaissance de la parole Whisper, environ 190 Mo téléchargés la première fois)
- Filtre tremblement de l'image
- Import des sous-titres .srt (par exemple exportés depuis CapCut ou YouTube)
- Fichiers rangés avec le projet : copie dans « <projet> - fichiers », repérage et filtre des fichiers
  situés ailleurs, fichiers retrouvés quand le dossier du projet a été déplacé
- Import direct des fichiers zip (par exemple des photos téléchargées) : pas besoin de les extraire
- Titres (6 polices au choix, émojis en couleur), fondus, transitions, filtres, images clés, repères
- Création de vignettes 16:9 : fond, textes, images, flèches, traits, rectangles, cercles, émojis
- Sélection multiple (Ctrl + clic), copier / coller (Ctrl+C / Ctrl+V)
- Import des projets MLT (format de Shotcut)
- Export MP4 (H.264 / H.265), WebM, suite d'images PNG, ou le son seul (MP3, WAV)
- Aperçu « Fluide » : deux fois plus d'images par seconde (jusqu'à 60) si l'ordinateur suit
- Frise en pellicule : chaque vignette d'une vidéo montre l'image à cet endroit
- Interface compacte au niveau Expert : moins d'aides, boutons en icônes (réglable dans Outils)
- Sauvegarde automatique et récupération après un arrêt inattendu

## Compiler soi-même

Il faut [Rust](https://rustup.rs). Sous Linux, quelques bibliothèques de développement :

```
sudo apt install libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
cargo build --release
```

Le programme se trouve ensuite dans `target/release/`.

## Licence

Bobine est un logiciel libre, distribué sous la licence GNU GPL version 3 ou ultérieure
(texte complet dans le fichier `LICENSE`). Vous pouvez l'utiliser, l'étudier, le modifier et le
redistribuer ; toute version modifiée redistribuée doit l'être sous la même licence, avec son code source.
Les éléments repris d'autres projets gardent leur propre licence (voir « Crédits »).

## Crédits

- Polices Anton, Bebas Neue, Bangers et Lobster : licence SIL Open Font License 1.1 ;
  Permanent Marker : licence Apache 2.0 (fichiers de licence dans `assets/fonts/`).
- Émojis : [Twemoji](https://github.com/jdecked/twemoji), © Twitter, Inc. et autres
  contributeurs, licence CC-BY 4.0 (`assets/emoji/LICENSE-GRAPHICS.txt`).
- Reconnaissance de la parole : [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (licence MIT)
  et le modèle Whisper « small » d'OpenAI (licence MIT), téléchargés à la première utilisation.
