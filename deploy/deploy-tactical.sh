#!/usr/bin/env bash
# Tactical Mini App (T-UI-03, T-TECH-01) to the Amsterdam server, as a static site
# served by the existing Caddy: https://ceasefire.85-137-95-37.sslip.io/
#
#   cd client && npm run deploy:tactical     # wasm + build:tactical + this script + verify
#   bash deploy/deploy-tactical.sh           # deploys the build already in client/dist-tactical
#   bash deploy/deploy-tactical.sh --rollback
#
# Releases: /opt/bots/sites/ceasefire-tg/releases/<UTC time>-<sha12>, the link
# «current» is switched atomically, the old one is kept in «previous». Before the
# upload the live Caddyfile is saved locally (CEASEFIRE_DEPLOY_BACKUPS, default
# ~/.cache/ceasefire-deploy); on the server only the managed ceasefire-tg block
# changes, validated before it replaces the live config. No secrets are needed.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
host=${CEASEFIRE_DEPLOY_HOST:-85.137.95.37}
ssh_options=(-o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=20)

if [ "${1:-}" = "--rollback" ]; then
    ssh "${ssh_options[@]}" "root@$host" "bash /opt/bots/sites/ceasefire-tg/install-tactical-release.sh --rollback"
    exit 0
fi

metadata=$(python3 "$root/deploy/prepare-tactical-release.py")
release=$(printf '%s' "$metadata" | python3 -c 'import json,sys;print(json.load(sys.stdin)["release"])')
archive=$(printf '%s' "$metadata" | python3 -c 'import json,sys;print(json.load(sys.stdin)["archive"])')
backups=${CEASEFIRE_DEPLOY_BACKUPS:-$HOME/.cache/ceasefire-deploy}
mkdir -p "$backups"
scp "${ssh_options[@]}" "root@$host:/etc/caddy/Caddyfile" "$backups/Caddyfile.$host.before-$release"
incoming="/tmp/ceasefire-deploy-$release"
ssh "${ssh_options[@]}" "root@$host" "mkdir -m 700 '$incoming' && mkdir -p /opt/bots/sites/ceasefire-tg"
scp "${ssh_options[@]}" "$archive" "$root/deploy/ceasefire-tg.Caddyfile" "$root/deploy/install-tactical-release.sh" "root@$host:$incoming/"
# The installer stays on the server for --rollback.
ssh "${ssh_options[@]}" "root@$host" "install -m 755 '$incoming/install-tactical-release.sh' /opt/bots/sites/ceasefire-tg/install-tactical-release.sh && bash /opt/bots/sites/ceasefire-tg/install-tactical-release.sh '$incoming' '$release'"
rm -rf "$(dirname "$archive")"
printf 'https://ceasefire.85-137-95-37.sslip.io/  (release %s; Caddyfile backup in %s)\n' "$release" "$backups"
