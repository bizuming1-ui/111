# MineKaggle v15 "Meridian" - deeper, not bigger

`mc` (the v11 core) and the v12 / v13 / v14 layers are **not modified** (SHA-256 checked by the loader). v15 sits on top; the ladder is `v15 -> v14 -> v13 -> v12 -> plain v11`.

| change | how it was verified |
|---|---|
| **Aurora HD pack restored** - `v12/packs/aurora.mkp` was never in the GitHub repo, so v14 always fell back to v9 materials. v15 installs rustup (minimal) itself when rustc is missing, bakes the pack from an embedded 19 KB art table (no node needed) and accepts it only if raw SHA-256 == `09ca237e...` | run on a clean HOME without rustc: `raw SHA-256 == the published one`, `packcheck.c OK` |
| **Forge 2.7x faster** (`native/forge15.c`): per-direction offset tables, exact reciprocal division, branch-free interior path. Output bytes are identical to v14 | 38 ms vs 103 ms per pass on 4 cores; `cmp` of the atlas = identical on a 512x512 window (interior and border paths); `forge.rs` (plain arithmetic) still audits it at run time |
| **JS twin** (`js/forge15.mjs`) of forge15.c, used by the browser simulator when a Python-side bake window exists | `node scripts/selftest15.mjs <forge15 binary> <cols.bin> 812 150 512 3` -> BYTE-IDENTICAL |
| **Resources, honestly**: cgroup-aware core count, CPU / RAM telemetry (`telemetry()`), `PROFILE = light | balanced | max`, BLAS thread env | printed at start and end of every run |
| 123 KB single cell, embedded files hash-checked | `python3 v15/tools/build_cell15.py` |

Release: edit files in `v15/`, run `python3 v15/tools/build_cell15.py`, commit. Browser check: `node scripts/sim-e2e.mjs` (real Pyodide under Node).
