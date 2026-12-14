# Déploiement de `hydra-server` sur Raspberry Pi (Tailscale + MicroSD)

Ce dossier contient tout le nécessaire pour déployer [`GameOneDev/hydra-server`](https://github.com/GameOneDev/hydra-server) sur un **Raspberry Pi (OS 64-bit `arm64`)** connecté à **Tailscale**, en utilisant directement l'image Docker multi-architecture officielle (`ghcr.io/gameonedev/hydra-server`, aucune compilation Rust sur le Pi) et des réglages adaptés pour préserver une carte microSD.

---

## 1. Prérequis sur le Raspberry Pi

- **OS 64-bit** (`aarch64` / `arm64` — ex. _Raspberry Pi OS Lite 64-bit_ ou _Ubuntu Server ARM64_). Vérifie avec `uname -m` (doit afficher `aarch64`).
- **Tailscale** installé et connecté (`tailscale status`).
- **Docker + Docker Compose** installés. Si ce n'est pas encore fait :
  ```bash
  curl -fsSL https://get.docker.com | sh
  sudo usermod -aG docker "$USER"
  # Déconnecte-toi puis reconnecte-toi en SSH pour appliquer le groupe docker
  ```

---

## 2. Copier les fichiers sur le Raspberry Pi

Depuis ton Mac (dans le dossier racine du projet Hydra) :

```bash
scp -r deploy/hydra-server-pi <USER_PI>@<IP_OU_NOM_TAILSCALE>:~/hydra-server
```

Puis connecte-toi au Pi en SSH :

```bash
ssh <USER_PI>@<IP_OU_NOM_TAILSCALE>
cd ~/hydra-server
```

---

## 3. Lancer l'installation (`setup-pi.sh`)

```bash
chmod +x setup-pi.sh
./setup-pi.sh
```

Le script :

1. Détecte automatiquement ton **IP Tailscale** (`100.x.y.z`) et ton **nom MagicDNS** (`*.ts.net`).
2. Te propose deux modes d'exposition sur ton réseau Tailscale :
   - **Mode 1 — HTTPS via `tailscale serve` (recommandé si activé sur ton tailnet)** :
     - Le conteneur écoute uniquement sur `127.0.0.1:8788` (rien d'exposé sur ton Wi-Fi/LAN local).
     - `tailscale serve --bg 8788` fournit automatiquement un certificat HTTPS valide (`https://<pi>.<tailnet>.ts.net`).
     - `HYDRA_TRUST_PROXY_HEADERS=true` est activé automatiquement.
   - **Mode 2 — HTTP direct via Tailscale (le plus simple)** :
     - Le serveur écoute sur le port `8788` et répond sur `http://<IP_TAILSCALE>:8788`.
     - _(Optionnel sécurité LAN)_ Si le Pi est sur un réseau local partagé, restreins le port `8788` à l'interface `tailscale0` avec UFW :
       ```bash
       sudo ufw allow in on tailscale0 to any port 8788 proto tcp
       sudo ufw deny 8788/tcp
       ```
3. Génère le fichier `.env` avec des valeurs économes pour la carte microSD :
   - Quota par défaut : **5 GiB** (`HYDRA_MAX_BYTES_PER_USER=5368709120`), modifiable ensuite dans `/admin`.
   - Suppression automatique des anciennes sauvegardes remplacées (`HYDRA_AUTO_DELETE_SAVES=true`).
   - Rétention des sauvegardes SQLite réduite à 3 jours (`HYDRA_BACKUP_KEEP=3`) et historique à 30 jours (`HYDRA_EVENT_RETENTION_DAYS=30`).
   - Rotation des logs Docker (`max-size: 10m`, `max-file: 3`).
4. Télécharge l'image `linux/arm64`, démarre le conteneur et teste `/health` et `/capabilities`.

---

## 4. Connecter Hydra Launcher

Dans ton application Hydra (Mac, Windows, Linux ou Steam Deck connecté au même Tailscale) :

1. Ouvre **Settings → Integrations → Self-hosted cloud storage**.
2. Colle l'URL affichée à la fin du script (ex. `https://raspberrypi.tailXXXX.ts.net` ou `http://100.x.y.z:8788`).
3. Clique sur **Test connection** puis **Save changes**.

Panneau d'administration web : `<URL_SERVEUR>/admin` (connecte-toi avec `HYDRA_ADMIN_PASSWORD` défini dans `.env`).

---

## 5. Conseils carte microSD & migration future vers un SSD

- **Limitation d'accès** : renseigne `HYDRA_ALLOWED_USERS` dans `.env` (ou depuis `/admin`) pour éviter que n'importe quel compte Hydra ne puisse écrire sur ta carte SD.
- **Surveiller l'espace disque** : `df -h` et `du -sh ~/hydra-server/data`.
- **Mettre à jour `hydra-server` plus tard** :
  ```bash
  cd ~/hydra-server
  # Mettre à jour HYDRA_SERVER_IMAGE_TAG dans .env si besoin
  docker compose pull && docker compose up -d
  ```
- **Migrer vers un SSD USB plus tard (sans rien perdre)** :
  ```bash
  cd ~/hydra-server
  docker compose down
  sudo rsync -aHAX ./data/ /mnt/ssd/hydra-data/
  # Puis remplace `- ./data:/data` par `- /mnt/ssd/hydra-data:/data` dans docker-compose.yml
  docker compose up -d
  ```
