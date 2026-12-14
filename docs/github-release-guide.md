# Guide complet — Publier une Release GitHub (Hydra)

Ce guide explique pas à pas comment créer, builder et publier une nouvelle release d'Hydra depuis le dépôt **`riwayattahtalard/hydra`** (branche **`Dev-OS`**).

---

## 1. Préparer la version dans le projet

1. Ouvrir [`package.json`](../package.json) et mettre à jour le champ `"version"` avec la nouvelle version (sans le `v`), par exemple :

   ```json
   "version": "4.4.6"
   ```

   > **Important :** le tag passé au workflow GitHub doit **correspondre exactement** à `"version"` dans `package.json` (ex. `"4.4.6"` → tag `v4.4.6`).

2. Vérifier localement (optionnel mais recommandé) :

   ```bash
   yarn lint
   yarn build
   ```

3. Commiter et pousser sur `Dev-OS` :

   ```bash
   git add -A
   git commit -m "chore(release): prepare v4.4.6"
   git push origin Dev-OS
   ```

---

## 2. Lancer le workflow GitHub Actions (`Release`)

1. Ouvrir l'onglet **Actions** du dépôt GitHub :
   `https://github.com/riwayattahtalard/hydra/actions/workflows/release.yml`
2. Cliquer sur **Run workflow** (en haut à droite de la liste).
3. Remplir les champs :
   - **Use workflow from** : `Dev-OS`
   - **Release tag, must match package.json version** : `v4.4.6` _(remplacer `4.4.6` par la version choisie dans `package.json` ; laisser vide pour builder sans créer de release)_
   - **Create the draft release from successful OS builds even if one OS build fails** (`allow_partial_release`) : **coché (`true`)** _(recommandé : permet de publier la release Windows/Linux même si le build macOS échoue sans certificat Apple)._
4. Cliquer sur le bouton vert **Run workflow**.

---

## 3. Attendre la fin des builds

Le workflow exécute successivement :

- `epic-prerequisite-supervisor` (Windows + Linux)
- `build` (Windows x64, Windows ARM64, macOS, Linux)
- `release` (crée automatiquement une **Draft Release** dans **Releases** dès que les OS réussis sont collectés)

Une fois le job `release` terminé en vert (environ 10–20 minutes), passer à l'étape 4.

---

## 4. Publier la Draft Release sur GitHub

1. Ouvrir la page **Releases** du dépôt :
   `https://github.com/riwayattahtalard/hydra/releases`
2. Ouvrir le brouillon (**Draft**) nouvellement créé (icône crayon **Edit**).
3. Renseigner :
   - **Tag** : vérifier qu'il correspond bien à la version (ex. `v4.5.0`)
   - **Release title** : ex. `v4.5.0 — ROM Auto-Detect, Recomp Updates, Ally X/TV Profiles & Diagnostics`
   - **Describe this release** : copier le modèle ci-dessous (ou cliquer sur **Generate release notes**) :

     ```markdown
     ## Nouveautés v4.5.0

     - **Scan unifié PC & Recompilations** : détection prioritaire des recompilations (`C:\Games`, `C:\Recomp Library`, etc.) sans faux positifs Steam, plus modale de scan manette et ajout manuel d'exécutables `.exe` dans Big Picture.
     - **Bibliothèque & Recompilations** : onglet/filtre dédié **Recompilations** (Desktop & Big Picture), badge `Recomp`, hydratation des jaquettes (`coverUrl`), routage direct et bouton **Nettoyer doublons**.
     - **ROMs & Mises à jour des ports** : suggestion automatique des ROMs (`C:\Games\Rom`, vérification SHA-1) et alerte de mise à jour disponible pour les ports installés.
     - **ROG Xbox Ally X & Mode TV** : profil d'affichage `Auto` / `Ally X` / `TV` accessible dans le HUD Big Picture et les Paramètres.
     - **Auto-updater & Diagnostic** : vérification manuelle des mises à jour (`riwayattahtalard/hydra`), ouverture du dossier des logs et copie du diagnostic en 1 clic.
     ```

   - **Set as a pre-release** (optionnel) : cocher si vous voulez la marquer en test avant de passer en release finale, ou laisser décoché pour activer la mise à jour automatique (`latest.yml`).

4. Vérifier la section **Assets** (les `.exe`, `.dmg`, `.AppImage`, `.deb`, `.yml`, etc.).
5. Cliquer sur **Publish release**.

---

## 5. Quel fichier installer (ROG Xbox Ally X / Windows / Linux / Mac)

| Appareil / OS                             | Fichier à télécharger dans **Assets**                                                 |
| ----------------------------------------- | ------------------------------------------------------------------------------------- |
| **ROG Xbox Ally X / PC Windows (x64)**    | `hydralauncher-<version>-windows-x64-setup.exe` _(ou `...-windows-x64-portable.exe`)_ |
| **PC Windows ARM64** _(Snapdragon X)_     | `hydralauncher-<version>-windows-arm64-setup.exe`                                     |
| **Linux (Steam Deck / Bazzite / Ubuntu)** | `.AppImage` ou `.deb`                                                                 |
| **macOS**                                 | `.dmg` ou `.zip` _(si le job macOS a réussi)_                                         |

> **Attention :** Ne **pas** installer la version `windows-arm64-setup.exe` sur ROG Xbox Ally X (qui a un processeur AMD x64) : l'installeur se terminerait avec un dossier presque vide contenant uniquement `Uninstall Hydra.exe`.

---

## 6. Dépannage rapide

- **Le workflow `release` est ignoré alors que `build` a partiellement réussi :** vérifier que `allow_partial_release` était bien coché et que `tag` n'était pas vide.
- **L'installeur Windows est bloqué au lancement :** cliquer sur **Informations complémentaires → Exécuter quand même** (SmartScreen, car l'exécutable n'est pas signé par certificat payant) et vérifier que Windows Defender n'a pas mis l'exécutable en quarantaine.
- **Mettre à jour un ancien commit avant le build :** le tag Git n'est créé qu'au moment où vous cliquez sur **Publish release** ; tant que la release est en **Draft**, vous pouvez la supprimer, corriger un bug, pousser un nouveau commit et relancer le workflow avec le même tag.
