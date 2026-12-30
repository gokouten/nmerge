# nmerge

[English](../../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · **Français** · [Español](README.es.md)

Un outil de comparaison de fichiers et de dossiers pour Windows, macOS et Linux, inspiré de WinMerge.
L’interface est écrite avec [NSH](https://github.com/longbridge/nsh) et le moteur de comparaison est une bibliothèque Rust séparée.

> Chaque envoi est compilé, testé et lancé chez GitHub sous Windows et macOS. Le programme est jeune et peu éprouvé au quotidien : gardez une copie de vos fichiers importants.

## Fonctions

- **Texte** : deux ou trois volets, différences par ligne et dans la ligne, édition, copie des différences, annulation, recherche et remplacement, signets, lignes déplacées, coloration syntaxique, correctifs et rapports HTML.
- **Fusion à trois** : fusion automatique, fichiers en conflit et volet de résultat où l’on choisit un côté pour chaque conflit.
- **Dossiers** : deux ou trois dossiers, 7 méthodes de comparaison, filtres, 30 colonnes, copie, déplacement, suppression et renommage, fichiers renommés, archives (zip, tar, 7z) ouvertes comme des dossiers.
- **Tableaux** : fichiers CSV et TSV en colonnes, avec des colonnes à ignorer.
- **Images** : zones marquées, superposition, balayage, zoom, rotation, animations, SVG et texte reconnu dans les images.
- **Binaire** : vue hexadécimale et caractères, édition, modèles, encodage et décodage.
- **Pages web** : pages côte à côte et synchronisées, comparées par texte, capture, source ou fichiers utilisés.
- **Extensions** : dépaquetage, prétraitement, alignement et scripts d’édition, y compris vos propres commandes.

## Installation

Avec [Homebrew](https://brew.sh) sous macOS ou Linux :

```sh
brew tap gokouten/nmerge https://github.com/gokouten/nmerge
brew install --cask gokouten/nmerge/nmerge
```

Avec [Chocolatey](https://chocolatey.org) sous Windows, dans un terminal administrateur :

```powershell
choco source add -n=nmerge -s="https://raw.githubusercontent.com/gokouten/nmerge/main/choco/feed/index.json"
choco install nmerge
```

Sous Ubuntu 24.04, Debian 13 ou plus récent, avec le paquet .deb :

```sh
curl -LO https://github.com/gokouten/nmerge/releases/latest/download/nmerge-Linux-amd64.deb
sudo apt install ./nmerge-Linux-amd64.deb
```

La commande `nmerge` est alors aussi disponible dans le terminal. Vous pouvez aussi télécharger un paquet depuis [Releases](https://github.com/gokouten/nmerge/releases) :

- **Windows** : décompressez et lancez `nmerge.exe`. Rien d’autre à installer.
- **macOS** : décompressez et glissez `nmerge.app` dans Applications. Compatible Apple silicon et Intel. L’application n’est pas signée avec un certificat de développeur et macOS la bloque la première fois : double-cliquez dessus, puis ouvrez Réglages Système > Confidentialité et sécurité, descendez et choisissez « Ouvrir quand même ».
- **Linux** : GTK 4 est nécessaire, ainsi que WebKitGTK 6.0 pour les pages web.

### Compiler depuis les sources

Il faut Rust et, sous Linux, les paquets de développement de GTK 4 (Ubuntu : `libgtk-4-dev clang`).

```sh
cargo run --release -- left.txt right.txt
cargo run --release -- left.txt middle.txt right.txt
cargo run --release -- left-folder right-folder
cargo test --workspace
```

## Langue

L’interface suit la langue du système. Vous pouvez en choisir une autre dans Options > Général.
(À partir de la version 0.16 ; les précédentes sont uniquement en chinois.)

## Raccourcis sous macOS

Ils utilisent Ctrl, comme sous Windows ; annuler, couper, copier, coller et tout sélectionner marchent aussi avec ⌘.
Dans Options > Raccourcis, vous pouvez remplacer Ctrl par ⌘, voir les conflits avec le système, modifier chaque raccourci et les garder dans iCloud Drive pour vos autres Mac.

## Ligne de commande

Même écriture que WinMerge, avec `-` ou `/` au début. Les options les plus utiles :

| Option | Rôle |
| --- | --- |
| `-r`, `-f "*.c;*.h"`, `-m Quick` | Inclure les sous-dossiers ; filtre ; méthode (Full, Quick, Binary, Date, SizeDate, Size, Existence) |
| `-t Text` | Comparer en Text, Table, Binary, Image ou Webpage |
| `-wl`, `-wm`, `-wr` | Ouvrir ce côté en lecture seule |
| `-dl`, `-dm`, `-dr` | Afficher cette description au lieu du chemin |
| `-l`, `-c`, `-fl`, `-fm`, `-fr` | Ligne, colonne et volet de départ du curseur |
| `-ignorews:2`, `-ignorecase`, `-ignoreeol`, … | Ce qu’il faut ignorer ; conservé comme réglage |
| `-e`, `-x`, `-xq` | Quitter avec un seul Échap ; quitter si tout est identique, avec ou sans message |
| `-s`, `-sw`, `-s-` | Utiliser la fenêtre ouverte (lancée de la même façon) ; attendre sa fermeture ; toujours en ouvrir une nouvelle |
| `-al`, `-am`, `-ar` | Après comparaison de trois fichiers, fusionner automatiquement à gauche, au milieu ou à droite |
| `-or`, `-o` | Écrire un rapport ; où enregistrer le résultat |
| `-noninteractive -enableexitcode` | Sans fenêtre ; code 0 identique, 1 différent, 2 erreur |
| `-unpacker`, `-prediffer` | Extensions à utiliser |
| `-noprefs`, `-cfg name=value`, `-inifile file` | Ignorer les réglages enregistrés ; en changer un ; garder les réglages dans ce fichier |

## Ce qui manque

- Les images à plusieurs pages ne peuvent pas être enregistrées dans leur format. EMF et WMF ne sont pas pris en charge.
- La comparaison binaire n’ouvre pas directement les disques.
- Les extensions de WinMerge (`.sct`, `.dll`) ne fonctionnent pas ici.
- Les entrées de menu grisées sont des fonctions de WinMerge encore absentes.

Les [notes détaillées](../details.zh-CN.md) (en chinois) décrivent toutes les fonctions, la syntaxe des filtres et l’organisation des sources.

## Licence

Aucun code, aucune icône ni traduction de WinMerge (GPL) n’a été repris. Les icônes et les textes sont les nôtres.
Il n’y a pas encore de fichier de licence : tous droits réservés. Une licence sera peut-être ajoutée plus tard.
