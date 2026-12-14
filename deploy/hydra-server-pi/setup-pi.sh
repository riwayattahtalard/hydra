#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

echo "=== Déploiement hydra-server sur Raspberry Pi (Tailscale + MicroSD) ==="
echo

ARCH="$(uname -m)"
if [[ "$ARCH" != "aarch64" && "$ARCH" != "arm64" ]]; then
  echo "[!] Attention : architecture détectée = $ARCH."
  echo "    L'image officielle ghcr.io/gameonedev/hydra-server nécessite un OS 64-bit (aarch64/arm64)."
  read -rp "Continuer quand même ? [o/N] " cont
  if [[ ! "$cont" =~ ^[oOyY]$ ]]; then
    exit 1
  fi
fi

if ! command -v docker >/dev/null 2>&1; then
  echo "[x] Docker n'est pas installé."
  echo "    Installe-le avec : curl -fsSL https://get.docker.com | sh && sudo usermod -aG docker \$USER"
  exit 1
fi

if ! docker compose version >/dev/null 2>&1; then
  echo "[x] Le plugin 'docker compose' est manquant."
  echo "    Installe-le avec : sudo apt-get update && sudo apt-get install -y docker-compose-plugin"
  exit 1
fi

TS_IP=""
TS_DNS=""
if command -v tailscale >/dev/null 2>&1; then
  TS_IP="$(tailscale ip -4 2>/dev/null | head -n1 || true)"
  if command -v python3 >/dev/null 2>&1; then
    TS_DNS="$(tailscale status --json 2>/dev/null | python3 -c 'import sys,json; d=json.load(sys.stdin); print((d.get("Self",{}).get("DNSName") or "").rstrip("."))' 2>/dev/null || true)"
  fi
else
  echo "[!] Commande 'tailscale' introuvable sur ce Pi (tu pourras tout de même saisir l'URL manuellement)."
fi

echo "Tailscale détecté :"
echo "  IPv4     : ${TS_IP:-non détectée}"
echo "  MagicDNS : ${TS_DNS:-non détecté}"
echo

if [[ -f .env ]]; then
  read -rp "Un fichier .env existe déjà. Le conserver tel quel ? [O/n] " keep_env
  keep_env="${keep_env:-O}"
else
  keep_env="n"
fi

USE_TAILSCALE_SERVE="n"

if [[ ! "$keep_env" =~ ^[oOyY]$ ]]; then
  echo "Choisis le mode d'exposition Tailscale :"
  echo "  1) HTTPS via 'tailscale serve' (recommandé si HTTPS MagicDNS activé sur ton tailnet)"
  echo "  2) HTTP direct sur l'IP Tailscale (port 8788, le plus simple)"
  read -rp "Choix [1/2] (défaut: 2) : " mode_choice
  mode_choice="${mode_choice:-2}"

  if [[ "$mode_choice" == "1" ]]; then
    USE_TAILSCALE_SERVE="y"
    BIND_HOST="127.0.0.1"
    TRUST_PROXY="true"
    DEFAULT_URL="${TS_DNS:+https://$TS_DNS}"
    DEFAULT_URL="${DEFAULT_URL:-https://raspberrypi.tailnet.ts.net}"
  else
    BIND_HOST="0.0.0.0"
    TRUST_PROXY="false"
    DEFAULT_URL="http://${TS_IP:-100.x.y.z}:8788"
  fi

  read -rp "HYDRA_SERVER_PUBLIC_URL [$DEFAULT_URL] : " PUBLIC_URL
  PUBLIC_URL="${PUBLIC_URL:-$DEFAULT_URL}"
  PUBLIC_URL="${PUBLIC_URL%/}"

  read -rsp "Mot de passe admin (/admin) [Entrée pour générer automatiquement] : " ADMIN_PASS
  echo
  if [[ -z "$ADMIN_PASS" ]]; then
    ADMIN_PASS="$(LC_ALL=C tr -dc 'A-Za-z0-9' </dev/urandom | head -c 24)"
    echo "Mot de passe admin généré : $ADMIN_PASS"
  fi

  read -rp "Utilisateurs Hydra autorisés (usernames séparés par des virgules, vide = tous) : " ALLOWED_USERS
  read -rp "Quota par utilisateur en GiB (défaut: 5 pour carte microSD, 0 = illimité) [5] : " QUOTA_GIB
  QUOTA_GIB="${QUOTA_GIB:-5}"
  if [[ "$QUOTA_GIB" =~ ^[0-9]+$ ]] && [[ "$QUOTA_GIB" -gt 0 ]]; then
    MAX_BYTES="$((QUOTA_GIB * 1024 * 1024 * 1024))"
  else
    MAX_BYTES="0"
  fi

  cp .env.example .env

  python3 - "$BIND_HOST" "$PUBLIC_URL" "$ADMIN_PASS" "$ALLOWED_USERS" "$MAX_BYTES" "$TRUST_PROXY" <<'PY'
import sys
from pathlib import Path

bind_host, public_url, admin_pass, allowed_users, max_bytes, trust_proxy = sys.argv[1:7]
env_path = Path(".env")
updates = {
    "HYDRA_BIND_HOST": bind_host,
    "HYDRA_SERVER_PUBLIC_URL": public_url,
    "HYDRA_ADMIN_PASSWORD": admin_pass,
    "HYDRA_ALLOWED_USERS": allowed_users,
    "HYDRA_MAX_BYTES_PER_USER": max_bytes,
    "HYDRA_TRUST_PROXY_HEADERS": trust_proxy,
}
lines = env_path.read_text().splitlines()
out = []
for line in lines:
    replaced = False
    for key, val in updates.items():
        if line.startswith(f"{key}="):
            out.append(f"{key}={val}")
            replaced = True
            break
    if not replaced:
        out.append(line)
env_path.write_text("\n".join(out) + "\n")
PY
  chmod 600 .env
  echo "[ok] Fichier .env généré (permissions 600)."
fi

mkdir -p ./data

echo
echo "Téléchargement et démarrage de hydra-server..."
docker compose pull
docker compose up -d

if [[ "$USE_TAILSCALE_SERVE" == "y" ]] && command -v tailscale >/dev/null 2>&1; then
  echo "Configuration de tailscale serve sur le port 8788..."
  sudo tailscale serve --bg 8788
fi

echo "Vérification locale de /health et /capabilities..."
for i in $(seq 1 20); do
  if curl -fsS "http://127.0.0.1:8788/health" >/dev/null 2>&1; then
    echo "  /health       : $(curl -fsS http://127.0.0.1:8788/health)"
    echo "  /capabilities : $(curl -fsS http://127.0.0.1:8788/capabilities)"
    break
  fi
  if [[ "$i" -eq 20 ]]; then
    echo "[!] Le serveur n'a pas encore répondu. Vérifie les logs : docker compose logs -f"
    exit 1
  fi
  sleep 1
done

PUBLIC_URL_FINAL="$(grep -m1 '^HYDRA_SERVER_PUBLIC_URL=' .env | cut -d'=' -f2-)"
echo
echo "=== Terminé ==="
echo "URL à coller dans Hydra Launcher (Settings -> Integrations -> Self-hosted cloud storage) :"
echo "  $PUBLIC_URL_FINAL"
echo "Panneau admin :"
echo "  $PUBLIC_URL_FINAL/admin"
