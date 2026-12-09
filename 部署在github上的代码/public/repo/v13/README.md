# MineKaggle v13 "Zenith" - deeper, not bigger

`mc` (the v11 core) is **not modified** (SHA-256 checked by the loader). v12 stays in the repo untouched, so the v12 cell keeps working.

| file | language | role |
|---|---|---|
| `kaggle_cell.py` | Python | the one cell to paste into Kaggle / the browser simulator: mirrors (both repo layouts) -> SHA-256 -> cache -> patches -> pack -> audits -> run. Layer fallback v13 -> v12 -> plain v11 |
| `patches.json` | JSON | the 7 v12 patches + 3 `perf` patches (exact-once anchors) |
| `js/perf13.js` | JavaScript | in-page kernels: zero-garbage mesher, typed-queue light, merged fluid-tick relight - each enabled only after an old-vs-new byte comparison passes at boot |
| `native/lightcheck.c` | C | independent flood-fill light solver; must reproduce the FNV-1a of the JS kernel on `light_fixture.bin` |
| `native/light_fixture.bin` | data | 3x3-chunk window with torches / lava / a shaft (+ the page's OPAQUE / LBLOCK / EMIT tables) |
| `tools/selftest13.js` | JavaScript | release gate in Node: in-page proof, 4 seeds x 400 random edits (every vertex byte compared), fluid burst, benchmarks, fixture dump |
| `tools/harness.js` | JavaScript | loads the page's own World / Renderer / generator out of `mc` into Node |
| `tools/build_manifest.py` | Python | release tool: gate -> C audit -> Rust re-bake of the Aurora pack (must equal the published one) -> manifest |
| `../v12/native/aurora.rs` | Rust | deterministic Aurora pack generator (unchanged) |

Measured in Node on this repo (`node v13/tools/selftest13.js mc`): mesher ~1.3x faster and ~45 % fewer GC events, light ~25 % less per streamed chunk,
pouring water: worst tick 13-31 ms -> ~2 ms (total 4-5x), all with identical blocks, light and vertex bytes. Real frame rates depend on your GPU.

Switches: `CONFIG13["PERF"] = False` -> exactly the v12 behaviour. `CONFIG13["V11"] = {"SEED": 1, "ROOM": "friends"}` -> forwarded to the v11 CONFIG.
Release after editing anything: `python3 v13/tools/build_manifest.py` (needs node, gcc; rustc optional) and commit the changed files.
Upload: put `mc`, `v12/` and `v13/` at the repo root (or keep them inside `部署在github的代码/public/repo/` - the loader finds both).

## v13.1 - loader fix (the `mc` core, v12 and v13 layers are byte-for-byte unchanged)

* **Root cause of `OSError: cannot obtain mc`**: the loader looked in `部署在github的代码/public/repo/` - the real folder is `部署在github上的代码/public/repo/` (one character short), so every URL was a 404. Fixed, and `AUTO_ROOT` now asks GitHub / jsDelivr for the real file list when no known folder matches.
* `/kaggle/input`: the core and the v12 / v13 layer files are found anywhere inside an attached dataset (SHA-256 checked) - runs with Internet OFF.
* Failure messages name every host and the reason (`raw.githubusercontent.com: 404 x3`) and say whether the Internet is off or the file is in no known folder.
* The pack `v12/packs/aurora.mkp` is listed in the manifest but was never pushed: the loader re-bakes it with `aurora.rs` when rustc + node exist (accepted only on the published raw SHA-256); otherwise v9 materials stay. The file is included in the upload zip of the simulator site, together with `v13/native/light_fixture.bin` (both regenerated from the repo's own sources, SHA-256 identical to the manifest).
* `CONFIG13["PERF"]` and `apply_patches(..., groups)` are back (the README and `tools/build_manifest.py` rely on them).
* Tests: `node tools/sim-e2e.mjs` (real Pyodide, same code as the browser simulator) and `python3 tools/test_cell.py full|discover|offline|nonet` in the simulator project.
