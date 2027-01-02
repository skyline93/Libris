#!/usr/bin/env bash
# Build, upload, back up, swap and restart Libris on the VPS.
#
# Usage: update-vps.sh [--skip-build]
#
# The web client and the binary are uploaded to staging paths first, so the
# running instance keeps serving until the service is stopped for the swap.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(git rev-parse --show-toplevel)
vps=${VPS_HOST:-orca-vps}
binary=/tmp/libris-server-linux
skip_build=0

for arg in "$@"; do
  case $arg in
    --skip-build) skip_build=1 ;;
    *)
      echo "unknown argument: $arg" >&2
      exit 2
      ;;
  esac
done

if [ "$skip_build" -eq 0 ]; then
  "$here/build-linux.sh" "$binary"
fi

echo "==> upload to staging paths"
ssh "$vps" 'mkdir -p ~/libris/bin ~/libris/web.new && rm -rf ~/libris/web.new/*'
rsync -az --delete "$root/web/dist/" "$vps:libris/web.new/"
scp -q "$binary" "$vps:libris/bin/libris-server.new"
ssh "$vps" 'chmod +x ~/libris/bin/libris-server.new'

echo "==> back up, swap and restart"
ssh "$vps" 'bash -s' <<'REMOTE'
set -eu
ts=$(date +%Y%m%d-%H%M%S)
backup=~/libris-backups/$ts
mkdir -p "$backup/bin" "$backup/web"
sudo -n systemctl stop libris
trap 'sudo -n systemctl start libris || true' ERR
for file in ~/libris/data/libris.db*; do
  cp "$file" "$backup"/
done
cp ~/libris/bin/libris-server "$backup/bin/"
cp -a ~/libris/web/. "$backup/web/"
rm -rf ~/libris/web.old
mv ~/libris/web ~/libris/web.old
mv ~/libris/web.new ~/libris/web
mv ~/libris/bin/libris-server.new ~/libris/bin/libris-server
sudo -n systemctl start libris
sleep 2
echo "service: $(systemctl is-active libris)"
echo "health: $(curl -fsS http://127.0.0.1:8080/api/health)"
rm -rf ~/libris/web.old
echo "backup: $backup"
REMOTE

echo "==> verify"
ssh "$vps" 'bash -s' <<'REMOTE'
set -eu
asset=$(grep -o 'assets/index-[^"]*\.css' ~/libris/web/index.html)
echo "asset: $asset"
curl -fsSI http://127.0.0.1:8080/sw.js | grep -qi 'cache-control: no-cache' \
  && echo "sw.js: revalidated"
curl -fsSI "http://127.0.0.1:8080/$asset" | grep -qi 'immutable' \
  && echo "hashed assets: immutable"
sudo -n journalctl -u libris --since '-2 min' --no-pager | grep -q 'listening' \
  && echo "service: listening"
REMOTE

echo "deployed to $vps"
