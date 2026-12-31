# Backup and restore

Everything Libris owns lives in the data directory (`LIBRIS_DATA_DIR`,
`/data` in the container):

```
libris.db        SQLite database (plus -wal and -shm while running)
books/           original EPUB files, addressed by SHA-256
covers/          extracted cover images
tmp/             in-progress uploads; safe to delete while stopped
```

There are two supported ways to back up.

## 1. Offline copy (simplest)

Stop the server so nothing is writing, then copy the whole data directory:

```sh
docker compose stop libris
cp -a ./data ./backups/libris-$(date +%F)
docker compose start libris
```

With the Compose named volume, copy it through a temporary container instead:

```sh
docker compose stop libris
docker run --rm -v libris-data:/data -v "$PWD/backups":/backup alpine \
  tar czf /backup/libris-$(date +%F).tar.gz -C /data .
docker compose start libris
```

This is the most reliable option because it captures the database and the book
files at the same moment.

## 2. Online database backup (server keeps running)

SQLite can make a consistent snapshot while the server is running. Copy the
book and cover directories after the snapshot:

```sh
sqlite3 /data/libris.db ".backup '/backups/libris.db'"
rsync -a /data/books /data/covers /backups/
```

Inside Docker:

```sh
docker compose exec libris sh -c \
  'sqlite3 /data/libris.db ".backup \"/data/libris-backup.db\""'
docker compose cp libris:/data/libris-backup.db ./backups/libris.db
docker compose cp libris:/data/books ./backups/
docker compose cp libris:/data/covers ./backups/
docker compose exec libris rm /data/libris-backup.db
```

Annotations can also be exported per book as Markdown or JSON from the reader's
notes panel.

## Restore

1. Stop the server.
2. Replace the contents of the data directory with the backup. For a snapshot
   taken online, put `libris.db` next to the `books/` and `covers/`
   directories from the same backup, and remove any old `libris.db-wal` and
   `libris.db-shm` files.
3. Start the server. It applies any newer migrations automatically.

```sh
docker compose stop libris
docker run --rm -v libris-data:/data -v "$PWD/backups":/backup alpine \
  sh -c 'rm -rf /data/* && tar xzf /backup/libris-2026-12-30.tar.gz -C /data'
docker compose start libris
```

After restoring, open the library and check that a book opens, then check
**Settings → Offline Storage** on each device: pinned books are device-local,
so a browser that was pinned to a book deleted before the backup may still hold
a stale pin until its library refreshes.

## What is not in the backup

- Offline pins and the browser's automatic cache (device-local, rebuild by
  opening or pinning books again).
- Unsynchronised changes in a browser's offline queue. They only exist in that
  browser until it reconnects; the sidebar shows how many are waiting.

## Suggested schedule

For a personal library, a nightly copy of the data directory (or an online
snapshot plus `books/` and `covers/`) kept on a second disk or remote backup
target is enough. Keep a few generations so a damaged book or an accidental
deletion can be rolled back.
