#!/usr/bin/env bash
# Server side of deploy-tactical.sh (runs on 85.137.95.37 as root).
#   install-tactical-release.sh <incoming dir> <release ID>   — unpack, update the managed Caddy block, switch
#   install-tactical-release.sh --rollback                     — switch back to the previous release
# Only the block between «# BEGIN ceasefire-tg» and «# END ceasefire-tg» of
# /etc/caddy/Caddyfile is touched; the rest of the live config stays as it is.
# The new config is validated before it replaces the live one; a failed reload
# puts back the old config and the old release.
set -euo pipefail
site=/opt/bots/sites/ceasefire-tg
caddyfile=/etc/caddy/Caddyfile

switch_to() { # <target relative to $site>
    ln -s "$1" "$site/current-next"
    mv -Tf "$site/current-next" "$site/current"
}

if [ "${1:-}" = "--rollback" ]; then
    previous=$(cat "$site/previous" 2>/dev/null || true)
    [[ "$previous" =~ ^releases/[0-9]{8}T[0-9]{6}Z-[0-9a-f]{12}$ ]] || { echo "No previous release recorded" >&2; exit 1; }
    test -s "$site/$previous/index.html"
    current=$(readlink "$site/current")
    switch_to "$previous"
    printf '%s\n' "$current" > "$site/previous"
    printf 'Current: %s\nPrevious: %s\n' "$previous" "$current"
    exit 0
fi

incoming=${1:?incoming directory}
release=${2:?release ID}
[[ "$incoming" =~ ^/tmp/ceasefire-deploy-[0-9]{8}T[0-9]{6}Z-[0-9a-f]{12}$ ]]
[[ "$release" =~ ^[0-9]{8}T[0-9]{6}Z-[0-9a-f]{12}$ ]]
test ! -e "$site/releases/$release"
mkdir -p "$site/releases/$release"
tar --no-same-owner -xzf "$incoming/site.tar.gz" -C "$site/releases/$release"
test -s "$site/releases/$release/index.html"
test -s "$site/releases/$release/release.json"
chmod 755 "$site" "$site/releases"
chmod -R a+rX "$site/releases/$release"
previous=$(readlink "$site/current" || true)

backup="$caddyfile.ceasefire-before-$release"
next="$caddyfile.ceasefire-next-$release"
cp -p "$caddyfile" "$backup"
python3 - "$incoming/ceasefire-tg.Caddyfile" "$caddyfile" "$next" <<'PY'
import pathlib, sys
block = pathlib.Path(sys.argv[1]).read_text()
current = pathlib.Path(sys.argv[2]).read_text()
start, end = '# BEGIN ceasefire-tg', '# END ceasefire-tg'
if not block.lstrip().startswith(start) or end not in block:
    raise SystemExit('The block has no BEGIN/END markers; refusing to modify Caddy')
block = block.strip() + '\n'
if start in current:
    before, rest = current.split(start, 1)
    if end not in rest:
        raise SystemExit('Incomplete managed block; refusing to modify Caddy')
    _, after = rest.split(end, 1)
    current = before.rstrip() + '\n\n' + block + ('\n' + after.lstrip('\n') if after.strip() else '')
else:
    if 'ceasefire.85-137-95-37.sslip.io' in current:
        raise SystemExit('Unmanaged ceasefire domain exists; refusing to duplicate it')
    current = current.rstrip() + '\n\n' + block
pathlib.Path(sys.argv[3]).write_text(current)
PY
caddy validate --config "$next" --adapter caddyfile
changed=1
cmp -s "$next" "$caddyfile" && changed=0
if [ -n "$previous" ]; then printf '%s\n' "$previous" > "$site/previous"; fi
switch_to "releases/$release"
if [ "$changed" = 1 ]; then
    install -m 644 "$next" "$caddyfile"
    if ! systemctl reload caddy; then
        cp -p "$backup" "$caddyfile"
        if [ -n "$previous" ]; then switch_to "$previous"; fi
        systemctl reload caddy
        exit 1
    fi
else
    rm -f "$backup"
fi
rm -f "$next"
rm -rf "$incoming"
printf 'Release: %s\nPrevious: %s\nCaddy: %s\n' "$release" "${previous:-none}" "$([ "$changed" = 1 ] && echo "block updated, reloaded" || echo unchanged)"
