<div align="center">

<img src="crates/hydra-gpui/resources/marelle.png" width="128" alt="Logo de Marelle"/>

<h1>Marelle</h1>

<p><strong>Tous vos jeux au même endroit : PC, émulation et recompilations, à la souris comme à la manette.</strong></p>

[![Version](https://img.shields.io/github/v/release/riwayattahtalard/marelle?label=version&color=e8f15b&labelColor=1b1120)](https://github.com/riwayattahtalard/marelle/releases/latest)
[![Vérifications](https://img.shields.io/github/actions/workflow/status/riwayattahtalard/marelle/marelle.yml?branch=main&label=v%C3%A9rifications&labelColor=1b1120)](https://github.com/riwayattahtalard/marelle/actions/workflows/marelle.yml)

![L'accueil de Marelle en Big Picture](docs/images/big-picture.jpg)

</div>

Marelle est un lanceur de jeux pour Windows, écrit en Rust. C'est un fork de [Hydra Launcher](https://github.com/hydralauncher/hydra), avec son propre nom, sa propre interface et son propre serveur : il fonctionne sans ceux d'Hydra. Il n'est ni publié ni soutenu par l'équipe d'Hydra.

## Télécharger

Prenez la dernière version sur la [page des versions](https://github.com/riwayattahtalard/marelle/releases/latest) :

- `Marelle-…-setup.exe` : l'installateur, qui garde vos réglages et vos données lors d'une mise à jour ;
- `Hydra-Neo-…-windows-x64.zip` : la version portable, à décompresser où vous voulez.

Il faut Windows 10 ou 11 en 64 bits. Les fichiers ne sont pas signés : Windows SmartScreen peut afficher un avertissement au premier lancement.

## Ce que fait Marelle

### Votre bibliothèque

![La bibliothèque](docs/images/bibliotheque.jpg)

- Réunit vos jeux Steam, Epic Games et GOG, ceux déjà installés sur vos disques et n'importe quel programme que vous ajoutez.
- Suit le temps de jeu et les succès, et range les jeux par statut : à faire, en cours, terminés, abandonnés.
- Se range toute seule grâce aux étagères automatiques, avec la rangée « À finir » sur l'accueil.
- Télécharge avec une file d'attente, la pause et la reprise, et l'extraction automatique.
- Montre ce qui prend de la place et aide à faire le ménage.

### Recompilations et portages

![Le catalogue des recompilations en Big Picture](docs/images/recompilations.jpg)

- Le catalogue de [RecompLauncher](https://recomplauncher.com) : des classiques des consoles qui tournent nativement sur PC, du plus récent au plus ancien.
- Installe le portage, puis utilise votre propre copie du jeu. Un portage déjà présent sur le disque peut être relié sans rien réinstaller.
- Installe des mods sur les portages qui les acceptent, et signale les mises à jour.

### Émulation

- Indiquez vos dossiers de ROM : Marelle reconnaît les jeux, ajoute les jaquettes et les lance en un clic.
- Installe et met à jour DuckStation, PCSX2, RPCS3, shadPS4, PPSSPP, Dolphin et RetroArch.
- Affiche les succès RetroAchievements.

### Big Picture et consoles portables

- Une interface complète pour la manette, sur la télé ou sur une console portable.
- Sur ROG Ally : boutons arrière M1 et M2, bouton Xbox, puissance et fréquence de l'écran réglées pour chaque jeu.
- Limite d'images par seconde et compteur d'images par-dessus le jeu.
- Jeu à distance avec Sunshine et Moonlight.

### Votre bilan

![Le bilan de l'année](docs/images/bilan.jpg)

Temps de jeu, jours joués, succès et jeux préférés, par mois ou par année.

### Votre propre serveur

Compte, sauvegardes, succès, amis, messages, captures et classements passent par un serveur qui est à vous :

- **sur votre PC**, sans rien installer : Marelle le lance et l'arrête avec elle ;
- **sur un Raspberry Pi**, pour partager le même compte entre plusieurs appareils. Marelle le trouve sur votre réseau et y transfère vos données. Voir le [guide du serveur](server/README.md).

Une copie de sauvegarde est faite chaque jour, et les sept dernières sont gardées.

## Compiler

Il faut Rust, CMake, LLVM et vcpkg (FFmpeg et dav1d). Le [guide de développement](docs/development.md), en anglais, donne tous les détails.

```powershell
. tools/env-windows.ps1
cargo build --workspace
cargo run -p hydra-gpui
```

| Dossier | Contenu |
| --- | --- |
| `crates/` | l'application et ses bibliothèques, en Rust |
| `server/` | le serveur de Marelle, en TypeScript |
| `web/` | la version web d'Hydra |
| `assets/` | les traductions et les images communes |
| `tools/package/` | la création du zip et de l'installateur |

## Crédits et licence

Marelle repose sur le travail de l'équipe d'[Hydra Launcher](https://github.com/hydralauncher/hydra) et de ses [contributeurs](https://github.com/hydralauncher/hydra/graphs/contributors). Le catalogue des portages vient de [RecompLauncher](https://recomplauncher.com).

Le code est sous [licence Apache 2.0 avec la Commons Clause](LICENSE) : vous pouvez l'utiliser, le modifier et le partager, mais pas le vendre. Certains composants gardent leur propre licence ; [NOTICE](NOTICE) en donne la liste.

Les captures d'écran utilisent une bibliothèque de démonstration. Les jeux, leurs noms et leurs images appartiennent à leurs éditeurs.
