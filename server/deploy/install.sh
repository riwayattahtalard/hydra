#!/usr/bin/env bash
# Installs or updates the Marelle server on a Raspberry Pi (or any 64-bit
# Debian / Ubuntu). Run from this folder's parent: sudo bash deploy/install.sh
set -euo pipefail

APP=/opt/marelle-server
DATA="${MARELLE_DATA:-/var/lib/marelle}"
SOURCE="$(cd "$(dirname "$0")/.." && pwd)"

say() { printf '\n\033[1m%s\033[0m\n' "$1"; }
die() { printf '\nErreur : %s\n' "$1" >&2; exit 1; }

[ "$(id -u)" = 0 ] || die "lancez-le avec sudo : sudo bash deploy/install.sh"
command -v apt-get >/dev/null || die "ce script demande un système Debian (Raspberry Pi OS, Ubuntu)."
case "$(dpkg --print-architecture)" in
  arm64 | amd64) ;;
  *) die "il faut un système 64 bits. Réinstallez Raspberry Pi OS (64-bit) avec Raspberry Pi Imager, sur un Pi 3 ou plus récent." ;;
esac

node_ok() { command -v node >/dev/null && node -e 'const [a, b] = process.versions.node.split(".").map(Number); process.exit(a > 22 || (a === 22 && b >= 18) ? 0 : 1)'; }
if ! node_ok; then
  say "Installation de Node.js 22"
  apt-get update -q
  apt-get install -y -q ca-certificates curl gnupg
  install -d -m 0755 /etc/apt/keyrings
  curl -fsSL https://deb.nodesource.com/gpgkey/nodesource.gpg.key | gpg --dearmor --yes -o /etc/apt/keyrings/nodesource.gpg
  chmod 0644 /etc/apt/keyrings/nodesource.gpg
  echo "deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://deb.nodesource.com/node_22.x nodistro main" >/etc/apt/sources.list.d/nodesource.list
  apt-get update -q
  apt-get install -y -q nodejs
  node_ok || die "Node.js 22.18 ou plus récent n'a pas pu être installé."
fi
# Debian ships npm apart from its own Node
command -v npm >/dev/null || { apt-get update -q; apt-get install -y -q npm; }

say "Copie du serveur dans $APP"
id marelle >/dev/null 2>&1 || useradd --system --home-dir "$DATA" --shell /usr/sbin/nologin marelle
# The new version is made ready beside the old one, which runs until then
rm -rf "$APP.new"
mkdir -p "$APP.new"
cp -r "$SOURCE/src" "$SOURCE/deploy" "$SOURCE/package.json" "$SOURCE/package-lock.json" "$SOURCE/.env.example" "$SOURCE/README.md" "$APP.new/"
(cd "$APP.new" && npm ci --omit=dev --no-audit --no-fund --loglevel=error)

if [ -f "$APP/.env" ]; then
  cp -p "$APP/.env" "$APP.new/.env"
else
  # Letters and digits that can't be mistaken for one another
  code="$(node -p 'const a="abcdefghjkmnpqrstuvwxyz23456789"; Array.from({ length: 10 }, () => a[require("crypto").randomInt(a.length)]).join("")')"
  sed -e "s|^INVITE_CODE=.*|INVITE_CODE=$code|" -e "s|^DATA_DIR=.*|DATA_DIR=$DATA|" "$SOURCE/.env.example" >"$APP.new/.env"
fi
chown -R root:marelle "$APP.new"
chmod -R u=rwX,g=rX,o= "$APP.new"
# An existing .env may name another folder: that one counts
DATA="$(sed -n 's/^DATA_DIR=//p' "$APP.new/.env" | tail -n 1)"
case "$DATA" in /*) ;; *) die "DATA_DIR doit être un chemin complet dans $APP/.env (ici : « $DATA »)." ;; esac
install -d -o marelle -g marelle -m 0700 "$DATA" "$DATA/backups"

systemctl stop marelle-server 2>/dev/null || true
rm -rf "$APP.old"
[ ! -d "$APP" ] || mv "$APP" "$APP.old"
mv "$APP.new" "$APP"

say "Démarrage"
for unit in marelle-server.service marelle-backup.service marelle-backup.timer; do
  sed -e "s|@DATA@|$DATA|g" -e "s|@NODE@|$(command -v node)|g" "$APP/deploy/$unit" >"/etc/systemd/system/$unit"
done
cat >/usr/local/bin/marelle <<EOF
#!/bin/sh
# Upkeep of the Marelle server, as its own user: a file made by root would lock it out
cd $APP || exit 1
# Not through cli.ts, which opens the database this one replaces
if [ "\$1" = restore-backup ]; then
  if systemctl is-active -q marelle-server; then
    echo "Arrêtez d'abord le serveur : sudo systemctl stop marelle-server" >&2
    exit 1
  fi
  shift
  exec sudo -u marelle $(command -v node) --disable-warning=ExperimentalWarning src/restore.ts "\$@"
fi
exec sudo -u marelle $(command -v node) --disable-warning=ExperimentalWarning src/cli.ts "\$@"
EOF
chmod 0755 /usr/local/bin/marelle
systemctl daemon-reload
systemctl enable -q marelle-server.service marelle-backup.timer
systemctl restart marelle-server.service
systemctl start marelle-backup.timer

PORT="$(sed -n 's/^PORT=//p' "$APP/.env" | tail -n 1)"
PORT="${PORT:-3000}"
for _ in $(seq 1 30); do
  if curl -fs "http://127.0.0.1:$PORT/health" >/dev/null 2>&1; then
    rm -rf "$APP.old"
    IP="$(hostname -I | awk '{print $1}')"
    say "Le serveur tourne."
    echo "  Adresse à taper dans Marelle :  $IP:$PORT   (ou $(hostname).local:$PORT)"
    echo "  Code d'invitation :             $(sed -n 's/^INVITE_CODE=//p' "$APP/.env" | tail -n 1)"
    echo "  Comptes, sauvegardes :          sudo marelle help"
    echo
    echo "Le catalogue se télécharge pour la première fois : comptez de 15 à 40 minutes"
    echo "avant de l'avoir en entier. Pour suivre :  journalctl -fu marelle-server"
    exit 0
  fi
  sleep 1
done
journalctl -u marelle-server -n 20 --no-pager >&2 || true
[ ! -d "$APP.old" ] || echo "La version d'avant est encore dans $APP.old" >&2
die "le serveur n'a pas démarré. Son journal est ci-dessus."
