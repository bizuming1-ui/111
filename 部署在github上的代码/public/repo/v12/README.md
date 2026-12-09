# MineKaggle v12 "Aether"

`mc` (v11 core) is **not modified**. Everything new lives in `v12/`:

| file | language | role |
|---|---|---|
| `kaggle_cell.py` | Python | the only cell you paste into Kaggle: mirrors → SHA-256 → cache → patches → pack → run |
| `manifest.json` | JSON | SHA-256 + size of every file, validated patched-core hash, pack descriptor |
| `patches.json` | JSON | 7 exact-once anchor patches on the v11 source (skipped, never forced, if an anchor changed) |
| `js/pack12.js` | JavaScript | in-page runtime: verifies and applies the pack, makes v9 skip the tiles the pack owns |
| `packs/aurora.mkp` | binary (zlib) | Rust-baked HD materials: 32 tiles x (albedo + height + specular) at 128 px |
| `native/aurora.rs` | Rust | deterministic pack generator (no crates, no libm → byte-identical everywhere) |
| `native/packcheck.c` | C | independent audit of the pack (FNV-1a, mean colour, seams, relief) |
| `tools/extract_art.js` | JavaScript | dumps the exact 16x16 art of every tile (input of aurora.rs) |
| `tools/build_manifest.py` | Python | release tool: bake twice (must be identical) → audit → manifest |
| `tools/selftest_pack.js` | JavaScript | runs the page's REAL v9 synthesiser and the pack applier in node, checks skip-path == full-path |
| `tools/preview.py` | Python | contact sheet of a raw pack |

Release after editing anything: `python3 v12/tools/build_manifest.py` (needs node, rustc, gcc) and commit the changed files.
Kaggle: Settings → Internet **On**. Optional in `CONFIG12`: `"REF": "<commit sha>"` to freeze, `"REGEN_CHECK": True` to re-bake the pack on Kaggle and require the identical SHA-256,
`"V11": {"SEED": 123, "ROOM": "friends"}` to forward overrides to the v11 CONFIG.
