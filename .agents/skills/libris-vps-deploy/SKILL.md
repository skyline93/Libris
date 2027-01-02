---
name: libris-vps-deploy
description: Build and deploy Libris to the production VPS (orca-vps) — web client, static x86_64 server binary, backup, atomic swap under systemd, and verification. Use this whenever the user asks to update, deploy, publish or release Libris to the VPS or the live server, says things like "更新到 vps", "部署到服务器", "上线", "发版", or asks whether production is running the latest merged code, even if they do not mention a script.
---

# Deploying Libris to the VPS

The VPS does not run Docker, Rust or Node, and has no git checkout. Production
is a single static binary plus a built web client, managed by systemd and
reverse-proxied by nginx with basic auth. Everything is built on the
development machine and copied over.

## Production layout (`orca-vps`)

| Path | Contents |
| --- | --- |
| `~/libris/bin/libris-server` | static x86_64 musl binary, `ExecStart` of the unit |
| `~/libris/web/` | contents of `web/dist` directly (not a `dist` subdirectory) |
| `~/libris/data/` | `LIBRIS_DATA_DIR`: `libris.db*`, `books/`, `covers/` |
| `~/libris-backups/<YYYYmmdd-HHMMSS>/` | `libris.db*`, `bin/`, `web/` for rollback |

- `libris.service` runs as `orca`, binds `127.0.0.1:8080`, writes only to the
  data directory. Passwordless sudo works: `sudo -n systemctl …`.
- nginx site `libris` terminates TLS (self-signed) with basic auth and proxies
  to `127.0.0.1:8080`; the public URL is
  `https://libris.47.107.63.140.sslip.io`. The service must never be exposed
  past nginx.
- Database migrations run on startup, so the binary and the web client must be
  deployed together.

## Workflow

1. **Deploy merged code.** The user usually merges the PR first. Check that the
   tree you are about to ship is what is on `main`:
   `git fetch origin && git diff --stat origin/main HEAD` — an empty diff means
   the current worktree matches. If it is not empty, deploy `origin/main`
   instead of the feature branch, or confirm with the user.
2. **Run the deploy script** from the repository root:

   ```sh
   .claude/skills/libris-vps-deploy/scripts/update-vps.sh
   ```

   It builds the web client, cross-builds the binary in Docker, smoke-tests it
   in a container, uploads to staging paths, backs up the database, binary and
   web client, stops the service, swaps the files, restarts it and verifies the
   health endpoint and cache headers. Expect about a minute with a warm Docker
   cache (the first build takes several minutes), and a few seconds of downtime
   while the service restarts.
3. **Read the output.** The last lines must show `service: active`, a health
   JSON body, the new `assets/index-*.css` name, `sw.js: revalidated`,
   `hashed assets: immutable` and `service: listening`. If anything failed, fix
   it before reporting success; the script restarts the service on failure, so
   a failed run does not leave production down.

Pass `--skip-build` only when the artifacts in `/tmp/libris-server-linux` and
`web/dist` are already the ones you want (for example after a failed upload).

## Verification detail

- `curl -fsS http://127.0.0.1:8080/api/health` from the VPS.
- `grep -o 'assets/index-[^"]*\.css' ~/libris/web/index.html` should match the
  CSS hash that `pnpm --dir web build` produced locally.
- `curl -sI http://127.0.0.1:8080/sw.js` must return `cache-control: no-cache`;
  the hashed asset must return `public, max-age=31536000, immutable`. These
  headers are what lets a rebuilt client replace the service worker instead of
  being masked by the old one.
- `sudo -n journalctl -u libris --since '-2 min' --no-pager` for migration or
  startup errors.
- From outside, `curl -sk -o /dev/null -w '%{http_code}' https://libris.47.107.63.140.sslip.io/`
  returns `401` (basic auth) when nginx and the upstream are healthy.

## Rollback

The deploy prints the backup path. To restore it:

```sh
ssh orca-vps 'bash -s' <<'EOF'
set -eu
backup=~/libris-backups/<timestamp>
sudo -n systemctl stop libris
cp "$backup"/libris.db* ~/libris/data/
rm -rf ~/libris/web && cp -a "$backup/web" ~/libris/web
cp "$backup/bin/libris-server" ~/libris/bin/libris-server
sudo -n systemctl start libris
sleep 2 && systemctl is-active libris && curl -fsS http://127.0.0.1:8080/api/health
EOF
```

The database is only restored when the schema changed incompatibly; for a
normal client fix, restoring `bin/` and `web/` is enough and keeps new data.

## Gotchas

- The database lives in `~/libris/data/`, not `~/libris/`. Backing up the wrong
  directory silently skips the data.
- Never rsync over `~/libris/web` while the service runs; upload to
  `~/libris/web.new` and swap it after stopping the service, as the script does.
- The binary must stay static musl x86_64; a glibc build from the repository
  `Dockerfile` or a macOS build will not run there. `build-linux.sh` checks the
  `file` output and smoke-tests the result in an amd64 container.
- The browser keeps the previous service worker until it revalidates. After a
  deploy, tell the user to reload once (the app also checks for updates when it
  regains focus); if the old UI persists, clear site data once.
- Offline reading, pinning and the write queue need a secure context, which is
  why production goes through nginx over HTTPS rather than plain HTTP.
- Do not put basic-auth credentials or host keys in the skill; use the
  `orca-vps` SSH alias from `~/.ssh/config`.
