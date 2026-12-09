# MineKaggle v12 "Prism"

Infinite voxel world for a CPU-only Kaggle notebook. **v12 = v11 + a GitHub resource pack** – same world, saves, controls, multiplayer, recipes, shaders and pipeline.

| file | what |
|---|---|
| `mc` | the v12 cell (paste into ONE Kaggle code cell – fully offline capable) |
| `kaggle_lite.py` | 30-line cell: downloads `mc` from GitHub, verifies SHA-256 (`manifest.json`), caches, runs |
| `legacy/mc_v11` | the untouched v11 cell (rollback) |
| `mk/packs/prism-ssaa/` | baked resource pack: `L192.mkp` (4K/8K), `L96.mkp` (High), `L48.mkp` (Low/Medium), `pack.json` |
| `mk/src/` | the embedded C / C++ / Rust / TS sources, split out for review and CI |
| `mk/web/` | the game page (`game.template.html`) and the pack loader |
| `tools/` | `make_v12.py` (v11 + patches → v12), `bake_pack.js`, `verify_pack.py`, `test_pack.js` |
| `.github/workflows/verify.yml` | CI: rebuild v12, compile C / C++ / Rust, run the cell, verify + test the pack |

## How the resource pack works
The ~31 photoreal materials used to be synthesised per texel on the player's CPU at every start. `tools/bake_pack.js` runs the game's **own** synthesiser (`buildHD9`, cut out of the template between `MK12-ART` / `MK12-HD` markers) at 2× supersampling and box-filters it to the three atlas tiers. The page downloads the bundle **from the player's browser** (jsDelivr → raw.githubusercontent.com), so Kaggle Internet may be off.

Checks before a pixel is used: 16 px-art FNV-1a match → byte length + SHA-256 → per-tile FNV-1a → v9 colour-identity test (mean colour within 30/255). Anything fails → that tile / the whole pack falls back to the v11 procedural material. `CONFIG["RESOURCE_PACK"] = "off"` restores v11 exactly.

## Config (all optional)
`RESOURCE_PACK` (`"auto"` / `"off"` / mirror URL), `PACK_NAME`, `GITHUB_REPO`, `GITHUB_REF`, `PACK_PIN`, `PACK_BASES`, `PACK_WAIT_MS`.
Override without editing the file: `MK_CONFIG_OVERRIDES = {"SEED": 7}` before the lite cell, or env `MK_CONFIG` (JSON).

## Rebuild
```
python3 tools/make_v12.py                      # mc + mk/src + mk/web + manifest.json
node tools/bake_pack.js                        # mk/packs/prism-ssaa (≈10 s)
python3 tools/verify_pack.py && node tools/test_pack.js
python3 tools/make_v12.py                      # refresh manifest.json hashes
```
After pushing, purge jsDelivr if you use a branch name: `https://purge.jsdelivr.net/gh/<repo>@main/mc`.
