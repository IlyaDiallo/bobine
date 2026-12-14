# Bobine

Un logiciel de montage vidéo simple à prendre en main : on commence avec l'essentiel
(importer, placer sur la frise, couper, titrer, exporter) et on active les outils avancés
au fur et à mesure (niveaux Débutant, Intermédiaire, Expert, ou outil par outil).

## Télécharger

Les versions prêtes à l'emploi pour **Linux** et **Windows** se trouvent dans l'onglet
**Releases** du dépôt.

- Linux : décompressez `bobine-linux-x86_64.tar.gz` puis lancez `bobine`.
- Windows : décompressez `bobine-windows-x86_64.zip` puis lancez `bobine.exe`.

Au premier lancement, Bobine propose d'installer FFmpeg en un clic (nécessaire pour lire
les vidéos, le son et exporter).

## Fonctions principales

- Frise de montage aimantée, pistes vidéo, titres et son, option « Toutes les pistes »
  pour couper et supprimer sans désynchroniser le son et l'image
- Aperçu des fichiers avant de les placer, écoute des sons, enregistrement au micro
- Titres, fondus, transitions, filtres, images clés, repères
- Sélection multiple (Ctrl + clic), copier / coller (Ctrl+C / Ctrl+V)
- Import des projets MLT (format de Shotcut)
- Export MP4 (H.264 / H.265), WebM, suite d'images PNG
- Sauvegarde automatique et récupération après un arrêt inattendu

## Compiler soi-même

Il faut [Rust](https://rustup.rs). Sous Linux, quelques bibliothèques de développement :

```
sudo apt install libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
cargo build --release
```

Le programme se trouve ensuite dans `target/release/`.
