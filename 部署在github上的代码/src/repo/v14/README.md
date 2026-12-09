# MineKaggle v14 "Helios" - deeper, not bigger

`mc` (the v11 core) is **not modified** (SHA-256 checked by the loader). The v12 and v13 layers are untouched too. v14 is a third layer on top of them;
the loader ladder is `v14 -> v13 -> v12 -> plain v11` and any layer that does not validate is dropped, never forced.

| file | language | role |
|---|---|---|
| `kaggle_cell.py` | Python | the ONE cell to paste into Kaggle / the browser simulator. v13.1 loader + the v14 files embedded (zlib + base64, SHA-256 per file) |
| `native/forge.c` | C (pthreads) | bakes the terrain light atlas on every core: 12 sun-azimuth horizon maps, Monte-Carlo sky occlusion, convexity. Integer-only. `bake` / `daemon` / `selftest` |
| `native/forge.rs` | Rust | independent twin of forge.c: must write the same bytes (fixture + the real window) before the atlas is trusted |
| `js/helios14.js` | JavaScript | in the page: inflate + FNV-1a-verify the atlas, upload it, compile the V14 world shader after the plain one, bind per frame |
| `patches.json` | JSON | 13 exact-once patches over the v13-patched core (GLSL behind `#ifdef V14` / `V14T`, renderer hooks, payload hook in `build_page`) |
| `tools/make_patches.py`, `tools/build_cell.py` | Python | release tools: regenerate `patches.json`, fill `cell_template.py` + `layer14.inc` -> `kaggle_cell.py`, write `manifest.json` |

## What you get
* **Lighting** - terrain sky occlusion (valleys and cliff feet are darker), mountain shadows far beyond the shadow map (and on Low / Medium, which have none),
  convexity shading, sky-chroma hemispheric ambient (blue shadows by day, warm at dusk), sun-aware aerial perspective with wavelength-dependent extinction.
* **CPU** - the Forge bake runs every core at ~99 % (the log prints the measured figure per pass). Afterwards a `nice 10` daemon keeps refining the atlas
  (`CPU_TARGET`, default 95 %); its state is saved every 20 s and resumed by the next Run; it stops after `KEEPALIVE_HOURS` or on `stop_forge()`.
  Refinement has diminishing returns after ~100 passes - it is real work, not a spin loop, but it is not infinite improvement.
* **Safety** - GLSL variants are compiled by the page after the plain shader; no atlas / FNV mismatch / refused shader -> exactly the v13 look.

## Switches (`CONFIG14`)
`V14=False` -> exactly v13.1 | `HELIOS=False` -> v13 shader | `FORGE=False` -> no native bake | `KEEPALIVE=False` -> no daemon |
`FORGE_SECONDS` / `FORGE_PASSES` / `FORGE_THREADS` / `CPU_TARGET` / `KEEPALIVE_NICE` / `KEEPALIVE_HOURS`.

Release after editing anything here: `python3 v14/tools/build_cell.py`, then commit the changed files.
Browser simulator: no gcc / rustc / node inside a tab, so Forge is skipped there; the V14 shader (aerial perspective + hemispheric ambient) still runs.
