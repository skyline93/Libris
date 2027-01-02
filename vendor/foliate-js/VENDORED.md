# Vendored foliate-js

This directory is a copy of [foliate-js](https://github.com/johnfactotum/foliate-js),
not a git submodule, so Libris can carry engine changes in-tree and review them
with the rest of the code.

- Upstream: `https://github.com/johnfactotum/foliate-js`
- Vendored revision: `78914aef4466eb960965702401634c2cb348e9b1`
- License: MIT, see `LICENSE`

## When updating

1. Copy the new upstream tree over this directory, keeping `LICENSE` and this
   file.
2. Re-apply the changes below, or confirm they are upstream.
3. Run the web checks (`lint`, `typecheck`, `test`, `build`).
4. Update the revision above and the change list.

## Local changes

- `epub.js` — `EPUB.init()` accepts `{ snapshot, takeSnapshot }`. A snapshot
  records the parsed resources, spine, section CFIs, TOC and encryption table,
  so a later open rebuilds the book without reading or parsing the container,
  package, navigation or encryption documents again. An unusable snapshot falls
  back to a normal parse. `Resources.fromSnapshot()` resolves a location to its
  section from the recorded spine CFIs.
- `view.js` — `makeBook()` and the view's `open()` pass the open options through
  to the EPUB loader.
- `paginator.js` — the sections on either side of the current one are preloaded
  after it settles, so crossing a chapter does not wait for an inflate. The
  book's `data` listener is removed when the view is destroyed, which lets one
  parsed book be shown by more than one view.
