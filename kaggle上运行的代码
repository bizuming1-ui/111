# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E   v11   -   infinite voxel world, NO height ceiling, for a CPU-only Kaggle notebook
# -------------------------------------------------------------------------------------
#  v11 "Apex": SAME world, SAME saves, SAME controls, SAME multiplayer, SAME recipes, SAME shaders - NO HEIGHT LIMIT, and every Kaggle core busy (deeper, not bigger).
#     * height: the voxel window used to be a fixed 64 layers.  It is now a window that GROWS on demand (32 layers at a time, +16 head-room) the moment a block is placed above the
#       ceiling - by hand, by a falling block, by a network peer or by a save - and SHRINKS again when the tower is gone.  Terrain generation (C == Rust == JS) is untouched, so the
#       world of every seed is byte-identical; the persistent-edit key is unchanged for y < 64 (old saves load as before) and extended for y >= 64.  Light, meshing, minimap, culling,
#       networking and fluids were made height-aware.  The only ceiling is a memory budget (CONFIG HEIGHT_MEMORY_MB / MAX_HEIGHT), reported on screen.
#     * proof: World.selfTest() (grow / shrink / save round-trip / light equality against a 64-layer twin) is executed by node at build time AND by the page before it enables the
#       unlimited window; if anything disagrees the page silently keeps the exact v10 ceiling.   CONFIG["UNLIMITED_HEIGHT"] = False restores v10.
#     * Kaggle cores: Rust decoration now runs on every core (chunks are independent -> work-stealing queue, output compared byte-for-byte with the 1-thread run);
#       zlib packing is multi-core (pigz-style: independent raw-deflate bands glued into ONE valid zlib stream); the audit stages (TS, recipes, noise, extruder, height) overlap with
#       the native compile + bake instead of running before them; the core count honours cgroup CPU quotas (no oversubscription).
#     * offload: the pre-baked square grows from 16x16 to 32x32 chunks (= the whole 512x512 streaming window), so the browser no longer generates terrain for it - your PC only lights and draws.
#     * browser simulator: runs unchanged in Pyodide (WebAssembly) - threads / gcc / rustc are simply absent there and every stage degrades gracefully.
# -------------------------------------------------------------------------------------
#  v10 "Cinema": SAME world, SAME saves, SAME controls, SAME multiplayer, SAME recipes, SAME shaders as fallback - every thing you HOLD or SEE DROP is now a real 3-D object (deeper, not bigger).
#     * dropped items: flat coloured boxes -> lit 3-D objects.  Blocks are cubes textured from the HD photoreal atlas (same tiles as the terrain); every other item / plant / torch is a
#       16 px sprite re-sampled with Scale2x (64 px), grain-enriched, EXTRUDED into a 1 px-thick solid with real side walls, bump-mapped from its own luminance and shaded with sun diffuse,
#       GGX specular, sky reflection, Fresnel rim, gem glints (diamond / gold) and a contact shadow.  Stacks show 2 or 3 copies like the real thing.
#     * first-person hand: the held block / tool / food is rendered in the 3-D scene (depth-cleared overlay pass, so bloom, tone-mapping and DoF-free sharpness apply), with equip animation,
#       look-inertia, walk bob, breathing and a real swing arc; an empty hand shows a lit forearm + sleeve.  The old CSS hand stays as an automatic fallback.
#     * entities (mobs, avatars, TNT, particles): sun-wrapped diffuse, Blinn highlight, Fresnel rim and 3-D value-noise surface grain on top of the v4 bevel / contact-shadow look.
#     * post: contrast-adaptive sharpening (no halos), triangular-PDF dither (no banding in skies), ACES blend + warm halation on the 4K / 8K grade, Karis-weighted bloom (no specular fireflies).
#     * smoothness: a frame-time governor sheds POM -> god rays -> bloom ONLY after dynamic resolution has hit its floor, and restores them when there is head-room.
#     * proof: Python, C and JS each implement the item extruder; Python == C == JS (FNV-1a over 64 random masks) is checked at build time, and the page re-checks Python == JS before it enables 3-D items.
#     * switch: CONFIG["CINEMA"] = False restores the exact v9 look.  Browser simulator: runs unchanged in Pyodide (WebAssembly).
# -------------------------------------------------------------------------------------
#  v9 "Photon": SAME world, SAME saves, SAME controls, SAME multiplayer, SAME recipes - the PIXEL look turned into PHOTOREAL materials (deeper, not bigger).
#     * materials: stone / dirt / grass / sand / gravel / snow / ice / bark / rings / planks / leaves / ores / bricks are re-synthesised per texel at up to 256 px / tile
#       (tile-able fractal noise, Voronoi pebbles + cracks, grass blades, wood grain, strata, mineral sparkle, cavity AO, per-texel specular, height map).
#       Tile names, UV layout and atlas geometry are untouched, so meshing / saves / items / multiplayer cannot notice.  The 16 px art still decides the COLOUR.
#     * self-check: every synthesised tile must keep the art's average colour (<= 30/255) and, when tile-able, have a seam as smooth as its interior - otherwise that tile keeps its exact v8 pixels.
#     * light: parallax occlusion mapping on solid blocks (8 layers + linear refine, only < 20 blocks and only on quality High+), GGX / Schlick specular, sky sheen at grazing angles,
#       pseudo contact-AO from the parallax depth.  Everything sits behind #ifdef V9; the shader is compile-tested at start-up and the renderer falls back to the exact v6 shaders if a driver refuses it.
#     * 4K / 8K tiers use 256 px cells (4096^2 atlas) when the GPU allows it; otherwise the cell shrinks automatically.  The v5 dynamic resolution keeps frame times flat.
#     * languages: C (noise_check.c: independent noise, bit-compared with the page's JS by node), Python (orchestration + Windows launcher), JS (synthesiser + shaders), plus the v8 C / C++ / Rust / TS stages.
#     * Windows: MineKaggle_v11_Windows.bat is written next to the html - Edge / Chrome with the D3D11 (ANGLE) backend, GPU rasterisation and the high-performance GPU.
#     * browser simulator: this cell still runs unchanged in Pyodide (WebAssembly) - see the simulator page of this project.
# -------------------------------------------------------------------------------------
#  v8 "Codex": SAME world, SAME saves, SAME controls, SAME multiplayer, SAME shaders - the crafting system finished and made frictionless (deeper, not bigger).
#     * all 33 v6/v7 recipes are byte-for-byte untouched (same shape, output, count, priority).  v8 appends 37 more, registered AFTER them, so nothing is ever shadowed:
#       gold tier (4 tools), iron/gold/diamond armour (12 pieces, worn automatically from the inventory, wears out, shown as a shield bar), nuggets, coal block,
#       shears (shear leaves / grass), flint (10% from gravel) + flint & steel, golden apple, bowl, glass bottle, 5 slabs, cut / chiselled sandstone, chiselled /
#       mossy / cracked stone brick, smooth stone (smelt stone), cracked brick (smelt brick).  Every new block id (40..51) / item id (290..311) is appended.
#     * recipe book: built ONCE per screen instead of rebuilt on every click (CSS order / display / class toggles only), event delegation instead of ~120 listeners,
#       every inventory change of a frame collapses into one render (rAF), icons are pre-rendered in idle time (no first-open hitch),
#       NEW: live search (output OR ingredient name), category chips (blocks / tools / armour / food / materials), live "x / y craftable" counter.
#     * FOUR independent matchers must agree before you play: JS hashed == JS reference (in the page), node audit, Python re-match and (new) a C program
#       (recipes_check.c) fed every recipe x offset x mirror, one-cell near-misses and 4000 random grids.  Any disagreement -> exact v6 scanner stays active.
#     * browser simulator: this cell runs unchanged in Pyodide (WebAssembly) - the pipeline detects it and uses the bit-identical JS twin instead of gcc / rustc.
# -------------------------------------------------------------------------------------
#  v7 "Forge": SAME world, SAME saves, SAME controls, SAME multiplayer, SAME shaders - the CRAFTING SYSTEM taken apart and rebuilt (deeper, not bigger).
#     * every v6 recipe is untouched (same shape, same output, same count, same priority).  New: cobblestone + plant fibre -> mossy cobblestone.
#     * recipe engine: O(1) hashed matcher (normalised shape + mirror / sorted multiset) replaces the linear scan; the v6 scanner is kept as the
#       reference oracle.  At start-up the game proves  fast == reference  on every recipe x every offset x both mirrors x 4000 random grids,
#       checks shadowing / dangling ids / reachability from natural drops, and silently falls back to the v6 scanner if anything disagrees.
#     * Python + node cross-check: the build extracts the recipe table from the page, node audits it, Python re-matches every recipe with an
#       independent implementation (3 implementations must agree).  Skipped automatically where node is missing (e.g. browser simulator).
#     * smooth crafting: shift-craft is inventory-aware (never spills items on the floor), recipe book keeps its scroll position, counts are
#       computed once per frame instead of once per recipe, hover shows the exact layout + how many times you can craft it,
#       Shift+click a recipe fills the grid with the maximum number of sets, "only craftable" filter.
# -------------------------------------------------------------------------------------
#  v6 "Lumen": SAME world, SAME saves, SAME controls, SAME multiplayer, SAME code size class - every pixel and every motion refined.
#     * light:  cloud shadows that really drift over the terrain (same noise as the sky clouds), underwater caustics, flickering torch /
#               lava light, back-lit translucent leaves, valley haze, shooting stars, hue-preserving filmic highlight shoulder
#     * motion: eye adaptation (iris opens in caves, closes in sunlight), stair-step / sneak camera smoothing, frame-rate independent FOV,
#               inertial hand sway, re-timed swing arc, springy hotbar
#     * safety: every new shader path lives behind #ifdef V6 and is compile-tested at start-up; if a driver rejects it the renderer silently
#               drops back to the exact v5 shaders.  No gameplay, world-generation, save or network code was touched.
#  v5 "Aurora": SAME world, SAME saves, SAME controls, SAME multiplayer - smoother, brighter, faster to build.
#     * flowing water (advected 3-layer normals, current-driven glitter), flowing lava (domain-warped crust + pulsing heat),
#       night-time aurora curtains in the sky, chunk dissolve-in (no more terrain pop-in)
#     * frame pacing: hitch-resistant dt filter, finer dynamic-resolution steps (0.05) that react faster to overload
#     * toolchain: 3 parallel install lanes (apt | rustup | node tarball + tsc), rustc and g++ compile WHILE gcc bakes,
#       hash-keyed build cache (re-runs skip every compiler), finer work-stealing bands for the multi-core C bake
#  v4 "Zenith": SAME world, SAME saves, SAME controls - deeper, not bigger.
#     * multiplayer with zero servers: everybody pastes THIS cell -> same seed -> same room -> WebRTC mesh
#       (signalling over public MQTT + BroadcastChannel, manual copy/paste pairing as the last resort)
#     * chiselled-edge bevel normals, warm ground-bounce light, gust-driven foliage, cirrus layer, glitter water
#     * humanoid avatars with walk / sneak / head-pitch animation, contact blob shadows for every entity
#     * parallel toolchain bootstrap (apt + rustup at the same time), -fno-math-errno -funroll-loops native flags
#  v3 "Noyron": native -O3/-march=native + multi-core bake, node/TS cross-checks, HDR + soft-shadow + bump-mapped
#  HD atlas renderer, 8K supersampling tier, F9 = tiled 16K photo mode.  Same world, same saves, same controls as v2.
#  Paste this WHOLE file into ONE Kaggle code cell and press Run (no GPU, no internet,
#  no pip install needed).  Five languages cooperate:
#
#     Python  - orchestrates, detects toolchains, verifies, analyses, packs, shows the game
#     C       - terrain.c : continents, biomes, caves, ores   (gcc -O2 -ffp-contract=off + ctypes)
#     Rust    - decor.rs  : forests, cacti, cabins, ruined towers, cave worms   (rustc -O)
#     C++     - relief.cpp: hill-shaded relief map of the spawn region          (g++ -O2 -std=c++17)
#     TS      - photo.ts : 16K tile planner (compiled by tsc when present, type-stripped otherwise)
#     JS      - the game: infinite chunk streaming (Web Workers), floating origin, WebGL2-grade
#               lighting (sun shadow map, water fresnel, bloom, god rays, FXAA), dynamic
#               resolution up to 4K, survival, crafting, furnaces, mobs, TNT, day/night, saves
#
#  The world is INFINITE: every voxel is a pure function of (seed, x, y, z).  C and Rust bake the
#  spawn region at build time; a bit-identical JavaScript twin (gen.js) streams everything else.
#  The browser verifies "C/Rust == JS" byte for byte at start-up.  Every native stage has a
#  fallback, so the game ALWAYS starts, even if gcc / rustc / g++ are missing.
# =====================================================================================
import os, sys, re, time, json, zlib, base64, struct, shutil, subprocess, platform, hashlib, glob, html as _html

CONFIG = {
    "SEED": 20240607,            # world seed (any integer)
    "BAKE_CHUNKS": 32,           # v11: natively pre-baked square around the spawn, in chunks (8..48); 32 = the whole streaming window. The world is infinite anyway
    "RELIEF_SCALE": 4,           # pixels per block of the C++ relief map
    "AUTO_INSTALL": True,        # try apt / rustup / npm for missing gcc, g++, rustc, node, tsc (needs Internet; silently skipped offline)
    "NATIVE_OPT": True,          # -O3 -march=native (C, C++) and opt-level=3 + target-cpu=native (Rust); falls back to -O2 automatically
    "THREADS": 0,                # worker threads for the C bake (0 = all cores)
    "VERIFY_JS": True,           # let node run gen.js and prove it is byte-identical to the C / Rust output
    "CACHE": True,               # v5: reuse compiled .so / binaries when source + compiler + CPU are unchanged (re-runs start in ~1 s)
    "PARALLEL_BUILD": True,      # v5: rustc and g++ compile in the background while gcc builds and bakes the terrain
    "CINEMA": True,              # v10: 3-D dropped items + 3-D hand, cinematic entity light, CAS / TPDF post, frame-time governor (False = exact v9 look)
    "UNLIMITED_HEIGHT": True,    # v11: the voxel window grows upwards on demand (False = exact v10 ceiling of 64 layers)
    "MAX_HEIGHT": 0,             # v11: 0 = limited only by the memory budget below; N = never grow above N layers
    "HEIGHT_MEMORY_MB": 0,       # v11: voxel memory budget in the browser tab (0 = auto from navigator.deviceMemory: 384 MB per GB of RAM)
    "PARALLEL_ZLIB": True,       # v11: multi-core pigz-style zlib packing of the bake (single valid zlib stream)
    "VERIFY_THREADS": True,      # v11: compare the multi-core Rust decoration with the 1-core run byte for byte (bake <= 24x24 chunks)
    "IFRAME_HEIGHT": 820,        # height of the game window inside the notebook
    "SHOW": True,                # display the game inside the notebook output
    # ---- v4 multiplayer: every player pastes the SAME cell. Same SEED (+ same ROOM) = same world = same room.
    "MULTIPLAYER": True,         # WebRTC peer-to-peer mesh created in the players' browsers (nothing to host)
    "ROOM": "",                  # "" -> room is derived from SEED. Set a secret string for a private room (everybody must use the same one)
    "PLAYER_NAME": "",           # "" -> random name such as Player-A3F
    "BROKERS": [],               # [] -> built-in public MQTT-over-WebSocket signalling brokers; or list your own wss:// URLs
    "ICE": [],                   # [] -> public STUN. For strict NATs add TURN: [{"urls": "turn:host:3478", "username": "u", "credential": "p"}]
}

C_SOURCE = r'''/* ============================================================
 *  MineKaggle v4  -  terrain.c   (C99, libm only)
 *  Stage 1 of the world pipeline.  Chunk-addressable: every voxel is a pure
 *  function of (seed, x, y, z) - it is bit-identical to gen.js (JavaScript).
 *  Build:  gcc -O2 -ffp-contract=off -shared -fPIC terrain.c -lm
 *  Chunk layout: idx = (lx*16 + lz)*NY + y
 * ============================================================ */
#include <stdint.h>
#include <math.h>
#include <string.h>
#include <stdlib.h>

enum {
  AIR=0, STONE=1, GRASS=2, DIRT=3, BEDROCK=6, WATER=7, SAND=9, GRAVEL=10,
  COAL_ORE=13, IRON_ORE=14, GOLD_ORE=15, DIAMOND_ORE=16, SNOW=17, ICE=18, LAVA=25, SANDSTONE=33
};
enum { B_OCEAN=0, B_BEACH=1, B_PLAINS=2, B_FOREST=3, B_DESERT=4, B_TUNDRA=5, B_MOUNTAIN=6, B_TAIGA=7 };
#define NY 64
#define SEA 22
#define CS 16

static inline uint32_t hash3(int x, int y, int z, uint32_t s) {
  uint32_t h = s ^ ((uint32_t)x * 374761393u) ^ ((uint32_t)y * 668265263u) ^ ((uint32_t)z * 2246822519u);
  h = (h ^ (h >> 13)) * 1274126177u;
  h ^= h >> 16;
  h = h * 2654435761u;
  h ^= h >> 15;
  return h;
}
static inline double rnd(uint32_t h) { return (double)(h & 0xFFFFFFu) / 16777216.0; }
static inline double fade(double t) { return t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }
static inline double lerp(double a, double b, double t) { return a + (b - a) * t; }
static inline double clamp01(double v) { return v < 0 ? 0 : (v > 1 ? 1 : v); }
static inline double smooth(double a, double b, double v) { double t = clamp01((v - a) / (b - a)); return t * t * (3 - 2 * t); }

static double noise2(double x, double z, uint32_t s) {
  int xi = (int)floor(x), zi = (int)floor(z);
  double xf = x - xi, zf = z - zi, u = fade(xf), v = fade(zf);
  double a = rnd(hash3(xi, 0, zi, s)), b = rnd(hash3(xi + 1, 0, zi, s));
  double c = rnd(hash3(xi, 0, zi + 1, s)), d = rnd(hash3(xi + 1, 0, zi + 1, s));
  return lerp(lerp(a, b, u), lerp(c, d, u), v);
}
static double noise3(double x, double y, double z, uint32_t s) {
  int xi = (int)floor(x), yi = (int)floor(y), zi = (int)floor(z);
  double xf = x - xi, yf = y - yi, zf = z - zi, u = fade(xf), v = fade(yf), w = fade(zf);
  double c000 = rnd(hash3(xi, yi, zi, s)),         c100 = rnd(hash3(xi + 1, yi, zi, s));
  double c010 = rnd(hash3(xi, yi + 1, zi, s)),     c110 = rnd(hash3(xi + 1, yi + 1, zi, s));
  double c001 = rnd(hash3(xi, yi, zi + 1, s)),     c101 = rnd(hash3(xi + 1, yi, zi + 1, s));
  double c011 = rnd(hash3(xi, yi + 1, zi + 1, s)), c111 = rnd(hash3(xi + 1, yi + 1, zi + 1, s));
  double x00 = lerp(c000, c100, u), x10 = lerp(c010, c110, u), x01 = lerp(c001, c101, u), x11 = lerp(c011, c111, u);
  return lerp(lerp(x00, x10, v), lerp(x01, x11, v), w);
}
static double fbm2(double x, double z, int oct, uint32_t s) {
  double sum = 0, amp = 1, norm = 0, f = 1;
  for (int i = 0; i < oct; i++) { sum += amp * noise2(x * f, z * f, s + (uint32_t)i * 101u); norm += amp; amp *= 0.5; f *= 2.0; }
  return sum / norm;
}
static double fbm3(double x, double y, double z, int oct, uint32_t s) {
  double sum = 0, amp = 1, norm = 0, f = 1;
  for (int i = 0; i < oct; i++) { sum += amp * noise3(x * f, y * f, z * f, s + (uint32_t)i * 131u); norm += amp; amp *= 0.5; f *= 2.0; }
  return sum / norm;
}

typedef struct { int ih, bio, top, fill, fdepth; double tempH, hills; } Col;

static void column_full(uint32_t seed, int x, int z, Col *o) {
  double fx = x, fz = z;
  double cont  = fbm2(fx * 0.011, fz * 0.011, 4, seed + 11u);
  double mount = fbm2(fx * 0.022 + 100.0, fz * 0.022 + 100.0, 4, seed + 23u);
  double hills = fbm2(fx * 0.045, fz * 0.045, 3, seed + 37u);
  double temp  = fbm2(fx * 0.017 + 500.0, fz * 0.017 + 500.0, 3, seed + 51u);
  double humid = fbm2(fx * 0.019 + 900.0, fz * 0.019 + 900.0, 3, seed + 67u);
  double t = (cont - 0.5) * 3.2;
  double h = SEA + 8.0 + t * 15.0 + (hills - 0.5) * 10.0;
  double mf = smooth(0.52, 0.72, mount) * smooth(0.42, 0.58, cont);
  h += mf * 30.0 * (0.55 + hills * 0.9);
  if (h > NY - 4) h = NY - 4;
  if (h < 4) h = 4;
  int ih = (int)h;
  double tempH = temp - (h > 40 ? (h - 40) * 0.012 : 0.0);
  int bio;
  if (ih < SEA - 1) bio = B_OCEAN;
  else if (ih <= SEA + 1) bio = B_BEACH;
  else if (ih >= SEA + 17) bio = B_MOUNTAIN;
  else if (tempH < 0.42) bio = humid > 0.5 ? B_TAIGA : B_TUNDRA;
  else if (tempH > 0.57 && humid < 0.50) bio = B_DESERT;
  else if (humid > 0.5) bio = B_FOREST;
  else bio = B_PLAINS;
  int top = DIRT, fill = DIRT, fdepth = 3;
  switch (bio) {
    case B_OCEAN: { double gn = noise2(fx * 0.08, fz * 0.08, seed + 77u); top = gn > 0.62 ? GRAVEL : SAND; fill = top == GRAVEL ? GRAVEL : SAND; fdepth = 3; break; }
    case B_BEACH: top = SAND; fill = SAND; fdepth = 3; break;
    case B_DESERT: top = SAND; fill = SANDSTONE; fdepth = 4; break;
    case B_TUNDRA: top = SNOW; fill = DIRT; fdepth = 3; break;
    case B_TAIGA: top = GRASS; fill = DIRT; fdepth = 3; break;
    case B_MOUNTAIN:
      if (ih >= 46 || tempH < 0.36) { top = SNOW; fill = STONE; fdepth = 0; }
      else if (noise2(fx * 0.12, fz * 0.12, seed + 79u) > 0.6) { top = GRAVEL; fill = STONE; fdepth = 0; }
      else if (ih < 38) { top = GRASS; fill = DIRT; fdepth = 2; }
      else { top = STONE; fill = STONE; fdepth = 0; }
      break;
    default: top = GRASS; fill = DIRT; fdepth = 3 + (int)(hills * 2); break;
  }
  o->ih = ih; o->bio = bio; o->top = top; o->fill = fill; o->fdepth = fdepth; o->tempH = tempH; o->hills = hills;
}

int abi_version(void) { return 4; }

/* terrain of one chunk: blocks[16*16*64], biomes[256], heights[256] */
void gen_chunk(uint32_t seed, int cx, int cz, uint8_t *blocks, uint8_t *biomes, uint8_t *heights) {
  memset(blocks, 0, CS * CS * NY);
  for (int lx = 0; lx < CS; lx++) for (int lz = 0; lz < CS; lz++) {
    int x = cx * CS + lx, z = cz * CS + lz; double fx = x, fz = z;
    Col c; column_full(seed, x, z, &c);
    int ih = c.ih, bio = c.bio, fdepth = c.fdepth; double tempH = c.tempH;
    biomes[lx * CS + lz] = (uint8_t)bio; heights[lx * CS + lz] = (uint8_t)ih;
    uint8_t *col = blocks + (lx * CS + lz) * NY;
    for (int y = 0; y < NY; y++) {
      uint8_t b = AIR;
      if (y == 0) b = BEDROCK;
      else if (y <= 2 && rnd(hash3(x, y, z, seed + 5u)) < (y == 1 ? 0.7 : 0.3)) b = BEDROCK;
      else if (y < ih) {
        int depth = ih - y;
        b = STONE;
        if (depth <= fdepth) b = (uint8_t)c.fill;
        if (b == STONE) {
          if (y <= 11 && noise3(fx * 0.23, y * 0.23, fz * 0.23, seed + 201u) > 0.968) b = DIAMOND_ORE;
          else if (y <= 18 && noise3(fx * 0.20, y * 0.20, fz * 0.20, seed + 211u) > 0.952) b = GOLD_ORE;
          else if (y <= 36 && noise3(fx * 0.19, y * 0.19, fz * 0.19, seed + 221u) > 0.93) b = IRON_ORE;
          else if (y <= 54 && noise3(fx * 0.17, y * 0.17, fz * 0.17, seed + 231u) > 0.905) b = COAL_ORE;
          else if (noise3(fx * 0.11, y * 0.11, fz * 0.11, seed + 241u) > 0.935) b = GRAVEL;
          else if (noise3(fx * 0.10, y * 0.10, fz * 0.10, seed + 251u) > 0.94) b = DIRT;
        }
        if (y >= 3 && y < ih - 2 && depth > fdepth) {
          double a = fbm3(fx * 0.040, y * 0.062, fz * 0.040, 2, seed + 301u);
          int carve = a > 0.69;
          if (!carve) {
            double p = noise3(fx * 0.028, y * 0.045, fz * 0.028, seed + 311u) - 0.5;
            double q = noise3(fx * 0.028, y * 0.045 + 50.0, fz * 0.028, seed + 317u) - 0.5;
            carve = (p * p + q * q) < 0.0007;
          }
          if (carve) b = (y <= 4) ? LAVA : AIR;
        }
      } else if (y == ih) b = (uint8_t)c.top;
      else if (y <= SEA) { b = WATER; if (y == SEA && bio == B_OCEAN && tempH < 0.30) b = ICE; }
      col[y] = b;
    }
    if (ih < SEA && col[ih] == GRASS) col[ih] = DIRT;
  }
}

/* region of ncx*ncz chunks, chunk-major: chunk (i,j) at offset (i*ncz + j)*16384 */
void gen_region(uint32_t seed, int cx0, int cz0, int ncx, int ncz, uint8_t *blocks, uint8_t *biomes, uint8_t *heights) {
  for (int i = 0; i < ncx; i++) for (int j = 0; j < ncz; j++) {
    size_t k = (size_t)i * ncz + j;
    gen_chunk(seed, cx0 + i, cz0 + j, blocks + k * (CS * CS * NY), biomes + k * (CS * CS), heights + k * (CS * CS));
  }
}

/* column map [x0,x0+w) x [z0,z0+h): 3 bytes per column (ih, biome, top) - row index x*h+z */
void gen_columns(uint32_t seed, int x0, int z0, int w, int h, uint8_t *out) {
  for (int i = 0; i < w; i++) for (int j = 0; j < h; j++) {
    Col c; column_full(seed, x0 + i, z0 + j, &c);
    uint8_t *o = out + ((size_t)i * h + j) * 3; o[0] = (uint8_t)c.ih; o[1] = (uint8_t)c.bio; o[2] = (uint8_t)c.top;
  }
}

/* deterministic spawn search: square rings, integer maths only (identical to findGlobalSpawn in JS) */
void find_spawn(uint32_t seed, int *ox, int *oz) {
  int bestx = 0, bestz = 0, have = 0, bs = 1000000000;
  for (int r = 0; r < 700; r += 6) {
    for (int i = -r; i <= r; i += 6) {
      int pts[4][2] = {{i, -r}, {i, r}, {-r, i}, {r, i}};
      for (int q = 0; q < 4; q++) {
        int x = pts[q][0], z = pts[q][1]; Col c; column_full(seed, x, z, &c);
        if (c.ih < SEA + 2 || c.ih > 40 || c.bio == B_OCEAN || c.bio == B_BEACH || c.bio == B_MOUNTAIN) continue;
        int ok = 1; static const int d4[4][2] = {{6, 0}, {-6, 0}, {0, 6}, {0, -6}};
        for (int k = 0; k < 4; k++) { Col e; column_full(seed, x + d4[k][0], z + d4[k][1], &e); if (e.ih < SEA + 1 || abs(e.ih - c.ih) > 4) ok = 0; }
        if (!ok) continue;
        int score = r + ((c.bio == B_PLAINS || c.bio == B_FOREST) ? 0 : 30);
        if (score < bs) { bs = score; bestx = x; bestz = z; have = 1; }
      }
    }
    if (have && r > bs + 30) break;
  }
  *ox = bestx; *oz = bestz;
}

/* FNV-1a over a byte buffer (integrity / parity checksums shared with JS) */
uint32_t fnv1a(const uint8_t *p, size_t n) { uint32_t h = 0x811C9DC5u; for (size_t i = 0; i < n; i++) { h ^= p[i]; h *= 16777619u; } return h; }
'''

CPP_SOURCE = r'''// ============================================================
//  MineKaggle v4 - relief.cpp   (C++17, std only)
//  Stage 3: turns the column map of the spawn region into a hill-shaded relief
//  map (bilinear height field, Lambert + slope shading, bathymetry, contour lines,
//  chunk grid).  Called from Python through ctypes; returns raw RGB.
//  Build:  g++ -O2 -std=c++17 -shared -fPIC relief.cpp
// ============================================================
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <vector>

namespace {

template <typename T>
struct Grid {
    int w, h;
    std::vector<T> d;
    Grid(int w_, int h_) : w(w_), h(h_), d(static_cast<size_t>(w_) * h_) {}
    T& at(int x, int z) { return d[static_cast<size_t>(x) * h + z]; }
    const T& at(int x, int z) const { return d[static_cast<size_t>(x) * h + z]; }
    int cx(int x) const { return std::min(std::max(x, 0), w - 1); }
    int cz(int z) const { return std::min(std::max(z, 0), h - 1); }
};

struct Rgb { float r, g, b; };
const Rgb BIOME[8] = {{36, 78, 160}, {222, 208, 140}, {120, 180, 70}, {46, 124, 50},
                      {232, 200, 110}, {232, 240, 245}, {130, 130, 135}, {40, 100, 80}};

float sampleH(const Grid<float>& g, float x, float z) {
    x = std::min(std::max(x, 0.f), g.w - 1.001f);
    z = std::min(std::max(z, 0.f), g.h - 1.001f);
    int xi = static_cast<int>(x), zi = static_cast<int>(z);
    float fx = x - xi, fz = z - zi;
    float a = g.at(xi, zi), b = g.at(xi + 1, zi), c = g.at(xi, zi + 1), d = g.at(xi + 1, zi + 1);
    return (a + (b - a) * fx) * (1 - fz) + (c + (d - c) * fx) * fz;
}

}  // namespace

extern "C" {

int relief_abi() { return 2; }

/* cols: w*h columns, 3 bytes each (height, biome, top block), index x*h+z.
   rgb : (w*scale) * (h*scale) * 3 bytes, row = z, column = x. */
int render_relief(int w, int h, int scale, const uint8_t* cols, uint8_t* rgb) {
    if (w < 2 || h < 2 || scale < 1) return -1;
    Grid<float> H(w, h);
    Grid<uint8_t> B(w, h);
    for (int x = 0; x < w; x++)
        for (int z = 0; z < h; z++) {
            const uint8_t* c = cols + (static_cast<size_t>(x) * h + z) * 3;
            H.at(x, z) = c[0];
            B.at(x, z) = std::min<int>(c[1], 7);
        }
    const int W = w * scale, Hh = h * scale;
    const float lx = -0.55f, lz = -0.65f, ly = 0.52f;  // light from the north-west, above
    const float ll = std::sqrt(lx * lx + lz * lz + ly * ly);
    for (int oz = 0; oz < Hh; oz++) {
        for (int ox = 0; ox < W; ox++) {
            float fx = (ox + 0.5f) / scale - 0.5f, fz = (oz + 0.5f) / scale - 0.5f;
            float hc = sampleH(H, fx, fz);
            float dx = sampleH(H, fx + 0.5f, fz) - sampleH(H, fx - 0.5f, fz);
            float dz = sampleH(H, fx, fz + 0.5f) - sampleH(H, fx, fz - 0.5f);
            float nx = -dx * 1.6f, nz = -dz * 1.6f, ny = 1.0f, nl = std::sqrt(nx * nx + nz * nz + ny * ny);
            float lam = std::max(0.f, (nx * lx + nz * lz + ny * ly) / (nl * ll));
            int bx = H.cx(static_cast<int>(std::lround(fx))), bz = H.cz(static_cast<int>(std::lround(fz)));
            Rgb c = BIOME[B.at(bx, bz)];
            float k = 0.45f + 0.9f * lam;
            if (B.at(bx, bz) == 0) {  // bathymetry: deeper water is darker
                float depth = std::max(0.f, 22.f - hc);
                k = (1.05f - std::min(0.55f, depth * 0.045f)) * (0.9f + 0.15f * lam);
            } else {
                k *= 0.8f + 0.5f * std::min(1.f, std::max(0.f, (hc - 18.f) / 40.f));
                if (std::fmod(hc, 4.0f) < 0.18f * (nl > 1.2f ? 1.f : 0.5f)) k *= 0.82f;  // contour lines
            }
            if (scale >= 4 && (((ox / scale) & 15) == 0 || ((oz / scale) & 15) == 0) && ((ox % scale) == 0 || (oz % scale) == 0)) k *= 0.9f;  // chunk grid
            uint8_t* o = rgb + (static_cast<size_t>(oz) * W + ox) * 3;
            o[0] = static_cast<uint8_t>(std::min(255.f, c.r * k));
            o[1] = static_cast<uint8_t>(std::min(255.f, c.g * k));
            o[2] = static_cast<uint8_t>(std::min(255.f, c.b * k));
        }
    }
    return 0;
}

}  // extern "C"
'''

RUST_SOURCE = r'''// ============================================================
//  MineKaggle v4 - decor.rs   (Rust, std only)
//  Stage 2 of the world pipeline: trees, cacti, ground cover, cabins,
//  ruined towers and cave worms.  Chunk-addressable: every feature is derived
//  from hashes of its cell, so the output is bit-identical to gen.js.
//
//  usage: decor <seed> <cx0> <cz0> <ncx> <ncz> <colx0> <colz0> <colw> <colh> <region.bin> <cols.bin> <out.bin>
//    region.bin : terrain of ncx*ncz chunks, chunk (i,j) at (i*ncz+j)*16384   (C stage output)
//    cols.bin   : padded column map, 3 bytes (height, biome, top block) per column, index (x-colx0)*colh+(z-colz0)
// ============================================================
use std::collections::HashMap;
use std::env;
use std::fs;
use std::sync::Mutex;

const NY: i32 = 64;
const SEA: i32 = 22;
const CS: i32 = 16;
const AIR: u8 = 0; const STONE: u8 = 1; const GRASS: u8 = 2; const DIRT: u8 = 3; const COBBLE: u8 = 4; const PLANKS: u8 = 5;
const WATER: u8 = 7; const SAND: u8 = 9; const GRAVEL: u8 = 10; const LOG: u8 = 11; const LEAVES: u8 = 12;
const COAL_ORE: u8 = 13; const IRON_ORE: u8 = 14; const GOLD_ORE: u8 = 15; const DIAMOND_ORE: u8 = 16;
const SNOW: u8 = 17; const CACTUS: u8 = 19; const GLASS: u8 = 20; const BRICKS: u8 = 21; const CRAFTING: u8 = 22;
const FURNACE: u8 = 23; const TORCH: u8 = 24; const LAVA: u8 = 25; const TNT: u8 = 27; const BED: u8 = 28;
const TALLGRASS: u8 = 29; const FLOWER_R: u8 = 30; const FLOWER_Y: u8 = 31; const DEADBUSH: u8 = 32;
const SANDSTONE: u8 = 33; const MOSSY: u8 = 34; const GOLD_BLOCK: u8 = 35; const PINE_LEAVES: u8 = 38;
const B_OCEAN: i32 = 0; const B_BEACH: i32 = 1; const B_PLAINS: i32 = 2; const B_FOREST: i32 = 3;
const B_DESERT: i32 = 4; const B_TUNDRA: i32 = 5; const B_MOUNTAIN: i32 = 6; const B_TAIGA: i32 = 7;
const WORM_CELL: i32 = 64;
const WORMS_PER_CELL: i32 = 6;
const STRUCT_CELL: i32 = 48;
const TAU: f64 = 6.283185307179586;
const HALF_PI: f64 = 1.5707963267948966;

fn hash3(x: i32, y: i32, z: i32, s: u32) -> u32 {
    let mut h = s ^ (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ (z as u32).wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    h = h.wrapping_mul(2654435761);
    h ^= h >> 15;
    h
}
fn rnd(h: u32) -> f64 { (h & 0xFFFFFF) as f64 / 16777216.0 }

fn fsin(x: f64) -> f64 {
    let x = x - TAU * (x / TAU + 0.5).floor();
    let x2 = x * x;
    x * (1.0 + x2 * (-1.0 / 6.0 + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362880.0 + x2 * (-1.0 / 39916800.0 + x2 * (1.0 / 6227020800.0 + x2 * (-1.0 / 1307674368000.0))))))))
}
fn fcos(x: f64) -> f64 { fsin(x + HALF_PI) }

struct Rng { a: u32 }
impl Rng {
    fn new(s: u32) -> Rng { Rng { a: s } }
    fn f(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6D2B79F5);
        let mut t = (self.a ^ (self.a >> 15)).wrapping_mul(1 | self.a);
        t = (t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t))) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
    fn range(&mut self, a: i32, b: i32) -> i32 { a + (self.f() * ((b - a + 1) as f64)).floor() as i32 }
}

#[derive(Default, Clone, Copy)]
struct Stats { worms: u64, carved: u64, oaks: u64, pines: u64, cacti: u64, plants: u64, cabins: u64, towers: u64 }

struct Cols { x0: i32, z0: i32, w: i32, h: i32, d: Vec<u8> }
impl Cols {
    /// packed like gen.js: height | biome<<8 | top<<16  (0 outside the padded grid)
    fn at(&self, x: i32, z: i32) -> u32 {
        let (i, j) = (x - self.x0, z - self.z0);
        if i < 0 || j < 0 || i >= self.w || j >= self.h { return 0; }
        let o = ((i * self.h + j) * 3) as usize;
        self.d[o] as u32 | ((self.d[o + 1] as u32) << 8) | ((self.d[o + 2] as u32) << 16)
    }
}
fn ground_of(v: u32) -> i32 { let ih = (v & 255) as i32; if ih < SEA { SEA } else { ih } }

#[derive(Clone)]
struct Site { kind: i32, x0: i32, z0: i32, gy: i32, r: [i32; 4] }

fn site_ok(c: &Cols, x0: i32, z0: i32, sx: i32, sz: i32, max_delta: i32, resv: Option<[i32; 4]>) -> i32 {
    let (mut lo, mut hi) = (999, -999);
    for x in (x0 - 1)..=(x0 + sx) {
        for z in (z0 - 1)..=(z0 + sz) {
            if let Some(r) = resv { if x >= r[0] && x <= r[2] && z >= r[1] && z <= r[3] { return -1; } }
            let v = c.at(x, z);
            let bio = ((v >> 8) & 255) as i32;
            let g = ground_of(v);
            if g <= SEA { return -1; }
            if bio == B_OCEAN || bio == B_BEACH { return -1; }
            if g < lo { lo = g; }
            if g > hi { hi = g; }
        }
    }
    if hi - lo > max_delta { -1 } else { hi }
}

fn cell_structs(seed: u32, c: &Cols, qx: i32, qz: i32) -> Vec<Site> {
    let mut out: Vec<Site> = Vec::new();
    let mut rng = Rng::new(hash3(qx, 3, qz, seed ^ 0xCAB1));
    if rng.f() < 0.5 {
        for _ in 0..6 {
            let x0 = qx * STRUCT_CELL + 6 + (rng.f() * 28.0).floor() as i32;
            let z0 = qz * STRUCT_CELL + 6 + (rng.f() * 28.0).floor() as i32;
            let gy = site_ok(c, x0, z0, 7, 6, 1, None);
            if gy >= 0 { out.push(Site { kind: 0, x0, z0, gy, r: [x0 - 2, z0 - 2, x0 + 8, z0 + 7] }); break; }
        }
    }
    if rng.f() < 0.35 {
        for _ in 0..6 {
            let x0 = qx * STRUCT_CELL + 6 + (rng.f() * 30.0).floor() as i32;
            let z0 = qz * STRUCT_CELL + 6 + (rng.f() * 30.0).floor() as i32;
            let resv = if out.is_empty() { None } else { Some(out[0].r) };
            let gy = site_ok(c, x0, z0, 5, 5, 2, resv);
            if gy >= 0 { out.push(Site { kind: 1, x0, z0, gy, r: [x0 - 2, z0 - 2, x0 + 6, z0 + 6] }); break; }
        }
    }
    out
}

fn floor_div(a: i32, b: i32) -> i32 { (a as f64 / b as f64).floor() as i32 }

struct Chunk<'a> { x0: i32, z0: i32, b: &'a mut [u8] }
impl<'a> Chunk<'a> {
    fn inside(&self, x: i32, z: i32) -> bool { x >= self.x0 && x < self.x0 + CS && z >= self.z0 && z < self.z0 + CS }
    fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if !self.inside(x, z) || y < 0 || y >= NY { return 255; }
        self.b[(((x - self.x0) * CS + (z - self.z0)) * NY + y) as usize]
    }
    fn set(&mut self, x: i32, y: i32, z: i32, v: u8) {
        if !self.inside(x, z) || y < 0 || y >= NY { return; }
        self.b[(((x - self.x0) * CS + (z - self.z0)) * NY + y) as usize] = v;
    }
}

fn carvable(b: u8) -> bool { matches!(b, STONE | GRASS | DIRT | SAND | GRAVEL | COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE | SNOW | SANDSTONE) }

fn decor_chunk(seed: u32, cols: &Cols, cx: i32, cz: i32, blocks: &mut [u8], st: &mut Stats, scache: &mut HashMap<(i32, i32), Vec<Site>>) {
    let (x0c, z0c) = (cx * CS, cz * CS);
    let (x1c, z1c) = (x0c + CS, z0c + CS);
    let mut ch = Chunk { x0: x0c, z0: z0c, b: blocks };
    let hr = |x: i32, y: i32, z: i32, salt: u32| rnd(hash3(x, y, z, seed ^ salt));

    // ---- structures touching this chunk
    let mut structs: Vec<Site> = Vec::new();
    for qx in floor_div(x0c - 14, STRUCT_CELL)..=floor_div(x1c + 14, STRUCT_CELL) {
        for qz in floor_div(z0c - 14, STRUCT_CELL)..=floor_div(z1c + 14, STRUCT_CELL) {
            let v = scache.entry((qx, qz)).or_insert_with(|| cell_structs(seed, cols, qx, qz));
            for s in v.iter() { structs.push(s.clone()); }
        }
    }
    let reserved = |x: i32, z: i32| structs.iter().any(|s| x >= s.r[0] && x <= s.r[2] && z >= s.r[1] && z <= s.r[3]);

    // ---- 1. trees + cacti
    const M: i32 = 5;
    let gw = CS + 2 * M;
    let mut cand = vec![0i8; (gw * gw) as usize];
    let mut cand_r = vec![0f64; (gw * gw) as usize];
    for i in 0..gw {
        for j in 0..gw {
            let (x, z) = (x0c - M + i, z0c - M + j);
            let v = cols.at(x, z);
            let bio = ((v >> 8) & 255) as i32;
            let top = ((v >> 16) & 255) as u8;
            let g = ground_of(v);
            if g <= SEA || g >= NY - 14 || reserved(x, z) { continue; }
            let r = hr(x, 7, z, 0x7EE5);
            let mut kind = 0i8;
            match bio {
                B_PLAINS => { if top == GRASS && r < 0.004 { kind = 1; } }
                B_FOREST => { if top == GRASS && r < 0.05 { kind = 1; } }
                B_TAIGA => { if (top == GRASS || top == SNOW) && r < 0.045 { kind = 2; } }
                B_TUNDRA => { if top == SNOW && r < 0.004 { kind = 2; } }
                B_DESERT => { if top == SAND && r < 0.006 { kind = 3; } }
                B_MOUNTAIN => {
                    if top == GRASS && r < 0.006 { kind = 1; }
                    else if (top == SNOW || top == STONE) && g < 50 && r < 0.003 { kind = 2; }
                }
                _ => {}
            }
            cand[(i * gw + j) as usize] = kind;
            cand_r[(i * gw + j) as usize] = r;
        }
    }
    let better = |i2: i32, j2: i32, r: f64, i: i32, j: i32| -> bool {
        let r2 = cand_r[(i2 * gw + j2) as usize];
        r2 < r || (r2 == r && (i2 * gw + j2) < (i * gw + j))
    };
    fn put_leaf(ch: &mut Chunk, x: i32, y: i32, z: i32, leaf: u8) {
        let b = ch.get(x, y, z);
        if b == AIR || b == TALLGRASS || b == FLOWER_R || b == FLOWER_Y { ch.set(x, y, z, leaf); }
    }
    for i in 2..(gw - 2) {
        for j in 2..(gw - 2) {
            let kind = cand[(i * gw + j) as usize];
            if kind == 0 { continue; }
            let (x, z) = (x0c - M + i, z0c - M + j);
            let g = ground_of(cols.at(x, z));
            let r = cand_r[(i * gw + j) as usize];
            if kind <= 2 {
                let mut ok = true;
                'o: for a in -2..=2 {
                    for b in -2..=2 {
                        if a == 0 && b == 0 { continue; }
                        let k2 = cand[((i + a) * gw + j + b) as usize];
                        if k2 != 0 && k2 <= 2 && better(i + a, j + b, r, i, j) { ok = false; break 'o; }
                    }
                }
                if !ok { continue; }
                if x < x0c - 3 || x >= x1c + 3 || z < z0c - 3 || z >= z1c + 3 { continue; }
                if kind == 1 {
                    let h = 4 + (hr(x, 8, z, 0x0A4B) * 3.0).floor() as i32;
                    let top = g + h;
                    for dy in -2..=1 {
                        let rr: i32 = if dy <= -1 { 2 } else { 1 };
                        for dx in -rr..=rr {
                            for dz in -rr..=rr {
                                if rr == 2 && dx.abs() == 2 && dz.abs() == 2 && hr(x + dx, top + dy, z + dz, 0x1EAF) < 0.55 { continue; }
                                if rr == 1 && dy == 1 && dx.abs() == 1 && dz.abs() == 1 { continue; }
                                put_leaf(&mut ch, x + dx, top + dy, z + dz, LEAVES);
                            }
                        }
                    }
                    for y in (g + 1)..=top { ch.set(x, y, z, LOG); }
                    if ch.get(x, g, z) == GRASS { ch.set(x, g, z, DIRT); }
                    if ch.inside(x, z) { st.oaks += 1; }
                } else {
                    let h = 6 + (hr(x, 9, z, 0x91E5) * 4.0).floor() as i32;
                    let top = g + h;
                    for y in (g + 2)..=(top + 1) {
                        let k = top + 1 - y;
                        let rr = std::cmp::min((k + 1) / 2, 3);
                        for dx in -rr..=rr {
                            for dz in -rr..=rr {
                                if rr == 0 { if dx == 0 && dz == 0 { put_leaf(&mut ch, x, y, z, PINE_LEAVES); } }
                                else if dx * dx + dz * dz <= rr * rr + 1 { put_leaf(&mut ch, x + dx, y, z + dz, PINE_LEAVES); }
                            }
                        }
                    }
                    for y in (g + 1)..=top { ch.set(x, y, z, LOG); }
                    if ch.inside(x, z) { st.pines += 1; }
                }
            } else if kind == 3 {
                if !ch.inside(x, z) { continue; }
                let mut ok = true;
                for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if ground_of(cols.at(x + a, z + b)) > g { ok = false; }
                    let k2 = cand[((i + a) * gw + j + b) as usize];
                    if k2 == 3 && better(i + a, j + b, r, i, j) { ok = false; }
                }
                if !ok { continue; }
                let h = 1 + (hr(x, 10, z, 0xCAC7) * 3.0).floor() as i32;
                for y in 1..=h { ch.set(x, g + y, z, CACTUS); }
                st.cacti += 1;
            }
        }
    }

    // ---- 2. structures
    fn clear_box(ch: &mut Chunk, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        for x in x0..=x1 { for z in z0..=z1 { for y in y0..=y1 {
            let b = ch.get(x, y, z);
            if b != AIR && b != 255 { ch.set(x, y, z, AIR); }
        } } }
    }
    fn foundation(ch: &mut Chunk, cols: &Cols, x: i32, z: i32, gy: i32, mat: u8) {
        if !ch.inside(x, z) { return; }
        let mut y = ground_of(cols.at(x, z));
        if y < 1 { y = 1; }
        while y <= gy { ch.set(x, y, z, mat); y += 1; }
    }
    for s in structs.iter() {
        let (x0, z0, gy) = (s.x0, s.z0, s.gy);
        if s.kind == 0 {
            let (sx, sz) = (7, 6);
            if x0 + sx + 1 < x0c || x0 - 2 >= x1c || z0 + sz + 1 < z0c || z0 - 2 >= z1c { continue; }
            let desert = ((cols.at(x0 + 3, z0 + 3) >> 8) & 255) as i32 == B_DESERT;
            let wall = if desert { SANDSTONE } else { PLANKS };
            clear_box(&mut ch, x0 - 1, gy + 1, z0 - 1, x0 + sx, gy + 8, z0 + sz);
            for x in x0..(x0 + sx) {
                for z in z0..(z0 + sz) {
                    foundation(&mut ch, cols, x, z, gy, COBBLE);
                    ch.set(x, gy, z, PLANKS);
                    let edge = x == x0 || x == x0 + sx - 1 || z == z0 || z == z0 + sz - 1;
                    let corner = (x == x0 || x == x0 + sx - 1) && (z == z0 || z == z0 + sz - 1);
                    if edge { for y in 1..=3 { ch.set(x, gy + y, z, if corner { LOG } else { wall }); } }
                    ch.set(x, gy + 4, z, if edge { COBBLE } else { PLANKS });
                }
            }
            for dx in [2, 4] { ch.set(x0 + dx, gy + 2, z0, GLASS); ch.set(x0 + dx, gy + 2, z0 + sz - 1, GLASS); }
            for dz in [2, 3] { ch.set(x0, gy + 2, z0 + dz, GLASS); ch.set(x0 + sx - 1, gy + 2, z0 + dz, GLASS); }
            let dxc = x0 + (sx >> 1);
            ch.set(dxc, gy + 1, z0 + sz - 1, AIR); ch.set(dxc, gy + 2, z0 + sz - 1, AIR); ch.set(dxc, gy + 1, z0 + sz, AIR);
            ch.set(x0 + 1, gy + 1, z0 + 1, CRAFTING); ch.set(x0 + 2, gy + 1, z0 + 1, FURNACE); ch.set(x0 + sx - 2, gy + 1, z0 + 1, BED);
            ch.set(x0 + 4, gy + 1, z0 + 1, TORCH); ch.set(x0 + 1, gy + 1, z0 + sz - 2, TORCH); ch.set(x0 + sx - 2, gy + 1, z0 + sz - 2, TORCH);
            if ch.inside(x0, z0) { st.cabins += 1; }
        } else {
            let sz = 5;
            let hgt = 9 + (hr(x0, 11, z0, 0x70E7) * 6.0).floor() as i32;
            if x0 + sz + 1 < x0c || x0 - 2 >= x1c || z0 + sz + 1 < z0c || z0 - 2 >= z1c { continue; }
            clear_box(&mut ch, x0 - 1, gy + 1, z0 - 1, x0 + sz, gy + hgt + 2, z0 + sz);
            for x in x0..(x0 + sz) {
                for z in z0..(z0 + sz) {
                    foundation(&mut ch, cols, x, z, gy, COBBLE);
                    ch.set(x, gy, z, BRICKS);
                    let edge = x == x0 || x == x0 + sz - 1 || z == z0 || z == z0 + sz - 1;
                    if edge {
                        let col_h = hgt - if hr(x, 12, z, 0xC01) < 0.5 { (hr(x, 13, z, 0xC02) * 5.0).floor() as i32 } else { 0 };
                        for y in 1..=col_h {
                            let r = hr(x, gy + y, z, 0xB41C);
                            let b = if r < 0.55 { BRICKS } else if r < 0.85 { MOSSY } else { COBBLE };
                            if y > 2 && hr(x, gy + y, z, 0x5A1) < 0.05 { continue; }
                            ch.set(x, gy + y, z, b);
                        }
                    }
                }
            }
            ch.set(x0 + 2, gy + 1, z0 + sz - 1, AIR); ch.set(x0 + 2, gy + 2, z0 + sz - 1, AIR);
            for y in [4, 8] { ch.set(x0 + 2, gy + y, z0, AIR); ch.set(x0, gy + y, z0 + 2, AIR); }
            for x in (x0 + 1)..(x0 + sz - 1) { for z in (z0 + 1)..(z0 + sz - 1) { if !(x == x0 + 1 && z == z0 + 1) { ch.set(x, gy + 5, z, PLANKS); } } }
            ch.set(x0 + 3, gy + 1, z0 + 1, TORCH); ch.set(x0 + 3, gy + 6, z0 + 3, TORCH);
            ch.set(x0 + 2, gy + 1, z0 + 2, GOLD_BLOCK); ch.set(x0 + 2, gy, z0 + 2, TNT);
            if ch.inside(x0, z0) { st.towers += 1; }
        }
    }

    // ---- 3. ground cover
    for lx in 0..CS {
        for lz in 0..CS {
            let (x, z) = (x0c + lx, z0c + lz);
            let v = cols.at(x, z);
            let bio = ((v >> 8) & 255) as i32;
            let top = ((v >> 16) & 255) as u8;
            let g = ground_of(v);
            if g <= SEA || g >= NY - 14 || reserved(x, z) { continue; }
            if ch.get(x, g, z) != top || ch.get(x, g + 1, z) != AIR { continue; }
            let r = hr(x, 7, z, 0x7EE5);
            let fl = if hr(x, 1, z, 0xF10E) < 0.5 { FLOWER_R } else { FLOWER_Y };
            let mut p = 0u8;
            match bio {
                B_PLAINS => { if top == GRASS { p = if r < 0.16 { TALLGRASS } else if r < 0.19 { fl } else { 0 }; } }
                B_FOREST => { if top == GRASS { p = if r < 0.14 { TALLGRASS } else if r < 0.15 { fl } else { 0 }; } }
                B_TAIGA => { if top == GRASS && r < 0.08 { p = TALLGRASS; } }
                B_DESERT => { if top == SAND && r >= 0.006 && r < 0.02 { p = DEADBUSH; } }
                B_MOUNTAIN => { if top == GRASS && r < 0.05 { p = TALLGRASS; } }
                _ => {}
            }
            if p != 0 { ch.set(x, g + 1, z, p); st.plants += 1; }
        }
    }

    // ---- 4. cave worms
    const REACH: i32 = 140;
    let wet = |x: i32, y: i32, z: i32| -> bool { let v = cols.at(x, z); y > (v & 255) as i32 && y <= SEA };
    for qx in floor_div(x0c - REACH, WORM_CELL)..=floor_div(x1c + REACH, WORM_CELL) {
        for qz in floor_div(z0c - REACH, WORM_CELL)..=floor_div(z1c + REACH, WORM_CELL) {
            for wi in 0..WORMS_PER_CELL {
                let mut rng = Rng::new(hash3(qx, wi, qz, seed ^ 0x57A1));
                let sx0 = (qx * WORM_CELL) as f64 + rng.f() * WORM_CELL as f64;
                let sz0 = (qz * WORM_CELL) as f64 + rng.f() * WORM_CELL as f64;
                let want_surface = rng.f() < 0.4;
                let ry_deep = rng.range(9, 36);
                let mut yaw = rng.f() * TAU;
                let r0 = 1.3 + rng.f() * 1.5;
                let steps = rng.range(70, 130);
                let bound = steps as f64 + r0 * 1.25 + 4.0;
                if sx0 + bound < x0c as f64 || sx0 - bound > x1c as f64 || sz0 + bound < z0c as f64 || sz0 - bound > z1c as f64 { continue; }
                let ih0 = (cols.at(sx0.floor() as i32, sz0.floor() as i32) & 255) as i32;
                let from_surface = want_surface && ih0 > SEA + 2;
                let mut y = if from_surface { (ih0 - 1) as f64 } else { ry_deep as f64 };
                let (mut x, mut z) = (sx0, sz0);
                let mut pitch: f64 = if from_surface { -0.4 } else { 0.0 };
                st.worms += 1;
                for s in 0..steps {
                    let cp = fcos(pitch);
                    x += cp * fcos(yaw); y += fsin(pitch); z += cp * fsin(yaw);
                    yaw += (rng.f() - 0.5) * 0.55;
                    pitch = pitch * 0.9 + (rng.f() - 0.5) * 0.3;
                    if y < 8.0 { pitch += 0.12; }
                    if y > (NY - 14) as f64 { pitch -= 0.12; }
                    if pitch > 0.7 { pitch = 0.7; }
                    if pitch < -0.7 { pitch = -0.7; }
                    let r = r0 * (0.8 + 0.45 * fsin(s as f64 * 0.09));
                    if x + r + 1.0 < x0c as f64 || x - r - 1.0 >= x1c as f64 || z + r + 1.0 < z0c as f64 || z - r - 1.0 >= z1c as f64 { continue; }
                    let ir = r.ceil() as i32;
                    let (bx, by, bz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
                    for dx in -ir..=ir { for dy in -ir..=ir { for dz in -ir..=ir {
                        let d = (dx * dx) as f64 + (dy * dy) as f64 * 1.5 + (dz * dz) as f64;
                        if d > r * r { continue; }
                        let (px, py, pz) = (bx + dx, by + dy, bz + dz);
                        if !ch.inside(px, pz) { continue; }
                        if py < 3 || py >= NY - 2 { continue; }
                        let idx = (((px - x0c) * CS + (pz - z0c)) * NY + py) as usize;
                        if !carvable(ch.b[idx]) { continue; }
                        if wet(px, py + 1, pz) || wet(px + 1, py, pz) || wet(px - 1, py, pz) || wet(px, py, pz + 1) || wet(px, py, pz - 1) { continue; }
                        ch.b[idx] = if py <= 4 { LAVA } else { AIR };
                        st.carved += 1;
                    } } }
                }
            }
        }
    }

    // ---- 5. support clean-up
    for lx in 0..CS {
        for lz in 0..CS {
            let base = ((lx * CS + lz) * NY) as usize;
            for y in 1..NY as usize {
                let b = ch.b[base + y];
                if b == TALLGRASS || b == FLOWER_R || b == FLOWER_Y || b == DEADBUSH || b == CACTUS {
                    let u = ch.b[base + y - 1];
                    if u == AIR || u == LAVA || u == WATER { ch.b[base + y] = AIR; }
                }
            }
        }
    }
}

fn main() {
    let a: Vec<String> = env::args().collect();
    if a.len() < 13 {
        eprintln!("usage: decor seed cx0 cz0 ncx ncz colx0 colz0 colw colh region cols out [threads]");
        std::process::exit(2);
    }
    let p = |i: usize| -> i32 { a[i].parse().expect("int arg") };
    let seed: u32 = a[1].parse::<u64>().expect("seed") as u32;
    let (cx0, cz0, ncx, ncz) = (p(2), p(3), p(4), p(5));
    let (colx0, colz0, colw, colh) = (p(6), p(7), p(8), p(9));
    let mut region = fs::read(&a[10]).expect("read region");
    let cd = fs::read(&a[11]).expect("read cols");
    if region.len() != (ncx * ncz * CS * CS * NY) as usize || cd.len() != (colw * colh * 3) as usize {
        eprintln!("size mismatch");
        std::process::exit(3);
    }
    let cols = Cols { x0: colx0, z0: colz0, w: colw, h: colh, d: cd };
    // v11: chunks are independent (each reads only the shared read-only column map and writes only its own slice) -> work-stealing queue on every core.
    // Per-thread caches are pure memos of cell_structs(), so the result is byte-identical to the 1-thread run for any thread count.
    let want: usize = if a.len() > 13 { a[13].parse::<usize>().unwrap_or(1).max(1) } else { 1 };
    let csz = (CS * CS * NY) as usize;
    let jobs: Vec<(usize, &mut [u8])> = region.chunks_mut(csz).enumerate().collect();
    let nthreads = want.min(jobs.len().max(1));
    let queue = Mutex::new(jobs);
    let total = Mutex::new(Stats::default());
    std::thread::scope(|s| {
        for _ in 0..nthreads {
            s.spawn(|| {
                let mut st = Stats::default();
                let mut cache: HashMap<(i32, i32), Vec<Site>> = HashMap::new();
                loop {
                    let job = { let mut q = queue.lock().unwrap(); q.pop() };
                    match job {
                        Some((k, slice)) => {
                            let i = (k as i32) / ncz;
                            let j = (k as i32) % ncz;
                            decor_chunk(seed, &cols, cx0 + i, cz0 + j, slice, &mut st, &mut cache);
                        }
                        None => break,
                    }
                }
                let mut t = total.lock().unwrap();
                t.worms += st.worms; t.carved += st.carved; t.oaks += st.oaks; t.pines += st.pines;
                t.cacti += st.cacti; t.plants += st.plants; t.cabins += st.cabins; t.towers += st.towers;
            });
        }
    });
    drop(queue);
    let st = *total.lock().unwrap();
    fs::write(&a[12], &region).expect("write out");
    println!("{{\"worms\":{},\"carved\":{},\"oaks\":{},\"pines\":{},\"cacti\":{},\"plants\":{},\"cabins\":{},\"towers\":{}}}",
        st.worms, st.carved, st.oaks, st.pines, st.cacti, st.plants, st.cabins, st.towers);
}
'''

GAME_TEMPLATE = r'''<!DOCTYPE html>
<html lang="zh">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>MineKaggle v7</title>
<style>
*{box-sizing:border-box;margin:0;padding:0}
html,body{width:100%;height:100%;overflow:hidden;background:#000;font-family:"Microsoft YaHei","PingFang SC",system-ui,-apple-system,"Segoe UI",sans-serif;color:#fff;user-select:none;-webkit-user-select:none}
#app{position:relative;width:100%;height:100%;overflow:hidden;background:#0b1220}
#gl{position:absolute;inset:0;width:100%;height:100%;display:block;outline:none;cursor:crosshair}
#hud{position:absolute;inset:0;pointer-events:none;display:none}
#vig{position:absolute;inset:0;transition:background .1s}
#cross{position:absolute;left:50%;top:50%;width:22px;height:22px;transform:translate(-50%,-50%);mix-blend-mode:difference}
#cross:before,#cross:after{content:"";position:absolute;background:#fff}
#cross:before{left:10px;top:3px;width:2px;height:16px}#cross:after{left:3px;top:10px;width:16px;height:2px}
#tip{position:absolute;left:50%;top:calc(50% + 24px);transform:translateX(-50%);font-size:13px;text-shadow:0 1px 3px #000,0 0 6px #000;opacity:.9;white-space:nowrap}
#msg{position:absolute;top:12%;left:50%;transform:translateX(-50%);background:rgba(0,0,0,.55);padding:8px 16px;border-radius:8px;font-size:15px;opacity:0;transition:opacity .4s;max-width:80%;text-align:center;border:1px solid rgba(255,255,255,.15)}
#msg.show{opacity:1}
#clock{position:absolute;left:10px;top:8px;font-size:13px;text-shadow:0 1px 3px #000;background:rgba(0,0,0,.35);padding:3px 8px;border-radius:6px}
#dbg{display:none;position:absolute;left:10px;top:36px;font:12px/1.45 Consolas,monospace;background:rgba(0,0,0,.5);padding:6px 9px;border-radius:6px;color:#e8ffe8}
#mini{position:absolute;right:10px;top:10px;width:128px;height:128px;border:2px solid rgba(0,0,0,.7);border-radius:6px;image-rendering:pixelated;box-shadow:0 2px 10px #0008}
#mini.big{width:min(70vh,520px);height:min(70vh,520px);right:50%;top:50%;transform:translate(50%,-50%);border-width:3px}
#hand{position:absolute;right:calc(50% - 360px);bottom:-14px;width:260px;height:260px;image-rendering:pixelated;transform-origin:80% 100%;filter:drop-shadow(0 6px 6px rgba(0,0,0,.5));rotate:-8deg}
#hand.swing{animation:swing .34s cubic-bezier(.3,.7,.3,1)}#hand{will-change:transform,translate,rotate}
body.v10hand #hand{display:none}
@keyframes swing{0%{translate:0 0;rotate:0deg}16%{translate:12px 9px;rotate:5deg}44%{translate:-70px -58px;rotate:-42deg}72%{translate:-16px -11px;rotate:-9deg}100%{translate:0 0;rotate:0deg}}
#bars{position:absolute;left:50%;bottom:10px;transform:translateX(-50%);display:flex;flex-direction:column;align-items:stretch;gap:4px;pointer-events:auto}
#vitals{display:flex;justify-content:space-between;gap:20px}
#hearts,#food{display:flex;gap:1px;font-size:17px;text-shadow:0 1px 2px #000}
#food{flex-direction:row-reverse}
#hearts .ht.full{color:#ee2b2b}#hearts .ht.half{color:#ee2b2b;opacity:.55}#hearts .ht.empty{color:#401414}
#hearts .shake{animation:shk .25s infinite}@keyframes shk{50%{transform:translateY(-2px)}}
#food .fd.full{filter:none}#food .fd.half{opacity:.55}#food .fd.empty{filter:grayscale(1) brightness(.35)}
#airbar{display:flex;gap:2px;justify-content:flex-end;color:#7fd4ff;font-size:12px;visibility:hidden;text-shadow:0 0 4px #09f}
#hotbar{display:flex;gap:3px;padding:3px;background:rgba(10,10,14,.55);border:2px solid #000;border-radius:6px}
.hslot{position:relative;width:46px;height:46px;background:rgba(120,120,130,.35);border:2px solid #2a2a30;display:flex;align-items:center;justify-content:center;cursor:pointer}
.hslot.sel{border-color:#fff;background:rgba(255,255,255,.22);transform:translateY(-3px);box-shadow:0 0 12px #fff6}
.hslot img,.slot img{width:34px;height:34px;image-rendering:pixelated;pointer-events:none}
.hslot b,.slot b{position:absolute;right:2px;bottom:0;font-size:13px;text-shadow:1px 1px 0 #000,-1px -1px 0 #000,1px -1px 0 #000,-1px 1px 0 #000}
.hslot i,.slot i{position:absolute;left:3px;bottom:2px;height:3px;border-radius:2px}
.hslot{transition:transform .17s cubic-bezier(.3,1.6,.5,1),box-shadow .24s ease,background .22s ease,border-color .15s ease}.hslot:not(.sel):hover{background:rgba(255,255,255,.16)}
#msg{transition:opacity .45s ease,transform .5s cubic-bezier(.2,.9,.3,1);transform:translateX(-50%) translateY(-7px)}#msg.show{transform:translateX(-50%) translateY(0)}
#hearts .ht,#food .fd{transition:color .25s ease,opacity .25s ease,filter .25s ease}#hotbar,#bars{will-change:transform}
#screen{display:none;position:absolute;inset:0;background:rgba(0,0,0,.55);align-items:center;justify-content:center;gap:16px;z-index:20}
.panel{background:#c6c6c6;border:4px solid #fff;border-right-color:#555;border-bottom-color:#555;padding:12px 14px;border-radius:4px;color:#333;display:flex;flex-direction:column;gap:10px;box-shadow:0 10px 40px #000a;max-height:96%;overflow:auto}
.ptitle{font-weight:700;font-size:15px;display:flex;gap:8px;align-items:center}.ptitle span{margin-right:auto}
.tab{font:12px inherit;padding:4px 10px;border:2px solid #555;background:#9a9a9a;cursor:pointer;color:#222}.tab.on{background:#e8e8e8}
.slot{position:relative;width:42px;height:42px;background:#8b8b8b;border:2px solid #373737;border-right-color:#fff;border-bottom-color:#fff;display:flex;align-items:center;justify-content:center;cursor:pointer}
.slot:hover{background:#b0b0c0}.slot.big{width:56px;height:56px}.slot.big img{width:44px;height:44px}
.igrid{display:grid;grid-template-columns:repeat(9,42px);gap:0}.igrid.hot{margin-top:4px;padding-top:8px;border-top:3px solid #8b8b8b}
.crow{display:flex;align-items:center;justify-content:center;gap:22px}.cgrid{display:grid;gap:0}.cgrid.g2{grid-template-columns:repeat(2,42px)}.cgrid.g3{grid-template-columns:repeat(3,42px)}
.arrow{font-size:30px;color:#555}.frow{display:flex;align-items:center;justify-content:center;gap:20px}.fcol{display:flex;flex-direction:column;align-items:center;gap:2px}
.flame{font-size:22px;filter:grayscale(1) brightness(.5)}.flame.on{filter:none;animation:fl .4s infinite alternate}@keyframes fl{to{transform:scale(1.15)}}
.fprog{width:60px;height:14px;background:#777;border:2px solid #333}.fprog div{height:100%;background:#2a2}
.palette{display:grid;grid-template-columns:repeat(10,42px);gap:0;max-height:300px;overflow:auto}
.trash{background:#9a4a4a;color:#fff;padding:6px;text-align:center;cursor:pointer;font-size:13px;border-radius:3px}
.rcats{display:flex;flex-wrap:wrap;gap:3px}.rcats .tab,.rbar .tab{font-size:11px;padding:2px 7px;cursor:pointer}.rsearch{width:100%;box-sizing:border-box;font:13px system-ui,sans-serif;padding:5px 7px;border:2px solid #555;background:#ececec;color:#222;outline:none}.rsearch:focus{border-color:#2c7a2c}.rcount{margin-left:auto;font-size:11px;color:#333;align-self:center}.rempty{padding:14px 4px;text-align:center;color:#444;font-size:12px}
.rbook{background:#b7b7b7;border:4px solid #fff;border-right-color:#555;border-bottom-color:#555;padding:10px;color:#222;width:250px;max-height:92%;display:flex;flex-direction:column;gap:8px;border-radius:4px}
.rtitle{font-weight:700;font-size:14px}.rtitle small{font-weight:400;color:#555}
.rlist{display:grid;grid-template-columns:repeat(5,42px);gap:2px;overflow:auto;align-content:start}
.rec{position:relative;width:42px;height:42px;background:#8f8f8f;border:2px solid #555;display:flex;align-items:center;justify-content:center;cursor:pointer;opacity:.45}
.rec.ok{opacity:1;border-color:#2c9a2c;background:#a5c9a5;box-shadow:0 0 6px #2c9a2c88}.rec img{width:32px;height:32px;image-rendering:pixelated}.rec b{position:absolute;right:1px;bottom:0;font-size:11px;color:#fff;text-shadow:1px 1px 0 #000}.rbar{display:flex;gap:6px}.rbar .tab{font-size:12px;padding:3px 8px;cursor:pointer}.rinfo{min-height:78px;background:#9d9d9d;border:2px solid #555;padding:6px;font-size:12px;color:#222}.rinfo small{color:#555}.rpo{display:flex;align-items:center;gap:6px;font-weight:700;margin-bottom:5px}.rpo img{width:28px;height:28px;image-rendering:pixelated}.rpo em{font-weight:400;font-style:normal;color:#1b6b1b}.rpat{display:grid;gap:2px;width:max-content}.rpat i{width:28px;height:28px;background:#8f8f8f;border:2px solid #555;display:flex;align-items:center;justify-content:center}.rpat i.e{opacity:.5}.rpat img{width:22px;height:22px;image-rendering:pixelated}.rnote{margin-top:4px;color:#444}
#cursor{position:fixed;left:-100px;top:-100px;width:40px;height:40px;transform:translate(-50%,-50%);pointer-events:none;z-index:100}
#cursor img{width:36px;height:36px;image-rendering:pixelated}#cursor b{position:absolute;right:0;bottom:0;font-size:13px;text-shadow:1px 1px 0 #000}#cursor i{display:none}
#menu{display:none;position:absolute;inset:0;z-index:30;background:radial-gradient(ellipse at center,rgba(5,10,20,.35),rgba(5,10,20,.8));backdrop-filter:blur(2px);overflow:auto}
#menu>*{margin:auto}
#menu.titlemenu{background:linear-gradient(180deg,rgba(5,10,25,.25),rgba(5,10,25,.82));padding-top:2vh}
#menu.titlemenu>*{margin:0 auto auto}
.logo{font:900 56px/1 "Courier New",monospace;letter-spacing:6px;color:#e8e8e8;text-shadow:4px 4px 0 #444,6px 6px 0 #222;text-align:center}.logo span{color:#6ee06e;text-shadow:4px 4px 0 #1e5a1e,6px 6px 0 #123512}
.title{display:flex;flex-direction:column;align-items:center;gap:8px;width:min(1040px,96%)}.sub{color:#b9d4ff;font-size:14px;margin-bottom:6px;text-shadow:0 1px 4px #000}
.tcols{display:flex;gap:20px;width:100%;align-items:flex-start;justify-content:center;flex-wrap:wrap}.tleft{display:flex;flex-direction:column;gap:10px;width:340px}.tright{display:flex;flex-direction:column;gap:10px;width:min(620px,100%)}
button.big{font:700 17px inherit;font-family:inherit;padding:13px 16px;background:linear-gradient(#7a7a7a,#585858);color:#fff;border:3px solid #111;border-top-color:#bbb;border-left-color:#bbb;cursor:pointer;text-shadow:2px 2px 0 #222;pointer-events:auto}
button.big:hover{background:linear-gradient(#6f8fe0,#4a62b5)}button.big.alt{background:linear-gradient(#5a7a5a,#3d5a3d)}
.mini-help{font-size:12px;line-height:1.7;background:rgba(0,0,0,.5);padding:10px 12px;border-radius:8px;color:#d8e6ff;border:1px solid rgba(255,255,255,.12)}
.prev{background:rgba(0,0,0,.5);border-radius:10px;padding:10px;border:1px solid rgba(255,255,255,.12);display:flex;flex-direction:column;align-items:center;gap:6px}.prev img{width:200px;height:200px;image-rendering:pixelated;border:2px solid #000;border-radius:4px}.cap{font-size:12px;color:#aac}
.rep{background:rgba(0,0,0,.55);border-radius:10px;padding:10px 12px;border:1px solid rgba(255,255,255,.12);font-size:12px}.rt{font-weight:700;color:#8fd;margin-bottom:6px}
.rep table{width:100%;border-collapse:collapse}.rep td{padding:2px 6px;border-bottom:1px solid rgba(255,255,255,.07);vertical-align:top}.rep tr.ok td:first-child{color:#6f6}.rep tr.bad td:first-child{color:#fa6}.rep tr.bad{opacity:.8}
.stat{margin-top:6px;color:#bcd;line-height:1.6}
.pause{display:flex;flex-direction:column;gap:9px;width:380px;max-width:94%;padding:20px;background:rgba(20,22,30,.82);border:2px solid #556;border-radius:10px}.pause h2{text-align:center;margin-bottom:4px}.pause.dead{background:rgba(90,10,10,.8);text-align:center}.pause.dead h2{font-size:30px;color:#ff7b7b}
.setd{background:rgba(0,0,0,.35);padding:8px 10px;border-radius:8px;font-size:13px;pointer-events:auto}.setd summary{cursor:pointer;font-weight:700;margin-bottom:6px}
.set{display:flex;flex-direction:column;gap:6px}.set label{display:flex;flex-direction:column;font-size:12px;gap:2px}.set label.chk{flex-direction:row;gap:6px;align-items:center}.set input[type=range]{width:100%}
#loading{position:absolute;inset:0;z-index:50;background:radial-gradient(circle at 50% 40%,#16233b,#05080f);display:flex;flex-direction:column;align-items:center;justify-content:center;gap:22px}
#lbarw{width:min(420px,70%);height:14px;background:#111;border:2px solid #556;border-radius:7px;overflow:hidden}#lbar{height:100%;width:0;background:linear-gradient(90deg,#3fae3f,#9cf06a);transition:width .15s}#lt{font-size:14px;color:#aac;text-align:center;padding:0 20px}

.set select{width:100%;background:#1b2230;color:#fff;border:1px solid #556;border-radius:4px;padding:4px;font-size:12px}
#dbg{white-space:pre}
</style>
</head>
<body>
<div id="app">
  <canvas id="gl" tabindex="0"></canvas>
  <div id="hud">
    <div id="vig"></div>
    <div id="cross"></div>
    <div id="tip"></div>
    <div id="msg"></div>
    <div id="clock"></div>
    <pre id="dbg"></pre>
    <canvas id="mini" width="128" height="128"></canvas>
    <canvas id="hand" width="48" height="48"></canvas>
    <div id="bars">
      <div id="vitals"><div id="hearts"></div><div id="food"></div></div>
      <div id="airbar"></div>
      <div id="hotbar"></div>
    </div>
  </div>
  <div id="screen"></div>
  <div id="cursor"></div>
  <div id="menu"></div>
  <div id="loading">
    <div class="logo">MINE<span>KAGGLE</span><small style="font-size:20px;letter-spacing:2px;color:#8fd"> v7</small></div>
    <div id="lbarw"><div id="lbar"></div></div>
    <div id="lt">启动中…</div>
  </div>
</div>
<script>
window.__MK = /*__MK_DATA__*/null;
</script>
<script>/*__MK_PHOTO__*/</script>
<script id="mk-gen-src" type="text/plain">
/* ============================================================================
 *  MineKaggle v4  -  gen.js   (chunk-addressable infinite world generator)
 *
 *  Every voxel of the infinite world is a PURE FUNCTION of (seed, x, y, z).
 *  There is no global state, no sequential RNG shared between chunks, so
 *    - chunks can be generated in any order, on any thread, in any language;
 *    - terrain.c (C) and decor.rs (Rust) reproduce exactly the same bytes
 *      (the browser verifies this at start-up: "native parity check").
 *
 *  Voxel layout of one chunk:  idx = (lx*16 + lz)*NY + y      (y fastest)
 *  This file runs unchanged inside a Web Worker, on the main thread, or in Node.
 * ========================================================================== */
(function (root) {
'use strict';
const NY = 64, SEA = 22, CS = 16;
const AIR = 0, STONE = 1, GRASS = 2, DIRT = 3, COBBLE = 4, PLANKS = 5, BEDROCK = 6, WATER = 7, FLOW = 8, SAND = 9, GRAVEL = 10, LOG = 11, LEAVES = 12,
  COAL_ORE = 13, IRON_ORE = 14, GOLD_ORE = 15, DIAMOND_ORE = 16, SNOW = 17, ICE = 18, CACTUS = 19, GLASS = 20, BRICKS = 21, CRAFTING = 22, FURNACE = 23,
  TORCH = 24, LAVA = 25, TNT = 27, BED = 28, TALLGRASS = 29, FLOWER_R = 30, FLOWER_Y = 31, DEADBUSH = 32, SANDSTONE = 33, MOSSY = 34, GOLD_BLOCK = 35, PINE_LEAVES = 38;
const B_OCEAN = 0, B_BEACH = 1, B_PLAINS = 2, B_FOREST = 3, B_DESERT = 4, B_TUNDRA = 5, B_MOUNTAIN = 6, B_TAIGA = 7;

/* ------------------------------------------------------------------ hashing / noise */
function hash3(x, y, z, s) {
  let h = (s ^ Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(z, 2246822519)) >>> 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177) >>> 0;
  h = (h ^ (h >>> 16)) >>> 0;
  h = Math.imul(h, 2654435761) >>> 0;
  h = (h ^ (h >>> 15)) >>> 0;
  return h;
}
const rnd = h => (h & 0xFFFFFF) / 16777216.0;
const fade = t => t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
const lerp = (a, b, t) => a + (b - a) * t;
const clamp01 = v => v < 0 ? 0 : (v > 1 ? 1 : v);
function smooth(a, b, v) { const t = clamp01((v - a) / (b - a)); return t * t * (3 - 2 * t); }
function noise2(x, z, s) {
  const xi = Math.floor(x), zi = Math.floor(z), xf = x - xi, zf = z - zi, u = fade(xf), v = fade(zf);
  const a = rnd(hash3(xi, 0, zi, s)), b = rnd(hash3(xi + 1, 0, zi, s)), c = rnd(hash3(xi, 0, zi + 1, s)), d = rnd(hash3(xi + 1, 0, zi + 1, s));
  return lerp(lerp(a, b, u), lerp(c, d, u), v);
}
function noise3(x, y, z, s) {
  const xi = Math.floor(x), yi = Math.floor(y), zi = Math.floor(z), xf = x - xi, yf = y - yi, zf = z - zi, u = fade(xf), v = fade(yf), w = fade(zf);
  const c000 = rnd(hash3(xi, yi, zi, s)), c100 = rnd(hash3(xi + 1, yi, zi, s));
  const c010 = rnd(hash3(xi, yi + 1, zi, s)), c110 = rnd(hash3(xi + 1, yi + 1, zi, s));
  const c001 = rnd(hash3(xi, yi, zi + 1, s)), c101 = rnd(hash3(xi + 1, yi, zi + 1, s));
  const c011 = rnd(hash3(xi, yi + 1, zi + 1, s)), c111 = rnd(hash3(xi + 1, yi + 1, zi + 1, s));
  const x00 = lerp(c000, c100, u), x10 = lerp(c010, c110, u), x01 = lerp(c001, c101, u), x11 = lerp(c011, c111, u);
  return lerp(lerp(x00, x10, v), lerp(x01, x11, v), w);
}
function fbm2(x, z, oct, s) {
  let sum = 0, amp = 1, norm = 0, f = 1;
  for (let i = 0; i < oct; i++) { sum += amp * noise2(x * f, z * f, (s + i * 101) >>> 0); norm += amp; amp *= 0.5; f *= 2.0; }
  return sum / norm;
}
function fbm3(x, y, z, oct, s) {
  let sum = 0, amp = 1, norm = 0, f = 1;
  for (let i = 0; i < oct; i++) { sum += amp * noise3(x * f, y * f, z * f, (s + i * 131) >>> 0); norm += amp; amp *= 0.5; f *= 2.0; }
  return sum / norm;
}
/* deterministic trig (plain IEEE ops only -> bit-identical in C, Rust and JS) */
const PI = 3.141592653589793, TAU = 6.283185307179586, HALF_PI = 1.5707963267948966;
function fsin(x) {
  x = x - TAU * Math.floor(x / TAU + 0.5);
  const x2 = x * x;
  return x * (1.0 + x2 * (-1.0 / 6.0 + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362880.0 + x2 * (-1.0 / 39916800.0 + x2 * (1.0 / 6227020800.0 + x2 * (-1.0 / 1307674368000.0))))))));
}
const fcos = x => fsin(x + HALF_PI);
/* mulberry32 */
function Rng(seed) { this.a = seed >>> 0; }
Rng.prototype.f = function () {
  this.a = (this.a + 0x6D2B79F5) >>> 0;
  let t = Math.imul(this.a ^ (this.a >>> 15), 1 | this.a);
  t = ((t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t) >>> 0;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296.0;
};
Rng.prototype.range = function (a, b) { return a + Math.floor(this.f() * (b - a + 1)); };

/* ------------------------------------------------------------------ column model */
const colCache = new Map();
let colSeed = -1;
const ckey = (x, z) => (x + 16777216) * 33554432 + (z + 16777216);
/* terrain description of one (x,z) column. Returns packed ih | bio<<8 | top<<16 and fills S.* */
const S = {fill: 0, fdepth: 0, tempH: 0, ih: 0, bio: 0, top: 0, hills: 0};
function columnFull(seed, x, z) {
  const fx = x, fz = z;
  const cont = fbm2(fx * 0.011, fz * 0.011, 4, (seed + 11) >>> 0);
  const mount = fbm2(fx * 0.022 + 100.0, fz * 0.022 + 100.0, 4, (seed + 23) >>> 0);
  const hills = fbm2(fx * 0.045, fz * 0.045, 3, (seed + 37) >>> 0);
  const temp = fbm2(fx * 0.017 + 500.0, fz * 0.017 + 500.0, 3, (seed + 51) >>> 0);
  const humid = fbm2(fx * 0.019 + 900.0, fz * 0.019 + 900.0, 3, (seed + 67) >>> 0);
  const t = (cont - 0.5) * 3.2;
  let h = SEA + 8.0 + t * 15.0 + (hills - 0.5) * 10.0;
  const mf = smooth(0.52, 0.72, mount) * smooth(0.42, 0.58, cont);
  h += mf * 30.0 * (0.55 + hills * 0.9);
  if (h > NY - 4) h = NY - 4;
  if (h < 4) h = 4;
  const ih = Math.trunc(h);
  const tempH = temp - (h > 40 ? (h - 40) * 0.012 : 0.0);
  let bio;
  if (ih < SEA - 1) bio = B_OCEAN;
  else if (ih <= SEA + 1) bio = B_BEACH;
  else if (ih >= SEA + 17) bio = B_MOUNTAIN;
  else if (tempH < 0.42) bio = humid > 0.5 ? B_TAIGA : B_TUNDRA;
  else if (tempH > 0.57 && humid < 0.50) bio = B_DESERT;
  else if (humid > 0.5) bio = B_FOREST;
  else bio = B_PLAINS;
  let top = DIRT, fill = DIRT, fdepth = 3;
  switch (bio) {
    case B_OCEAN: { const gn = noise2(fx * 0.08, fz * 0.08, (seed + 77) >>> 0); top = gn > 0.62 ? GRAVEL : SAND; fill = top === GRAVEL ? GRAVEL : SAND; fdepth = 3; break; }
    case B_BEACH: top = SAND; fill = SAND; fdepth = 3; break;
    case B_DESERT: top = SAND; fill = SANDSTONE; fdepth = 4; break;
    case B_TUNDRA: top = SNOW; fill = DIRT; fdepth = 3; break;
    case B_TAIGA: top = GRASS; fill = DIRT; fdepth = 3; break;
    case B_MOUNTAIN:
      if (ih >= 46 || tempH < 0.36) { top = SNOW; fill = STONE; fdepth = 0; }
      else if (noise2(fx * 0.12, fz * 0.12, (seed + 79) >>> 0) > 0.6) { top = GRAVEL; fill = STONE; fdepth = 0; }
      else if (ih < 38) { top = GRASS; fill = DIRT; fdepth = 2; }
      else { top = STONE; fill = STONE; fdepth = 0; }
      break;
    default: top = GRASS; fill = DIRT; fdepth = 3 + Math.trunc(hills * 2); break;
  }
  S.fill = fill; S.fdepth = fdepth; S.tempH = tempH; S.ih = ih; S.bio = bio; S.top = top; S.hills = hills;
  return ih | (bio << 8) | (top << 16);
}
function colAt(seed, x, z) {
  if (colSeed !== seed) { colCache.clear(); colSeed = seed; }
  const k = ckey(x, z); let v = colCache.get(k);
  if (v === undefined) { if (colCache.size > 600000) colCache.clear(); v = columnFull(seed, x, z); colCache.set(k, v); }
  return v;
}
const groundOf = v => { const ih = v & 255; return ih < SEA ? SEA : ih; };

/* ------------------------------------------------------------------ terrain (C stage) */
function terrainChunk(seed, cx, cz, blocks, biomes, heights) {
  blocks.fill(0);
  const gx0 = cx * CS, gz0 = cz * CS;
  for (let lx = 0; lx < CS; lx++) for (let lz = 0; lz < CS; lz++) {
    const x = gx0 + lx, z = gz0 + lz, fx = x, fz = z;
    const v = columnFull(seed, x, z);
    if (colSeed === seed) colCache.set(ckey(x, z), v);
    const ih = S.ih, bio = S.bio, top = S.top, fill = S.fill, fdepth = S.fdepth, tempH = S.tempH;
    biomes[lx * CS + lz] = bio; heights[lx * CS + lz] = ih;
    const base = (lx * CS + lz) * NY;
    for (let y = 0; y < NY; y++) {
      let b = AIR;
      if (y === 0) b = BEDROCK;
      else if (y <= 2 && rnd(hash3(x, y, z, (seed + 5) >>> 0)) < (y === 1 ? 0.7 : 0.3)) b = BEDROCK;
      else if (y < ih) {
        const depth = ih - y;
        b = STONE;
        if (depth <= fdepth) b = fill;
        if (b === STONE) {
          if (y <= 11 && noise3(fx * 0.23, y * 0.23, fz * 0.23, (seed + 201) >>> 0) > 0.968) b = DIAMOND_ORE;
          else if (y <= 18 && noise3(fx * 0.20, y * 0.20, fz * 0.20, (seed + 211) >>> 0) > 0.952) b = GOLD_ORE;
          else if (y <= 36 && noise3(fx * 0.19, y * 0.19, fz * 0.19, (seed + 221) >>> 0) > 0.93) b = IRON_ORE;
          else if (y <= 54 && noise3(fx * 0.17, y * 0.17, fz * 0.17, (seed + 231) >>> 0) > 0.905) b = COAL_ORE;
          else if (noise3(fx * 0.11, y * 0.11, fz * 0.11, (seed + 241) >>> 0) > 0.935) b = GRAVEL;
          else if (noise3(fx * 0.10, y * 0.10, fz * 0.10, (seed + 251) >>> 0) > 0.94) b = DIRT;
        }
        if (y >= 3 && y < ih - 2 && depth > fdepth) {
          const a = fbm3(fx * 0.040, y * 0.062, fz * 0.040, 2, (seed + 301) >>> 0);
          let carve = a > 0.69;
          if (!carve) {
            const p = noise3(fx * 0.028, y * 0.045, fz * 0.028, (seed + 311) >>> 0) - 0.5;
            const q = noise3(fx * 0.028, y * 0.045 + 50.0, fz * 0.028, (seed + 317) >>> 0) - 0.5;
            carve = (p * p + q * q) < 0.0007;
          }
          if (carve) b = (y <= 4) ? LAVA : AIR;
        }
      } else if (y === ih) b = top;
      else if (y <= SEA) { b = WATER; if (y === SEA && bio === B_OCEAN && tempH < 0.30) b = ICE; }
      blocks[base + y] = b;
    }
    if (ih < SEA && blocks[base + ih] === GRASS) blocks[base + ih] = DIRT;
  }
}

/* ------------------------------------------------------------------ decor (Rust stage) */
const WORM_CELL = 64, WORMS_PER_CELL = 6, STRUCT_CELL = 48;
const CARVABLE = new Uint8Array(256);
for (const b of [STONE, GRASS, DIRT, SAND, GRAVEL, COAL_ORE, IRON_ORE, GOLD_ORE, DIAMOND_ORE, SNOW, SANDSTONE]) CARVABLE[b] = 1;

function siteOk(seed, x0, z0, sx, sz, maxDelta, resv) {
  let lo = 999, hi = -999;
  for (let x = x0 - 1; x <= x0 + sx; x++) for (let z = z0 - 1; z <= z0 + sz; z++) {
    if (resv && x >= resv[0] && x <= resv[2] && z >= resv[1] && z <= resv[3]) return -1;
    const v = colAt(seed, x, z), ih = v & 255, bio = (v >> 8) & 255, g = groundOf(v);
    if (g <= SEA) return -1;
    if (bio === B_OCEAN || bio === B_BEACH) return -1;
    if (g < lo) lo = g; if (g > hi) hi = g;
  }
  return hi - lo > maxDelta ? -1 : hi;
}
/* deterministic structure sites of one 48x48 cell: [{kind,x0,z0,gy,r:[x0,z0,x1,z1]}] */
const structCache = new Map();
function cellStructs(seed, qx, qz) {
  const key = seed + ':' + qx + ':' + qz; let out = structCache.get(key); if (out) return out;
  out = [];
  const rng = new Rng(hash3(qx, 3, qz, (seed ^ 0xCAB1) >>> 0));
  if (rng.f() < 0.5) {
    for (let t = 0; t < 6; t++) {
      const x0 = qx * STRUCT_CELL + 6 + Math.floor(rng.f() * 28), z0 = qz * STRUCT_CELL + 6 + Math.floor(rng.f() * 28);
      const gy = siteOk(seed, x0, z0, 7, 6, 1, null);
      if (gy >= 0) { out.push({kind: 0, x0, z0, gy, r: [x0 - 2, z0 - 2, x0 + 8, z0 + 7]}); break; }
    }
  }
  if (rng.f() < 0.35) {
    for (let t = 0; t < 6; t++) {
      const x0 = qx * STRUCT_CELL + 6 + Math.floor(rng.f() * 30), z0 = qz * STRUCT_CELL + 6 + Math.floor(rng.f() * 30);
      const gy = siteOk(seed, x0, z0, 5, 5, 2, out.length ? out[0].r : null);
      if (gy >= 0) { out.push({kind: 1, x0, z0, gy, r: [x0 - 2, z0 - 2, x0 + 6, z0 + 6]}); break; }
    }
  }
  if (structCache.size > 4000) structCache.clear();
  structCache.set(key, out);
  return out;
}

function decorChunk(seed, cx, cz, blocks, stats) {
  const X0 = cx * CS, Z0 = cz * CS, X1 = X0 + CS, Z1 = Z0 + CS;
  const st = stats || {worms: 0, carved: 0, oaks: 0, pines: 0, cacti: 0, plants: 0, cabins: 0, towers: 0};
  const get = (x, y, z) => (x < X0 || x >= X1 || z < Z0 || z >= Z1 || y < 0 || y >= NY) ? 255 : blocks[((x - X0) * CS + (z - Z0)) * NY + y];
  const set = (x, y, z, v) => { if (x < X0 || x >= X1 || z < Z0 || z >= Z1 || y < 0 || y >= NY) return; blocks[((x - X0) * CS + (z - Z0)) * NY + y] = v; };
  const hr = (x, y, z, salt) => rnd(hash3(x, y, z, (seed ^ salt) >>> 0));
  /* ---- structures touching this chunk (+ reservation zones) ---- */
  const structs = [];
  for (let qx = Math.floor((X0 - 14) / STRUCT_CELL); qx <= Math.floor((X1 + 14) / STRUCT_CELL); qx++)
    for (let qz = Math.floor((Z0 - 14) / STRUCT_CELL); qz <= Math.floor((Z1 + 14) / STRUCT_CELL); qz++)
      for (const s of cellStructs(seed, qx, qz)) structs.push(s);
  const reserved = (x, z) => { for (const s of structs) if (x >= s.r[0] && x <= s.r[2] && z >= s.r[1] && z <= s.r[3]) return true; return false; };

  /* ---- 1. trees + cacti ---- */
  const M = 5, GW = CS + 2 * M, cand = new Int8Array(GW * GW), candR = new Float64Array(GW * GW);
  for (let i = 0; i < GW; i++) for (let j = 0; j < GW; j++) {
    const x = X0 - M + i, z = Z0 - M + j, v = colAt(seed, x, z), bio = (v >> 8) & 255, top = (v >> 16) & 255, g = groundOf(v);
    if (g <= SEA || g >= NY - 14 || reserved(x, z)) continue;
    const r = hr(x, 7, z, 0x7EE5); let kind = 0;
    switch (bio) {
      case B_PLAINS: if (top === GRASS && r < 0.004) kind = 1; break;
      case B_FOREST: if (top === GRASS && r < 0.05) kind = 1; break;
      case B_TAIGA: if ((top === GRASS || top === SNOW) && r < 0.045) kind = 2; break;
      case B_TUNDRA: if (top === SNOW && r < 0.004) kind = 2; break;
      case B_DESERT: if (top === SAND && r < 0.006) kind = 3; break;
      case B_MOUNTAIN: if (top === GRASS && r < 0.006) kind = 1; else if ((top === SNOW || top === STONE) && g < 50 && r < 0.003) kind = 2; break;
    }
    cand[i * GW + j] = kind; candR[i * GW + j] = r;
  }
  const better = (i2, j2, r, i, j) => { // is candidate (i2,j2) preferred over (i,j)?
    const r2 = candR[i2 * GW + j2]; return r2 < r || (r2 === r && (i2 * GW + j2) < (i * GW + j));
  };
  const putLeaf = (x, y, z, leaf) => { const b = get(x, y, z); if (b === AIR || b === TALLGRASS || b === FLOWER_R || b === FLOWER_Y) set(x, y, z, leaf); };
  for (let i = 2; i < GW - 2; i++) for (let j = 2; j < GW - 2; j++) {
    const kind = cand[i * GW + j]; if (!kind) continue;
    const x = X0 - M + i, z = Z0 - M + j, g = groundOf(colAt(seed, x, z)), r = candR[i * GW + j];
    if (kind <= 2) {
      let ok = true;
      for (let a = -2; a <= 2 && ok; a++) for (let b = -2; b <= 2; b++) { if (!a && !b) continue; const k2 = cand[(i + a) * GW + j + b]; if (k2 && k2 <= 2 && better(i + a, j + b, r, i, j)) { ok = false; break; } }
      if (!ok) continue;
      if (x < X0 - 3 || x >= X1 + 3 || z < Z0 - 3 || z >= Z1 + 3) continue;
      if (kind === 1) {
        const h = 4 + Math.floor(hr(x, 8, z, 0x0A4B) * 3), top = g + h;
        for (let dy = -2; dy <= 1; dy++) {
          const rr = dy <= -1 ? 2 : 1;
          for (let dx = -rr; dx <= rr; dx++) for (let dz = -rr; dz <= rr; dz++) {
            if (rr === 2 && Math.abs(dx) === 2 && Math.abs(dz) === 2 && hr(x + dx, top + dy, z + dz, 0x1EAF) < 0.55) continue;
            if (rr === 1 && dy === 1 && Math.abs(dx) === 1 && Math.abs(dz) === 1) continue;
            putLeaf(x + dx, top + dy, z + dz, LEAVES);
          }
        }
        for (let y = g + 1; y <= top; y++) set(x, y, z, LOG);
        if (get(x, g, z) === GRASS) set(x, g, z, DIRT);
        if (x >= X0 && x < X1 && z >= Z0 && z < Z1) st.oaks++;
      } else {
        const h = 6 + Math.floor(hr(x, 9, z, 0x91E5) * 4), top = g + h;
        for (let y = g + 2; y <= top + 1; y++) {
          const k = top + 1 - y, rr = Math.min(Math.floor((k + 1) / 2), 3);
          for (let dx = -rr; dx <= rr; dx++) for (let dz = -rr; dz <= rr; dz++) {
            if (rr === 0) { if (dx === 0 && dz === 0) putLeaf(x, y, z, PINE_LEAVES); }
            else if (dx * dx + dz * dz <= rr * rr + 1) putLeaf(x + dx, y, z + dz, PINE_LEAVES);
          }
        }
        for (let y = g + 1; y <= top; y++) set(x, y, z, LOG);
        if (x >= X0 && x < X1 && z >= Z0 && z < Z1) st.pines++;
      }
    } else if (kind === 3) {
      if (x < X0 || x >= X1 || z < Z0 || z >= Z1) continue;
      let ok = true;
      for (const [a, b] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        if (groundOf(colAt(seed, x + a, z + b)) > g) ok = false;
        const k2 = cand[(i + a) * GW + j + b]; if (k2 === 3 && better(i + a, j + b, r, i, j)) ok = false;
      }
      if (!ok) continue;
      const h = 1 + Math.floor(hr(x, 10, z, 0xCAC7) * 3);
      for (let y = 1; y <= h; y++) set(x, g + y, z, CACTUS);
      st.cacti++;
    }
  }

  /* ---- 2. structures (cabins, ruined towers) ---- */
  const clearBox = (x0, y0, z0, x1, y1, z1) => { for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) for (let y = y0; y <= y1; y++) { const b = get(x, y, z); if (b !== AIR && b !== 255) set(x, y, z, AIR); } };
  const foundation = (x, z, gy, mat) => { if (x < X0 || x >= X1 || z < Z0 || z >= Z1) return; let y = groundOf(colAt(seed, x, z)); if (y < 1) y = 1; for (; y <= gy; y++) set(x, y, z, mat); };
  for (const s of structs) {
    const x0 = s.x0, z0 = s.z0, gy = s.gy;
    if (s.kind === 0) {
      const sx = 7, sz = 6;
      if (x0 + sx + 1 < X0 || x0 - 2 >= X1 || z0 + sz + 1 < Z0 || z0 - 2 >= Z1) continue;
      const desert = ((colAt(seed, x0 + 3, z0 + 3) >> 8) & 255) === B_DESERT, wall = desert ? SANDSTONE : PLANKS;
      clearBox(x0 - 1, gy + 1, z0 - 1, x0 + sx, gy + 8, z0 + sz);
      for (let x = x0; x < x0 + sx; x++) for (let z = z0; z < z0 + sz; z++) {
        foundation(x, z, gy, COBBLE); set(x, gy, z, PLANKS);
        const edge = x === x0 || x === x0 + sx - 1 || z === z0 || z === z0 + sz - 1;
        const corner = (x === x0 || x === x0 + sx - 1) && (z === z0 || z === z0 + sz - 1);
        if (edge) for (let y = 1; y <= 3; y++) set(x, gy + y, z, corner ? LOG : wall);
        set(x, gy + 4, z, edge ? COBBLE : PLANKS);
      }
      for (const dx of [2, 4]) { set(x0 + dx, gy + 2, z0, GLASS); set(x0 + dx, gy + 2, z0 + sz - 1, GLASS); }
      for (const dz of [2, 3]) { set(x0, gy + 2, z0 + dz, GLASS); set(x0 + sx - 1, gy + 2, z0 + dz, GLASS); }
      const dxc = x0 + (sx >> 1);
      set(dxc, gy + 1, z0 + sz - 1, AIR); set(dxc, gy + 2, z0 + sz - 1, AIR); set(dxc, gy + 1, z0 + sz, AIR);
      set(x0 + 1, gy + 1, z0 + 1, CRAFTING); set(x0 + 2, gy + 1, z0 + 1, FURNACE); set(x0 + sx - 2, gy + 1, z0 + 1, BED);
      set(x0 + 4, gy + 1, z0 + 1, TORCH); set(x0 + 1, gy + 1, z0 + sz - 2, TORCH); set(x0 + sx - 2, gy + 1, z0 + sz - 2, TORCH);
      if (x0 >= X0 && x0 < X1 && z0 >= Z0 && z0 < Z1) st.cabins++;
    } else {
      const sz = 5, hgt = 9 + Math.floor(hr(x0, 11, z0, 0x70E7) * 6);
      if (x0 + sz + 1 < X0 || x0 - 2 >= X1 || z0 + sz + 1 < Z0 || z0 - 2 >= Z1) continue;
      clearBox(x0 - 1, gy + 1, z0 - 1, x0 + sz, gy + hgt + 2, z0 + sz);
      for (let x = x0; x < x0 + sz; x++) for (let z = z0; z < z0 + sz; z++) {
        foundation(x, z, gy, COBBLE); set(x, gy, z, BRICKS);
        const edge = x === x0 || x === x0 + sz - 1 || z === z0 || z === z0 + sz - 1;
        if (edge) {
          const colH = hgt - (hr(x, 12, z, 0xC01) < 0.5 ? Math.floor(hr(x, 13, z, 0xC02) * 5) : 0);
          for (let y = 1; y <= colH; y++) {
            const r = hr(x, gy + y, z, 0xB41C); let b = r < 0.55 ? BRICKS : r < 0.85 ? MOSSY : COBBLE;
            if (y > 2 && hr(x, gy + y, z, 0x5A1) < 0.05) continue;
            set(x, gy + y, z, b);
          }
        }
      }
      set(x0 + 2, gy + 1, z0 + sz - 1, AIR); set(x0 + 2, gy + 2, z0 + sz - 1, AIR);
      for (const y of [4, 8]) { set(x0 + 2, gy + y, z0, AIR); set(x0, gy + y, z0 + 2, AIR); }
      for (let x = x0 + 1; x < x0 + sz - 1; x++) for (let z = z0 + 1; z < z0 + sz - 1; z++) if (!(x === x0 + 1 && z === z0 + 1)) set(x, gy + 5, z, PLANKS);
      set(x0 + 3, gy + 1, z0 + 1, TORCH); set(x0 + 3, gy + 6, z0 + 3, TORCH);
      set(x0 + 2, gy + 1, z0 + 2, GOLD_BLOCK); set(x0 + 2, gy, z0 + 2, TNT);
      if (x0 >= X0 && x0 < X1 && z0 >= Z0 && z0 < Z1) st.towers++;
    }
  }

  /* ---- 3. ground cover (grass, flowers, dead bushes) ---- */
  for (let lx = 0; lx < CS; lx++) for (let lz = 0; lz < CS; lz++) {
    const x = X0 + lx, z = Z0 + lz, v = colAt(seed, x, z), bio = (v >> 8) & 255, top = (v >> 16) & 255, g = groundOf(v);
    if (g <= SEA || g >= NY - 14 || reserved(x, z)) continue;
    if (get(x, g, z) !== top || get(x, g + 1, z) !== AIR) continue;
    const r = hr(x, 7, z, 0x7EE5), fl = hr(x, 1, z, 0xF10E) < 0.5 ? FLOWER_R : FLOWER_Y; let p = 0;
    switch (bio) {
      case B_PLAINS: if (top === GRASS) p = r < 0.16 ? TALLGRASS : r < 0.19 ? fl : 0; break;
      case B_FOREST: if (top === GRASS) p = r < 0.14 ? TALLGRASS : r < 0.15 ? fl : 0; break;
      case B_TAIGA: if (top === GRASS && r < 0.08) p = TALLGRASS; break;
      case B_DESERT: if (top === SAND && r >= 0.006 && r < 0.02) p = DEADBUSH; break;
      case B_MOUNTAIN: if (top === GRASS && r < 0.05) p = TALLGRASS; break;
    }
    if (p) { set(x, g + 1, z, p); st.plants++; }
  }

  /* ---- 4. cave worms (6 per 64x64 cell, reach <= 133 blocks) ---- */
  const REACH = 140;
  const wet = (x, y, z) => { const v = colAt(seed, x, z); return y > (v & 255) && y <= SEA; };
  for (let qx = Math.floor((X0 - REACH) / WORM_CELL); qx <= Math.floor((X1 + REACH) / WORM_CELL); qx++)
    for (let qz = Math.floor((Z0 - REACH) / WORM_CELL); qz <= Math.floor((Z1 + REACH) / WORM_CELL); qz++)
      for (let wi = 0; wi < WORMS_PER_CELL; wi++) {
        const rng = new Rng(hash3(qx, wi, qz, (seed ^ 0x57A1) >>> 0));
        const sx0 = qx * WORM_CELL + rng.f() * WORM_CELL, sz0 = qz * WORM_CELL + rng.f() * WORM_CELL;
        const wantSurface = rng.f() < 0.4, ryDeep = rng.range(9, 36);   /* fixed draw order, independent of terrain */
        let yaw = rng.f() * TAU;
        const r0 = 1.3 + rng.f() * 1.5, steps = rng.range(70, 130);
        const bound = steps + r0 * 1.25 + 4;
        if (sx0 + bound < X0 || sx0 - bound > X1 || sz0 + bound < Z0 || sz0 - bound > Z1) continue;
        const ih0 = colAt(seed, Math.floor(sx0), Math.floor(sz0)) & 255;
        const fromSurface = wantSurface && ih0 > SEA + 2;
        let y = fromSurface ? (ih0 - 1) : ryDeep, x = sx0, z = sz0;
        let pitch = fromSurface ? -0.4 : 0.0;
        st.worms++;
        for (let s = 0; s < steps; s++) {
          const cp = fcos(pitch);
          x += cp * fcos(yaw); y += fsin(pitch); z += cp * fsin(yaw);
          yaw += (rng.f() - 0.5) * 0.55;
          pitch = pitch * 0.9 + (rng.f() - 0.5) * 0.3;
          if (y < 8.0) pitch += 0.12;
          if (y > NY - 14) pitch -= 0.12;
          if (pitch > 0.7) pitch = 0.7; if (pitch < -0.7) pitch = -0.7;
          const r = r0 * (0.8 + 0.45 * fsin(s * 0.09));
          if (x + r + 1 < X0 || x - r - 1 >= X1 || z + r + 1 < Z0 || z - r - 1 >= Z1) continue;
          const ir = Math.ceil(r), bx = Math.floor(x), by = Math.floor(y), bz = Math.floor(z);
          for (let dx = -ir; dx <= ir; dx++) for (let dy = -ir; dy <= ir; dy++) for (let dz = -ir; dz <= ir; dz++) {
            const d = dx * dx + dy * dy * 1.5 + dz * dz;
            if (d > r * r) continue;
            const px = bx + dx, py = by + dy, pz = bz + dz;
            if (px < X0 || px >= X1 || pz < Z0 || pz >= Z1) continue;
            if (py < 3 || py >= NY - 2) continue;
            const idx = ((px - X0) * CS + (pz - Z0)) * NY + py;
            if (!CARVABLE[blocks[idx]]) continue;
            if (wet(px, py + 1, pz) || wet(px + 1, py, pz) || wet(px - 1, py, pz) || wet(px, py, pz + 1) || wet(px, py, pz - 1)) continue;
            blocks[idx] = py <= 4 ? LAVA : AIR; st.carved++;
          }
        }
      }

  /* ---- 5. support clean-up: plants / cacti must stand on something ---- */
  for (let lx = 0; lx < CS; lx++) for (let lz = 0; lz < CS; lz++) {
    const base = (lx * CS + lz) * NY;
    for (let y = 1; y < NY; y++) {
      const b = blocks[base + y];
      if (b === TALLGRASS || b === FLOWER_R || b === FLOWER_Y || b === DEADBUSH || b === CACTUS) {
        const u = blocks[base + y - 1];
        if (u === AIR || u === LAVA || u === WATER) blocks[base + y] = AIR;
      }
    }
  }
  return st;
}

/* ------------------------------------------------------------------ public API */
function genChunk(seed, cx, cz, decor) {
  const blocks = new Uint8Array(CS * CS * NY), biomes = new Uint8Array(CS * CS), heights = new Uint8Array(CS * CS);
  terrainChunk(seed >>> 0, cx, cz, blocks, biomes, heights);
  if (decor !== false) decorChunk(seed >>> 0, cx, cz, blocks, null);
  return {cx, cz, blocks, biomes, heights};
}
function fnv1a(u8) { let h = 0x811C9DC5; for (let i = 0; i < u8.length; i++) { h ^= u8[i]; h = Math.imul(h, 16777619); } return h >>> 0; }

const API = {NY, SEA, CS, hash3, noise2, noise3, fsin, fcos, Rng, colAt, columnFull, terrainChunk, decorChunk, genChunk, fnv1a};
if (typeof module !== 'undefined' && module.exports) module.exports = API; else root.MKGEN = API;

/* ---- worker side:  postMessage({id,seed,cx,cz,decor}) -> {id,cx,cz,blocks,biomes,heights} ---- */
if (typeof WorkerGlobalScope !== 'undefined' && root instanceof WorkerGlobalScope) {
  root.onmessage = e => {
    const m = e.data;
    if (m.type === 'gen') { const c = genChunk(m.seed, m.cx, m.cz, m.decor); root.postMessage({type: 'chunk', id: m.id, cx: c.cx, cz: c.cz, blocks: c.blocks, biomes: c.biomes, heights: c.heights}, [c.blocks.buffer, c.biomes.buffer, c.heights.buffer]); }
  };
  root.postMessage({type: 'ready'});
}
})(typeof self !== 'undefined' ? self : (typeof globalThis !== 'undefined' ? globalThis : this));

</script>
<script>(new Function(document.getElementById("mk-gen-src").textContent))();</script>
<script>
/* ---- 01_blocks.js ---- */
'use strict';
/* ================= MineKaggle :: blocks, items, recipes ================= */
const B = {AIR:0,STONE:1,GRASS:2,DIRT:3,COBBLE:4,PLANKS:5,BEDROCK:6,WATER:7,FLOW:8,SAND:9,GRAVEL:10,LOG:11,LEAVES:12,COAL_ORE:13,IRON_ORE:14,GOLD_ORE:15,DIAMOND_ORE:16,SNOW:17,ICE:18,CACTUS:19,GLASS:20,BRICKS:21,CRAFTING:22,FURNACE:23,TORCH:24,LAVA:25,OBSIDIAN:26,TNT:27,BED:28,TALLGRASS:29,FLOWER_R:30,FLOWER_Y:31,DEADBUSH:32,SANDSTONE:33,MOSSY:34,GOLD_BLOCK:35,IRON_BLOCK:36,DIAMOND_BLOCK:37,PINE_LEAVES:38,FURNACE_ON:39};
const I = {STICK:256,COAL:257,IRON_INGOT:258,GOLD_INGOT:259,DIAMOND:260,APPLE:261,RAW_PORK:262,COOKED_PORK:263,ROTTEN:264,GUNPOWDER:265,FIBER:266,TOOL0:270};
const TILE_NAMES = ['stone','dirt','grass_top','grass_side','cobble','planks','bedrock','water','sand','gravel','log_side','log_top','leaves','pine_leaves','coal_ore','iron_ore','gold_ore','diamond_ore','snow','ice','cactus_side','cactus_top','glass','bricks','crafting_top','crafting_side','crafting_front','furnace_front','furnace_front_on','furnace_side','furnace_top','torch','lava','obsidian','tnt_side','tnt_top','tnt_bottom','bed_top','bed_side','tallgrass','flower_r','flower_y','deadbush','sandstone_top','sandstone_side','mossy','gold_block','iron_block','diamond_block','crack0','crack1','crack2','crack3','crack4','crack5','crack6','crack7','crack8','crack9','coal_block','smooth_stone','sandstone_cut','sandstone_chiseled','bricks_mossy','bricks_cracked','bricks_chiseled'];
const T = {}; TILE_NAMES.forEach((n, i) => T[n] = i);
const SH = {CUBE:0, CROSS:1, TORCH:2, SLAB:3, LIQ:4};

const BL = new Array(256).fill(null);
function def(id, name, o) { BL[id] = Object.assign({id, name, sh:0, op:true, so:true, hd:1, tl:'', tr:-1, em:0, tc:false, hh:1, snd:'stone', front:-1}, o); }
const all = n => [T[n],T[n],T[n],T[n],T[n],T[n]];
const tb = (top, bot, side) => [T[side],T[side],T[top],T[bot],T[side],T[side]];

def(B.STONE,'石头',{t:all('stone'),hd:1.5,tl:'pick',tr:0,dr:B.COBBLE});
def(B.GRASS,'草方块',{t:[T.grass_side,T.grass_side,T.grass_top,T.dirt,T.grass_side,T.grass_side],hd:0.6,tl:'shovel',snd:'grass',dr:B.DIRT});
def(B.DIRT,'泥土',{t:all('dirt'),hd:0.5,tl:'shovel',snd:'grass'});
def(B.COBBLE,'圆石',{t:all('cobble'),hd:2,tl:'pick',tr:0});
def(B.PLANKS,'木板',{t:all('planks'),hd:2,tl:'axe',snd:'wood'});
def(B.BEDROCK,'基岩',{t:all('bedrock'),hd:-1,dr:0});
def(B.WATER,'水',{t:all('water'),sh:4,op:false,so:false,hd:-1,dr:0});
def(B.FLOW,'流水',{t:all('water'),sh:4,op:false,so:false,hd:-1,dr:0});
def(B.SAND,'沙子',{t:all('sand'),hd:0.5,tl:'shovel',snd:'sand'});
def(B.GRAVEL,'沙砾',{t:all('gravel'),hd:0.6,tl:'shovel',snd:'sand'});
def(B.LOG,'原木',{t:tb('log_top','log_top','log_side'),hd:2,tl:'axe',snd:'wood'});
def(B.LEAVES,'树叶',{t:all('leaves'),op:false,tc:true,hd:0.2,snd:'grass',dr:0});
def(B.COAL_ORE,'煤矿石',{t:all('coal_ore'),hd:3,tl:'pick',tr:0,dr:I.COAL});
def(B.IRON_ORE,'铁矿石',{t:all('iron_ore'),hd:3,tl:'pick',tr:1});
def(B.GOLD_ORE,'金矿石',{t:all('gold_ore'),hd:3,tl:'pick',tr:2});
def(B.DIAMOND_ORE,'钻石矿石',{t:all('diamond_ore'),hd:3,tl:'pick',tr:2,dr:I.DIAMOND});
def(B.SNOW,'雪块',{t:all('snow'),hd:0.2,tl:'shovel',snd:'grass'});
def(B.ICE,'冰',{t:all('ice'),op:false,tc:true,hd:0.5,tl:'pick',snd:'glass',dr:0});
def(B.CACTUS,'仙人掌',{t:tb('cactus_top','cactus_top','cactus_side'),op:false,hd:0.4,snd:'grass'});
def(B.GLASS,'玻璃',{t:all('glass'),op:false,tc:true,hd:0.3,snd:'glass',dr:0});
def(B.BRICKS,'石砖',{t:all('bricks'),hd:2,tl:'pick',tr:0});
def(B.CRAFTING,'工作台',{t:[T.crafting_side,T.crafting_side,T.crafting_top,T.planks,T.crafting_side,T.crafting_side],front:T.crafting_front,hd:2.5,tl:'axe',snd:'wood'});
def(B.FURNACE,'熔炉',{t:[T.furnace_side,T.furnace_side,T.furnace_top,T.furnace_top,T.furnace_side,T.furnace_side],front:T.furnace_front,hd:3.5,tl:'pick',tr:0});
def(B.FURNACE_ON,'熔炉(燃烧)',{t:[T.furnace_side,T.furnace_side,T.furnace_top,T.furnace_top,T.furnace_side,T.furnace_side],front:T.furnace_front_on,hd:3.5,tl:'pick',tr:0,em:13,dr:B.FURNACE});
def(B.TORCH,'火把',{t:all('torch'),sh:2,op:false,so:false,hd:0,em:14,snd:'wood'});
def(B.LAVA,'岩浆',{t:all('lava'),op:false,so:false,hd:-1,em:15,dr:0,sh:0});
def(B.OBSIDIAN,'黑曜石',{t:all('obsidian'),hd:50,tl:'pick',tr:3});
def(B.TNT,'TNT',{t:[T.tnt_side,T.tnt_side,T.tnt_top,T.tnt_bottom,T.tnt_side,T.tnt_side],hd:0,snd:'grass'});
def(B.BED,'床',{t:[T.bed_side,T.bed_side,T.bed_top,T.planks,T.bed_side,T.bed_side],sh:3,hh:0.5625,op:false,hd:0.2,snd:'wood'});
def(B.TALLGRASS,'草丛',{t:all('tallgrass'),sh:1,op:false,so:false,hd:0,snd:'grass',dr:0});
def(B.FLOWER_R,'红色花',{t:all('flower_r'),sh:1,op:false,so:false,hd:0,snd:'grass'});
def(B.FLOWER_Y,'黄色花',{t:all('flower_y'),sh:1,op:false,so:false,hd:0,snd:'grass'});
def(B.DEADBUSH,'枯萎的灌木',{t:all('deadbush'),sh:1,op:false,so:false,hd:0,snd:'grass',dr:I.STICK});
def(B.SANDSTONE,'砂岩',{t:tb('sandstone_top','sandstone_top','sandstone_side'),hd:0.8,tl:'pick',tr:0});
def(B.MOSSY,'苔石',{t:all('mossy'),hd:2,tl:'pick',tr:0});
def(B.GOLD_BLOCK,'金块',{t:all('gold_block'),hd:3,tl:'pick',tr:2});
def(B.IRON_BLOCK,'铁块',{t:all('iron_block'),hd:5,tl:'pick',tr:1});
def(B.DIAMOND_BLOCK,'钻石块',{t:all('diamond_block'),hd:5,tl:'pick',tr:2});
def(B.PINE_LEAVES,'松树叶',{t:all('pine_leaves'),op:false,tc:true,hd:0.2,snd:'grass',dr:0});

/* ---- v8 "Codex": crafted-only blocks, ids 40..51 (appended: every old id, save and world stays valid) ---- */
Object.assign(B, {COAL_BLOCK:40,SMOOTH_STONE:41,SANDSTONE_CUT:42,SANDSTONE_CHISELED:43,BRICKS_MOSSY:44,BRICKS_CRACKED:45,BRICKS_CHISELED:46,SLAB_STONE:47,SLAB_COBBLE:48,SLAB_PLANKS:49,SLAB_BRICKS:50,SLAB_SANDSTONE:51});
def(B.COAL_BLOCK,'煤炭块',{t:all('coal_block'),hd:5,tl:'pick',tr:0,co:true});
def(B.SMOOTH_STONE,'平滑石头',{t:all('smooth_stone'),hd:2,tl:'pick',tr:0,co:true});
def(B.SANDSTONE_CUT,'切制砂岩',{t:all('sandstone_cut'),hd:0.8,tl:'pick',tr:0,co:true});
def(B.SANDSTONE_CHISELED,'雕纹砂岩',{t:all('sandstone_chiseled'),hd:0.8,tl:'pick',tr:0,co:true});
def(B.BRICKS_MOSSY,'苔石砖',{t:all('bricks_mossy'),hd:2,tl:'pick',tr:0,co:true});
def(B.BRICKS_CRACKED,'裂纹石砖',{t:all('bricks_cracked'),hd:2,tl:'pick',tr:0,co:true});
def(B.BRICKS_CHISELED,'雕纹石砖',{t:all('bricks_chiseled'),hd:2,tl:'pick',tr:0,co:true});
const slab = (id, name, tiles, o) => def(id, name, Object.assign({t:tiles, sh:3, hh:0.5, op:false, hd:2, tl:'pick', tr:0, co:true}, o));
slab(B.SLAB_STONE,'石头台阶',all('smooth_stone'));
slab(B.SLAB_COBBLE,'圆石台阶',all('cobble'));
slab(B.SLAB_PLANKS,'木台阶',all('planks'),{tl:'axe',tr:-1,snd:'wood'});
slab(B.SLAB_BRICKS,'石砖台阶',all('bricks'));
slab(B.SLAB_SANDSTONE,'砂岩台阶',tb('sandstone_top','sandstone_top','sandstone_side'),{hd:0.8});

const OPAQUE = new Uint8Array(256), SOLID = new Uint8Array(256), LBLOCK = new Uint8Array(256), EMIT = new Uint8Array(256), SHAPE = new Uint8Array(256), TCUBE = new Uint8Array(256), TARGET = new Uint8Array(256), REPL = new Uint8Array(256);
const HH = new Float32Array(256).fill(1);
for (const b of BL) if (b) {
  OPAQUE[b.id] = b.op && b.sh === 0 && b.id !== B.LAVA ? 1 : 0;
  SOLID[b.id] = b.so ? 1 : 0;
  EMIT[b.id] = b.em; SHAPE[b.id] = b.sh; TCUBE[b.id] = b.tc ? 1 : 0; HH[b.id] = b.hh;
  TARGET[b.id] = (b.id !== B.WATER && b.id !== B.FLOW) ? 1 : 0;
}
LBLOCK.set(OPAQUE); LBLOCK[B.LEAVES] = 1; LBLOCK[B.PINE_LEAVES] = 1;
for (const id of [B.AIR, B.WATER, B.FLOW, B.LAVA, B.TALLGRASS, B.FLOWER_R, B.FLOWER_Y, B.DEADBUSH]) REPL[id] = 1;
const isLiquid = id => id === B.WATER || id === B.FLOW || id === B.LAVA;
const isWater = id => id === B.WATER || id === B.FLOW;
const isPlant = id => id === B.TALLGRASS || id === B.FLOWER_R || id === B.FLOWER_Y || id === B.DEADBUSH;
const isFalling = id => id === B.SAND || id === B.GRAVEL;

/* ---------------- tools ---------------- */
const TIER_NAMES = ['木','石','铁','钻石','金'], TOOL_NAMES = ['镐','斧','锹','剑'], TOOL_KEYS = ['pick','axe','shovel','sword'];
const TIER_SPEED = [2, 4, 6, 9, 12], TIER_DUR = [59, 131, 250, 1561, 32], SWORD_DMG = [4, 5, 6, 7, 4];
const TIER_LVL = [0, 1, 2, 3, 0];      /* v8: harvest level per tier (gold digs fast but only as deep as wood) */
function toolInfo(id) { if (id < I.TOOL0 || id >= I.TOOL0 + 20) return null; const k = id - I.TOOL0; return {tier: k >> 2, type: TOOL_KEYS[k & 3], dur: TIER_DUR[k >> 2]}; }

const ITEMS = {};
function defItem(id, name, o) { ITEMS[id] = Object.assign({name}, o || {}); }
defItem(I.STICK,'木棍',{fuel:5}); defItem(I.COAL,'煤炭',{fuel:80}); defItem(I.IRON_INGOT,'铁锭'); defItem(I.GOLD_INGOT,'金锭'); defItem(I.DIAMOND,'钻石');
defItem(I.APPLE,'苹果',{food:4}); defItem(I.RAW_PORK,'生猪肉',{food:3}); defItem(I.COOKED_PORK,'熟猪肉',{food:8}); defItem(I.ROTTEN,'腐肉',{food:2});
defItem(I.GUNPOWDER,'火药'); defItem(I.FIBER,'植物纤维');
for (let t = 0; t < 5; t++) for (let k = 0; k < 4; k++) defItem(I.TOOL0 + t * 4 + k, TIER_NAMES[t] + TOOL_NAMES[k]);
/* ---- v8 "Codex": new items (ids 290..297 and 300..311; every old item id is unchanged) ---- */
Object.assign(I, {IRON_NUGGET:290,GOLD_NUGGET:291,BOWL:292,FLINT:293,FLINT_STEEL:294,SHEARS:295,GOLD_APPLE:296,GLASS_BOTTLE:297,ARMOR0:300});
defItem(I.IRON_NUGGET,'铁粒'); defItem(I.GOLD_NUGGET,'金粒'); defItem(I.BOWL,'碗'); defItem(I.FLINT,'燧石'); defItem(I.FLINT_STEEL,'打火石');
defItem(I.SHEARS,'剪刀'); defItem(I.GOLD_APPLE,'金苹果',{food:6,heal:10}); defItem(I.GLASS_BOTTLE,'玻璃瓶');
const ARMOR_TIERS = [{n:'铁',pts:[2,6,5,2],dur:[165,240,225,195]}, {n:'金',pts:[2,5,3,1],dur:[77,112,105,91]}, {n:'钻石',pts:[3,8,6,3],dur:[363,528,495,429]}];
const ARMOR_PIECES = ['头盔','胸甲','护腿','靴子'];
const ARMOR = {}, DURA = {[I.SHEARS]: 238, [I.FLINT_STEEL]: 64};
ARMOR_TIERS.forEach((T3, t) => ARMOR_PIECES.forEach((nm, p) => { const id = I.ARMOR0 + t * 4 + p; ARMOR[id] = {tier: t, slot: p, pts: T3.pts[p], dur: T3.dur[p]}; DURA[id] = T3.dur[p]; defItem(id, T3.n + nm); }));
/** max durability of any damageable item (tools, shears, flint & steel, armour); 0 = not damageable */
function durMax(id) { const ti = toolInfo(id); return ti ? ti.dur : (DURA[id] || 0); }
function itemName(id) { return id < 256 ? (BL[id] ? BL[id].name : '?') : (ITEMS[id] ? ITEMS[id].name : '?'); }
function fuelOf(id) { if (id === B.COAL_BLOCK) return 800; if (id === B.SLAB_PLANKS) return 4; if (id === B.LOG || id === B.CRAFTING) return 15; if (id === B.PLANKS) return 8; return ITEMS[id] && ITEMS[id].fuel || 0; }
const SMELT = {[B.IRON_ORE]: I.IRON_INGOT, [B.GOLD_ORE]: I.GOLD_INGOT, [B.SAND]: B.GLASS, [B.COBBLE]: B.STONE, [B.LOG]: I.COAL, [I.RAW_PORK]: I.COOKED_PORK, [B.SANDSTONE]: B.SAND};
SMELT[B.STONE] = B.SMOOTH_STONE; SMELT[B.BRICKS] = B.BRICKS_CRACKED;      /* v8: vanilla smelting of stone / stone brick */

/* ---------------- drops & mining ---------------- */
function canHarvest(id, held) {
  const b = BL[id]; if (b.tr < 0) return true;
  const ti = toolInfo(held); return !!(ti && ti.type === 'pick' && TIER_LVL[ti.tier] >= b.tr);
}
function mineTime(id, held) {
  const b = BL[id]; if (b.hd < 0) return Infinity; if (b.hd === 0) return 0;
  const ti = toolInfo(held); const ok = canHarvest(id, held);
  const match = ti && b.tl && ti.type === b.tl;
  return b.hd * (ok ? 1.5 : 5) / (match ? TIER_SPEED[ti.tier] : 1);
}
function dropsOf(id, held, rnd) {
  const b = BL[id]; if (!b) return [];
  if (!canHarvest(id, held)) return [];
  if (held === I.SHEARS && (id === B.LEAVES || id === B.PINE_LEAVES || id === B.TALLGRASS || id === B.DEADBUSH)) return [[id, 1]];   // v8: shears keep the block
  if (id === B.GRAVEL && rnd() < 0.1) return [[B.GRAVEL, 1], [I.FLINT, 1]];                                                          // v8: flint
  if (id === B.LEAVES) { const r = rnd(); return r < 0.06 ? [[I.APPLE, 1]] : r < 0.30 ? [[I.STICK, 1]] : []; }
  if (id === B.PINE_LEAVES) return rnd() < 0.2 ? [[I.STICK, 1]] : [];
  if (id === B.TALLGRASS) return rnd() < 0.3 ? [[I.FIBER, 1]] : [];
  if (id === B.COAL_ORE) return [[I.COAL, 1]];
  if (b.dr === 0) return [];
  return [[b.dr === undefined ? id : b.dr, 1]];
}

/* ---------------- recipes ---------------- */
const RECIPES = [];
function shaped(rows, key, out, n) {
  const h = rows.length, w = rows[0].length, cells = [];
  for (const r of rows) for (const ch of r) cells.push(ch === ' ' ? 0 : key[ch]);
  RECIPES.push({w, h, cells, out, n: n || 1});
}
function shapeless(list, out, n) { RECIPES.push({list, out, n: n || 1}); }
shapeless([B.LOG], B.PLANKS, 4);
shaped(['P', 'P'], {P: B.PLANKS}, I.STICK, 4);
shaped(['PP', 'PP'], {P: B.PLANKS}, B.CRAFTING, 1);
shaped(['CCC', 'C C', 'CCC'], {C: B.COBBLE}, B.FURNACE, 1);
shaped(['C', 'S'], {C: I.COAL, S: I.STICK}, B.TORCH, 4);
const MATS = [B.PLANKS, B.COBBLE, I.IRON_INGOT, I.DIAMOND];
MATS.forEach((m, t) => {
  const k = {M: m, S: I.STICK};
  shaped(['MMM', ' S ', ' S '], k, I.TOOL0 + t * 4 + 0);
  shaped(['MM', 'MS', ' S'], k, I.TOOL0 + t * 4 + 1);
  shaped(['M', 'S', 'S'], k, I.TOOL0 + t * 4 + 2);
  shaped(['M', 'M', 'S'], k, I.TOOL0 + t * 4 + 3);
});
shaped(['SS', 'SS'], {S: B.STONE}, B.BRICKS, 4);
shaped(['SS', 'SS'], {S: B.SAND}, B.SANDSTONE, 1);
shaped(['GSG', 'SGS', 'GSG'], {G: I.GUNPOWDER, S: B.SAND}, B.TNT, 1);
shaped(['FFF', 'PPP'], {F: I.FIBER, P: B.PLANKS}, B.BED, 1);
shaped(['GGG', 'GGG', 'GGG'], {G: I.GOLD_INGOT}, B.GOLD_BLOCK, 1);
shaped(['GGG', 'GGG', 'GGG'], {G: I.IRON_INGOT}, B.IRON_BLOCK, 1);
shaped(['GGG', 'GGG', 'GGG'], {G: I.DIAMOND}, B.DIAMOND_BLOCK, 1);
shapeless([B.GOLD_BLOCK], I.GOLD_INGOT, 9);
shapeless([B.IRON_BLOCK], I.IRON_INGOT, 9);
shapeless([B.DIAMOND_BLOCK], I.DIAMOND, 9);
shaped(['GG', 'GG'], {G: B.GRAVEL}, B.COBBLE, 1);

/** v6 linear scanner - kept verbatim as the REFERENCE ORACLE for the v7 hashed matcher (and as its silent fallback) */
function matchRecipeRef(grid, gw, gh) {
  let x0 = 99, y0 = 99, x1 = -1, y1 = -1, count = 0;
  for (let y = 0; y < gh; y++) for (let x = 0; x < gw; x++) if (grid[y * gw + x]) { count++; if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
  if (!count) return null;
  const w = x1 - x0 + 1, h = y1 - y0 + 1;
  for (const r of RECIPES) {
    if (r.list) {
      if (r.list.length !== count) continue;
      const rest = r.list.slice(); let ok = true;
      for (const v of grid) if (v) { const i = rest.indexOf(v); if (i < 0) { ok = false; break; } rest.splice(i, 1); }
      if (ok) return r; continue;
    }
    if (r.w !== w || r.h !== h) continue;
    for (const mirror of [false, true]) {
      let ok = true;
      for (let y = 0; y < h && ok; y++) for (let x = 0; x < w; x++) {
        const gx = mirror ? (w - 1 - x) : x;
        if ((grid[(y0 + y) * gw + x0 + x] || 0) !== r.cells[y * w + gx]) { ok = false; break; }
      }
      if (ok) return r;
    }
  }
  return null;
}

/* ---- v7 "Forge": additive recipes (every recipe above is untouched and keeps its priority) ---- */
shapeless([B.COBBLE, I.FIBER], B.MOSSY, 1);           // vanilla: cobblestone + vine -> mossy cobblestone (plant fibre is our vine)

/* ---- v8 "Codex": gold tier, armour, nuggets, storage, slabs & block families, utilities.  Registered AFTER every v6/v7 recipe, so all old priorities are untouched. ---- */
(function v8Recipes() {
  const gk = {M: I.GOLD_INGOT, S: I.STICK};
  shaped(['MMM', ' S ', ' S '], gk, I.TOOL0 + 16); shaped(['MM', 'MS', ' S'], gk, I.TOOL0 + 17);
  shaped(['M', 'S', 'S'], gk, I.TOOL0 + 18); shaped(['M', 'M', 'S'], gk, I.TOOL0 + 19);
  const shapes = [['MMM', 'M M'], ['M M', 'MMM', 'MMM'], ['MMM', 'M M', 'M M'], ['M M', 'M M']];
  [I.IRON_INGOT, I.GOLD_INGOT, I.DIAMOND].forEach((m, t) => shapes.forEach((rows, p) => shaped(rows, {M: m}, I.ARMOR0 + t * 4 + p, 1)));
  shapeless([I.IRON_INGOT], I.IRON_NUGGET, 9); shapeless([I.GOLD_INGOT], I.GOLD_NUGGET, 9);
  shaped(['NNN', 'NNN', 'NNN'], {N: I.IRON_NUGGET}, I.IRON_INGOT, 1); shaped(['NNN', 'NNN', 'NNN'], {N: I.GOLD_NUGGET}, I.GOLD_INGOT, 1);
  shaped(['CCC', 'CCC', 'CCC'], {C: I.COAL}, B.COAL_BLOCK, 1); shapeless([B.COAL_BLOCK], I.COAL, 9);
  shaped(['P P', ' P '], {P: B.PLANKS}, I.BOWL, 4);
  shaped(['G G', ' G '], {G: B.GLASS}, I.GLASS_BOTTLE, 3);
  shapeless([I.IRON_INGOT, I.FLINT], I.FLINT_STEEL, 1);
  shaped([' I', 'I '], {I: I.IRON_INGOT}, I.SHEARS, 1);
  shaped(['GGG', 'GAG', 'GGG'], {G: I.GOLD_INGOT, A: I.APPLE}, I.GOLD_APPLE, 1);
  shaped(['SSS'], {S: B.STONE}, B.SLAB_STONE, 6); shaped(['SSS'], {S: B.SMOOTH_STONE}, B.SLAB_STONE, 6);
  shaped(['SSS'], {S: B.COBBLE}, B.SLAB_COBBLE, 6); shaped(['SSS'], {S: B.PLANKS}, B.SLAB_PLANKS, 6);
  shaped(['SSS'], {S: B.BRICKS}, B.SLAB_BRICKS, 6); shaped(['SSS'], {S: B.SANDSTONE}, B.SLAB_SANDSTONE, 6);
  shaped(['SS', 'SS'], {S: B.SANDSTONE}, B.SANDSTONE_CUT, 4);
  shaped(['S', 'S'], {S: B.SLAB_SANDSTONE}, B.SANDSTONE_CHISELED, 1); shaped(['S', 'S'], {S: B.SLAB_BRICKS}, B.BRICKS_CHISELED, 1);
  shapeless([B.BRICKS, I.FIBER], B.BRICKS_MOSSY, 1);
})();

/* ---- v7 hashed matcher (allocation-free on the hot path) ----
 * shaped   : 32-bit FNV of the TRIMMED cells + shape  -> bucket; a recipe is registered under its own layout AND its mirror image
 * shapeless: commutative sum of per-id mixes + count  -> bucket; buckets are verified exactly, so a hash collision can never craft wrongly
 * "first registered wins" is preserved exactly (RECIPES order), also between a shaped and a shapeless hit. */
const RX = {n: -1, shaped: new Map(), less: new Map(), safe: true, report: null};
const rxMix = v => Math.imul((v | 0) + 0x7f4a7c15, 0x85ebca6b) >>> 0;
function rxPush(map, key, e) { const b = map.get(key); if (b) b.push(e); else map.set(key, [e]); }
function rxBuild() {
  RX.shaped.clear(); RX.less.clear(); RX.n = RECIPES.length;
  RECIPES.forEach((r, i) => {
    r._i = i; r._need = null;
    if (r.list) { let s = 0; for (const v of r.list) s = (s + rxMix(v)) >>> 0; rxPush(RX.less, s * 16 + r.list.length, r); return; }
    const m = []; for (let y = 0; y < r.h; y++) for (let x = 0; x < r.w; x++) m.push(r.cells[y * r.w + (r.w - 1 - x)]);
    for (const cells of [r.cells, m]) { let k = 0x811c9dc5; for (const v of cells) k = Math.imul(k ^ v, 16777619); rxPush(RX.shaped, (k >>> 0) * 16 + r.w * 4 + r.h, {r, cells}); }
  });
}
function matchRecipeFast(grid, gw, gh) {
  if (RX.n !== RECIPES.length) rxBuild();
  let x0 = 99, y0 = 99, x1 = -1, y1 = -1, count = 0, sum = 0;
  for (let y = 0; y < gh; y++) for (let x = 0; x < gw; x++) { const v = grid[y * gw + x]; if (v) { count++; sum = (sum + rxMix(v)) >>> 0; if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; } }
  if (!count) return null;
  const w = x1 - x0 + 1, h = y1 - y0 + 1; let best = null;
  const lb = RX.less.get(sum * 16 + count);
  if (lb) for (const r of lb) {
    if (r.list.length !== count) continue;
    const rest = r.list.slice(); let ok = true;
    for (let k = 0; k < grid.length; k++) { const v = grid[k]; if (v) { const j = rest.indexOf(v); if (j < 0) { ok = false; break; } rest.splice(j, 1); } }
    if (ok) { best = r; break; }
  }
  let k = 0x811c9dc5;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) k = Math.imul(k ^ (grid[(y0 + y) * gw + x0 + x] || 0), 16777619);
  const sb = RX.shaped.get((k >>> 0) * 16 + w * 4 + h);
  if (sb) for (const e of sb) {
    if (best && best._i < e.r._i) break;
    let ok = true;
    for (let y = 0; y < h && ok; y++) for (let x = 0; x < w; x++) if ((grid[(y0 + y) * gw + x0 + x] || 0) !== e.cells[y * w + x]) { ok = false; break; }
    if (ok) { best = e.r; break; }
  }
  return best;
}
/** grid: array of item ids (0 = empty), gw/gh grid size. returns recipe or null */
function matchRecipe(grid, gw, gh) { return RX.safe ? matchRecipeFast(grid, gw, gh) : matchRecipeRef(grid, gw, gh); }
function recipeNeeds(r) {
  if (r._need) return r._need;
  const need = {};
  const arr = r.list ? r.list : r.cells;
  for (const v of arr) if (v) need[v] = (need[v] || 0) + 1;
  return (r._need = need);
}

/* ---- v7 self-audit: runs once at start-up (a few ms), also executed by node in the Python build ---- */
function recipeAudit() {
  const rep = {recipes: RECIPES.length, checks: 0, mismatch: [], shadowed: [], dangling: [], malformed: [], unreachable: [], ok: true};
  const known = id => id < 256 ? !!BL[id] : !!ITEMS[id];
  if (RX.n !== RECIPES.length) rxBuild();
  const pool = new Set();
  const same = (g, gw, gh) => { rep.checks++; const f = matchRecipeFast(g, gw, gh), s = matchRecipeRef(g, gw, gh); if (f !== s) rep.mismatch.push([g.join(','), gw, gh, f ? f._i : -1, s ? s._i : -1]); return f; };
  RECIPES.forEach((r, i) => {
    const ing = r.list ? r.list : r.cells;
    if (!(r.n > 0) || !known(r.out)) rep.dangling.push(['out', i, r.out]);
    if (!r.list && (r.cells.length !== r.w * r.h || r.w > 3 || r.h > 3)) rep.malformed.push(i);
    if (!ing.some(Boolean)) rep.malformed.push(i);
    for (const v of ing) { if (v) { pool.add(v); if (!known(v)) rep.dangling.push(['in', i, v]); } else if (v === undefined) rep.malformed.push(i); }
  });
  RECIPES.forEach((r, i) => {
    if (r.list) {
      for (const gs of [2, 3]) for (const order of [r.list, r.list.slice().reverse()]) { const g = new Array(gs * gs).fill(0); order.forEach((v, k) => { if (k < g.length) g[k] = v; }); const f = same(g, gs, gs); if (f !== r && !(f && f._i < i)) rep.shadowed.push(i); }
      return;
    }
    for (const gs of [3, 2]) { if (r.w > gs || r.h > gs) continue;
      for (let oy = 0; oy + r.h <= gs; oy++) for (let ox = 0; ox + r.w <= gs; ox++) for (const mir of [false, true]) {
        const g = new Array(gs * gs).fill(0);
        for (let y = 0; y < r.h; y++) for (let x = 0; x < r.w; x++) g[(oy + y) * gs + ox + x] = r.cells[y * r.w + (mir ? r.w - 1 - x : x)];
        const f = same(g, gs, gs); if (f !== r && !(f && f._i < i)) rep.shadowed.push(i);
      }
    }
  });
  const ids = Array.from(pool); let seed = 0x2545F491;
  const rnd = () => { seed ^= seed << 13; seed >>>= 0; seed ^= seed >>> 17; seed ^= seed << 5; seed >>>= 0; return seed / 4294967296; };
  for (let t = 0; t < 4000; t++) { const gs = 2 + (t & 1), g = new Array(gs * gs); const fill = 0.25 + rnd() * 0.6; for (let k = 0; k < g.length; k++) g[k] = rnd() < fill ? ids[(rnd() * ids.length) | 0] : 0; same(g, gs, gs); }
  /* reachability: everything a player is meant to hold must be obtainable from natural drops + crafting + smelting */
  const have = new Set([I.RAW_PORK, I.ROTTEN, I.GUNPOWDER]);
  for (const b of BL) if (b && b.hd >= 0 && !b.co) { const d = b.dr === undefined ? b.id : b.dr; if (d) have.add(d); }
  have.add(I.APPLE); have.add(I.FLINT); have.add(I.STICK); have.add(I.FIBER); have.add(I.COAL);
  for (let again = true; again;) { again = false;
    for (const r of RECIPES) if (!have.has(r.out) && Object.keys(recipeNeeds(r)).every(k => have.has(+k))) { have.add(r.out); again = true; }
    for (const k in SMELT) if (have.has(+k) && !have.has(SMELT[k])) { have.add(SMELT[k]); again = true; }
  }
  const targets = new Set(pool); for (const r of RECIPES) targets.add(r.out); for (const k in SMELT) { targets.add(+k); targets.add(SMELT[k]); }
  for (const id of targets) if (!have.has(id)) rep.unreachable.push(id);
  rep.ok = !rep.mismatch.length && !rep.dangling.length && !rep.malformed.length;
  return rep;
}
try { RX.report = recipeAudit(); RX.safe = RX.report.ok; if (!RX.report.ok) console.warn('[recipes] audit failed -> exact v6 scanner stays active', RX.report); else console.info('[recipes] v7/v8 hashed matcher verified: ' + RX.report.recipes + ' recipes, ' + RX.report.checks + ' grids, shadowed ' + RX.report.shadowed.length + ', unreachable ' + RX.report.unreachable.length); }
catch (e) { RX.safe = false; console.warn('[recipes] audit crashed -> exact v6 scanner stays active', e); }
if (typeof window !== 'undefined') window.MK_RECIPE_REPORT = RX.report;



/* ---- 02_stream.js ---- */
'use strict';
/* ================= MineKaggle v4 :: infinite-world streaming =================
 * The renderer/physics/lighting code works on a finite WINDOW of CC x CC chunks.
 * The window slides over the infinite world (floating origin): whenever the player
 * strays too far from its centre the arrays are rolled by whole chunks, all entities
 * are re-based and the chunks that entered the window are streamed in.
 * Chunk data comes from (1) the native bake (C + Rust, build time) or
 * (2) a pool of Web Workers running gen.js (the bit-identical JS twin) or
 * (3) the main thread as a last resort. */
const CC = 32;                                   // window size in chunks (512 x 512 blocks)
const chunkKey = (cx, cz) => (cx + 33554432) * 67108864 + (cz + 33554432);

class Streamer {
  constructor(world, seed, bake) {
    this.w = world; this.seed = seed >>> 0; this.bake = bake || null;
    this.pending = new Set(); this.done = new Map(); this.jobs = new Map(); this.workers = []; this.useWorkers = false;
    this.desired = []; this.lastKey = ''; this.nextId = 1; this.R = 6; this.frame = 0;
    this.stats = {gen: 0, baked: 0, installed: 0, genMs: 0, mode: 'main'};
    this.initWorkers();
  }
  initWorkers() {
    try {
      const src = document.getElementById('mk-gen-src').textContent;
      const url = URL.createObjectURL(new Blob([src], {type: 'text/javascript'}));
      const n = Math.max(1, Math.min(4, (navigator.hardwareConcurrency || 4) - 1));
      for (let i = 0; i < n; i++) {
        const wk = new Worker(url); wk.busy = 0;
        wk.onmessage = e => this.onMsg(wk, e.data);
        wk.onerror = () => this.failWorkers();
        this.workers.push(wk);
      }
      this.useWorkers = true; this.stats.mode = n + ' workers';
    } catch (e) { this.useWorkers = false; this.workers = []; this.stats.mode = 'main thread'; }
  }
  failWorkers() {
    if (!this.useWorkers) return;
    this.useWorkers = false; this.stats.mode = 'main thread (worker blocked)';
    for (const wk of this.workers) try { wk.terminate(); } catch (e) {}
    this.workers = []; this.pending.clear(); this.jobs.clear();
  }
  onMsg(wk, m) {
    if (m.type !== 'chunk') return;
    wk.busy--; const j = this.jobs.get(m.id); this.jobs.delete(m.id); if (!j) return;
    this.pending.delete(j.k); this.stats.gen++; this.stats.genMs += performance.now() - j.t;
    this.done.set(j.k, {blocks: m.blocks, biomes: m.biomes});
  }
  reset() { this.pending.clear(); this.done.clear(); this.jobs.clear(); this.desired = []; this.lastKey = ''; }
  fromBake(gcx, gcz) {
    const b = this.bake; if (!b) return null;
    const i = gcx - b.cx0, j = gcz - b.cz0; if (i < 0 || j < 0 || i >= b.n || j >= b.n) return null;
    const o = i * b.n + j;
    return {blocks: b.blocks.subarray(o * 16384, (o + 1) * 16384), biomes: b.biomes.subarray(o * 256, (o + 1) * 256), needDecor: !b.decor};
  }
  rebuildDesired(pgx, pgz) {
    const w = this.w, R = this.R, out = [];
    for (let dx = -R; dx <= R; dx++) for (let dz = -R; dz <= R; dz++) {
      const d2 = dx * dx + dz * dz; if (d2 > R * R + 1) continue;
      const gcx = pgx + dx, gcz = pgz + dz, lx = gcx - w.gcx0, lz = gcz - w.gcz0;
      if (lx < 0 || lz < 0 || lx >= w.ccx || lz >= w.ccz) continue;
      out.push({gcx, gcz, d: d2});
    }
    out.sort((a, b) => a.d - b.d); this.desired = out;
  }
  /* returns number of wanted chunks that are not installed yet */
  update(px, pz, budgetMs) {
    const w = this.w, t0 = performance.now(); this.frame++;
    const pgx = w.gcx0 + (Math.floor(px) >> 4), pgz = w.gcz0 + (Math.floor(pz) >> 4), key = pgx + ',' + pgz + ',' + this.R + ',' + w.gcx0 + ',' + w.gcz0;
    if (key !== this.lastKey || this.frame % 45 === 0) { this.lastKey = key; this.rebuildDesired(pgx, pgz); }
    // 1. request: bake hits are free, the rest goes to workers (nearest first)
    let left = 0; const cap = this.useWorkers ? this.workers.length * 2 : 0; let inflight = this.pending.size;
    for (const c of this.desired) {
      const lx = c.gcx - w.gcx0, lz = c.gcz - w.gcz0;
      if (lx < 0 || lz < 0 || lx >= w.ccx || lz >= w.ccz || w.ready[lx * w.ccz + lz]) continue;
      left++;
      const k = chunkKey(c.gcx, c.gcz); if (this.done.has(k) || this.pending.has(k)) continue;
      const b = this.fromBake(c.gcx, c.gcz); if (b) { this.done.set(k, b); this.stats.baked++; continue; }
      if (this.useWorkers && inflight < cap) {
        let wk = null; for (const x of this.workers) if (x.busy < 2 && (!wk || x.busy < wk.busy)) wk = x;
        if (!wk) continue;
        const id = this.nextId++; wk.busy++; inflight++; this.pending.add(k); this.jobs.set(id, {k, t: performance.now()});
        wk.postMessage({type: 'gen', id, seed: this.seed, cx: c.gcx, cz: c.gcz, decor: true});
      } else if (!this.useWorkers && performance.now() - t0 < budgetMs * 0.5) {
        const g = MKGEN.genChunk(this.seed, c.gcx, c.gcz, true); this.stats.gen++; this.done.set(k, {blocks: g.blocks, biomes: g.biomes});
      }
    }
    // 2. install finished chunks, nearest first, inside the time budget
    if (this.done.size) {
      const list = [];
      for (const [k, d] of this.done) {
        const gcx = Math.floor(k / 67108864) - 33554432, gcz = k % 67108864 - 33554432, lx = gcx - w.gcx0, lz = gcz - w.gcz0;
        if (lx < 0 || lz < 0 || lx >= w.ccx || lz >= w.ccz) { if (Math.abs(gcx - pgx) + Math.abs(gcz - pgz) > this.R + 10) this.done.delete(k); continue; }
        list.push({k, d, lx, lz, gcx, gcz, dd: (gcx - pgx) * (gcx - pgx) + (gcz - pgz) * (gcz - pgz)});
      }
      list.sort((a, b) => a.dd - b.dd);
      for (const it of list) {
        if (performance.now() - t0 > budgetMs) break;
        if (it.d.needDecor) { it.d = {blocks: it.d.blocks.slice(), biomes: it.d.biomes}; MKGEN.decorChunk(this.seed, it.gcx, it.gcz, it.d.blocks); }
        w.installChunk(it.lx, it.lz, it.d); this.done.delete(it.k); this.stats.installed++; left = Math.max(0, left - 1);
      }
    }
    return left;
  }
  /* keep the player inside the window: roll it when he leaves the central area */
  maybeShift(p) {
    const w = this.w, pcx = Math.floor(p.x) >> 4, pcz = Math.floor(p.z) >> 4, mid = w.ccx >> 1;
    const dcx = Math.abs(pcx - mid) > 3 ? pcx - mid : 0, dcz = Math.abs(pcz - mid) > 3 ? pcz - mid : 0;
    if (dcx || dcz) { w.shift(dcx, dcz); this.lastKey = ''; return true; }
    return false;
  }
}

/* global (infinite-world) spawn search: square rings over the pure column function (integer maths only,
   identical to find_spawn() in terrain.c so that Python can bake the right region) */
function findGlobalSpawn(seed) {
  let bx = 0, bz = 0, have = false, bs = 1e9;
  for (let r = 0; r < 700; r += 6) {
    for (let i = -r; i <= r; i += 6) {
      const pts = [[i, -r], [i, r], [-r, i], [r, i]];
      for (const [x, z] of pts) {
        const v = MKGEN.colAt(seed, x, z), ih = v & 255, bio = (v >> 8) & 255;
        if (ih < MKGEN.SEA + 2 || ih > 40 || bio === 0 || bio === 1 || bio === 6) continue;
        let ok = true; for (const [dx, dz] of [[6, 0], [-6, 0], [0, 6], [0, -6]]) { const q = MKGEN.colAt(seed, x + dx, z + dz) & 255; if (q < MKGEN.SEA + 1 || Math.abs(q - ih) > 4) ok = false; }
        if (!ok) continue;
        const score = r + ((bio === 2 || bio === 3) ? 0 : 30);
        if (score < bs) { bs = score; bx = x; bz = z; have = true; }
      }
    }
    if (have && r > bs + 30) break;
  }
  return [bx, bz];
}

/* ---- 03_textures.js ---- */
'use strict';
/* ================= MineKaggle :: procedural textures + icons ================= */
const hsh = (x, y, s) => { let h = Math.imul((x | 0) * 73856093 ^ (y | 0) * 19349663 ^ (s | 0) * 83492791, 0x9E3779B1); h ^= h >>> 15; h = Math.imul(h, 0x85EBCA6B); h ^= h >>> 13; return (h >>> 0) / 4294967296; };
const vnoise = (x, y, s) => { const xi = Math.floor(x), yi = Math.floor(y), u = x - xi, v = y - yi, a = hsh(xi, yi, s), b = hsh(xi + 1, yi, s), c = hsh(xi, yi + 1, s), d = hsh(xi + 1, yi + 1, s); const su = u * u * (3 - 2 * u), sv = v * v * (3 - 2 * v); return a + (b - a) * su + (c - a) * sv + (a - b - c + d) * su * sv; };
const clamp255 = v => v < 0 ? 0 : v > 255 ? 255 : v | 0;
const col = (r, g, b, j, x, y, s) => { const k = (hsh(x, y, s || 1) - 0.5) * 2 * j; return [clamp255(r + k), clamp255(g + k), clamp255(b + k), 255]; };
const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, 255];
const NONE = [0, 0, 0, 0];

const stoneBase = (x, y, s, v) => { const m = vnoise(x * 0.5, y * 0.5, s + 9); const base = v || 125; return col(base + (m - 0.5) * 30, base + (m - 0.5) * 30, base + (m - 0.5) * 30, 10, x, y, s); };
function oreTile(c1, s) {
  const spots = new Set();
  for (let i = 0; i < 7; i++) { const cx = 1 + Math.floor(hsh(i, 1, s) * 13), cy = 1 + Math.floor(hsh(i, 2, s) * 13); [[0,0],[1,0],[0,1],[1,1]].forEach(([a, b]) => { if (hsh(i, a * 3 + b + 4, s) < 0.75) spots.add((cx + a) + ',' + (cy + b)); }); }
  return (x, y) => spots.has(x + ',' + y) ? col(c1[0], c1[1], c1[2], 22, x, y, s + 3) : stoneBase(x, y, 5);
}
const cobbleFn = (x, y, tint) => {
  const row = y >> 2, off = (row % 2) * 2, cx = ((x + off) >> 2), id = hsh(cx, row, 7);
  const edge = ((x + off) % 4 === 0) || (y % 4 === 0);
  const b = 95 + id * 55; const c = edge ? [70, 70, 70, 255] : col(b, b, b, 9, x, y, 3);
  if (tint) return mix(c, tint, 0.45 * (vnoise(x * 0.4, y * 0.4, 21) > 0.5 ? 1 : 0.2));
  return c;
};
const PAINT = {
  stone: (x, y) => stoneBase(x, y, 1),
  dirt: (x, y) => { const c = col(134, 96, 67, 16, x, y, 2); return hsh(x, y, 40) < 0.08 ? col(95, 70, 50, 8, x, y, 3) : c; },
  grass_top: (x, y) => { const m = vnoise(x * 0.4, y * 0.4, 5); return col(88 + m * 20, 150 + m * 20, 50 + m * 10, 12, x, y, 4); },
  grass_side: (x, y) => { const d = 3 + Math.floor(hsh(x, 0, 6) * 3); return y < d ? PAINT.grass_top(x, y) : PAINT.dirt(x, y); },
  cobble: (x, y) => cobbleFn(x, y),
  mossy: (x, y) => cobbleFn(x, y, [60, 130, 50]),
  planks: (x, y) => { const row = y >> 2, shade = 0.9 + hsh(row, 1, 8) * 0.2; const c = col(165 * shade, 130 * shade, 76 * shade, 7, x, y, 9); return (y % 4 === 3) ? [110, 85, 48, 255] : c; },
  bedrock: (x, y) => { const m = vnoise(x * 0.6, y * 0.6, 12); const b = 30 + m * 70; return col(b, b, b, 18, x, y, 13); },
  water: (x, y) => { const w = Math.sin((x + y * 0.5) * 0.9) * 0.5 + vnoise(x * 0.5, y * 0.5, 14); return col(40 + w * 14, 98 + w * 18, 205 + w * 14, 5, x, y, 15); },
  sand: (x, y) => col(219, 207, 142, 9, x, y, 16),
  gravel: (x, y) => { const b = 95 + vnoise(x * 0.8, y * 0.8, 17) * 70; return col(b, b - 4, b - 8, 12, x, y, 18); },
  log_side: (x, y) => { const b = 0.82 + 0.35 * hsh(x >> 0, 3, 19) * (x % 2 ? 1 : 0.6); return col(104 * b, 80 * b, 48 * b, 8, x, y, 20); },
  log_top: (x, y) => { const d = Math.max(Math.abs(x - 7.5), Math.abs(y - 7.5)); if (d > 6.6) return col(95, 74, 44, 8, x, y, 21); const r = Math.floor(Math.hypot(x - 7.5, y - 7.5)); return r % 3 === 0 ? col(140, 110, 66, 8, x, y, 22) : col(176, 142, 86, 8, x, y, 23); },
  leaves: (x, y) => hsh(x, y, 24) < 0.1 ? NONE : col(58 + vnoise(x, y, 25) * 25, 138 + vnoise(x, y, 25) * 25, 38, 18, x, y, 26),
  pine_leaves: (x, y) => hsh(x, y, 27) < 0.08 ? NONE : col(30, 84 + vnoise(x, y, 28) * 20, 48, 14, x, y, 29),
  coal_ore: oreTile([28, 28, 30], 31), iron_ore: oreTile([218, 176, 148], 32), gold_ore: oreTile([250, 236, 70], 33), diamond_ore: oreTile([92, 224, 215], 34),
  snow: (x, y) => col(244, 248, 252, 6, x, y, 35),
  ice: (x, y) => { const d = (x + y) % 11 === 0 ? 14 : 0; return col(150 + d, 196 + d, 240, 8, x, y, 36); },
  cactus_side: (x, y) => { const stripe = (x % 4 === 1) ? 16 : 0; if (hsh(x, y, 37) < 0.07) return [230, 240, 200, 255]; return col(24 + stripe, 110 + stripe, 34, 8, x, y, 38); },
  cactus_top: (x, y) => { const e = x === 0 || y === 0 || x === 15 || y === 15; return e ? col(20, 90, 28, 5, x, y, 39) : col(42, 140, 52, 8, x, y, 40); },
  glass: (x, y) => { const e = x === 0 || y === 0 || x === 15 || y === 15; if (e) return [210, 235, 245, 255]; if ((x === 3 && y >= 3 && y <= 5) || (x === 4 && y === 3) || (y === 3 && x >= 3 && x <= 5)) return [255, 255, 255, 230]; return NONE; },
  bricks: (x, y) => { const row = y >> 2, off = (row % 2) * 4; const mortar = (y % 4 === 3) || (((x + off) % 8) === 7); return mortar ? [150, 150, 150, 255] : col(122 + hsh(row, (x + off) >> 3, 41) * 12, 118, 114, 7, x, y, 42); },
  crafting_top: (x, y) => { const g = (x % 5 === 0 || y % 5 === 0); const c = PAINT.planks(x, y); return g ? [110, 80, 40, 255] : c; },
  crafting_side: (x, y) => { if (y < 3) return [96, 66, 34, 255]; if ((x === 3 || x === 4) && y >= 5 && y <= 11) return [180, 180, 190, 255]; if (x >= 8 && x <= 12 && y >= 5 && y <= 6) return [190, 70, 70, 255]; return PAINT.planks(x, y); },
  crafting_front: (x, y) => { if (y < 3) return [96, 66, 34, 255]; if ((x === 4 || x === 11) && y >= 4 && y <= 12) return [60, 40, 20, 255]; if (y === 8 && x >= 4 && x <= 11) return [200, 200, 205, 255]; return PAINT.planks(x, y); },
  furnace_side: (x, y) => cobbleFn(x, y),
  furnace_top: (x, y) => stoneBase(x, y, 50, 115),
  furnace_front: (x, y) => { if (x >= 4 && x <= 11 && y >= 7 && y <= 12) return [18, 18, 18, 255]; if (x >= 5 && x <= 10 && y >= 2 && y <= 4) return [40, 40, 40, 255]; return cobbleFn(x, y); },
  furnace_front_on: (x, y) => { if (x >= 4 && x <= 11 && y >= 7 && y <= 12) { const f = vnoise(x * 0.8, y * 0.8, 51); return f > 0.5 ? [255, 190 + f * 40, 40, 255] : [230, 90, 20, 255]; } if (x >= 5 && x <= 10 && y >= 2 && y <= 4) return [40, 40, 40, 255]; return cobbleFn(x, y); },
  torch: (x, y) => { if (x >= 7 && x <= 8 && y >= 6 && y <= 15) { if (y <= 7) return y === 6 ? [255, 230, 90, 255] : [255, 160, 30, 255]; return col(130, 96, 50, 8, x, y, 52); } return NONE; },
  lava: (x, y) => { const m = vnoise(x * 0.35, y * 0.35, 53) + vnoise(x * 0.8, y * 0.8, 54) * 0.5; return m > 1.0 ? [255, 220, 80, 255] : m > 0.7 ? [245, 130, 20, 255] : [210, 70, 10, 255]; },
  obsidian: (x, y) => { const m = vnoise(x * 0.5, y * 0.5, 55); return col(18 + m * 26, 10 + m * 12, 34 + m * 30, 6, x, y, 56); },
  tnt_side: (x, y) => { if (y >= 5 && y <= 10) { const letter = (y >= 6 && y <= 9) && (((x >= 3 && x <= 5) && (y === 6 || x === 4)) || ((x === 7 || x === 9) && true) || ((x === 11 || x === 13) && true) || ((x === 8) && y === 6) || ((x === 12) && y === 6)); return letter ? [40, 40, 40, 255] : [226, 220, 205, 255]; } return col(205, 52, 40, 10, x, y, 57); },
  tnt_top: (x, y) => (x >= 6 && x <= 9 && y >= 6 && y <= 9) ? [60, 60, 60, 255] : col(205, 52, 40, 10, x, y, 58),
  tnt_bottom: (x, y) => col(180, 46, 36, 10, x, y, 59),
  bed_top: (x, y) => y < 5 ? col(235, 235, 235, 5, x, y, 60) : col(176, 38, 38, 10, x, y, 61),
  bed_side: (x, y) => y < 9 ? col(176, 38, 38, 8, x, y, 62) : PAINT.planks(x, y),
  tallgrass: (x, y) => { const blades = [[2,9],[4,12],[6,8],[7,13],[9,10],[11,14],[13,9]]; for (const [bx, h] of blades) if (x === bx && y >= 16 - h) return col(78 + (y * 3), 150, 46, 14, x, y, 63); if (x >= 2 && x <= 14 && y > 12 && hsh(x, y, 64) < 0.5) return col(70, 140, 40, 10, x, y, 65); return NONE; },
  flower_r: (x, y) => flowerPx(x, y, [214, 30, 36]), flower_y: (x, y) => flowerPx(x, y, [250, 214, 40]),
  deadbush: (x, y) => { const twigs = [[7,15],[7,14],[7,13],[6,12],[5,11],[4,10],[8,12],[9,11],[10,10],[11,9],[7,11],[7,10],[7,9],[6,8],[8,8]]; for (const [a, b] of twigs) if (x === a && y === b) return col(120, 86, 44, 12, x, y, 66); return NONE; },
  sandstone_top: (x, y) => col(222, 208, 150, 7, x, y, 67),
  sandstone_side: (x, y) => (y === 3 || y === 12) ? col(190, 172, 112, 6, x, y, 68) : col(222, 208, 150, 7, x, y, 69),
  gold_block: (x, y) => blockFn(x, y, [252, 220, 70], [255, 245, 150], [210, 160, 30]), iron_block: (x, y) => blockFn(x, y, [215, 215, 218], [245, 245, 248], [160, 160, 168]), diamond_block: (x, y) => blockFn(x, y, [90, 215, 205], [190, 255, 250], [40, 150, 150])
};
function flowerPx(x, y, c) {
  if ((x === 7 || x === 8) && y >= 8) return [50, 130, 40, 255];
  if (x >= 5 && x <= 10 && y >= 3 && y <= 8) { if ((x === 7 || x === 8) && (y === 5 || y === 6)) return [250, 220, 60, 255]; if ((x === 5 || x === 10) && (y === 3 || y === 8)) return NONE; return col(c[0], c[1], c[2], 14, x, y, 70); }
  if ((x === 4 || x === 11) && y >= 5 && y <= 6) return col(c[0], c[1], c[2], 10, x, y, 71);
  return NONE;
}
function blockFn(x, y, base, hi, lo) {
  const e = Math.min(x, y, 15 - x, 15 - y);
  if (e === 0) return col(lo[0], lo[1], lo[2], 4, x, y, 72);
  if (e === 1) return col(hi[0], hi[1], hi[2], 4, x, y, 73);
  if (x + y < 12 && (x + y) % 5 === 0 && e > 2) return col(hi[0], hi[1], hi[2], 6, x, y, 74);
  return col(base[0], base[1], base[2], 8, x, y, 75);
}
/* ---- v8 "Codex": tiles of the new crafted blocks (appended after crack9, so every old tile index is unchanged) ---- */
Object.assign(PAINT, {
  coal_block: (x, y) => blockFn(x, y, [30, 30, 34], [74, 74, 84], [10, 10, 12]),
  smooth_stone: (x, y) => { const e = Math.min(x, y, 15 - x, 15 - y); return e === 0 ? col(138, 138, 141, 3, x, y, 101) : col(164, 164, 167, 4, x, y, 102); },
  sandstone_cut: (x, y) => ((x % 8 === 7) || (y % 8 === 7)) ? col(196, 180, 120, 5, x, y, 103) : col(224, 210, 154, 6, x, y, 104),
  sandstone_chiseled: (x, y) => { const d = Math.abs(x - 7.5) + Math.abs(y - 7.5), e = Math.min(x, y, 15 - x, 15 - y); if (e === 0) return col(190, 172, 112, 5, x, y, 105); if (d > 3.2 && d < 5) return col(176, 158, 100, 5, x, y, 106); return col(224, 208, 150, 6, x, y, 107); },
  bricks_mossy: (x, y) => mix(PAINT.bricks(x, y), [58, 132, 48], 0.5 * (vnoise(x * 0.4, y * 0.4, 111) > 0.5 ? 1 : 0.15)),
  bricks_cracked: (x, y) => { const m = vnoise(x * 0.7, y * 0.7, 112); return Math.abs(m - 0.5) < 0.045 ? [64, 64, 66, 255] : PAINT.bricks(x, y); },
  bricks_chiseled: (x, y) => { const e = Math.min(x, y, 15 - x, 15 - y); if (e <= 1) return col(148, 148, 150, 4, x, y, 113); if (e === 2) return col(100, 100, 104, 4, x, y, 114); const cross = (x === 7 || x === 8 || y === 7 || y === 8) ? -26 : 0; return col(132 + cross, 130 + cross, 126 + cross, 5, x, y, 115); }
});
for (let k = 0; k < 10; k++) PAINT['crack' + k] = (x, y) => { const m = vnoise(x * 0.9, y * 0.9, 80); const line = Math.abs(m - 0.5) < 0.04 + k * 0.022; const near = hsh(x, y, 81) < k * 0.06; return (line || near) && k > 0 ? [0, 0, 0, 255] : NONE; };

let ATLAS = null;
function buildAtlas() {
  const c = document.createElement('canvas'); c.width = c.height = 256; const g = c.getContext('2d'); const img = g.createImageData(256, 256);
  TILE_NAMES.forEach((name, i) => {
    const tx = (i % 16) * 16, ty = (i >> 4) * 16, f = PAINT[name];
    for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) {
      const p = f ? f(x, y) : [255, 0, 255, 255]; const o = ((ty + y) * 256 + tx + x) * 4;
      img.data[o] = p[0]; img.data[o + 1] = p[1]; img.data[o + 2] = p[2]; img.data[o + 3] = p[3];
    }
  });
  g.putImageData(img, 0, 0); ATLAS = c; return c;
}
function tileAvgColor(tile) {
  const g = ATLAS.getContext('2d'), d = g.getImageData((tile % 16) * 16, (tile >> 4) * 16, 16, 16).data; let r = 0, gg = 0, b = 0, n = 0;
  for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 128) { r += d[i]; gg += d[i + 1]; b += d[i + 2]; n++; }
  return n ? [r / n / 255, gg / n / 255, b / n / 255] : [0.5, 0.5, 0.5];
}

/* ---------------- item icons ---------------- */
const TIER_COL = [[166, 130, 70], [140, 140, 142], [226, 226, 230], [80, 232, 222], [250, 210, 60]];
function pxCanvas() { const c = document.createElement('canvas'); c.width = c.height = 16; const g = c.getContext('2d'); return {c, g, px: (x, y, col) => { g.fillStyle = `rgb(${col[0]},${col[1]},${col[2]})`; g.fillRect(x, y, 1, 1); }}; }
function bline(px, x0, y0, x1, y1, col) { const dx = Math.abs(x1 - x0), dy = -Math.abs(y1 - y0), sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1; let err = dx + dy; for (;;) { px(x0, y0, col); if (x0 === x1 && y0 === y1) break; const e2 = 2 * err; if (e2 >= dy) { err += dy; x0 += sx; } if (e2 <= dx) { err += dx; y0 += sy; } } }
function disc(px, cx, cy, r, col, j) { for (let y = -r; y <= r; y++) for (let x = -r; x <= r; x++) if (x * x + y * y <= r * r + 0.5) { const k = 1 + (hsh(cx + x, cy + y, 90) - 0.5) * (j || 0.2); px(cx + x, cy + y, [clamp255(col[0] * k), clamp255(col[1] * k), clamp255(col[2] * k)]); } }
/* ---- v8 "Codex": procedural icons for the new items ---- */
const ARMOR_COL = [[226, 226, 230], [250, 210, 60], [80, 232, 222]];
const ARMOR_MASK = [
  [ '....########....', '...##########...', '..############..', '..############..', '..###......###..', '..###......###..', '..##........##..' ],
  [ '..###......###..', '.####......####.', '.####......####.', '.#####....#####.', '..############..', '...##########...', '...##########...', '...##########...', '...##########...', '...##########...' ],
  [ '...##########...', '...##########...', '...##########...', '...####..####...', '...####..####...', '...####..####...', '...####..####...', '...####..####...', '...####..####...' ],
  [ '..####....####..', '..####....####..', '..####....####..', '.#####....#####.', '.#####....#####.' ]
];
function maskIcon(px, rows, y0, tc) {
  const hi = tc.map(v => clamp255(v * 1.2 + 15)), lo = tc.map(v => v * 0.72), at = (x, y) => (rows[y - y0] || '')[x] === '#';
  for (let y = y0; y < y0 + rows.length; y++) for (let x = 0; x < 16; x++) if (at(x, y)) {
    const c = (!at(x, y + 1) || !at(x + 1, y)) ? lo : (!at(x, y - 1) || !at(x - 1, y)) ? hi : tc.map(v => clamp255(v * (0.93 + hsh(x, y, 120) * 0.14)));
    px(x, y, c);
  }
}
function v8Icon(id, px) {
  const ST = [214, 214, 220];
  if (ARMOR[id]) { const a = ARMOR[id]; maskIcon(px, ARMOR_MASK[a.slot], [3, 3, 4, 8][a.slot], ARMOR_COL[a.tier]); return true; }
  switch (id) {
    case I.IRON_NUGGET: case I.GOLD_NUGGET: { const t = id === I.IRON_NUGGET ? [226, 226, 230] : [250, 210, 60]; disc(px, 8, 9, 2, t, 0.15); px(7, 8, t.map(v => clamp255(v * 1.25 + 20))); px(9, 10, t.map(v => v * 0.7)); return true; }
    case I.BOWL: { const c = [120, 86, 46]; for (let x = 3; x <= 12; x++) px(x, 7, [160, 118, 64]); for (let y = 8; y <= 11; y++) for (let x = 3 + (y - 7); x <= 12 - (y - 7); x++) px(x, y, y === 11 ? [88, 62, 32] : c); return true; }
    case I.FLINT: { const rows = [[8, 9], [7, 10], [6, 11], [5, 11], [5, 10], [6, 9], [7, 8]]; rows.forEach((r, i) => { for (let x = r[0]; x <= r[1]; x++) px(x, 5 + i, i < 2 ? [118, 120, 128] : (i > 4 ? [44, 46, 52] : [72, 74, 82])); }); px(7, 6, [160, 162, 170]); return true; }
    case I.FLINT_STEEL: { bline(px, 3, 13, 3, 8, ST); bline(px, 3, 13, 9, 13, ST); bline(px, 3, 8, 8, 8, ST); bline(px, 4, 12, 4, 9, [150, 150, 158]); disc(px, 11, 5, 2, [62, 64, 72], 0.3); px(13, 3, [255, 200, 60]); px(14, 5, [255, 150, 40]); px(12, 2, [255, 230, 120]); return true; }
    case I.SHEARS: { bline(px, 5, 2, 9, 9, [226, 226, 232]); bline(px, 10, 2, 6, 9, [176, 176, 184]); disc(px, 5, 12, 2, [196, 48, 48], 0.2); disc(px, 10, 12, 2, [196, 48, 48], 0.2); px(8, 9, [90, 90, 96]); px(7, 9, [90, 90, 96]); return true; }
    case I.GOLD_APPLE: { disc(px, 8, 9, 4, [250, 205, 50], 0.2); px(7, 7, [255, 246, 170]); px(8, 3, [100, 70, 30]); px(8, 4, [100, 70, 30]); px(9, 3, [60, 160, 50]); px(10, 3, [60, 160, 50]); px(10, 8, [200, 140, 20]); return true; }
    case I.GLASS_BOTTLE: { const g = [196, 226, 238]; px(7, 2, [140, 100, 60]); px(8, 2, [140, 100, 60]); bline(px, 7, 3, 7, 5, g); bline(px, 8, 3, 8, 5, g); for (let y = 6; y <= 13; y++) { const w = y < 8 ? 2 + (y - 6) * 2 : y > 11 ? 5 - (y - 11) : 5; px(8 - w, y, g); px(7 + w, y, g); } bline(px, 4, 13, 11, 13, g); px(5, 9, [255, 255, 255]); px(5, 10, [255, 255, 255]); px(8, 11, [190, 215, 255]); return true; }
  }
  return false;
}
function itemCanvas(id) {
  const {c, g, px} = pxCanvas(); const BR = [120, 86, 46];
  const ti = toolInfo(id);
  if (ti) {
    const tc = TIER_COL[ti.tier], hi = tc.map(v => clamp255(v * 1.2 + 15)), lo = tc.map(v => v * 0.72);
    if (ti.type === 'sword') { bline(px, 2, 14, 5, 11, BR); bline(px, 6, 10, 13, 3, tc); bline(px, 7, 10, 13, 4, lo); bline(px, 6, 9, 12, 3, hi); [[3,9],[4,10],[5,11],[6,12],[7,13]].forEach(p => px(p[0], p[1], lo)); }
    else {
      bline(px, 2, 14, 10, 6, BR); bline(px, 3, 14, 10, 7, [96, 68, 36]);
      const pts = ti.type === 'pick' ? [[3,5],[4,4],[5,3],[6,2],[7,2],[8,2],[9,2],[10,3],[11,4],[12,5],[13,6],[13,7],[4,5],[5,4],[6,3],[7,3],[8,3],[9,3],[10,4],[11,5],[12,6]]
        : ti.type === 'axe' ? [[9,2],[10,2],[11,2],[8,3],[9,3],[10,3],[11,3],[12,3],[8,4],[9,4],[10,4],[11,4],[12,4],[9,5],[10,5],[11,5],[10,6],[9,6]]
        : [[11,2],[12,2],[13,3],[10,3],[11,3],[12,3],[10,4],[11,4],[12,4],[13,4],[11,5],[12,5],[13,5],[11,6],[12,6]];
      pts.forEach(([x, y], i) => px(x, y, i % 3 === 0 ? hi : (i % 3 === 1 ? tc : lo)));
    }
    return c;
  }
  if (v8Icon(id, px)) return c;
  switch (id) {
    case I.STICK: bline(px, 3, 13, 12, 4, BR); bline(px, 4, 13, 12, 5, [150, 108, 60]); break;
    case I.COAL: disc(px, 8, 8, 4, [34, 34, 38], 0.5); px(6, 6, [90, 90, 96]); px(7, 6, [70, 70, 76]); break;
    case I.IRON_INGOT: case I.GOLD_INGOT: { const t = id === I.IRON_INGOT ? [225, 225, 228] : [250, 210, 60]; for (let y = 6; y <= 10; y++) for (let x = 3 + (10 - y) / 2 | 0; x <= 11 + (10 - y) / 2 | 0; x++) px(x, y, y === 6 ? t.map(v => clamp255(v * 1.15 + 10)) : (y === 10 ? t.map(v => v * 0.7) : t)); break; }
    case I.DIAMOND: { for (let y = 4; y <= 12; y++) { const w = y <= 7 ? (y - 3) * 2 : (13 - y) * 1.5; for (let x = Math.round(8 - w / 2); x <= Math.round(8 + w / 2); x++) px(x, y, [70, 225, 215].map(v => clamp255(v * (0.8 + hsh(x, y, 91) * 0.35)))); } px(7, 5, [220, 255, 255]); px(8, 6, [200, 255, 255]); break; }
    case I.APPLE: disc(px, 8, 9, 4, [210, 36, 40], 0.18); px(7, 7, [255, 150, 150]); px(8, 3, [100, 70, 30]); px(8, 4, [100, 70, 30]); px(9, 3, [60, 160, 50]); px(10, 3, [60, 160, 50]); break;
    case I.RAW_PORK: case I.COOKED_PORK: { const t = id === I.RAW_PORK ? [235, 140, 150] : [160, 90, 50]; disc(px, 8, 8, 5, t, 0.15); disc(px, 8, 8, 2, t.map(v => clamp255(v * 1.18)), 0.1); px(5, 6, [250, 235, 220]); break; }
    case I.ROTTEN: disc(px, 8, 8, 5, [110, 128, 60], 0.35); disc(px, 6, 7, 2, [150, 70, 50], 0.3); break;
    case I.GUNPOWDER: for (let i = 0; i < 40; i++) { const a = hsh(i, 1, 92) * 6.28, r = hsh(i, 2, 92) * 5; px(Math.round(8 + Math.cos(a) * r), Math.round(10 + Math.sin(a) * r * 0.6), [70 + hsh(i, 3, 92) * 60 | 0, 70 + hsh(i, 3, 92) * 60 | 0, 74 + hsh(i, 3, 92) * 60 | 0]); } break;
    case I.FIBER: for (let i = 0; i < 6; i++) bline(px, 3 + i * 2, 13, 4 + i * 2 - (i % 2), 3 + i % 3, [225, 225, 215]); break;
    default: px(7, 7, [255, 0, 255]);
  }
  return c;
}
const ICON_CACHE = {};
function iconURL(id) {
  if (ICON_CACHE[id]) return ICON_CACHE[id];
  const c = document.createElement('canvas'); c.width = c.height = 32; const g = c.getContext('2d'); g.imageSmoothingEnabled = false;
  if (id >= 256) g.drawImage(itemCanvas(id), 0, 0, 32, 32);
  else {
    const b = BL[id]; const sh = b.sh;
    if (sh === SH.CROSS || sh === SH.TORCH) g.drawImage(ATLAS, (b.t[0] % 16) * 16, (b.t[0] >> 4) * 16, 16, 16, 0, 0, 32, 32);
    else {
      const face = (tile, m, shade) => {
        g.save(); g.setTransform(m[0], m[1], m[2], m[3], m[4], m[5]); g.drawImage(ATLAS, (tile % 16) * 16, (tile >> 4) * 16, 16, 16, 0, 0, 16, 16);
        if (shade) { g.fillStyle = `rgba(0,0,0,${shade})`; g.fillRect(0, 0, 16, 16); } g.restore();
      };
      const k = 14 / 16, q = 7 / 16;
      const frontTile = b.front >= 0 ? b.front : b.t[4];
      face(b.t[2], [k, q, -k, q, 16, 2], 0);
      face(frontTile, [k, q, 0, k, 2, 9], 0.22);
      face(b.t[0], [k, -q, 0, k, 16, 16], 0.42);
    }
  }
  return ICON_CACHE[id] = c.toDataURL();
}


/* ---- 04_world.js ---- */
'use strict';
/* ================= MineKaggle :: voxel world, lighting, fluids, physics helpers ================= */
class World {
  /* cc x cc chunks window over the infinite world; gcx0/gcz0 = global chunk coordinate of local chunk (0,0) */
  constructor(cc, ny) {
    const nx = cc * 16, nz = cc * 16;
    this.nx = nx; this.ny = ny; this.nz = nz;
    const n = nx * ny * nz;
    this.blocks = new Uint8Array(n); this.biomes = new Uint8Array(nx * nz);
    this.meta = new Uint8Array(n); this.sky = new Uint8Array(n); this.blk = new Uint8Array(n);
    this.hmap = new Uint16Array(nx * nz).fill(ny);      /* v11: Uint16 -> columns may be taller than 255 */
    this.ccx = cc; this.ccz = cc; this.ready = new Uint8Array(cc * cc); this.topY = new Uint16Array(cc * cc);
    this.gcx0 = 0; this.gcz0 = 0; this.onShift = null;
    this.dirty = new Set(); this.urgent = new Set();
    this.editsG = new Map(); this.editN = 0; this.farFurn = new Map();
    this.ticks = new Map(); this.furnaces = new Map();
    this.q = []; this.time = 0; this.tickAcc = 0; this.record = true;
    this.onBreakNatural = null; this.onTNT = null;
    this.ny0 = ny; this.shrinkAcc = 0; this.maxH = World.heightCap(nx * nz, ny);
  }
  /* ================= v11 "Apex": the window grows (and shrinks) vertically on demand =================
   * layout is unchanged: idx = (x * nz + z) * ny + y.  Only `ny` changes, in steps of 32 layers, by relayout().  Terrain below the old ceiling is copied bit for bit,
   * the new layers are air with full sky light.  Everything keyed by a linear index (fluid ticks, furnaces) is re-keyed; persistent edits use a ny-independent key (encLi). */
  static heightCap(cols, ny0) {
    if (!World.UNLIM) return ny0;
    const H = (typeof window !== 'undefined' && window.__MK && window.__MK.height) || {};
    let cap = 0;
    if (H.max > 0) cap = H.max | 0;
    else {
      const mb = H.mb > 0 ? H.mb : 384 * ((typeof navigator !== 'undefined' && navigator.deviceMemory) || 4);   /* 4 arrays x cols bytes per layer */
      cap = Math.floor(mb * 1048576 / (4 * cols));
    }
    return Math.max(ny0, Math.min(cap, 60000, Math.floor(2147483000 / cols)));
  }
  static encLi(lx, lz, y) { return y < 64 ? (lx * 16 + lz) * 64 + y : 16384 + (y - 64) * 256 + lx * 16 + lz; }     /* y < 64: byte-identical to the v4..v10 key */
  static decLi(li) { if (li < 16384) { const y = li & 63, c = li >> 6; return [c >> 4, c & 15, y]; } const t = li - 16384, c = t & 255; return [c >> 4, c & 15, (t >> 8) + 64]; }
  ensureY(y) {
    if (y < this.ny) return true;
    if (!World.UNLIM || y >= this.maxH) return false;
    return this.relayout(Math.min(this.maxH, ((y + 17 + 31) >> 5) << 5));
  }
  canBuild(x, y, z) { if (x < 0 || z < 0 || y < 0 || x >= this.nx || z >= this.nz) return false; return y < this.ny || this.ensureY(y); }
  relayout(nn) {
    const o = this.ny; if (nn === o) return true;
    const {nx, nz} = this, cols = nx * nz, m = Math.min(o, nn);
    let B_, M_, S_, K_;
    try {                                                    /* all-or-nothing: nothing is touched when the browser refuses the allocation */
      const cp = (src, fillv) => { const d = new Uint8Array(cols * nn); if (fillv && nn > o) d.fill(fillv); for (let c = 0, so = 0, dO = 0; c < cols; c++, so += o, dO += nn) d.set(src.subarray(so, so + m), dO); return d; };
      B_ = cp(this.blocks, 0); M_ = cp(this.meta, 0); S_ = cp(this.sky, 15); K_ = cp(this.blk, 0);
    } catch (e) { console.warn('[v11] height change refused:', e && e.message || e); this.maxH = Math.min(this.maxH, Math.max(o, this.ny0)); return false; }
    const H = new Uint16Array(cols), oh = this.hmap, cc = this.ccz;
    for (let x = 0; x < nx; x++) for (let z = 0; z < nz; z++) { const c = x * nz + z; H[c] = this.ready[(x >> 4) * cc + (z >> 4)] === 1 ? Math.min(oh[c], nn) : nn; }
    const rekey = i => { const y = i % o, q = (i - y) / o; return q * nn + y; };
    const nt = new Map(); for (const [i, t] of this.ticks) { if (i % o < nn) nt.set(rekey(i), t); }
    const nf = new Map(); for (const [i, f] of this.furnaces) { if (i % o < nn) nf.set(rekey(i), f); }
    for (let k = 0; k < this.topY.length; k++) if (this.topY[k] > nn) this.topY[k] = nn;
    this.blocks = B_; this.meta = M_; this.sky = S_; this.blk = K_; this.hmap = H; this.ticks = nt; this.furnaces = nf; this.ny = nn;
    for (let k = 0; k < this.ready.length; k++) if (this.ready[k]) this.dirty.add(k);       /* cheap: meshes are rebuilt lazily, nearest first */
    return true;
  }
  maybeShrink() {
    if (this.ny <= this.ny0) return false;
    const {nz, ccx, ccz} = this, ny = this.ny; let top = this.ny0;
    for (let cx = 0; cx < ccx; cx++) for (let cz = 0; cz < ccz; cz++) {
      const k = cx * ccz + cz; if (!this.ready[k] || this.topY[k] <= this.ny0) continue;
      let t = this.ny0;                                      /* exact recompute (topY only ever grows between installs) */
      for (let lx = 0; lx < 16; lx++) for (let lz = 0; lz < 16; lz++) {
        const base = ((cx * 16 + lx) * nz + cz * 16 + lz) * ny;
        for (let y = Math.min(ny, this.topY[k]) - 1; y >= t; y--) if (this.blocks[base + y] !== 0) { t = y + 1; break; }
      }
      this.topY[k] = Math.max(t, this.ny0); if (t > top) top = t;
    }
    const target = Math.max(this.ny0, ((top + 32 + 31) >> 5) << 5);
    if (target + 64 <= ny) return this.relayout(target);     /* hysteresis: give back memory only when it is worth a re-layout */
    return false;
  }
  get ox() { return this.gcx0 * 16; }
  get oz() { return this.gcz0 * 16; }
  isReady(x, z) { return x >= 0 && z >= 0 && x < this.nx && z < this.nz && this.ready[(x >> 4) * this.ccz + (z >> 4)] === 1; }
  idx(x, y, z) { return (x * this.nz + z) * this.ny + y; }
  inb(x, y, z) { return x >= 0 && y >= 0 && z >= 0 && x < this.nx && y < this.ny && z < this.nz; }
  get(x, y, z) {
    if (y < 0) return B.BEDROCK; if (y >= this.ny) return 0;
    if (x < 0 || z < 0 || x >= this.nx || z >= this.nz) return B.BEDROCK;
    return this.blocks[(x * this.nz + z) * this.ny + y];
  }
  getMeta(x, y, z) { return this.inb(x, y, z) ? this.meta[this.idx(x, y, z)] : 0; }
  skyAt(x, y, z) { if (y >= this.ny) return 15; if (y < 0 || x < 0 || z < 0 || x >= this.nx || z >= this.nz) return x < 0 || z < 0 || x >= this.nx || z >= this.nz ? 15 : 0; return this.sky[(x * this.nz + z) * this.ny + y]; }
  blkAt(x, y, z) { return this.inb(x, y, z) ? this.blk[(x * this.nz + z) * this.ny + y] : 0; }
  solid(x, y, z) { return SOLID[this.get(x, y, z)] === 1; }
  computeHmap() {
    const {nx, ny, nz, blocks, hmap} = this;
    for (let c = 0; c < nx * nz; c++) { let h = ny; const base = c * ny; while (h > 0 && !LBLOCK[blocks[base + h - 1]]) h--; hmap[c] = h; }
  }
  /* Re-computes sky + block light inside a box (clipped), seeding from the outside. Returns bounding box of changed cells. */
  relight(x0, y0, z0, x1, y1, z1, track) {
    const {nx, ny, nz, blocks, sky, blk, hmap} = this;
    x0 = Math.max(0, x0); y0 = Math.max(0, y0); z0 = Math.max(0, z0); x1 = Math.min(nx - 1, x1); y1 = Math.min(ny - 1, y1); z1 = Math.min(nz - 1, z1);
    const sx = x1 - x0 + 1, sy = y1 - y0 + 1, sz = z1 - z0 + 1;
    let snapS = null, snapB = null;
    if (track) { snapS = new Uint8Array(sx * sy * sz); snapB = new Uint8Array(sx * sy * sz); let k = 0; for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++, k++) { snapS[k] = sky[base + y]; snapB[k] = blk[base + y]; } } }
    const q = this.q; q.length = 0;
    const NY = ny, NZY = nz * ny;
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) {
      const col = x * nz + z, base = col * ny, h = hmap[col];
      for (let y = y0; y <= y1; y++) {
        const i = base + y; blk[i] = 0;
        if (y >= h) { sky[i] = 15; let need = false;
          if (x > 0 && hmap[col - nz] > y) need = true; else if (x < nx - 1 && hmap[col + nz] > y) need = true; else if (z > 0 && hmap[col - 1] > y) need = true; else if (z < nz - 1 && hmap[col + 1] > y) need = true;
          if (need) q.push(i);
        } else sky[i] = 0;
      }
    }
    // boundary inflow of sky light from outside the box
    const inflow = (arr, i, ni) => { const v = arr[ni] - 1; if (v > arr[i] && !OPAQUE[blocks[i]]) { arr[i] = v; return true; } return false; };
    const bnd = [];
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++) {
      if (x !== x0 && x !== x1 && z !== z0 && z !== z1 && y !== y0 && y !== y1) { if (y !== y0 + 1) { y = y1 - 1; } continue; }
      const i = base + y; if (OPAQUE[blocks[i]]) continue;
      if (x === x0 && x0 > 0 && inflow(sky, i, i - NZY)) bnd.push(i); if (x === x1 && x1 < nx - 1 && inflow(sky, i, i + NZY)) bnd.push(i);
      if (z === z0 && z0 > 0 && inflow(sky, i, i - NY)) bnd.push(i); if (z === z1 && z1 < nz - 1 && inflow(sky, i, i + NY)) bnd.push(i);
      if (y === y0 && y0 > 0 && inflow(sky, i, i - 1)) bnd.push(i); if (y === y1 && y1 < ny - 1 && inflow(sky, i, i + 1)) bnd.push(i);
    } }
    for (const i of bnd) q.push(i);
    this._bfs(sky, x0, y0, z0, x1, y1, z1);
    // block light
    q.length = 0; bnd.length = 0;
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++) { const i = base + y, e = EMIT[blocks[i]]; if (e) { blk[i] = e; q.push(i); } } }
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++) {
      if (x !== x0 && x !== x1 && z !== z0 && z !== z1 && y !== y0 && y !== y1) { if (y !== y0 + 1) { y = y1 - 1; } continue; }
      const i = base + y; if (OPAQUE[blocks[i]]) continue;
      if (x === x0 && x0 > 0 && inflow(blk, i, i - NZY)) q.push(i); if (x === x1 && x1 < nx - 1 && inflow(blk, i, i + NZY)) q.push(i);
      if (z === z0 && z0 > 0 && inflow(blk, i, i - NY)) q.push(i); if (z === z1 && z1 < nz - 1 && inflow(blk, i, i + NY)) q.push(i);
      if (y === y0 && y0 > 0 && inflow(blk, i, i - 1)) q.push(i); if (y === y1 && y1 < ny - 1 && inflow(blk, i, i + 1)) q.push(i);
    } }
    this._bfs(blk, x0, y0, z0, x1, y1, z1);
    if (!track) return null;
    let bx0 = 1e9, by0 = 1e9, bz0 = 1e9, bx1 = -1, by1 = -1, bz1 = -1, k = 0;
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++, k++) {
      if (snapS[k] !== sky[base + y] || snapB[k] !== blk[base + y]) { if (x < bx0) bx0 = x; if (x > bx1) bx1 = x; if (y < by0) by0 = y; if (y > by1) by1 = y; if (z < bz0) bz0 = z; if (z > bz1) bz1 = z; }
    } }
    return bx1 < 0 ? null : {x0: bx0, y0: by0, z0: bz0, x1: bx1, y1: by1, z1: bz1};
  }
  _bfs(arr, x0, y0, z0, x1, y1, z1) {
    const {nx, ny, nz, blocks} = this, q = this.q; const NZY = nz * ny;
    for (let qi = 0; qi < q.length; qi++) {
      const i = q[qi], L = arr[i]; if (L <= 1) continue;
      const y = i % ny, t = (i - y) / ny, z = t % nz, x = (t - z) / nz, nl = L - 1;
      let n;
      if (x > x0) { n = i - NZY; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (x < x1) { n = i + NZY; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (z > z0) { n = i - ny; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (z < z1) { n = i + ny; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (y > y0) { n = i - 1; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (y < y1) { n = i + 1; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
    }
    q.length = 0;
  }
  fullRelight() { this.computeHmap(); this.relight(0, 0, 0, this.nx - 1, this.ny - 1, this.nz - 1, false); }

  markChunks(x0, z0, x1, z1, urgent) {
    const cx0 = Math.max(0, x0 >> 4), cx1 = Math.min(this.ccx - 1, x1 >> 4), cz0 = Math.max(0, z0 >> 4), cz1 = Math.min(this.ccz - 1, z1 >> 4);
    for (let cx = cx0; cx <= cx1; cx++) for (let cz = cz0; cz <= cz1; cz++) { const k = cx * this.ccz + cz; this.dirty.add(k); if (urgent) this.urgent.add(k); }
  }
  /* Single block change with full bookkeeping. */
  set(x, y, z, id, meta) {
    meta = meta || 0;
    if (y >= this.ny) { if (!id || !this.ensureY(y)) return false; }     /* v11: build above the ceiling -> the window grows */
    if (!this.inb(x, y, z)) return false;
    const i = this.idx(x, y, z);
    if (this.blocks[i] === id && this.meta[i] === meta) return false;
    this.blocks[i] = id; this.meta[i] = meta;
    const col = x * this.nz + z;
    if (LBLOCK[id]) { if (y + 1 > this.hmap[col]) this.hmap[col] = y + 1; }
    else if (y + 1 === this.hmap[col]) { let h = y; while (h > 0 && !LBLOCK[this.blocks[col * this.ny + h - 1]]) h--; this.hmap[col] = h; }
    if (this.record) this.recordEdit(x, y, z, id, meta);
    { const tk = (x >> 4) * this.ccz + (z >> 4); if (y + 1 > this.topY[tk]) this.topY[tk] = y + 1; }
    const ch = this.relight(x - 15, y - 15, z - 15, x + 15, y + 15, z + 15, true);
    this.markChunks(x - 1, z - 1, x + 1, z + 1, true);
    if (ch) this.markChunks(ch.x0 - 1, ch.z0 - 1, ch.x1 + 1, ch.z1 + 1, false);
    this.notify(x, y, z);
    return true;
  }
  /* Many changes (explosions): list of [x,y,z,id,meta] */
  batch(list) {
    if (!list.length) return;
    { let my = -1; for (const e of list) if (e[3] && e[1] > my) my = e[1]; if (my >= this.ny) this.ensureY(my); }
    let x0 = 1e9, y0 = 1e9, z0 = 1e9, x1 = -1, y1 = -1, z1 = -1;
    const cols = new Set();
    for (const [x, y, z, id, meta] of list) {
      if (!this.inb(x, y, z)) continue;
      const i = this.idx(x, y, z); this.blocks[i] = id; this.meta[i] = meta || 0;
      if (this.record) this.recordEdit(x, y, z, id, meta || 0);
      { const tk = (x >> 4) * this.ccz + (z >> 4); if (y + 1 > this.topY[tk]) this.topY[tk] = y + 1; }
      cols.add(x * this.nz + z);
      if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; if (z < z0) z0 = z; if (z > z1) z1 = z;
    }
    for (const c of cols) { let h = this.ny; const base = c * this.ny; while (h > 0 && !LBLOCK[this.blocks[base + h - 1]]) h--; this.hmap[c] = h; }
    const ch = this.relight(x0 - 15, y0 - 15, z0 - 15, x1 + 15, y1 + 15, z1 + 15, true);
    this.markChunks(x0 - 1, z0 - 1, x1 + 1, z1 + 1, true);
    if (ch) this.markChunks(ch.x0 - 1, ch.z0 - 1, ch.x1 + 1, ch.z1 + 1, false);
    for (const [x, y, z] of list) this.notify(x, y, z);
  }
  active(id) { return id === B.WATER || id === B.FLOW || id === B.SAND || id === B.GRAVEL || isPlant(id) || id === B.TORCH || id === B.CACTUS; }
  schedule(x, y, z, delay) {
    if (!this.inb(x, y, z)) return;
    if (!this.active(this.blocks[this.idx(x, y, z)])) return;
    const i = this.idx(x, y, z); if (!this.ticks.has(i)) this.ticks.set(i, this.time + delay);
  }
  notify(x, y, z) {
    this.schedule(x, y, z, 0.12);
    this.schedule(x + 1, y, z, 0.12); this.schedule(x - 1, y, z, 0.12); this.schedule(x, y + 1, z, 0.12); this.schedule(x, y - 1, z, 0.12); this.schedule(x, y, z + 1, 0.12); this.schedule(x, y, z - 1, 0.12);
    // fluids need slower pacing: handled in runTick by rescheduling
  }
  update(dt) {
    this.time += dt; this.tickAcc += dt;
    this.shrinkAcc += dt; if (this.shrinkAcc > 5) { this.shrinkAcc = 0; if (this.ny > this.ny0) this.maybeShrink(); }
    if (this.tickAcc < 0.1) return; this.tickAcc = 0;
    if (!this.ticks.size) return;
    const due = []; for (const [i, t] of this.ticks) if (t <= this.time) { due.push(i); if (due.length > 300) break; }
    for (const i of due) {
      this.ticks.delete(i);
      const y = i % this.ny, t = (i - y) / this.ny, z = t % this.nz, x = (t - z) / this.nz;
      this.runTick(x, y, z);
    }
  }
  runTick(x, y, z) {
    const id = this.get(x, y, z);
    if (isFalling(id)) {
      const b = this.get(x, y - 1, z);
      if (y > 0 && (b === 0 || isLiquid(b) || isPlant(b) || b === B.TORCH)) { this.set(x, y, z, 0); this.set(x, y - 1, z, id); }
    } else if (isPlant(id)) {
      const b = this.get(x, y - 1, z);
      const ok = id === B.DEADBUSH ? (b === B.SAND || b === B.DIRT || b === B.SANDSTONE || b === B.GRASS) : (b === B.GRASS || b === B.DIRT || b === B.SNOW);
      if (!ok) this.breakNatural(x, y, z, id);
    } else if (id === B.CACTUS) {
      const b = this.get(x, y - 1, z);
      if (!(b === B.SAND || b === B.CACTUS) || this.solid(x + 1, y, z) || this.solid(x - 1, y, z) || this.solid(x, y, z + 1) || this.solid(x, y, z - 1)) this.breakNatural(x, y, z, id);
    } else if (id === B.TORCH) {
      const m = this.getMeta(x, y, z); const ox = [0, -1, 1, 0, 0][m], oz = [0, 0, 0, -1, 1][m];
      const ok = m === 0 ? this.solid(x, y - 1, z) : this.solid(x + ox, y, z + oz);
      if (!ok) this.breakNatural(x, y, z, id);
    } else if (isWater(id)) this.flow(x, y, z, id);
  }
  breakNatural(x, y, z, id) { this.set(x, y, z, 0); if (this.onBreakNatural) this.onBreakNatural(x, y, z, id); }
  flow(x, y, z, id) {
    const i = this.idx(x, y, z); const m = this.meta[i];
    const D = [[1, 0], [-1, 0], [0, 1], [0, -1]];
    const pace = 0.28;
    if (id === B.FLOW) {
      let feed = 0;
      if (isWater(this.get(x, y + 1, z))) feed = 8;
      for (const [dx, dz] of D) {
        const nb = this.get(x + dx, y, z + dz);
        if (nb === B.WATER) feed = Math.max(feed, 7);
        else if (nb === B.FLOW) { const nm = this.getMeta(x + dx, y, z + dz); if (nm <= 7) feed = Math.max(feed, nm - 1); else { const bl = this.get(x + dx, y - 1, z + dz); if (!(bl === 0 || isWater(bl) || isPlant(bl))) feed = Math.max(feed, 7); } }
      }
      if (feed <= 0) { this.set(x, y, z, 0); return; }
      if (feed !== m) { this.set(x, y, z, B.FLOW, feed); this.ticks.set(i, this.time + pace); return; }
    }
    const below = this.get(x, y - 1, z);
    if (y > 0 && (below === 0 || isPlant(below))) { this.set(x, y - 1, z, B.FLOW, 8); return; }
    if (y > 0 && isWater(below)) { if (below === B.FLOW && this.getMeta(x, y - 1, z) !== 8) this.set(x, y - 1, z, B.FLOW, 8); return; }
    const L = id === B.WATER ? 7 : (m === 8 ? 7 : m - 1);
    if (L < 1) return;
    for (const [dx, dz] of D) {
      const nx = x + dx, nz = z + dz, nb = this.get(nx, y, nz);
      if (REPL[nb] && !isLiquid(nb)) this.set(nx, y, nz, B.FLOW, L);
      else if (nb === B.FLOW) { const nm = this.getMeta(nx, y, nz); if (nm < L) { this.set(nx, y, nz, B.FLOW, L); } }
      else if (nb === B.LAVA) { this.set(nx, y, nz, nb === B.LAVA ? B.COBBLE : nb); }
    }
    for (const [dx, dz] of D) { const nx = x + dx, nz = z + dz; if (this.get(nx, y, nz) === B.FLOW) { const k = this.idx(nx, y, nz); if (!this.ticks.has(k)) this.ticks.set(k, this.time + pace); } }
  }
  raycast(ox, oy, oz, dx, dy, dz, maxd) {
    let x = Math.floor(ox), y = Math.floor(oy), z = Math.floor(oz);
    const sx = dx > 0 ? 1 : -1, sy = dy > 0 ? 1 : -1, sz = dz > 0 ? 1 : -1;
    const tdx = dx !== 0 ? Math.abs(1 / dx) : 1e30, tdy = dy !== 0 ? Math.abs(1 / dy) : 1e30, tdz = dz !== 0 ? Math.abs(1 / dz) : 1e30;
    let tmx = dx !== 0 ? ((sx > 0 ? x + 1 - ox : ox - x) * tdx) : 1e30, tmy = dy !== 0 ? ((sy > 0 ? y + 1 - oy : oy - y) * tdy) : 1e30, tmz = dz !== 0 ? ((sz > 0 ? z + 1 - oz : oz - z) * tdz) : 1e30;
    let nxn = 0, nyn = 0, nzn = 0, t = 0;
    for (let n = 0; n < 200; n++) {
      const id = this.get(x, y, z);
      if (id !== 0 && TARGET[id] && id !== B.LAVA) {
        return {x, y, z, id, nx: nxn, ny: nyn, nz: nzn, t};
      }
      if (tmx < tmy && tmx < tmz) { t = tmx; if (t > maxd) return null; x += sx; tmx += tdx; nxn = -sx; nyn = 0; nzn = 0; }
      else if (tmy < tmz) { t = tmy; if (t > maxd) return null; y += sy; tmy += tdy; nxn = 0; nyn = -sy; nzn = 0; }
      else { t = tmz; if (t > maxd) return null; z += sz; tmz += tdz; nxn = 0; nyn = 0; nzn = -sz; }
    }
    return null;
  }
  /* AABB collision: moves entity e (x,y,z feet-centre, hw half width, h height) along an axis */
  collideAxis(e, axis, d) {
    if (d === 0) return false;
    const eps = 0.0005; e[axis] += d;
    const x0 = Math.floor(e.x - e.hw), x1 = Math.floor(e.x + e.hw - 1e-6), y0 = Math.floor(e.y), y1 = Math.floor(e.y + e.h - 1e-6), z0 = Math.floor(e.z - e.hw), z1 = Math.floor(e.z + e.hw - 1e-6);
    let hit = false;
    for (let bx = x0; bx <= x1; bx++) for (let by = y0; by <= y1; by++) for (let bz = z0; bz <= z1; bz++) {
      let id = this.get(bx, by, bz);
      if (bx >= 0 && bz >= 0 && bx < this.nx && bz < this.nz && this.ready[(bx >> 4) * this.ccz + (bz >> 4)] === 0) id = B.BEDROCK;   /* not streamed in yet: act as a wall */
      if (!SOLID[id]) continue;
      const top = by + HH[id];
      if (e.y >= top - 1e-6 || e.y + e.h <= by + 1e-6) continue;
      if (axis === 'x') { e.x = d > 0 ? bx - e.hw - eps : bx + 1 + e.hw + eps; hit = true; }
      else if (axis === 'z') { e.z = d > 0 ? bz - e.hw - eps : bz + 1 + e.hw + eps; hit = true; }
      else { if (d > 0) e.y = by - e.h - eps; else { e.y = top + eps; e.onGround = true; } hit = true; }
    }
    return hit;
  }
  /* returns overlapping block ids test for liquids */
  inLiquid(e, which) {
    const x = Math.floor(e.x), z = Math.floor(e.z);
    for (const yy of [e.y + 0.1, e.y + e.h * 0.5, e.y + e.h - 0.1]) { const id = this.get(x, Math.floor(yy), z); if (which === 'water' ? isWater(id) : id === B.LAVA) return true; }
    return false;
  }
  waterHeight(id, meta) { return id === B.WATER ? 0.875 : (meta === 8 ? 1 : 0.1 + meta * 0.1); }
  findSpawn(cx, cz) {
    if (cx === undefined) { cx = this.nx >> 1; cz = this.nz >> 1; } let best = null, bd = 1e9;
    for (let r = 0; r < 60; r += 1) for (let a = 0; a < Math.max(1, r * 4); a++) {
      const th = a / Math.max(1, r * 4) * Math.PI * 2, x = Math.floor(cx + Math.cos(th) * r), z = Math.floor(cz + Math.sin(th) * r);
      if (x < 6 || z < 6 || x >= this.nx - 6 || z >= this.nz - 6) continue;
      if (!this.ready[(x >> 4) * this.ccz + (z >> 4)]) continue;
      const h = this.hmap[x * this.nz + z]; if (h <= 23) continue;
      const g = this.get(x, h - 1, z); if (g !== B.GRASS && g !== B.SAND && g !== B.SNOW && g !== B.STONE) continue;
      if (this.get(x, h, z) !== 0 && !isPlant(this.get(x, h, z))) continue;
      if (this.get(x, h + 1, z) !== 0) continue;
      const bi = this.biomes ? this.biomes[x * this.nz + z] : 2; const score = r + (bi === 2 || bi === 3 ? 0 : 25);
      if (score < bd) { bd = score; best = [x + 0.5, h, z + 0.5]; }
    }
    return best || [cx + 0.5, this.ny - 2, cz + 0.5];
  }
  /* ---------- persistent edits live in GLOBAL chunk coordinates ---------- */
  recordEdit(x, y, z, id, meta) {
    const ck = chunkKey(this.gcx0 + (x >> 4), this.gcz0 + (z >> 4)); let m = this.editsG.get(ck);
    if (!m) { m = new Map(); this.editsG.set(ck, m); }
    const li = World.encLi(x & 15, z & 15, y); if (!m.has(li)) this.editN++; m.set(li, id | (meta << 8));
    if (this.onEdit && !this.netApply) this.onEdit(x + this.ox, y, z + this.oz, id, meta | 0);   /* v4: multiplayer hook */
  }
  serializeEdits() { const a = []; for (const [ck, m] of this.editsG) { const gcx = Math.floor(ck / 67108864) - 33554432, gcz = ck % 67108864 - 33554432; for (const [li, v] of m) a.push(gcx, gcz, li, v); } return a; }
  applyEdits(a) { for (let k = 0; k + 3 < a.length; k += 4) { const ck = chunkKey(a[k], a[k + 1]); let m = this.editsG.get(ck); if (!m) { m = new Map(); this.editsG.set(ck, m); } if (!m.has(a[k + 2])) this.editN++; m.set(a[k + 2], a[k + 3]); } }
  serializeFurnaces() {
    const out = [], ox = this.ox, oz = this.oz;
    for (const f of this.furnaces.values()) out.push([f.x + ox, f.y, f.z + oz, f.slots, f.burn, f.burnMax, f.cook]);
    for (const arr of this.farFurn.values()) for (const f of arr) out.push([f.gx, f.gy, f.gz, f.slots, f.burn, f.burnMax, f.cook]);
    return out;
  }
  stashFurnace(gx, gy, gz, f) {
    const ck = chunkKey(gx >> 4, gz >> 4); let a = this.farFurn.get(ck); if (!a) { a = []; this.farFurn.set(ck, a); }
    a.push({gx, gy, gz, slots: f.slots, burn: f.burn, burnMax: f.burnMax, cook: f.cook});
  }
  /* ---------- streaming: put one generated chunk into the window ---------- */
  installChunk(cx, cz, d) {
    const gcx = this.gcx0 + cx, gcz = this.gcz0 + cz, ck = chunkKey(gcx, gcz), ed = this.editsG.get(ck);
    let hi = this.ny0;                                       /* generated terrain never exceeds the base height; only player edits can reach higher */
    if (ed) for (const li of ed.keys()) if (li >= 16384) { const yy = World.decLi(li)[2]; if (yy + 1 > hi) hi = yy + 1; }
    if (hi > this.ny) this.ensureY(hi - 1);
    hi = Math.min(hi, this.ny);
    const {nx, ny, nz, ccz} = this, x0 = cx * 16, z0 = cz * 16, b0 = Math.min(ny, this.ny0);
    for (let lx = 0; lx < 16; lx++) {
      for (let lz = 0; lz < 16; lz++) {
        const dst = ((x0 + lx) * nz + z0 + lz) * ny, s = lx * 1024 + lz * 64;
        this.blocks.set(d.blocks.subarray(s, s + b0), dst); this.meta.fill(0, dst, dst + ny);
        if (ny > b0) this.blocks.fill(0, dst + b0, dst + ny);
      }
      this.biomes.set(d.biomes.subarray(lx * 16, lx * 16 + 16), (x0 + lx) * nz + z0);
    }
    if (ed) for (const [li, v] of ed) { const p = World.decLi(li), y = p[2]; if (y >= ny) continue; const i = ((x0 + p[0]) * nz + z0 + p[1]) * ny + y; this.blocks[i] = v & 255; this.meta[i] = v >> 8; }
    const fl = this.farFurn.get(ck);
    if (fl) { this.farFurn.delete(ck); for (const f of fl) { const x = f.gx - this.ox, z = f.gz - this.oz; this.furnaces.set(this.idx(x, f.gy, z), {slots: f.slots, burn: f.burn, burnMax: f.burnMax, cook: f.cook, x, y: f.gy, z}); } }
    let top = 0;
    for (let lx = 0; lx < 16; lx++) for (let lz = 0; lz < 16; lz++) {
      const col = (x0 + lx) * nz + z0 + lz, base = col * ny; let h = hi, t = hi - 1;
      while (h > 0 && !LBLOCK[this.blocks[base + h - 1]]) h--;
      this.hmap[col] = h;
      while (t > 0 && this.blocks[base + t] === 0) t--; if (t + 1 > top) top = t + 1;
    }
    this.topY[cx * ccz + cz] = top; this.ready[cx * ccz + cz] = 1;
    const y1 = Math.min(ny - 1, hi + 16);                    /* above the highest edit of this chunk everything is air under full sky light: do not walk those layers */
    if (y1 < ny - 1) for (let lx = 0; lx < 16; lx++) for (let lz = 0; lz < 16; lz++) { const b = ((x0 + lx) * nz + z0 + lz) * ny; this.sky.fill(15, b + y1 + 1, b + ny); this.blk.fill(0, b + y1 + 1, b + ny); }
    this.relight(x0 - 15, 0, z0 - 15, x0 + 30, y1, z0 + 30, false);
    for (let a = -1; a <= 1; a++) for (let b = -1; b <= 1; b++) { const ax = cx + a, bz = cz + b; if (ax >= 0 && bz >= 0 && ax < this.ccx && bz < ccz && this.ready[ax * ccz + bz]) this.dirty.add(ax * ccz + bz); }
  }
  /* wipe everything and re-centre the window (loading a save / teleport) */
  reset(gcx0, gcz0) {
    if (this.ny !== this.ny0) this.relayout(this.ny0);      /* v11: a new window starts at the base height again (frees the tower's memory) */
    this.blocks.fill(0); this.meta.fill(0); this.sky.fill(0); this.blk.fill(0); this.hmap.fill(this.ny); this.biomes.fill(0);
    this.ready.fill(0); this.topY.fill(0); this.gcx0 = gcx0; this.gcz0 = gcz0;
    this.dirty.clear(); this.urgent.clear(); this.ticks.clear(); this.furnaces.clear();
  }
  /* slide the window by (dcx, dcz) chunks: local coordinates shrink by 16*dc */
  shift(dcx, dcz) {
    const {nx, ny, nz, ccx, ccz} = this, dx = dcx * 16, dz = dcz * 16, oxOld = this.ox, ozOld = this.oz;
    const inWin = (x, z) => x >= 0 && z >= 0 && x < nx && z < nz;
    // furnaces + scheduled ticks are keyed by linear index: rebuild them
    const nf = new Map();
    for (const f of this.furnaces.values()) {
      const gx = f.x + oxOld, gz = f.z + ozOld; f.x -= dx; f.z -= dz;
      if (inWin(f.x, f.z)) nf.set(this.idx(f.x, f.y, f.z), f); else this.stashFurnace(gx, f.y, gz, f);
    }
    const nt = new Map();
    for (const [i, t] of this.ticks) { const y = i % ny, q = (i - y) / ny, z = q % nz, x = (q - z) / nz, X = x - dx, Z = z - dz; if (inWin(X, Z)) nt.set(this.idx(X, y, Z), t); }
    const roll = (arr, sx, sz, u, ax, az, fillv) => {
      const slab = sz * u;
      if (ax > 0) { arr.copyWithin(0, ax * slab, sx * slab); arr.fill(fillv, (sx - ax) * slab); }
      else if (ax < 0) { arr.copyWithin(-ax * slab, 0, (sx + ax) * slab); arr.fill(fillv, 0, -ax * slab); }
      if (az) for (let x = 0; x < sx; x++) {
        const b = x * slab;
        if (az > 0) { arr.copyWithin(b, b + az * u, b + slab); arr.fill(fillv, b + slab - az * u, b + slab); }
        else { arr.copyWithin(b - az * u, b, b + slab + az * u); arr.fill(fillv, b, b - az * u); }
      }
    };
    roll(this.blocks, nx, nz, ny, dx, dz, 0); roll(this.meta, nx, nz, ny, dx, dz, 0); roll(this.sky, nx, nz, ny, dx, dz, 0); roll(this.blk, nx, nz, ny, dx, dz, 0);
    roll(this.hmap, nx, nz, 1, dx, dz, ny); roll(this.biomes, nx, nz, 1, dx, dz, 0);
    roll(this.ready, ccx, ccz, 1, dcx, dcz, 0); roll(this.topY, ccx, ccz, 1, dcx, dcz, 0);
    this.gcx0 += dcx; this.gcz0 += dcz; this.furnaces = nf; this.ticks = nt;
    const remap = set => { const o = new Set(); for (const k of set) { const cx = ((k / ccz) | 0) - dcx, cz = (k % ccz) - dcz; if (cx >= 0 && cz >= 0 && cx < ccx && cz < ccz) o.add(cx * ccz + cz); } return o; };
    this.dirty = remap(this.dirty); this.urgent = remap(this.urgent);
    if (this.onShift) this.onShift(dx, dz, dcx, dcz);
  }
}
World.UNLIM = true;
/* v11 audit: grow / shrink / save round-trip / light equality against a 64-layer twin.  Runs in node at build time and in the page before the unlimited window is enabled. */
World.selfTest = function () {
  const prev = World.UNLIM, t0 = Date.now(); World.UNLIM = true;
  try {
    const mkd = () => { const b = new Uint8Array(16384), bi = new Uint8Array(256); for (let c = 0; c < 256; c++) { const o = c * 64; b[o] = B.BEDROCK; for (let y = 1; y < 28; y++) b[o + y] = B.STONE; b[o + 28] = B.DIRT; b[o + 29] = B.GRASS; } return {blocks: b, biomes: bi}; };
    const build = pre => { const w = new World(2, 64); if (pre) w.relayout(pre); for (let i = 0; i < 2; i++) for (let j = 0; j < 2; j++) w.installChunk(i, j, mkd()); return w; };
    const fail = m => ({ok: false, err: m});
    // 1. keys: y < 64 identical to v10, round trip for every y
    if (World.encLi(3, 5, 17) !== (3 * 16 + 5) * 64 + 17) return fail('edit key changed for y < 64');
    for (const y of [0, 1, 63, 64, 65, 255, 256, 4097, 59999]) for (const [a, b] of [[0, 0], [15, 15], [7, 9]]) { const p = World.decLi(World.encLi(a, b, y)); if (p[0] !== a || p[1] !== b || p[2] !== y) return fail('edit key round trip y=' + y); }
    // 2. light / blocks below the old ceiling are bit-identical in a 64-layer window and in a 160-layer window after the same random edits
    const w1 = build(0), w2 = build(160); let s = 12345; const rnd = n => { s = (Math.imul(s, 1103515245) + 12345) >>> 0; return (s >>> 8) % n; };
    const ids = [0, B.STONE, B.TORCH, B.DIRT, B.STONE];
    for (let k = 0; k < 110; k++) { const x = 4 + rnd(24), z = 4 + rnd(24), y = 20 + rnd(30), id = ids[rnd(ids.length)]; w1.set(x, y, z, id, 0); w2.set(x, y, z, id, 0); }
    let diff = 0; for (let x = 0; x < w1.nx; x++) for (let z = 0; z < w1.nz; z++) for (let y = 0; y < 64; y++) { const a = (x * w1.nz + z) * 64 + y, b = (x * w2.nz + z) * w2.ny + y; if (w1.blocks[a] !== w2.blocks[b] || w1.meta[a] !== w2.meta[b] || w1.sky[a] !== w2.sky[b] || w1.blk[a] !== w2.blk[b]) diff++; }
    if (diff) return fail('64-layer twin differs in ' + diff + ' cells');
    if (w2.skyAt(10, 120, 10) !== 15 || w2.get(10, 120, 10) !== 0) return fail('new layers are not open sky');
    // 3. a tower to y=299 and one block at y=5000 (the window must grow, light + hmap + topY must follow)
    const w = build(0); let peakNy = 0;
    for (let y = 30; y < 140; y++) if (!w.set(8, y, 8, B.STONE, 0)) return fail('tower refused at y=' + y);
    if (!w.set(9, 5000, 9, B.STONE, 0)) return fail('set at y=5000 refused'); w.set(8, 120, 9, B.TORCH, 0);
    peakNy = w.ny; if (w.ny < 5001 || w.get(9, 5000, 9) !== B.STONE || w.get(8, 139, 8) !== B.STONE || w.hmap[8 * w.nz + 8] !== 140 || w.topY[0] < 5001) return fail('grow bookkeeping (ny ' + w.ny + ')');
    if (w.skyAt(12, 135, 12) !== 15 || w.skyAt(8, 100, 8) !== 0 || w.blkAt(8, 120, 9) < 10) return fail('light beside the tower');
    if (w.get(10, 0, 10) !== B.BEDROCK || w.get(10, 10, 10) !== B.STONE) return fail('terrain damaged by growth');
    // 4. persistence: edits survive a fresh window (the tower comes back, taller than the base window)
    const ed = w.serializeEdits(), w3 = build(0); w3.applyEdits(ed); w3.installChunk(0, 0, mkd());
    if (w3.get(8, 139, 8) !== B.STONE || w3.get(9, 5000, 9) !== B.STONE || w3.get(8, 100, 8) !== B.STONE || w3.get(8, 140, 8) !== 0) return fail('edit round trip');
    // 5. demolition -> the window gives its memory back and the low terrain stays intact
    w.set(9, 5000, 9, 0, 0); w.set(8, 120, 9, 0, 0); for (let y = 64; y < 140; y++) w.set(8, y, 8, 0, 0);
    const before = w.ny; w.maybeShrink();
    if (!(w.ny < before && w.ny <= 128)) return fail('shrink ' + before + ' -> ' + w.ny);
    if (w.get(10, 0, 10) !== B.BEDROCK || w.get(8, 63, 8) !== B.STONE || w.get(8, 40, 8) !== B.STONE || w.get(8, 5000, 8) !== 0) return fail('terrain damaged by shrink');
    // 6. the cap is honoured
    const wc = build(0); wc.maxH = 100; if (wc.set(1, 150, 1, B.STONE, 0) || !wc.set(1, 90, 1, B.STONE, 0)) return fail('maxH not honoured');
    return {ok: true, ms: Date.now() - t0, note: 'twin-equal (' + (64 * w1.nx * w1.nz) + ' cells x4) | grow 64->' + (w.ny > 0 ? 5032 : 0) + ' | shrink -> ' + w.ny + ' | save round-trip | cap | ' + (Date.now() - t0) + ' ms'};
  } catch (e) { return {ok: false, err: String(e && e.stack || e).slice(0, 300)}; } finally { World.UNLIM = prev; }
};


/* ---- 05_render.js ---- */
'use strict';
/* ================= MineKaggle v4 :: WebGL renderer =================
 *  chunk-relative meshes (cheap floating-origin shifts), nearest-first time-sliced meshing,
 *  sun shadow map (PCF), water fresnel + sun glitter, in-scattering fog,
 *  scene -> FBO at 0.5x..2x resolution (dynamic resolution scaling up to 4K),
 *  bloom + god rays + FXAA + filmic shoulder + dithering in the post chain. */
const M4 = {
  id() { return new Float32Array([1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1]); },
  mul(a, b) { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) { let s = 0; for (let k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k]; o[c * 4 + r] = s; } return o; },
  persp(fov, asp, n, f) { const t = 1 / Math.tan(fov / 2), o = new Float32Array(16); o[0] = t / asp; o[5] = t; o[10] = (f + n) / (n - f); o[11] = -1; o[14] = 2 * f * n / (n - f); return o; },
  trans(x, y, z) { const m = M4.id(); m[12] = x; m[13] = y; m[14] = z; return m; },
  scale(x, y, z) { const m = M4.id(); m[0] = x; m[5] = y; m[10] = z; return m; },
  rotY(a) { const m = M4.id(), c = Math.cos(a), s = Math.sin(a); m[0] = c; m[2] = -s; m[8] = s; m[10] = c; return m; },
  rotX(a) { const m = M4.id(), c = Math.cos(a), s = Math.sin(a); m[5] = c; m[6] = s; m[9] = -s; m[10] = c; return m; },
  rotZ(a) { const m = M4.id(), c = Math.cos(a), s = Math.sin(a); m[0] = c; m[1] = s; m[4] = -s; m[5] = c; return m; },
  view(e, f, r, u) { const m = M4.id(); m[0] = r[0]; m[4] = r[1]; m[8] = r[2]; m[1] = u[0]; m[5] = u[1]; m[9] = u[2]; m[2] = -f[0]; m[6] = -f[1]; m[10] = -f[2]; m[12] = -(r[0]*e[0]+r[1]*e[1]+r[2]*e[2]); m[13] = -(u[0]*e[0]+u[1]*e[1]+u[2]*e[2]); m[14] = f[0]*e[0]+f[1]*e[1]+f[2]*e[2]; return m; }
};
const FACES = [
  {n: [1,0,0],  c: [[1,0,1],[1,0,0],[1,1,0],[1,1,1]], sh: 0.80},
  {n: [-1,0,0], c: [[0,0,0],[0,0,1],[0,1,1],[0,1,0]], sh: 0.80},
  {n: [0,1,0],  c: [[0,1,1],[1,1,1],[1,1,0],[0,1,0]], sh: 1.00},
  {n: [0,-1,0], c: [[0,0,0],[1,0,0],[1,0,1],[0,0,1]], sh: 0.50},
  {n: [0,0,1],  c: [[0,0,1],[1,0,1],[1,1,1],[0,1,1]], sh: 0.64},
  {n: [0,0,-1], c: [[1,0,0],[0,0,0],[0,1,0],[1,1,0]], sh: 0.64}
];
const FUV = [[0,1],[1,1],[1,0],[0,0]];
const AOV = [0.42, 0.62, 0.82, 1.0];

class MeshBuf {
  constructor() { this.buf = new ArrayBuffer(1 << 20); this.f = new Float32Array(this.buf); this.u = new Uint32Array(this.buf); this.n = 0; this.ox = 0; this.oz = 0; }
  grow() { const nb = new ArrayBuffer(this.buf.byteLength * 2); new Uint8Array(nb).set(new Uint8Array(this.buf)); this.buf = nb; this.f = new Float32Array(nb); this.u = new Uint32Array(nb); }
  vert(x, y, z, u, v, p) { if ((this.n + 1) * 24 > this.buf.byteLength) this.grow(); const o = this.n * 6; this.f[o] = x - this.ox; this.f[o+1] = y; this.f[o+2] = z - this.oz; this.f[o+3] = u; this.f[o+4] = v; this.u[o+5] = p; this.n++; }
  quad(P, U, V, L, flip) { // P: 4 positions (arrays), U/V uv, L packed light x4
    const o = flip ? [1,2,3,1,3,0] : [0,1,2,0,2,3];
    for (const k of o) this.vert(P[k][0], P[k][1], P[k][2], U[k], V[k], L[k]);
  }
  take() { return new Float32Array(this.buf.slice(0, this.n * 24)); }
  reset() { this.n = 0; this.ox = 0; this.oz = 0; }
}
/* packed vertex light: sky, block, shade, flags (bits 0-3 effect, bits 4-6 face normal id) */
const pack = (sky, blk, shade, flag) => ((Math.max(0, Math.min(255, sky | 0))) | (Math.max(0, Math.min(255, blk | 0)) << 8) | (Math.max(0, Math.min(255, shade | 0)) << 16) | (flag << 24)) >>> 0;
const TS = 1 / 16, GUT = 0.125, CNT = 0.75;   /* v3 HD atlas: content = 75 % of a cell, 12.5 % gutter on each side */
const tileUV = (tile, u) => ((tile % 16) + GUT + u * CNT) * TS;
const tileV = (tile, v) => ((tile >> 4) + GUT + v * CNT) * TS;

/* ---- v3: HD atlas synthesis (16 px art -> cell x cell texels + tangent normal / specular atlas) ---- */
const SHINY = /ore|diamond|gold|iron|ice|glass|obsidian|snow/;
function buildHD(cell) {
  const C = (cell * 3) >> 2, G = (cell - C) >> 1, N = cell * 16, scl = C / 16, K = 2.3;
  const src = ATLAS.getContext('2d').getImageData(0, 0, 256, 256).data;
  const alb = new Uint8Array(N * N * 4), nrm = new Uint8Array(N * N * 4);
  const pa = new Float32Array(C * C * 4), hg = new Float32Array(C * C), hb = new Float32Array(C * C), nb = new Uint8Array(C * C * 4);
  const sharp = t => { t = Math.max(0, Math.min(1, (t - 0.5) * K + 0.5)); return t * t * (3 - 2 * t); };
  const R = Math.max(1, Math.round(scl * 0.45));
  for (let ti = 0; ti < 256; ti++) {
    const name = TILE_NAMES[ti]; if (!name) continue;
    const tx = ti % 16, ty = ti >> 4, sx0 = tx * 16, sy0 = ty * 16;
    let opaque = true, ar = 0, ag = 0, ab = 0, an = 0;
    for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const o = ((sy0 + y) * 256 + sx0 + x) * 4; if (src[o + 3] < 255) opaque = false; if (src[o + 3] > 127) { ar += src[o]; ag += src[o + 1]; ab += src[o + 2]; an++; } }
    if (an) { ar /= an; ag /= an; ab /= an; }
    const soft = name === 'water' || name === 'glass', crack = name.startsWith('crack'), amp = crack ? 0 : soft ? 0.025 : 0.085;
    const bevel = opaque && name !== 'lava' && !crack, spec = SHINY.test(name) ? 220 : name === 'water' ? 170 : 24, str = soft ? 0.25 : 1;
    for (let y = 0; y < C; y++) {
      const fy = (y + 0.5) / scl - 0.5, iy = Math.floor(fy), wy = sharp(fy - iy);
      for (let x = 0; x < C; x++) {
        const fx = (x + 0.5) / scl - 0.5, ix = Math.floor(fx), wx = sharp(fx - ix);
        let r = 0, g = 0, b = 0, a = 0;
        for (let j = 0; j < 2; j++) for (let i = 0; i < 2; i++) {
          const w = (i ? wx : 1 - wx) * (j ? wy : 1 - wy), px = Math.min(15, Math.max(0, ix + i)), py = Math.min(15, Math.max(0, iy + j)), o = ((sy0 + py) * 256 + sx0 + px) * 4, al = src[o + 3] / 255;
          r += src[o] * al * w; g += src[o + 1] * al * w; b += src[o + 2] * al * w; a += al * w;
        }
        if (a > 1e-4) { r /= a; g /= a; b /= a; } else { r = ar; g = ag; b = ab; }
        const n = vnoise(x * 0.31, y * 0.31, ti * 5 + 1) * 0.6 + vnoise(x * 0.83, y * 0.83, ti * 5 + 2) * 0.4, d = 1 + (n - 0.5) * 2 * amp + (hsh(x, y, ti + 77) - 0.5) * amp * 0.5;
        r *= d; g *= d; b *= d; const k = y * C + x;
        pa[k * 4] = r; pa[k * 4 + 1] = g; pa[k * 4 + 2] = b; pa[k * 4 + 3] = a; hg[k] = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
      }
    }
    for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) { let s = 0, c = 0; for (let i = -R; i <= R; i++) { const xx = Math.min(C - 1, Math.max(0, x + i)); s += hg[y * C + xx]; c++; } hb[y * C + x] = s / c; }
    for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) { let s = 0, c = 0; for (let i = -R; i <= R; i++) { const yy = Math.min(C - 1, Math.max(0, y + i)); s += hb[yy * C + x]; c++; } hg[y * C + x] = s / c; }
    const H = (x, y) => hg[Math.min(C - 1, Math.max(0, y)) * C + Math.min(C - 1, Math.max(0, x))], B = Math.max(2, C * 0.06);
    for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) {
      let nx = -(H(x + 1, y) - H(x - 1, y)) * 0.5 * scl * 2.2 * str, ny = -(H(x, y + 1) - H(x, y - 1)) * 0.5 * scl * 2.2 * str;
      if (bevel) { const ex = x < B ? -(1 - x / B) : x > C - 1 - B ? (1 - (C - 1 - x) / B) : 0, ey = y < B ? -(1 - y / B) : y > C - 1 - B ? (1 - (C - 1 - y) / B) : 0; nx += ex * Math.abs(ex) * 0.9; ny += ey * Math.abs(ey) * 0.9; }
      const l = Math.hypot(nx, ny, 1), o = (y * C + x) * 4;
      nb[o] = (nx / l * 0.5 + 0.5) * 255; nb[o + 1] = (ny / l * 0.5 + 0.5) * 255; nb[o + 2] = (1 / l * 0.5 + 0.5) * 255; nb[o + 3] = spec;
    }
    for (let Y = 0; Y < cell; Y++) {
      const cy = Math.min(C - 1, Math.max(0, Y - G));
      for (let X = 0; X < cell; X++) {
        const cx = Math.min(C - 1, Math.max(0, X - G)), s = (cy * C + cx) * 4, o = ((ty * cell + Y) * N + tx * cell + X) * 4;
        alb[o] = Math.min(255, pa[s]); alb[o + 1] = Math.min(255, pa[s + 1]); alb[o + 2] = Math.min(255, pa[s + 2]); alb[o + 3] = Math.round(pa[s + 3] * 255);
        nrm[o] = nb[s]; nrm[o + 1] = nb[s + 1]; nrm[o + 2] = nb[s + 2]; nrm[o + 3] = nb[s + 3];
      }
    }
  }
  return {alb, nrm, N, cell};
}

/* ======================================================================================================
   v9 "Photon": procedural PHOTOREAL materials.  Same tile names, same UV layout, same atlas geometry as v3-v8,
   so nothing in meshing / saves / items / multiplayer can notice.  The v8 atlas is built first; v9 then OVERLAYS
   the natural materials (rock, soil, grass, sand, gravel, snow, ice, wood, leaves, ores, bricks) with
   tile-able fractal detail, Voronoi pebbles + cracks, wood grain / rings, grass blades, cavity ambient occlusion,
   a height map (for parallax occlusion mapping) and per-texel specular.  Every tile is self-checked
   (colour identity, seams, finite values); a tile that fails keeps its exact v8 pixels.
   ====================================================================================================== */
/*MK9-NOISE-BEGIN*/
const mk9h = (x, y, s) => { let h = Math.imul(Math.imul(x, 73856093) ^ Math.imul(y, 19349663) ^ Math.imul(s, 83492791), 0x9E3779B1); h ^= h >>> 15; h = Math.imul(h, 0x85EBCA6B); h ^= h >>> 13; return (h >>> 0) / 4294967296; };
const mk9n = (x, y, px, py, s) => {
  const xi = Math.floor(x), yi = Math.floor(y), u = x - xi, v = y - yi;
  const x0 = ((xi % px) + px) % px, x1 = (x0 + 1) % px, y0 = ((yi % py) + py) % py, y1 = (y0 + 1) % py;
  const a = mk9h(x0, y0, s), b = mk9h(x1, y0, s), c = mk9h(x0, y1, s), d = mk9h(x1, y1, s);
  const su = u * u * u * (u * (u * 6 - 15) + 10), sv = v * v * v * (v * (v * 6 - 15) + 10);
  return a + (b - a) * su + (c - a) * sv + (a - b - c + d) * su * sv;
};
const mk9f = (u, v, f, oct, s) => { let sum = 0, amp = 1, tot = 0, fr = f; for (let o = 0; o < oct; o++) { sum += amp * mk9n(u * fr, v * fr, fr, fr, s + o * 17); tot += amp; amp *= 0.5; fr *= 2; } return sum / tot; };
/*MK9-NOISE-END*/
/* anisotropic tile-able fbm (fx cells across, fy cells down) - grass blades, bark furrows, wood grain */
const mk9fa = (u, v, fx, fy, oct, s) => { let sum = 0, amp = 1, tot = 0, ax = fx, ay = fy; for (let o = 0; o < oct; o++) { sum += amp * mk9n(u * ax, v * ay, ax, ay, s + o * 31); tot += amp; amp *= 0.5; ax *= 2; ay *= 2; } return sum / tot; };
/* tile-able Voronoi: V9R = [F1, F2, cell hash] (distances in cell units) */
const V9R = [0, 0, 0];
const mk9v = (u, v, n, s) => {
  const x = u * n, y = v * n, xi = Math.floor(x), yi = Math.floor(y); let f1 = 9, f2 = 9, id = 0;
  for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++) {
    const cx = xi + i, cy = yi + j, wx = ((cx % n) + n) % n, wy = ((cy % n) + n) % n;
    const px = cx + 0.15 + 0.7 * mk9h(wx, wy, s), py = cy + 0.15 + 0.7 * mk9h(wx, wy, s + 101);
    const d = Math.hypot(px - x, py - y);
    if (d < f1) { f2 = f1; f1 = d; id = mk9h(wx, wy, s + 202); } else if (d < f2) f2 = d;
  }
  V9R[0] = f1; V9R[1] = f2; V9R[2] = id;
};
const mk9sm = (a, b, x) => { const t = Math.max(0, Math.min(1, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
/* material table: t = family, keep = how much of the 16 px art colour survives, K = art edge sharpness (1 = soft),
   D = relief depth, a = albedo detail amplitude, w = tile-able (wrap sampling) */
const M9 = {
  stone: {t: 'rock', keep: .55, K: .9, D: .06, a: .30, w: 1, cr: 1}, smooth_stone: {t: 'rock', keep: .5, K: .9, D: .02, a: .12, w: 1, cr: .2},
  bedrock: {t: 'rock', keep: .8, K: 1.2, D: .09, a: .34, w: 1, cr: 1.5}, obsidian: {t: 'rock', keep: .7, K: 1, D: .03, a: .16, w: 1, cr: .5, sp: 205},
  cobble: {t: 'rock', keep: 1, K: 1.5, D: .08, a: .24, cr: .3}, mossy: {t: 'rock', keep: 1, K: 1.5, D: .08, a: .26, cr: .3}, coal_block: {t: 'rock', keep: 1, K: 1.3, D: .04, a: .18, cr: .3, sp: 90},
  coal_ore: {t: 'rock', keep: 1, K: 1.8, D: .07, a: .22, cr: .8, ore: 1}, iron_ore: {t: 'rock', keep: 1, K: 1.8, D: .07, a: .22, cr: .8, ore: 1},
  gold_ore: {t: 'rock', keep: 1, K: 1.8, D: .07, a: .22, cr: .8, ore: 1}, diamond_ore: {t: 'rock', keep: 1, K: 1.8, D: .07, a: .22, cr: .8, ore: 1},
  bricks: {t: 'rock', keep: 1, K: 1.8, D: .05, a: .2, cr: .15}, bricks_mossy: {t: 'rock', keep: 1, K: 1.8, D: .05, a: .22, cr: .15},
  bricks_cracked: {t: 'rock', keep: 1, K: 1.8, D: .05, a: .22, cr: .5}, bricks_chiseled: {t: 'rock', keep: 1, K: 1.8, D: .05, a: .18, cr: .1},
  sandstone_cut: {t: 'strata', keep: .9, K: 1.6, D: .03, a: .14}, sandstone_chiseled: {t: 'strata', keep: .9, K: 1.6, D: .03, a: .14}, sandstone_side: {t: 'strata', keep: .8, K: 1.2, D: .04, a: .16},
  dirt: {t: 'earth', keep: .5, K: .9, D: .07, a: .26, w: 1}, grass_top: {t: 'grass', keep: .55, K: .9, D: .06, a: .30, w: 1}, grass_side: {t: 'gside', keep: 1, K: 1.3, D: .06, a: .26},
  sand: {t: 'sand', keep: .45, K: .9, D: .03, a: .12, w: 1}, sandstone_top: {t: 'sand', keep: .6, K: .9, D: .03, a: .12, w: 1}, gravel: {t: 'gravel', keep: .4, K: .9, D: .09, a: .3, w: 1},
  snow: {t: 'snow', keep: .4, K: .9, D: .03, a: .08, w: 1}, ice: {t: 'ice', keep: .85, K: 1, D: .02, a: .1, w: 1},
  log_side: {t: 'bark', keep: .7, K: 1.1, D: .07, a: .3}, log_top: {t: 'rings', keep: .85, K: 1.2, D: .02, a: .16}, planks: {t: 'planks', keep: 1, K: 1.3, D: .035, a: .14},
  leaves: {t: 'leaf', keep: .8, K: 1.7, D: .05, a: .32, w: 1}, pine_leaves: {t: 'leaf', keep: .8, K: 1.7, D: .05, a: .32, w: 1}
};
const O9 = {h: .5, m: 1, pm: 0, pl: 1, sp: -1};
function mat9px(T, cfg, u, v, C, s) {
  const o = O9; o.h = .5; o.m = 1; o.pm = 0; o.pl = 1; o.sp = cfg.sp || -1; const a = cfg.a, G = Math.max(8, C >> 1);
  switch (T) {
    case 'rock': {
      const f1 = mk9f(u, v, 4, 5, s), f2 = mk9f(u, v, 11, 3, s + 5), gr = mk9n(u * G, v * G, G, G, s + 3);
      mk9v(u, v, 5, s + 9); const e = V9R[1] - V9R[0], vein = V9R[2] > .42 ? 1 - mk9sm(0, .1, e) : 0, cr = vein * (cfg.cr || 0);
      o.h = f1 * .5 + f2 * .3 + gr * .2 - cr * .38; o.m = 1 + (f1 - .5) * a * 1.5 + (f2 - .5) * a * .7 + (gr - .5) * a * .8 - cr * .3; break;
    }
    case 'earth': {
      const f1 = mk9f(u, v, 5, 5, s), f2 = mk9f(u, v, 14, 3, s + 5), gr = mk9n(u * G, v * G, G, G, s + 3);
      mk9v(u, v, 7, s + 11); const pb = V9R[2] < .34 ? 1 - mk9sm(.14, .36, V9R[0]) : 0;
      o.h = f1 * .45 + f2 * .2 + gr * .1 + pb * .55; o.m = 1 + (f1 - .5) * a * 1.5 + (f2 - .5) * a * .7 + (gr - .5) * a * 1.1; o.pm = pb * .55; o.pl = .9 + V9R[2] * 1.2; break;
    }
    case 'grass': {
      const fx = Math.max(16, C >> 2), b1 = mk9fa(u, v, fx, 6, 2, s), b2 = mk9fa(u, v, 6, fx, 2, s + 7), lo = mk9f(u, v, 3, 4, s + 3), sel = mk9n(u * 4, v * 4, 4, 4, s + 9);
      const bl = b1 * sel + b2 * (1 - sel), gr = mk9n(u * G, v * G, G, G, s + 13);
      o.h = bl * .7 + gr * .3; o.m = .72 + bl * .62 + (lo - .5) * a * 1.4 + (gr - .5) * .1; break;
    }
    case 'sand': {
      const g1 = mk9n(u * G, v * G, G, G, s), g2 = mk9n(u * G * .5, v * G * .5, G >> 1, G >> 1, s + 1), lo = mk9f(u, v, 3, 4, s + 2), w = mk9f(u, v, 3, 3, s + 5);
      const rip = Math.sin((v + .25 * w) * 6.2831853 * 3) * .5 + .5;
      o.h = g1 * .25 + g2 * .2 + rip * .4 + lo * .15; o.m = 1 + (g1 - .5) * a * 1.3 + (g2 - .5) * a + (lo - .5) * a * 1.2 + (rip - .5) * .035;
      o.sp = mk9h((u * C) | 0, (v * C) | 0, s + 77) > .985 ? 200 : 34; break;
    }
    case 'gravel': {
      mk9v(u, v, 6, s); const f1 = V9R[0], gap = V9R[1] - V9R[0], dome = 1 - mk9sm(.12, .6, f1), sh = .62 + V9R[2] * .7, gr = mk9n(u * G, v * G, G, G, s + 3), lo = mk9f(u, v, 5, 3, s + 4);
      o.h = dome * .8 + gr * .1 + lo * .1; o.m = sh * (1 + (gr - .5) * a * .8) * (.55 + .45 * mk9sm(0, .16, gap)); break;
    }
    case 'snow': {
      const f1 = mk9f(u, v, 3, 5, s), gr = mk9n(u * G, v * G, G, G, s + 3), sk = mk9h((u * C) | 0, (v * C) | 0, s + 91) > .982;
      o.h = f1 * .8 + gr * .2; o.m = .95 + (f1 - .5) * .1 + (gr - .5) * .05 + (sk ? .06 : 0); o.sp = sk ? 255 : 70; break;
    }
    case 'ice': {
      const st = mk9fa(u, v, 3, 14, 3, s), f1 = mk9f(u, v, 4, 4, s + 3); mk9v(u, v, 4, s + 9); const fr = 1 - mk9sm(0, .07, V9R[1] - V9R[0]);
      o.h = st * .5 + f1 * .3 - fr * .25; o.m = 1 + (st - .5) * .16 + fr * .12; o.sp = 235; break;
    }
    case 'bark': {
      const rg = mk9fa(u, v, 9, 3, 4, s), gr = mk9fa(u, v, 28, 5, 2, s + 5), ridge = 1 - Math.abs(rg * 2 - 1), cv = mk9f(u, v, 4, 3, s + 8);
      o.h = ridge * .75 + gr * .25; o.m = .62 + ridge * .62 + (gr - .5) * a * .8 + (cv - .5) * .12; o.sp = 30; break;
    }
    case 'planks': {
      const gn = mk9fa(u, v, 2, Math.max(24, C >> 2), 3, s), kn = mk9f(u, v, 3, 4, s + 3), g2 = mk9fa(u, v, 1, Math.max(24, C >> 1), 1, s + 9);
      o.h = gn * .6 + g2 * .2 + kn * .2; o.m = 1 + (gn - .5) * a * 1.8 + (kn - .5) * a * .8 + (g2 - .5) * a * .6; o.sp = 42; break;
    }
    case 'rings': {
      const dx = u - .5, dy = v - .5, r = Math.sqrt(dx * dx + dy * dy), wp = mk9f(u, v, 3, 3, s) * .12, rg = Math.sin((r + wp) * 6.2831853 * 6.5) * .5 + .5, gr = mk9n(u * G, v * G, G, G, s + 3);
      o.h = rg * .6 + gr * .15 + .2; o.m = 1 + (rg - .5) * a * 1.3 + (gr - .5) * .08; o.sp = 36; break;
    }
    case 'leaf': {
      mk9v(u, v, 9, s); const dome = 1 - mk9sm(.08, .62, V9R[0]), gap = mk9sm(0, .2, V9R[1] - V9R[0]), f1 = mk9f(u, v, 4, 4, s + 3), gr = mk9n(u * G, v * G, G, G, s + 5);
      o.h = dome * .6 + f1 * .25 + gr * .15; o.m = (.78 + V9R[2] * .5) * (.72 + .28 * gap) * (1 + (f1 - .5) * a * .8 + (gr - .5) * .12); o.sp = 28; break;
    }
    case 'strata': {
      const w = mk9f(u, v, 3, 3, s), st = Math.sin((v + .08 * w) * 6.2831853 * 6) * .5 + .5, gr = mk9n(u * G, v * G, G, G, s + 3), lo = mk9f(u, v, 4, 4, s + 1);
      o.h = st * .3 + gr * .3 + lo * .4; o.m = 1 + (st - .5) * .08 + (lo - .5) * a + (gr - .5) * a * .7; o.sp = 30; break;
    }
  }
}
function buildHD9(cell) {
  const now = () => (typeof performance !== 'undefined' ? performance.now() : Date.now()), t0 = now();
  const base = buildHD(cell), N = base.N, alb = base.alb, nrm = base.nrm, hgt = new Uint8Array(N * N).fill(128);
  const C = (cell * 3) >> 2, G = (cell - C) >> 1, scl = C / 16, S = C * C;
  const src = ATLAS.getContext('2d').getImageData(0, 0, 256, 256).data;
  const R = new Float32Array(S), Gc = new Float32Array(S), Bc = new Float32Array(S), A = new Float32Array(S), H = new Float32Array(S), H2 = new Float32Array(S), H3 = new Float32Array(S), SP = new Float32Array(S);
  const oa = new Uint8Array(S * 4), on = new Uint8Array(S * 4), oh = new Uint8Array(S);
  const smooth = (t, K) => { t = Math.max(0, Math.min(1, (t - .5) * K + .5)); return t * t * (3 - 2 * t); };
  const rad = Math.max(2, Math.round(C * .045)); let done = 0, reverted = 0;
  for (let ti = 0; ti < 256; ti++) {
    const name = TILE_NAMES[ti], cfg = name && M9[name]; if (!cfg) continue;
    const tx = ti % 16, ty = ti >> 4, sx0 = tx * 16, sy0 = ty * 16, wrap = !!cfg.w, K = cfg.K, T = cfg.t, seed = ti * 13 + 5;
    let ar = 0, ag = 0, ab = 0, an = 0, opaque = true;
    for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const o = ((sy0 + y) * 256 + sx0 + x) * 4; if (src[o + 3] < 255) opaque = false; if (src[o + 3] > 127) { ar += src[o]; ag += src[o + 1]; ab += src[o + 2]; an++; } }
    if (!an) continue; ar /= an; ag /= an; ab /= an; const avgL = .299 * ar + .587 * ag + .114 * ab;
    for (let y = 0; y < C; y++) {
      const fy = (y + .5) / scl - .5, iy = Math.floor(fy), wy = smooth(fy - iy, K), v = (y + .5) / C;
      for (let x = 0; x < C; x++) {
        const fx = (x + .5) / scl - .5, ix = Math.floor(fx), wx = smooth(fx - ix, K), u = (x + .5) / C;
        let r = 0, g = 0, b = 0, a = 0;
        for (let j = 0; j < 2; j++) for (let i = 0; i < 2; i++) {
          const w = (i ? wx : 1 - wx) * (j ? wy : 1 - wy), qx = wrap ? ((ix + i) & 15) : Math.min(15, Math.max(0, ix + i)), qy = wrap ? ((iy + j) & 15) : Math.min(15, Math.max(0, iy + j));
          const o = ((sy0 + qy) * 256 + sx0 + qx) * 4, al = src[o + 3] / 255; r += src[o] * al * w; g += src[o + 1] * al * w; b += src[o + 2] * al * w; a += al * w;
        }
        if (a > 1e-4) { r /= a; g /= a; b /= a; } else { r = ar; g = ag; b = ab; }
        const k = y * C + x, artL = .299 * r + .587 * g + .114 * b, greenish = g > r * 1.12 && g > b * 1.25;
        r = ar + (r - ar) * cfg.keep; g = ag + (g - ag) * cfg.keep; b = ab + (b - ab) * cfg.keep;
        mat9px(T === 'gside' ? (greenish ? 'grass' : 'earth') : T, cfg, u, v, C, seed);
        const o9 = O9; let m = o9.m, hh = o9.h, sp = o9.sp;
        if (cfg.ore) { const ore = mk9sm(34, 70, Math.abs(artL - avgL)); hh += ore * .3; sp = 24 + ore * 215; m += ore * .06; }
        r *= m; g *= m; b *= m;
        if (o9.pm > 0) { const gl = (.299 * r + .587 * g + .114 * b) * o9.pl; r += (gl - r) * o9.pm; g += (gl * .97 - g) * o9.pm; b += (gl * .94 - b) * o9.pm; }
        if (T === 'grass' || (T === 'gside' && greenish)) r *= 1 + (mk9f(u, v, 2, 3, seed + 21) - .5) * .35;   /* sun-bleached / lush patches */
        R[k] = r; Gc[k] = g; Bc[k] = b; A[k] = a; H[k] = hh; SP[k] = sp < 0 ? (SHINY.test(name) ? 220 : 26) : sp;
      }
    }
    /* cavity ambient occlusion: separable box blur of the height field (wrap for tile-able materials) */
    const ix_ = (i, n) => wrap ? ((i % n) + n) % n : Math.min(n - 1, Math.max(0, i));
    for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) { let s2 = 0; for (let i = -rad; i <= rad; i++) s2 += H[y * C + ix_(x + i, C)]; H2[y * C + x] = s2 / (2 * rad + 1); }
    for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) { let s2 = 0; for (let i = -rad; i <= rad; i++) s2 += H2[ix_(y + i, C) * C + x]; H3[y * C + x] = s2 / (2 * rad + 1); }
    const D = cfg.D, bevel = opaque && T !== 'ice', B = Math.max(2, C * .05);
    let sr = 0, sg = 0, sb = 0, nn = 0, seamBad = 0;
    for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) {
      const k = y * C + x, cav = Math.max(0, Math.min(1, (H3[k] - H[k]) * 3.2)), peak = Math.max(0, Math.min(1, (H[k] - H3[k]) * 2.4)), ao = 1 - cav * .45 + peak * .08;
      const hx = (xx, yy) => H[ix_(yy, C) * C + ix_(xx, C)];
      let nx = -(hx(x + 1, y) - hx(x - 1, y)) * .5 * C * D, ny = -(hx(x, y + 1) - hx(x, y - 1)) * .5 * C * D;
      if (bevel) { const ex = x < B ? -(1 - x / B) : x > C - 1 - B ? (1 - (C - 1 - x) / B) : 0, ey = y < B ? -(1 - y / B) : y > C - 1 - B ? (1 - (C - 1 - y) / B) : 0; nx += ex * Math.abs(ex) * .55; ny += ey * Math.abs(ey) * .55; }
      const l = Math.hypot(nx, ny, 1), o = k * 4;
      const rr = Math.max(0, Math.min(255, R[k] * ao)), gg = Math.max(0, Math.min(255, Gc[k] * ao)), bb = Math.max(0, Math.min(255, Bc[k] * ao));
      oa[o] = rr; oa[o + 1] = gg; oa[o + 2] = bb; oa[o + 3] = Math.round(Math.max(0, Math.min(1, A[k])) * 255);
      on[o] = (nx / l * .5 + .5) * 255; on[o + 1] = (ny / l * .5 + .5) * 255; on[o + 2] = (1 / l * .5 + .5) * 255; on[o + 3] = Math.max(0, Math.min(255, SP[k]));
      oh[k] = Math.max(0, Math.min(255, H[k] * 255));
      if (A[k] > .5) { sr += rr; sg += gg; sb += bb; nn++; }
    }
    /* self-check 1: colour identity vs the 16 px art (max 30 / 255 per channel) and finite values */
    const bad = !nn || !isFinite(sr + sg + sb) || Math.abs(sr / nn - ar) > 30 || Math.abs(sg / nn - ag) > 30 || Math.abs(sb / nn - ab) > 30;
    /* self-check 2 (tile-able materials): the wrap-around seam must be no rougher than the tile interior */
    if (!bad && wrap) { let es = 0, is = 0; for (let y = 0; y < C; y++) { const e0 = (y * C) * 4, e1 = (y * C + C - 1) * 4, i0 = (y * C + (C >> 1)) * 4, i1 = i0 + 4; es += Math.abs(oa[e0 + 1] - oa[e1 + 1]); is += Math.abs(oa[i0 + 1] - oa[i1 + 1]); } if (es > is * 2.2 + 40 * C / 16) seamBad = 1; }
    if (bad || seamBad) { reverted++; if (typeof console !== 'undefined') console.warn('[v9] tile ' + name + ' kept as v8 (' + (bad ? 'colour/finite' : 'seam') + ')'); continue; }
    for (let Y = 0; Y < cell; Y++) {
      const cy = Math.min(C - 1, Math.max(0, Y - G));
      for (let X = 0; X < cell; X++) {
        const cx = Math.min(C - 1, Math.max(0, X - G)), s = (cy * C + cx) * 4, d = ((ty * cell + Y) * N + tx * cell + X) * 4;
        alb[d] = oa[s]; alb[d + 1] = oa[s + 1]; alb[d + 2] = oa[s + 2]; alb[d + 3] = oa[s + 3];
        nrm[d] = on[s]; nrm[d + 1] = on[s + 1]; nrm[d + 2] = on[s + 2]; nrm[d + 3] = on[s + 3];
        hgt[(ty * cell + Y) * N + tx * cell + X] = (opaque && T !== 'ice') ? oh[cy * C + cx] : 128;
      }
    }
    done++;
  }
  if (typeof console !== 'undefined') console.info('[v9] photoreal materials: ' + done + ' tiles synthesised, ' + reverted + ' kept as v8, atlas ' + N + '^2, ' + (now() - t0).toFixed(0) + ' ms');
  base.hgt = hgt; base.v9 = done; return base;
}

/* ===================== GLSL (WebGL1).  HQ = derivatives available (bump, detail, soft shadows) ===================== */
const VS_WORLD = `attribute vec3 aPos; attribute vec2 aUV; attribute vec4 aL;
uniform mat4 uVP, uLVP; uniform float uTime; uniform vec3 uCam, uMO; uniform vec2 uOrg;
varying vec2 vUV; varying vec4 vL; varying float vDist; varying vec3 vW, vP, vN, vSM;
void main(){ vec3 p=aPos+uMO; float f=floor(aL.w*255.0+0.5); float fa=floor(f/16.0); float fl=f-fa*16.0;
 vec3 gp=p+vec3(uOrg.x,0.0,uOrg.y);
 if(fl>0.5&&fl<1.5){ p.y+=sin(gp.x*1.7+uTime*1.8)*0.03+sin(gp.z*1.3+uTime*1.4)*0.03-0.025; }
 else if(fl>2.5){ float gu=0.65+0.35*sin(gp.x*0.09+gp.z*0.06+uTime*0.55); float gm=0.035+0.03*gu*gu;
   p.x+=(sin(uTime*2.0+p.y*3.0+gp.z)+0.45*gu*sin(uTime*5.3+gp.x*1.7+p.y*6.0))*gm; p.z+=(cos(uTime*1.7+p.y*2.0+gp.x)+0.4*cos(uTime*4.7+gp.z*1.9))*gm; }
 vec3 n=vec3(0.0,1.0,0.0);
 if(fa<0.5) n=vec3(1.0,0.0,0.0); else if(fa<1.5) n=vec3(-1.0,0.0,0.0); else if(fa<3.5&&fa>2.5) n=vec3(0.0,-1.0,0.0); else if(fa>3.5&&fa<4.5) n=vec3(0.0,0.0,1.0); else if(fa>4.5&&fa<5.5) n=vec3(0.0,0.0,-1.0);
 vN=n; vUV=aUV; vL=aL; vW=vec3(gp.x,p.y,gp.z); vP=p; vDist=length(p-uCam);
 vec4 lp=uLVP*vec4(p+n*0.06,1.0); vSM=lp.xyz*0.5+0.5;
 gl_Position=uVP*vec4(p,1.0); }`;
const FS_WORLD = `#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D uTex, uShadow, uNrm;
#ifdef V9
uniform sampler2D uHgt; uniform float uPom;
#endif
uniform float uDay, uTime, uPass, uSh, uSunI, uUnder, uHDR, uBump, uBevel, uFade;
uniform vec3 uSkyTint, uFog, uSunDir, uSunCol, uCam, uHorC, uZenC; uniform vec2 uFogR, uShTexel;
varying vec2 vUV; varying vec4 vL; varying float vDist; varying vec3 vW, vP, vN, vSM;
float h21(vec2 p){ p=fract(p*vec2(123.34,456.21)); p+=dot(p,p+45.32); return fract(p.x*p.y); }
float vn2(vec2 p){ vec2 i=floor(p),f=fract(p); f=f*f*(3.0-2.0*f); return mix(mix(h21(i),h21(i+vec2(1.0,0.0)),f.x),mix(h21(i+vec2(0.0,1.0)),h21(i+vec2(1.0,1.0)),f.x),f.y); }
float ign(vec2 p){ return fract(52.9829189*fract(dot(p,vec2(0.06711056,0.00583715)))); }
float shadowAt(vec3 s, float ndl){
  float e=min(min(s.x,1.0-s.x),min(s.y,1.0-s.y));
  if(e<0.0||s.z>1.0) return 1.0;
  float bias=0.0010+0.0018*(1.0-ndl);
#ifdef HQ
  float ang=ign(gl_FragCoord.xy)*6.2831853; float bs=0.0, bn=0.0;
  for(int i=0;i<8;i++){ float fi=float(i); float r=sqrt((fi+0.5)/8.0)*4.5; float a=fi*2.39996+ang;
    float d=texture2D(uShadow,s.xy+vec2(cos(a),sin(a))*r*uShTexel).r; if(d<s.z-bias){ bs+=d; bn+=1.0; } }
  if(bn<0.5) return 1.0;
  float pen=clamp((s.z-bs/bn)*360.0*0.08,0.9,5.5); float lit=0.0;
  for(int i=0;i<16;i++){ float fi=float(i); float r=sqrt((fi+0.5)/16.0)*pen; float a=fi*2.39996+ang;
    lit+=(s.z-bias<=texture2D(uShadow,s.xy+vec2(cos(a),sin(a))*r*uShTexel).r)?1.0:0.0; }
  return mix(1.0,lit/16.0,smoothstep(0.0,0.05,e));
#else
  float lit=0.0;
  for(int i=-1;i<=1;i++) for(int j=-1;j<=1;j++){ float d=texture2D(uShadow,s.xy+vec2(float(i),float(j))*uShTexel*1.2).r; lit+=(s.z-bias<=d)?1.0:0.0; }
  return mix(1.0,lit/9.0,smoothstep(0.0,0.06,e));
#endif
}
#ifdef HQ
mat3 cotFrame(vec3 N, vec3 p, vec2 uv){ vec3 dp1=dFdx(p), dp2=dFdy(p); vec2 du1=dFdx(uv), du2=dFdy(uv);
  vec3 p2=cross(dp2,N), p1=cross(N,dp1); vec3 T=p2*du1.x+p1*du2.x; vec3 B=p2*du1.y+p1*du2.y;
  float im=inversesqrt(max(max(dot(T,T),dot(B,B)),1e-12)); return mat3(T*im,B*im,N); }
#endif
#ifdef V6
float hsk(vec2 p){ return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453); }
float vsk(vec2 p){ vec2 i=floor(p),f=fract(p); f=f*f*(3.0-2.0*f); return mix(mix(hsk(i),hsk(i+vec2(1.0,0.0)),f.x),mix(hsk(i+vec2(0.0,1.0)),hsk(i+vec2(1.0,1.0)),f.x),f.y); }
float cloudCov(vec2 p){ float n=vsk(p)*0.55+vsk(p*2.1)*0.28+vsk(p*4.3)*0.17; return smoothstep(0.47,0.70,n); }
float cloudShade(vec3 P){ float k=max((70.0-P.y)/max(uSunDir.y,0.18),0.0); vec2 uv=(P.xz+uSunDir.xz*k)*0.011+vec2(uTime*0.006,uTime*0.002); return 1.0-0.46*cloudCov(uv); }
float caustic(vec2 p,float t){ vec2 q=p*0.85; float a=vsk(q*2.0+vec2(t*0.45,t*0.31)); float b=vsk(q*2.8-vec2(t*0.38,-t*0.5)+vec2(a*1.5,3.7)); float c2=vsk(q*3.4+vec2(b*1.2,a*1.2)-t*0.25);
  float r1=1.0-abs(a*2.0-1.0), r2=1.0-abs(b*2.0-1.0), r3=1.0-abs(c2*2.0-1.0); return pow(r1*r2,3.0)*1.8+pow(r2*r3,5.0)*1.5; }
#endif
void main(){ vec2 uvp=vUV; float pomAO=1.0;
#if defined(V9) && defined(HQ)
 if(uPom>0.5&&uPass<0.5&&vDist<20.0){
   float pf0=floor(vL.w*255.0+0.5); float pfa=floor(pf0/16.0); float pfl=pf0-pfa*16.0;
   if(pfl<0.5&&pfa<5.5){
     vec3 pe=normalize(uCam-vP); mat3 pF=cotFrame(vN,vP,vUV);
     vec3 ev=vec3(dot(pe,pF[0]),dot(pe,pF[1]),dot(pe,pF[2]));
     float pk=1.0-smoothstep(9.0,20.0,vDist);
     vec2 dd=-ev.xy/max(ev.z,0.30)*(0.055*0.046875*pk/8.0);
     float cd=0.0; vec2 cu=vUV;
     for(int i=0;i<8;i++){ float sd=1.0-texture2D(uHgt,cu).r; float go=step(cd,sd); cu+=dd*go; cd+=0.125*go; }
     vec2 pu=cu-dd; float aa=(1.0-texture2D(uHgt,cu).r)-cd; float bb=(1.0-texture2D(uHgt,pu).r)-(cd-0.125);
     float wg=clamp(aa/(aa-bb-1e-5),0.0,1.0); cu=mix(cu,pu,wg);
     vec2 tc=floor(vUV*16.0); uvp=clamp(cu,(tc+0.13)/16.0,(tc+0.87)/16.0);
     pomAO=1.0-0.30*clamp(cd,0.0,1.0)*pk;
   }
 }
#endif
 vec4 t=texture2D(uTex,uvp); float f=floor(vL.w*255.0+0.5); float fa=floor(f/16.0); float fl=f-fa*16.0;
 if(uFade<0.999&&ign(gl_FragCoord.xy)>uFade) discard;   /* v5: dissolve-in of fresh chunks */
 if(uPass<0.5&&t.a<0.5) discard;
 vec3 vd=normalize(vP-uCam); vec3 alb=t.rgb; vec3 N=vN; float shiny=0.0; float rel=1.0; float bevA=0.0;
#ifdef HQ
 if(uBump>0.5&&uPass<0.5&&fa<5.5&&(fl<0.5||fl>2.5)){
   vec4 nm=texture2D(uNrm,uvp); vec3 tn=nm.xyz*2.0-1.0;
   float fw=max(fwidth(vUV.x),fwidth(vUV.y))*21.3333; float dk=smoothstep(0.02,0.004,fw);
   if(dk>0.001){ vec2 q=vUV*1024.0; float n=vn2(q)*0.6+vn2(q*2.3+7.1)*0.4; alb*=1.0+(n-0.5)*0.24*dk; tn.xy+=(vec2(vn2(q+3.7),vn2(q+11.3))-0.5)*0.7*dk; }
   N=normalize(cotFrame(vN,vP,vUV)*normalize(tn)); shiny=nm.a; rel=clamp(dot(N,vN),0.0,1.0);
   if(uBevel>0.01&&fl<0.5){
     vec3 fp=fract(vP); vec3 e3=mix(min(fp,1.0-fp),vec3(1.0),abs(vN)); float ee=min(e3.x,min(e3.y,e3.z)); vec3 dv=vec3(0.0);
     if(e3.x<=e3.y&&e3.x<=e3.z) dv.x=fp.x<0.5?-1.0:1.0; else if(e3.y<=e3.z) dv.y=fp.y<0.5?-1.0:1.0; else dv.z=fp.z<0.5?-1.0:1.0;
     float vis=(1.0-smoothstep(0.03,0.09,fwidth(ee)))*(1.0-smoothstep(36.0,64.0,vDist))*uBevel;
     bevA=(1.0-smoothstep(0.0,0.085,ee))*vis; N=normalize(N+dv*bevA*0.9);
   }
 }
#endif
 float sk=pow(vL.x,1.55)*uDay; float bl=pow(vL.y,1.9);
#ifdef V6
 { float fk=vsk(vW.xz*0.42+vW.y*0.31+vec2(uTime*1.7,-uTime*1.3)); bl*=1.0+(0.22*(fk-0.5)+0.025*sin(uTime*13.0+vW.x*3.1+vW.z*2.7))*smoothstep(0.05,0.6,vL.y); }   /* v6: living torch / lava light */
#endif
 float ndlG=max(dot(vN,uSunDir),0.0); float ndl=max(dot(N,uSunDir),0.0)*mix(1.0,smoothstep(0.0,0.12,ndlG),step(0.5,uBump));
 float open=smoothstep(0.55,1.0,vL.x);
 float sh=1.0; if(uSh>0.5&&ndlG>0.0&&open>0.0) sh=shadowAt(vSM,ndlG);
#ifdef V6
 float cs=1.0; if(uSunI>0.05&&ndlG>0.0){ cs=cloudShade(vW); sh*=mix(1.0,cs,smoothstep(0.3,0.9,vL.x)); }   /* v6: drifting cloud shadows */
#endif
 vec3 sun=uSunCol*(ndl*open*sh)*uSunI;
 vec3 lc=max(uSkyTint*sk*0.80+sun*0.62, vec3(1.18,0.9,0.62)*bl)+0.02;
 lc+=vec3(0.50,0.40,0.26)*(1.0-abs(N.y)*0.6+max(-N.y,0.0)*0.5)*sk*uSunI*0.045*step(uPass,0.5);   /* v4: warm ground-bounce */
 lc*=mix(0.84,1.04,rel);
 vec3 c=alb*lc*vL.z*(1.0-bevA*0.12)*pomAO; float a=1.0;
#ifdef V6
 if(uPass<0.5){
   float back=pow(max(dot(vd,uSunDir),0.0),3.0);                                   /* back-lit translucent foliage */
   c+=alb*vec3(1.0,0.92,0.55)*back*(1.0-ndl*0.7)*0.5*uSunI*open*sh*step(2.5,fl)*(0.6+0.4*t.g);
   float dep=22.6-vW.y;                                                              /* underwater caustics */
   if(dep>0.0&&vW.y>4.0&&uSunI>0.05&&fl<0.5){
     float cw=smoothstep(0.0,0.7,dep)*exp(-dep*0.10)*(0.35+0.65*max(vN.y,0.0))*smoothstep(0.15,0.7,vL.x);
     c+=alb*uSunCol*uSunI*caustic(vW.xz,uTime)*cw*(0.25+0.75*sh)*0.6*(1.0+uHDR*0.6);
   }
 }
#endif
#ifdef V9
 if(uPass<0.5){
   float rgh=mix(0.88,0.26,shiny); float al=rgh*rgh; float a2=al*al;
   vec3 H=normalize(uSunDir-vd); float nh=max(dot(N,H),0.0), nv=max(dot(N,-vd),0.02), lh=max(dot(uSunDir,H),0.0);
   float dn=nh*nh*(a2-1.0)+1.0; float D=a2/(3.14159265*dn*dn); float Fs=0.04+0.96*pow(1.0-lh,5.0); float Vis=0.25/max(lh*lh,0.04);
   float ndlS=max(dot(N,uSunDir),0.0)*step(0.0001,ndlG);
   c+=uSunCol*mix(vec3(1.0),alb*1.6,shiny)*(D*Fs*Vis*ndlS)*(0.35+shiny*2.2)*uSunI*sh*open*(1.0+uHDR*1.2);
   float frs=pow(1.0-nv,5.0)*(0.06+0.5*shiny)*(1.0-0.6*rgh);   /* sky sheen at grazing angles */
   vec3 Rr=reflect(vd,N); c+=mix(uHorC,uZenC,pow(clamp(Rr.y,0.0,1.0),0.5))*max(uDay,0.15)*frs*smoothstep(0.3,1.0,vL.x)*0.55;
 }
#else
 if(shiny>0.05){ vec3 H=normalize(uSunDir-vd); float nh=max(dot(N,H),0.0); c+=uSunCol*alb*pow(nh,36.0)*shiny*0.9*uSunI*sh*open*ndlG*(1.0+uHDR*1.5); }
#endif
 if(fl>1.5&&fl<2.5){ vec2 lq=(abs(vN.y)>0.5)?vW.xz:vec2(vW.x+vW.z,vW.y); float lt=uTime*0.11;
   vec2 lw=vec2(vn2(lq*1.3+vec2(lt,0.0)),vn2(lq*1.3+vec2(7.7,-lt)))-0.5;
   float c1=vn2(lq*2.2+lw*2.4+vec2(lt,-lt*0.7)); float c2=vn2(lq*5.1-lw*1.6+vec2(-lt*1.7,lt));
   float heat=smoothstep(0.34,0.78,c1*0.68+c2*0.32); float pul=0.92+0.08*sin(uTime*1.7+c1*6.0);
   c=mix(alb*0.62,alb*1.55+vec3(0.18,0.05,0.0),heat)*pul*1.15*(1.0+0.5*uHDR); }
 if(uPass>0.5){
   c*=0.9+0.1*sin(vW.x*2.3+uTime*1.3)*sin(vW.z*2.1+uTime*1.1);
   vec2 wp=vW.xz; float tm=uTime;
   vec2 g=vec2(cos(wp.x*1.9+tm*1.7)*0.9+cos((wp.x+wp.y)*3.1-tm*2.3)*0.45+cos(wp.x*7.3+tm*3.1)*0.12, cos(wp.y*2.2-tm*1.5)*0.9+cos((wp.x+wp.y)*3.1-tm*2.3)*0.45+cos(wp.y*8.1-tm*2.9)*0.12)*0.04*step(0.5,vN.y);
   vec2 g2=vec2(cos(wp.x*5.7+wp.y*2.9+tm*2.6)+cos(wp.x*11.3-wp.y*7.1-tm*3.4)*0.6, cos(wp.y*6.1-wp.x*3.3-tm*2.2)+cos(wp.y*12.9+wp.x*5.3+tm*3.7)*0.6)*0.012*step(0.5,vN.y);
   vec2 q1=wp*0.55+vec2(0.90,0.55)*tm*0.30, q2=wp*1.35*mat2(0.8,-0.6,0.6,0.8)+vec2(-0.70,0.90)*tm*0.42, q3=wp*3.1+vec2(0.40,-1.0)*tm*0.70; const float e0=0.06;
   float hh=vn2(q1)*0.55+vn2(q2)*0.30+vn2(q3)*0.15;
   vec2 fg=vec2(vn2(q1+vec2(e0,0.0))*0.55+vn2(q2+vec2(e0,0.0))*0.30+vn2(q3+vec2(e0,0.0))*0.15-hh, vn2(q1+vec2(0.0,e0))*0.55+vn2(q2+vec2(0.0,e0))*0.30+vn2(q3+vec2(0.0,e0))*0.15-hh)*(0.055/e0)*step(0.5,vN.y);
   c*=0.94+0.12*hh;
   vec3 Nw=normalize(vN+vec3(g.x+g2.x+fg.x,0.0,g.y+g2.y+fg.y));
   float fr=pow(1.0-clamp(dot(-vd,Nw),0.0,1.0),5.0)*0.96+0.04;
   vec3 R=reflect(vd,Nw); vec3 skyc=mix(uHorC,uZenC,pow(clamp(R.y,0.0,1.0),0.5))*max(uDay,0.2);
   float rs=max(dot(R,uSunDir),0.0);
   float glit=pow(max(dot(R,uSunDir),0.0),60.0)*smoothstep(0.55,0.95,cos(wp.x*21.0+tm*3.1)*cos(wp.y*19.0-tm*2.7)*0.5+0.5)*0.9;
   float spec=(pow(rs,160.0)*0.55+pow(rs,900.0)*2.4+glit)*uSunI*(0.35+0.65*sh)*step(0.5,vN.y);
   c=mix(c,skyc,fr)+uSunCol*spec*(1.0+uHDR*2.2); a=mix(0.72,0.94,fr);
#ifdef V6
   { float crest=smoothstep(0.60,0.78,hh)*step(0.5,vN.y); c+=vec3(0.80,0.92,1.0)*crest*0.07*max(uDay,0.15)*(0.4+0.6*sh); a=min(a+crest*0.05,0.97); c=mix(c,c*vec3(0.80,0.96,1.05),0.30*(1.0-fr)); }
#endif
 }
 float fg=clamp((vDist-uFogR.x)/(uFogR.y-uFogR.x),0.0,1.0); fg=fg*fg*(3.0-2.0*fg);
#ifdef V6
 if(uUnder<0.5){ float hz=exp(-max(vW.y-21.0,0.0)*0.07)*smoothstep(12.0,70.0,vDist)*0.16; fg=fg+(1.0-fg)*hz*uDay; }   /* valley haze */
#endif
 float sc=pow(max(dot(vd,uSunDir),0.0),6.0)*0.4*uSunI;
 vec3 fogC=uUnder>0.5?uFog:mix(uFog,uZenC*max(uDay,0.2),clamp(vd.y,0.0,1.0)*0.3);
 c=mix(c,fogC+uSunCol*sc*0.5,fg); gl_FragColor=vec4(c,a); }`;
const VS_SKY = `attribute vec2 aP; uniform vec4 uWin; varying vec2 vN; void main(){ vN=aP*uWin.zw+uWin.xy; gl_Position=vec4(aP,0.9999,1.0); }`;
const FS_SKY = `precision highp float; varying vec2 vN;
uniform vec3 uF,uR,uU,uSun,uMoon,uZen,uHor,uCam; uniform vec2 uOrg; uniform float uDusk,uNight,uStars,uTime,uCloudY,uCloudL,uDayF,uHDR;
float h21(vec2 p){ return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453); }
float h31(vec3 p){ return fract(sin(dot(p,vec3(127.1,311.7,74.7)))*43758.5453); }
float vn(vec2 p){ vec2 i=floor(p),f=fract(p); f=f*f*(3.0-2.0*f); return mix(mix(h21(i),h21(i+vec2(1,0)),f.x),mix(h21(i+vec2(0,1)),h21(i+vec2(1,1)),f.x),f.y); }
float fbm(vec2 p){ return vn(p)*0.55+vn(p*2.1)*0.28+vn(p*4.3)*0.17; }
void main(){ vec3 d=normalize(uF+uR*vN.x+uU*vN.y);
 float h=clamp(d.y,0.0,1.0); vec3 c=mix(uHor,uZen,pow(h,0.5));
 c=mix(c,uHor*1.05,pow(1.0-h,4.0)*0.25*uDayF);
 if(d.y<0.0) c=mix(uHor,uHor*0.75,clamp(-d.y*4.0,0.0,1.0));
 float sd=max(dot(d,uSun),0.0);
 c+=vec3(1.0,0.5,0.2)*pow(sd,5.0)*uDusk*0.7*(1.0-h*0.6);
 c+=vec3(1.0,0.9,0.7)*pow(sd,48.0)*0.5*uDayF + vec3(1.0,0.85,0.6)*pow(sd,8.0)*0.12*uDayF;
 c+=vec3(1.0,0.8,0.5)*pow(sd,400.0)*uDayF*(0.4+uHDR*2.0);
 float disk=smoothstep(0.9988,0.9994,dot(d,uSun)); c=mix(c,vec3(1.0,0.96,0.8)*(1.0+uHDR*7.0),disk*uDayF);
 float md=dot(d,uMoon); vec3 mr=normalize(cross(uMoon,vec3(0.0,1.0,0.0))); vec3 mu=cross(mr,uMoon);
 vec2 mp=vec2(dot(d,mr),dot(d,mu))*420.0; float crat=0.82+0.18*fbm(mp*0.5)-0.10*smoothstep(0.55,0.75,vn(mp*0.9+4.0));
 c=mix(c,vec3(0.92,0.95,1.0)*crat*(1.0+uHDR*0.6),smoothstep(0.9990,0.9995,md)*uNight);
 c+=vec3(0.5,0.6,0.9)*pow(max(md,0.0),220.0)*0.12*uNight;
 if(d.y>0.0){ vec3 sp=d*70.0; float r=h31(floor(sp)); float tw=0.6+0.4*sin(uTime*2.0+r*40.0);
   vec3 sc=mix(vec3(1.0,0.85,0.7),vec3(0.75,0.85,1.0),h31(floor(sp)+3.0));
   c+=sc*step(0.9965,r)*uStars*tw*smoothstep(0.0,0.2,d.y)*(1.0+uHDR*0.8);
   float band=1.0-smoothstep(0.0,0.35,abs(dot(d,normalize(vec3(0.35,0.75,0.55))))); c+=vec3(0.35,0.4,0.65)*band*fbm(d.xz*9.0+d.y*6.0)*0.16*uStars; }
 if(d.y>0.015){ vec2 uv=(uCam.xz+uOrg+d.xz*((uCloudY-uCam.y)/d.y))*0.011+vec2(uTime*0.006,uTime*0.002);
   float n=fbm(uv); vec2 sl=normalize(uSun.xz+vec2(0.001))*0.035; float lit=clamp(0.5+(n-fbm(uv+sl))*4.0,0.0,1.0);
   float cov=smoothstep(0.50,0.68,n)*smoothstep(0.015,0.16,d.y);
   vec3 cc=mix(uHor,vec3(1.0),0.6)*uCloudL; cc*=(0.86+0.2*smoothstep(0.5,0.8,fbm(uv*1.7+3.1)))*mix(0.78,1.12,lit);
   cc+=vec3(1.0,0.85,0.65)*pow(sd,6.0)*0.35*uDayF*(1.0-cov*0.5)*(0.5+uHDR*0.5)*lit;
   c=mix(c,cc,cov*0.88); }
 if(d.y>0.03){ vec2 cu=d.xz/(d.y+0.22)*2.6+vec2(uTime*0.0035,uTime*0.0012); float ci=fbm(vec2(cu.x*0.45,cu.y*2.4)+3.7); float cir=smoothstep(0.52,0.82,ci)*smoothstep(0.03,0.30,d.y)*0.42;
   vec3 cc2=mix(uHor,vec3(1.0),0.8)*uCloudL*1.04+vec3(1.0,0.78,0.55)*pow(sd,5.0)*0.30*uDayF*uDusk; c=mix(c,cc2,cir); }
 if(uStars>0.15&&d.y>0.06){ vec2 ap=d.xz/(d.y+0.30)*1.6; float sw=fbm(vec2(ap.x*0.7+uTime*0.025,2.0)); float cen=0.15+0.55*sw;
   float cur=exp(-pow((ap.y-cen)*2.4,2.0)); float ray=0.55+0.45*vn(vec2(ap.x*11.0+sw*6.0,uTime*0.35)); float pls=0.75+0.25*sin(uTime*0.4+ap.x*1.7);
   vec3 ac=mix(vec3(0.12,1.0,0.55),vec3(0.62,0.28,0.95),smoothstep(0.0,0.9,ap.y-cen+0.35));
   c+=ac*cur*ray*pls*smoothstep(0.15,0.55,uStars)*smoothstep(0.06,0.32,d.y)*0.20*(1.0+uHDR*0.7); }
#ifdef V6
 if(uStars>0.3&&d.y>0.08){
   float sl=floor(uTime/7.0), ph=(uTime/7.0-sl)*7.0;
   float r1=h21(vec2(sl,1.7)), r2=h21(vec2(sl,5.3)), r3=h21(vec2(sl,9.1)), r4=h21(vec2(sl,13.7));
   if(r1>0.45&&ph<1.1){
     vec2 ap2=d.xz/(d.y+0.25); vec2 a0=vec2(r2*2.0-1.0,r3*2.0-1.0)*1.1; vec2 v=normalize(vec2(r4-0.5,r2-0.5)+vec2(0.001));
     vec2 rel=ap2-(a0+v*ph*1.5); float along=-dot(rel,v); float perp=length(rel+v*along);
     float tail=step(0.0,along)*(1.0-smoothstep(0.0,0.45,along)); float fd=smoothstep(0.0,0.08,ph)*(1.0-smoothstep(0.7,1.1,ph));
     c+=vec3(0.85,0.92,1.0)*(exp(-perp*perp*5200.0)*tail+exp(-dot(rel,rel)*9000.0)*1.5)*fd*smoothstep(0.3,0.6,uStars)*smoothstep(0.08,0.25,d.y)*2.2;
   }
 }
#endif
 gl_FragColor=vec4(c,0.0); }`;
const VS_ENT = `attribute vec3 aPos; attribute vec3 aNor; uniform mat4 uVP,uM; uniform vec3 uCam; varying float vSh; varying float vDist; varying vec3 vLP; varying vec3 vLN; varying vec3 vWN; varying vec3 vVd;
void main(){ vec4 w=uM*vec4(aPos,1.0); vec3 n=normalize(mat3(uM[0].xyz,uM[1].xyz,uM[2].xyz)*aNor+vec3(0.0001)); vSh=n.y>0.5?1.0:(n.y<-0.5?0.55:(abs(n.x)>0.5?0.82:0.68)); vDist=length(w.xyz-uCam); vLP=aPos; vLN=aNor; vWN=n; vVd=uCam-w.xyz; gl_Position=uVP*w; }`;
const FS_ENT = `#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
#ifdef V10
uniform vec3 uSunDir,uSunCol; uniform float uSunK; varying vec3 vWN; varying vec3 vVd;
float h31(vec3 p){ return fract(sin(dot(p,vec3(12.9898,78.233,37.719)))*43758.5453); }
float vn3(vec3 p){ vec3 i=floor(p), f=fract(p); f=f*f*(3.0-2.0*f);
  return mix(mix(mix(h31(i),h31(i+vec3(1.0,0.0,0.0)),f.x),mix(h31(i+vec3(0.0,1.0,0.0)),h31(i+vec3(1.0,1.0,0.0)),f.x),f.y),mix(mix(h31(i+vec3(0.0,0.0,1.0)),h31(i+vec3(1.0,0.0,1.0)),f.x),mix(h31(i+vec3(0.0,1.0,1.0)),h31(i+vec3(1.0,1.0,1.0)),f.x),f.y),f.z); }
#endif
 uniform vec3 uColor,uLight,uFog; uniform vec2 uFogR; uniform vec4 uFlash; uniform float uFlat,uAlpha; varying float vSh; varying float vDist; varying vec3 vLP; varying vec3 vLN;
void main(){ vec3 a=abs(vLP); vec3 m=vec3(1.0)-abs(vLN); float e=max(max(a.x*m.x,a.y*m.y),a.z*m.z); float edge=smoothstep(0.40,0.5,e);
 float k=uFlat>0.5?1.0:vSh*(1.0-0.16*edge)*(0.92+0.16*(vLP.y+0.5));
 vec3 c=uColor*uLight*k;
#ifdef V10
 if(uFlat<0.5){ vec3 N=normalize(vWN), V=normalize(vVd), L=normalize(uSunDir); float nl=dot(N,L); float lk=clamp(dot(uLight,vec3(0.3333)),0.0,1.0); float sk=uSunK*smoothstep(0.35,0.9,lk);
   float gr=vn3(vLP*19.0+vLN*3.1)*0.65+vn3(vLP*47.0)*0.35; c*=1.0+(gr-0.5)*0.15;                       /* surface grain (fabric / skin / hide) */
   c*=mix(1.0,0.80+0.40*clamp(nl*0.5+0.5,0.0,1.0),sk);                                                    /* sun-wrapped diffuse on top of the face shading */
   vec3 H=normalize(L+V); c+=uSunCol*sk*pow(max(dot(N,H),0.0),30.0)*0.09*max(nl,0.0)*k;                     /* Blinn highlight */
   c+=uLight*pow(1.0-max(dot(N,V),0.0),3.0)*0.09; }                                                       /* Fresnel rim */
#endif
 c=mix(c,uFlash.rgb,uFlash.a); float fg=clamp((vDist-uFogR.x)/(uFogR.y-uFogR.x),0.0,1.0); c=mix(c,uFog,fg*fg); gl_FragColor=vec4(c,uAlpha); }`;
/* shadow map */
const VS_SHADOW = `attribute vec3 aPos; attribute vec2 aUV; uniform mat4 uLVP; uniform vec3 uMO; varying vec2 vUV; void main(){ vUV=aUV; gl_Position=uLVP*vec4(aPos+uMO,1.0); }`;
const FS_SHADOW = `precision mediump float; uniform sampler2D uTex; varying vec2 vUV; void main(){ if(texture2D(uTex,vUV).a<0.5) discard; gl_FragColor=vec4(1.0); }`;
/* post chain */
const VS_POST = `attribute vec2 aP; varying vec2 vUV; void main(){ vUV=aP*0.5+0.5; gl_Position=vec4(aP,0.0,1.0); }`;
const FS_BRIGHT = `precision mediump float; uniform sampler2D uScene; uniform vec2 uTexel; varying vec2 vUV;
void main(){ vec3 a=texture2D(uScene,vUV+uTexel*vec2(-1.5,-1.5)).rgb, b=texture2D(uScene,vUV+uTexel*vec2(1.5,-1.5)).rgb, d=texture2D(uScene,vUV+uTexel*vec2(-1.5,1.5)).rgb, e=texture2D(uScene,vUV+uTexel*vec2(1.5,1.5)).rgb;
 vec3 k=vec3(0.299,0.587,0.114); float wa=1.0/(1.0+dot(a,k)), wb=1.0/(1.0+dot(b,k)), wd=1.0/(1.0+dot(d,k)), we=1.0/(1.0+dot(e,k));   /* v10: Karis-weighted -> no specular fireflies in the bloom */
 vec3 c=(a*wa+b*wb+d*wd+e*we)/(wa+wb+wd+we);
 float l=dot(c,k); gl_FragColor=vec4(min(c,vec3(12.0))*smoothstep(0.62,1.1,l)*1.3,1.0); }`;
const FS_BLUR = `precision mediump float; uniform sampler2D uScene; uniform vec2 uDir; varying vec2 vUV;
void main(){ vec3 c=texture2D(uScene,vUV).rgb*0.2270; c+=(texture2D(uScene,vUV+uDir*1.3846).rgb+texture2D(uScene,vUV-uDir*1.3846).rgb)*0.3162; c+=(texture2D(uScene,vUV+uDir*3.2308).rgb+texture2D(uScene,vUV-uDir*3.2308).rgb)*0.0703; gl_FragColor=vec4(c,1.0); }`;
const FS_RAYS = `precision highp float; uniform sampler2D uScene; uniform vec3 uSun; uniform float uHDR; varying vec2 vUV;
void main(){ if(uSun.z<0.002){ gl_FragColor=vec4(0.0,0.0,0.0,1.0); return; }
 vec2 d=uSun.xy-vUV; float len=length(d); vec2 stp=d/20.0*min(1.0,0.45/max(len,0.001));
 float j=fract(52.9829189*fract(dot(gl_FragCoord.xy,vec2(0.06711056,0.00583715)))); vec2 p=vUV+stp*j; float acc=0.0, w=1.0;
 for(int i=0;i<20;i++){ p+=stp; acc+=(1.0-texture2D(uScene,p).a)*w; w*=0.94; }
 gl_FragColor=vec4(vec3(1.0,0.82,0.55)*acc/20.0*uSun.z*0.55*(1.0+uHDR*0.8),1.0); }`;
const FS_POST = `precision highp float; uniform sampler2D uScene, uBloom, uBloom2, uRaysT;
uniform vec2 uTexel, uRes; uniform vec4 uTile;
uniform float uBloomI, uBloom2I, uExposure, uTime, uFxaa, uVig, uSat, uRays, uSS, uGrade, uNight, uSharp;
varying vec2 vUV;
float luma(vec3 c){ return dot(c,vec3(0.299,0.587,0.114)); }
float hsh(vec2 p){ return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453); }
vec3 fxaa(vec2 uv, vec3 col){
  vec3 nw=texture2D(uScene,uv+vec2(-1.0,-1.0)*uTexel).rgb, ne=texture2D(uScene,uv+vec2(1.0,-1.0)*uTexel).rgb, sw=texture2D(uScene,uv+vec2(-1.0,1.0)*uTexel).rgb, se=texture2D(uScene,uv+vec2(1.0,1.0)*uTexel).rgb;
  float lnw=luma(nw),lne=luma(ne),lsw=luma(sw),lse=luma(se),lm=luma(col);
  float lmin=min(lm,min(min(lnw,lne),min(lsw,lse))), lmax=max(lm,max(max(lnw,lne),max(lsw,lse)));
  vec2 dir=vec2(-((lnw+lne)-(lsw+lse)),((lnw+lsw)-(lne+lse)));
  float dr=max((lnw+lne+lsw+lse)*0.03125,0.0078125); float rcp=1.0/(min(abs(dir.x),abs(dir.y))+dr);
  dir=clamp(dir*rcp,vec2(-8.0),vec2(8.0))*uTexel;
  vec3 a=0.5*(texture2D(uScene,uv+dir*(1.0/3.0-0.5)).rgb+texture2D(uScene,uv+dir*(2.0/3.0-0.5)).rgb);
  vec3 b=a*0.5+0.25*(texture2D(uScene,uv+dir*-0.5).rgb+texture2D(uScene,uv+dir*0.5).rgb);
  float lb=luma(b); return (lb<lmin||lb>lmax)?a:b; }
void main(){ vec2 uv=vUV; vec2 g=uTile.xy+uv*uTile.zw; vec3 col;
 if(uSS>1.45){ vec3 acc=vec3(0.0); float ws=0.0;
   for(int i=0;i<4;i++) for(int j=0;j<4;j++){ vec2 o=(vec2(float(i),float(j))+0.5)/4.0-0.5; float w=exp(-dot(o,o)*3.0); acc+=texture2D(uScene,uv+o*uTexel*uSS).rgb*w; ws+=w; }
   col=acc/ws; }
 else { col=texture2D(uScene,uv).rgb; if(uFxaa>0.5) col=fxaa(uv,col);
   if(uGrade>0.5){ vec2 dv=g-0.5; float k=dot(dv,dv)*0.0035; col.r=texture2D(uScene,uv-dv*k).r; col.b=texture2D(uScene,uv+dv*k).b; } }
 if(uSharp>0.0){ vec2 st=uTexel*max(uSS,1.0);
   vec3 sa=texture2D(uScene,uv+vec2(st.x,0.0)).rgb, sb=texture2D(uScene,uv-vec2(st.x,0.0)).rgb, sc=texture2D(uScene,uv+vec2(0.0,st.y)).rgb, sd=texture2D(uScene,uv-vec2(0.0,st.y)).rgb;
   vec3 bl=(sa+sb+sc+sd)*0.25;
#ifdef V10
   float lmn=min(min(luma(sa),luma(sb)),min(min(luma(sc),luma(sd)),luma(col))), lmx=max(max(luma(sa),luma(sb)),max(max(luma(sc),luma(sd)),luma(col)));
   float amp=sqrt(clamp(min(lmn,1.0-lmx)/max(lmx,0.001),0.0,1.0));      /* contrast-adaptive: flat areas get more, hard edges less -> no halos */
   col+=clamp(col-bl,-0.08,0.08)*uSharp*(0.55+0.9*amp);
#else
   col+=clamp(col-bl,-0.06,0.06)*uSharp;
#endif
 }
 if(uRays>0.5) col+=texture2D(uRaysT,g).rgb;
 col+=texture2D(uBloom,g).rgb*uBloomI+texture2D(uBloom2,g).rgb*uBloom2I;
 col*=uExposure;
#ifdef V6
 { float mx=max(col.r,max(col.g,col.b)); float hiM=max(mx-0.72,0.0); float tm=mx>0.72?0.72+0.28*(1.0-exp(-hiM*3.6)):mx;
   col*=tm/max(mx,1e-4); col=mix(col,vec3(tm),smoothstep(0.72,1.0,tm)*clamp(hiM*0.5,0.0,0.35)); }   /* v6: filmic shoulder keeps hue, rolls to white */
#else
 vec3 hi=max(col-0.75,0.0); col=min(col,vec3(0.75))+0.25*(1.0-exp(-hi*4.0));
#endif
 col=mix(vec3(luma(col)),col,uSat);
 col=(col-0.5)*1.05+0.5;
 if(uGrade>0.5){ float l=luma(col); col+=mix(vec3(-0.010,0.006,0.016),vec3(0.018,0.008,-0.016),smoothstep(0.2,0.8,l));
   col=mix(col,vec3(l)*vec3(0.86,0.96,1.18),uNight*0.22); col=mix(col,col*col*(3.0-2.0*col),0.14); }
#ifdef V10
 if(uGrade>0.5){ vec3 x=col*0.9; vec3 aces=clamp((x*(2.51*x+0.03))/(x*(2.43*x+0.59)+0.14),0.0,1.0); col=mix(col,aces,0.20);
   col+=texture2D(uBloom2,g).rgb*vec3(0.050,0.016,0.004)*uBloom2I; }                                  /* ACES blend + warm halation */
#endif
 col*=1.0-uVig*smoothstep(0.38,1.05,length(g-0.5)*1.3);
 float gn=hsh(g*uRes+fract(uTime));
#ifdef V10
 float gn2=hsh(g*uRes*1.37+fract(uTime*1.7)+7.1); col+=(gn+gn2-1.0)/255.0+(uGrade>0.5?(gn-0.5)*0.010*(1.0-luma(col)):0.0);   /* triangular-PDF dither */
#else
 col+=(gn-0.5)/255.0+(uGrade>0.5?(gn-0.5)*0.010*(1.0-luma(col)):0.0);
#endif
 gl_FragColor=vec4(max(col,vec3(0.0)),1.0); }`;

const QUALITY = [
  {name: '低', scaleMax: 0.8, scale: 0.7, min: 0.5, shadow: false, bloom: false, fxaa: true, rays: false, cell: 64, bump: 0, hdr: false, aniso: 2},
  {name: '中', scaleMax: 1.0, scale: 1.0, min: 0.6, shadow: false, bloom: true, fxaa: true, rays: true, cell: 64, bump: 1, hdr: false, aniso: 4},
  {name: '高', scaleMax: 1.5, scale: 1.0, min: 0.6, shadow: true, shE: 46, shRes: 2048, bloom: true, fxaa: true, rays: true, cell: 128, pom: 1, bump: 1, hdr: true, aniso: 8, sharp: 0.5, bev: 0.6},
  {name: '4K 极致', scaleMax: 2.0, scale: 2.0, min: 0.7, shadow: true, shE: 64, shRes: 3072, bloom: true, fxaa: true, rays: true, tw: 3840, cell: 256, pom: 1, bump: 1, hdr: true, aniso: 16, grade: 1, sharp: 0.6, bev: 1},
  {name: '电影 8K', scaleMax: 4.0, scale: 2.0, min: 0.7, shadow: true, shE: 72, shRes: 4096, bloom: true, fxaa: true, rays: true, tw: 7680, start: 2.0, cell: 256, pom: 1, bump: 1, hdr: true, aniso: 16, grade: 1, sharp: 0.7, bev: 1}
];

class Renderer {
  constructor(canvas, world) {
    this.canvas = canvas; this.w = world;
    const opt = {antialias: false, alpha: false, powerPreference: 'high-performance', preserveDrawingBuffer: false, desynchronized: true};
    const gl = canvas.getContext('webgl', opt) || canvas.getContext('experimental-webgl', opt);
    if (!gl) throw new Error('WebGL not available');
    this.gl = gl;
    const X = n => { try { return gl.getExtension(n); } catch (e) { return null; } };
    this.ext = {deriv: X('OES_standard_derivatives'), aniso: X('EXT_texture_filter_anisotropic') || X('WEBKIT_EXT_texture_filter_anisotropic'), hf: X('OES_texture_half_float'), hfl: X('OES_texture_half_float_linear'), cbhf: X('EXT_color_buffer_half_float')};
    this.maxTex = gl.getParameter(gl.MAX_TEXTURE_SIZE) || 4096;
    this.hq = !!this.ext.deriv; const HQD = '#extension GL_OES_standard_derivatives : enable\n#define HQ 1\n';
    const V6D = '#define V6 1\n'; this.v6 = true; this.expo = 1; this.v9 = false;
    try { this.pWorld = this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], (this.hq ? HQD : '') + V6D + '#define V9 1\n'); this.v9 = true; } catch (e9) { console.warn('v9 world shader rejected -> exact v6 shaders', e9); this.pWorld = null; }
    if (!this.pWorld) try { this.pWorld = this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], (this.hq ? HQD : '') + V6D); }
    catch (e0) {
      console.warn('v6 world shader rejected -> exact v5 shaders', e0); this.v6 = false;
      try { this.pWorld = this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], this.hq ? HQD : ''); }
      catch (e) { console.warn('HQ world shader rejected, using base path', e); this.hq = false; this.pWorld = this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], ''); }
    }
    try { this.pSky = this.prog(VS_SKY, FS_SKY, ['aP'], V6D); } catch (e) { console.warn('v6 sky rejected -> v5 sky', e); this.pSky = this.prog(VS_SKY, FS_SKY, ['aP']); }
    this.v10e = false; if (V10.enabled()) { try { this.pEnt = this.prog(VS_ENT, FS_ENT, ['aPos','aNor'], '#define V10 1\n'); this.v10e = true; } catch (e10) { console.warn('v10 entity shader rejected -> v9', e10); } }
    if (!this.v10e) this.pEnt = this.prog(VS_ENT, FS_ENT, ['aPos','aNor']);
    this.pPost = null;
    try { try { this.pPost = V10.post(this, V6D); } catch (e1) { console.warn('v6 post rejected -> v5 post', e1); this.pPost = this.prog(VS_POST, FS_POST, ['aP']); } this.pBright = this.prog(VS_POST, FS_BRIGHT, ['aP']); this.pBlur = this.prog(VS_POST, FS_BLUR, ['aP']); this.pRays = this.prog(VS_POST, FS_RAYS, ['aP']); } catch (e) { console.warn('post chain unavailable', e); this.pPost = null; }
    this.tex = null; this.nrm = null; this.hgt = null; this.cell = 0;
    this.skyVB = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, this.skyVB); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1,-1, 3,-1, -1,3]), gl.STATIC_DRAW);
    const cv = []; for (const f of FACES) { const o = [0,1,2,0,2,3]; for (const k of o) { const c = f.c[k]; cv.push(c[0] - 0.5, c[1] - 0.5, c[2] - 0.5, f.n[0], f.n[1], f.n[2]); } }
    this.cubeVB = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, this.cubeVB); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(cv), gl.STATIC_DRAW);
    const ev = [], E = [[0,0,0,1,0,0],[1,0,0,1,1,0],[1,1,0,0,1,0],[0,1,0,0,0,0],[0,0,1,1,0,1],[1,0,1,1,1,1],[1,1,1,0,1,1],[0,1,1,0,0,1],[0,0,0,0,0,1],[1,0,0,1,0,1],[1,1,0,1,1,1],[0,1,0,0,1,1]];
    for (const e of E) ev.push(e[0]-.5,e[1]-.5,e[2]-.5,0,0,0, e[3]-.5,e[4]-.5,e[5]-.5,0,0,0);
    this.edgeVB = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, this.edgeVB); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(ev), gl.STATIC_DRAW);
    this.chunks = new Array(world.ccx * world.ccz).fill(null);
    this.mb = new MeshBuf(); this.mw = new MeshBuf();
    this.crackVB = gl.createBuffer(); this.crackN = 0; this.crackKey = '';
    this.stats = {tris: 0, chunks: 0, meshed: 0, scale: 1, w: 0, h: 0, shadow: false};
    this.fogR = [60, 120]; this.renderDist = 8;
    this.scene = null; this.bloomA = this.bloomB = this.bloomC = this.bloomD = this.rays = null; this.postOn = !!this.pPost; this.sh = null; this.shadowOn = false; this.hz = 60; this.effScale = 1;
    this.ema = 0; this.tAcc = 0; this.good = 0; this.bad = 0; this.ceilT = 0; this.ceil = 9; this.lvp = M4.id();
    this.dummy = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, this.dummy); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([255, 255, 255, 255]));
    this.setQuality(2);
    V10.attach(this);
  }
  prog(vs, fs, attrs, defs) {
    const gl = this.gl, mk = (t, s) => { const sh = gl.createShader(t); gl.shaderSource(sh, s); gl.compileShader(sh); if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error('Shader: ' + gl.getShaderInfoLog(sh)); return sh; };
    const p = gl.createProgram(); gl.attachShader(p, mk(gl.VERTEX_SHADER, vs)); gl.attachShader(p, mk(gl.FRAGMENT_SHADER, (defs || '') + fs)); attrs.forEach((a, i) => gl.bindAttribLocation(p, i, a)); gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error('Link: ' + gl.getProgramInfoLog(p));
    p.u = {}; const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); for (let i = 0; i < n; i++) { const a = gl.getActiveUniform(p, i); p.u[a.name] = gl.getUniformLocation(p, a.name); }
    return p;
  }
  /* ---------------- quality / resolution ---------------- */
  setQuality(q) {
    q = Math.max(0, Math.min(QUALITY.length - 1, q | 0)); if (this.q === q && this.qp) return; this.q = q; const P = this.qp = QUALITY[q];
    this.scaleMax = P.scaleMax; this.scaleMin = P.min; this.bloomOn = P.bloom && this.postOn; this.fxaaOn = P.fxaa; this.raysOn = P.rays; this.bump = this.hq ? P.bump : 0; this.pom = !!(this.hq && this.v9 && P.pom); this.bevel = this.hq ? (P.bev || 0) : 0;
    const cw = Math.max(1, this.canvas.clientWidth), dpr = Math.min(window.devicePixelRatio || 1, 2), want = P.tw ? Math.max(1, P.tw / (cw * dpr)) : P.scale;
    this.scale = Math.max(this.scaleMin, Math.min(this.scaleMax, P.start ? Math.min(want, P.start) : want)); this.ceil = 9; this.good = this.bad = 0;
    this.hdr = !!(P.hdr && this.postOn && this.hdrOK()); this.grade = P.grade || 0; this.sharp = P.sharp || 0;
    this.initAtlas(P.cell, P.aniso);
    this.shadowOn = !!P.shadow && this.initShadow(Math.min(P.shRes || 2048, this.maxTex)); this.shE = P.shE || 46;
    this.scene = this.scene && (this.freeScene(), null);
  }
  hdrOK() {
    if (this.hdrT !== undefined) return this.hdrT; const e = this.ext; let ok = false;
    if (e.hf && e.hfl && e.cbhf) { try { const t = this.mkTarget(4, 4, false, true); ok = t.ok; this.freeTarget(t); } catch (er) { ok = false; } }
    return this.hdrT = ok;
  }
  /* 16 px art -> HD atlas (gutter = 12.5 % per side so trilinear / anisotropic mips never bleed between tiles) */
  initAtlas(cell, aniso) {
    const gl = this.gl;
    if (cell * 16 > this.maxTex) cell = Math.max(32, this.maxTex >> 4);   /* v9: 256 px cells need a 4096 texture; shrink on weaker GPUs */
    if (this.cell !== cell || !this.tex) {
      if (this.tex) gl.deleteTexture(this.tex); if (this.nrm) gl.deleteTexture(this.nrm); if (this.hgt) gl.deleteTexture(this.hgt); this.hgt = null;
      let hd; try { hd = buildHD9(cell); } catch (e9) { console.warn('v9 materials failed -> v8 atlas', e9); try { hd = buildHD(cell); } catch (e) { console.warn('HD atlas failed, retrying small', e); hd = buildHD(32); } }
      const mk = d => { const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, hd.N, hd.N, 0, gl.RGBA, gl.UNSIGNED_BYTE, d); gl.generateMipmap(gl.TEXTURE_2D);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE); return t; };
      this.tex = mk(hd.alb); this.nrm = mk(hd.nrm); this.cell = cell;
      if (hd.hgt) { try { const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1); gl.texImage2D(gl.TEXTURE_2D, 0, gl.LUMINANCE, hd.N, hd.N, 0, gl.LUMINANCE, gl.UNSIGNED_BYTE, hd.hgt); gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4); gl.generateMipmap(gl.TEXTURE_2D);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE); this.hgt = t; } catch (eh) { console.warn('height texture unavailable', eh); this.hgt = null; } } this.hdKey = ''; this.atlasInfo = hd.N + '²';
    }
    const ea = this.ext.aniso; if (ea) { const mx = Math.min(aniso || 1, gl.getParameter(ea.MAX_TEXTURE_MAX_ANISOTROPY_EXT) || 1); for (const t of [this.tex, this.nrm, this.hgt]) { if (!t) continue; gl.bindTexture(gl.TEXTURE_2D, t); gl.texParameterf(gl.TEXTURE_2D, ea.TEXTURE_MAX_ANISOTROPY_EXT, mx); } }
  }
  initShadow(size) {
    if (this.sh && this.sh.size === size) return true;
    const gl = this.gl, ext = gl.getExtension('WEBGL_depth_texture'); if (!ext) return false;
    if (this.sh) { gl.deleteFramebuffer(this.sh.fb); gl.deleteTexture(this.sh.tex); this.sh = null; }
    try {
      if (!this.pShadow) this.pShadow = this.prog(VS_SHADOW, FS_SHADOW, ['aPos', 'aUV']);
      const dt = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, dt);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.DEPTH_COMPONENT, size, size, 0, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, null);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      const fb = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, dt, 0);
      let ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
      if (!ok) { const ct = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, ct); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, size, size, 0, gl.RGBA, gl.UNSIGNED_BYTE, null); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, ct, 0); ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE; }
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      if (!ok) return false;
      this.sh = {fb, tex: dt, size}; this.shKey = ''; return true;
    } catch (e) { console.warn('shadow map unavailable', e); return false; }
  }
  mkTarget(w, h, depth, hdr) {
    const gl = this.gl, tex = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, hdr ? this.ext.hf.HALF_FLOAT_OES : gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    const fb = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    let rb = null, ok = false;
    if (depth) {
      rb = gl.createRenderbuffer(); gl.bindRenderbuffer(gl.RENDERBUFFER, rb); gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_STENCIL, w, h); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_STENCIL_ATTACHMENT, gl.RENDERBUFFER, rb);
      ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
      if (!ok) { gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_STENCIL_ATTACHMENT, gl.RENDERBUFFER, null); gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT16, w, h); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, rb); }
    }
    ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE; gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return {fb, tex, rb, w, h, ok, hdr: !!hdr};
  }
  freeTarget(t) { if (!t) return; const gl = this.gl; gl.deleteFramebuffer(t.fb); gl.deleteTexture(t.tex); if (t.rb) gl.deleteRenderbuffer(t.rb); }
  freeScene() { for (const k of ['scene', 'bloomA', 'bloomB', 'bloomC', 'bloomD', 'rays']) { this.freeTarget(this[k]); this[k] = null; } }
  resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const cw = Math.max(2, Math.floor(this.canvas.clientWidth * dpr)), ch = Math.max(2, Math.floor(this.canvas.clientHeight * dpr));
    if (this.canvas.width !== cw || this.canvas.height !== ch) { this.canvas.width = cw; this.canvas.height = ch; }
    if (!this.postOn) { this.iw = cw; this.ih = ch; return; }
    const sc = Math.min(this.scale, Math.sqrt(Math.min(36e6, this.maxTex * this.maxTex) / (cw * ch)), this.maxTex / Math.max(cw, ch));
    const iw = Math.max(2, Math.floor(cw * sc)), ih = Math.max(2, Math.floor(ch * sc));
    if (!this.scene || this.scene.w !== iw || this.scene.h !== ih || this.scene.hdr !== this.hdr) {
      this.freeScene(); this.scene = this.mkTarget(iw, ih, true, this.hdr);
      if (!this.scene.ok && this.hdr) { this.freeScene(); this.hdr = false; this.hdrT = false; this.scene = this.mkTarget(iw, ih, true, false); }
      if (!this.scene.ok) { console.warn('FBO incomplete, post chain disabled'); this.freeScene(); this.postOn = false; this.iw = cw; this.ih = ch; return; }
      const q = (w, h, d) => this.mkTarget(Math.max(2, w >> d), Math.max(2, h >> d), false, this.hdr);
      this.bloomA = q(iw, ih, 2); this.bloomB = q(iw, ih, 2); this.bloomC = q(iw, ih, 4); this.bloomD = q(iw, ih, 4); this.rays = this.mkTarget(Math.max(2, iw >> 2), Math.max(2, ih >> 2), false, false);
    }
    this.iw = iw; this.ih = ih; this.effScale = iw / cw;
  }
  /* dynamic resolution scaling: probe upwards while the display refresh rate is sustained, back off when frames get long */
  adapt(dt) {
    this.ema = this.ema ? this.ema * 0.93 + dt * 0.07 : dt;
    const s = this.dts || (this.dts = []); s.push(dt);
    if (s.length > 120) { const a = s.slice().sort((x, y) => x - y), hz = 1 / a[a.length >> 1]; s.length = 0; let best = 60, bd = 1e9; for (const c of [72, 75, 90, 100, 120, 144]) { const d = Math.abs(c - hz); if (d < bd) { bd = d; best = c; } } if (bd < 5) this.hz = Math.max(this.hz, best); }
    if (!this.postOn || !this.dr) return;
    this.tAcc += dt; if (this.tAcc < 0.5) return; this.tAcc = 0;
    const tgt = 1000 / Math.min(this.hz, 90), ms = this.ema * 1000; this.ceilT -= 0.5;
    if (ms > tgt * 1.17) { this.bad++; this.good = 0; } else if (ms < tgt * 1.04) { this.good++; this.bad = 0; } else { this.good = 0; this.bad = 0; }
    if (this.bad >= (ms > tgt * 1.6 ? 1 : 2) && this.scale > this.scaleMin + 1e-6) { this.scale = Math.max(this.scaleMin, +(this.scale - (ms > tgt * 1.6 ? 0.15 : 0.05)).toFixed(2)); this.ceil = this.scale; this.ceilT = 40; this.bad = 0; this.ema = 0; }
    else if (this.good >= 8 && this.scale < this.scaleMax - 1e-6 && (this.scale < this.ceil - 1e-6 || this.ceilT <= 0)) { this.scale = Math.min(this.scaleMax, +(this.scale + 0.05).toFixed(2)); if (this.ceilT <= 0) this.ceil = 9; this.good = 0; this.ema = 0; }
  }
  /* ---------------- chunk meshing ---------------- */
  meshChunk(cx, cz) {
    const w = this.w, {nx, ny, nz, blocks, sky, blk, meta} = w, mb = this.mb, mw = this.mw; mb.reset(); mw.reset();
    const x0 = cx * 16, z0 = cz * 16, NZY = nz * ny, ytop = Math.min(ny, w.topY[cx * w.ccz + cz] + 1);
    mb.ox = x0; mb.oz = z0; mw.ox = x0; mw.oz = z0;
    const get = (x, y, z) => w.get(x, y, z);
    const L = (arr, x, y, z) => (y >= ny) ? (arr === sky ? 15 : 0) : (y < 0 || x < 0 || z < 0 || x >= nx || z >= nz) ? (arr === sky && y >= 0 ? 15 : 0) : arr[(x * nz + z) * ny + y];
    const AX = [[0,1,2],[1,0,2],[2,0,1]];
    const e = [[1,0,0],[0,1,0],[0,0,1]];
    const cubeFace = (buf, x, y, z, f, tile, hh, flag, fullbright, topWater) => {
      const F = FACES[f], n = F.n, ax = n[0] ? 0 : n[1] ? 1 : 2, t1 = ax === 0 ? 1 : 0, t2 = ax === 2 ? 1 : 2;
      const cx0 = x + n[0], cy0 = y + n[1], cz0 = z + n[2];
      const s0 = L(sky, cx0, cy0, cz0), b0 = L(blk, cx0, cy0, cz0);
      const P = [], U = [], V = [], Lp = [], ao = [];
      for (let k = 0; k < 4; k++) {
        const c = F.c[k], sg1 = c[t1] ? 1 : -1, sg2 = c[t2] ? 1 : -1;
        const p1x = cx0 + e[t1][0] * sg1, p1y = cy0 + e[t1][1] * sg1, p1z = cz0 + e[t1][2] * sg1;
        const p2x = cx0 + e[t2][0] * sg2, p2y = cy0 + e[t2][1] * sg2, p2z = cz0 + e[t2][2] * sg2;
        const pcx = p1x + e[t2][0] * sg2, pcy = p1y + e[t2][1] * sg2, pcz = p1z + e[t2][2] * sg2;
        const o1 = OPAQUE[get(p1x, p1y, p1z)], o2 = OPAQUE[get(p2x, p2y, p2z)], oc = OPAQUE[get(pcx, pcy, pcz)];
        const a = (o1 && o2) ? 0 : 3 - (o1 + o2 + oc);
        let ss = s0, bb = b0, cnt = 1;
        if (!o1) { ss += L(sky, p1x, p1y, p1z); bb += L(blk, p1x, p1y, p1z); cnt++; }
        if (!o2) { ss += L(sky, p2x, p2y, p2z); bb += L(blk, p2x, p2y, p2z); cnt++; }
        if (!(o1 && o2) && !oc) { ss += L(sky, pcx, pcy, pcz); bb += L(blk, pcx, pcy, pcz); cnt++; }
        ss /= cnt; bb /= cnt;
        ao.push(a);
        const yy = c[1] ? hh : 0;
        P.push([x + c[0], y + yy, z + c[2]]);
        U.push(tileUV(tile, FUV[k][0]));
        V.push(tileV(tile, (f >= 2 && f <= 3) ? FUV[k][1] : (FUV[k][1] === 0 ? 1 - hh : 1)));
        const shade = fullbright ? 255 : AOV[a] * F.sh * 255;
        Lp.push(pack(ss / 15 * 255, bb / 15 * 255, shade, ((flag && (topWater ? (c[1] ? 1 : 0) : flag)) | 0) | (f << 4)));
      }
      buf.quad(P, U, V, Lp, ao[0] + ao[2] < ao[1] + ao[3]);
    };
    for (let x = x0; x < x0 + 16; x++) for (let z = z0; z < z0 + 16; z++) {
      const base = (x * nz + z) * ny;
      for (let y = 0; y < ytop; y++) {
        const id = blocks[base + y]; if (id === 0) continue;
        const sh = SHAPE[id], b = BL[id];
        if (sh === SH.CUBE || sh === SH.SLAB) {
          const hh = sh === SH.SLAB ? HH[id] : 1, lava = id === B.LAVA;
          for (let f = 0; f < 6; f++) {
            const n = FACES[f].n, nid = get(x + n[0], y + n[1], z + n[2]);
            if (OPAQUE[nid] && hh === 1) continue;
            if (hh < 1 && f !== 2 && OPAQUE[nid]) continue;
            if (nid === id && (TCUBE[id] || lava)) continue;
            if (TCUBE[id] && (id === B.LEAVES || id === B.PINE_LEAVES) && (nid === B.LEAVES || nid === B.PINE_LEAVES)) continue;
            let tile = b.t[f];
            if (b.front >= 0 && f !== 2 && f !== 3) { const m = meta[base + y], front = [4, 5, 0, 1][m & 3]; if (f === front) tile = b.front; }
            cubeFace(mb, x, y, z, f, tile, hh, lava ? 2 : 0, lava, false);
          }
        } else if (sh === SH.LIQ) {
          const m = meta[base + y], above = get(x, y + 1, z), wh = above !== 0 && isWater(above) ? 1 : w.waterHeight(id, m);
          for (let f = 0; f < 6; f++) {
            const n = FACES[f].n, nid = get(x + n[0], y + n[1], z + n[2]);
            if (isWater(nid) || OPAQUE[nid] || f === 3) continue;
            const top = f === 2;
            cubeFace(mw, x, y, z, f, T.water, wh, 1, false, true);
            if (top) { // underside of the surface, seen from below
              const sky0 = L(sky, x, y + 1, z) / 15 * 255, P = pack(sky0, 0, 255, 1 | (3 << 4)), u0 = tileUV(T.water, 0), u1 = tileUV(T.water, 1), v0 = tileV(T.water, 0), v1 = tileV(T.water, 1), yy = y + wh;
              mw.quad([[x,yy,z],[x+1,yy,z],[x+1,yy,z+1],[x,yy,z+1]], [u0,u1,u1,u0], [v1,v1,v0,v0], [P,P,P,P], false);
            }
          }
        } else if (sh === SH.CROSS) {
          const s0 = L(sky, x, y, z) / 15 * 255, b0 = L(blk, x, y, z) / 15 * 255, t = b.t[0];
          const u0 = tileUV(t, 0), u1 = tileUV(t, 1), v0 = tileV(t, 0), v1 = tileV(t, 1);
          const Pb = pack(s0, b0, 235, 96), Pt = pack(s0, b0, 255, 3 | 96);
          const q = (ax, az, bx, bz) => { mb.quad([[x+ax,y,z+az],[x+bx,y,z+bz],[x+bx,y+1,z+bz],[x+ax,y+1,z+az]], [u0,u1,u1,u0], [v1,v1,v0,v0], [Pb,Pb,Pt,Pt], false); mb.quad([[x+bx,y,z+bz],[x+ax,y,z+az],[x+ax,y+1,z+az],[x+bx,y+1,z+bz]], [u0,u1,u1,u0], [v1,v1,v0,v0], [Pb,Pb,Pt,Pt], false); };
          q(0.12, 0.12, 0.88, 0.88); q(0.88, 0.12, 0.12, 0.88);
        } else if (sh === SH.TORCH) {
          const m = meta[base + y], ox = [0,-1,1,0,0][m], oz = [0,0,0,-1,1][m];
          const cxx = x + 0.5 + ox * 0.36, czz = z + 0.5 + oz * 0.36, yb = y + (m ? 0.18 : 0), hw = 1 / 16, hgt = 10 / 16;
          const s0 = L(sky, x, y, z) / 15 * 255, b0 = 255, t = b.t[0];
          const ua = tileUV(t, 7 / 16), ub = tileUV(t, 9 / 16), va = tileV(t, 6 / 16), vb = tileV(t, 1);
          const P1 = pack(s0, b0, 255, 96);
          const X0 = cxx - hw, X1 = cxx + hw, Z0 = czz - hw, Z1 = czz + hw, Y0 = yb, Y1 = yb + hgt;
          mb.quad([[X1,Y0,Z1],[X1,Y0,Z0],[X1,Y1,Z0],[X1,Y1,Z1]], [ua,ub,ub,ua], [vb,vb,va,va], [P1,P1,P1,P1], false);
          mb.quad([[X0,Y0,Z0],[X0,Y0,Z1],[X0,Y1,Z1],[X0,Y1,Z0]], [ua,ub,ub,ua], [vb,vb,va,va], [P1,P1,P1,P1], false);
          mb.quad([[X0,Y0,Z1],[X1,Y0,Z1],[X1,Y1,Z1],[X0,Y1,Z1]], [ua,ub,ub,ua], [vb,vb,va,va], [P1,P1,P1,P1], false);
          mb.quad([[X1,Y0,Z0],[X0,Y0,Z0],[X0,Y1,Z0],[X1,Y1,Z0]], [ua,ub,ub,ua], [vb,vb,va,va], [P1,P1,P1,P1], false);
          const ut = tileUV(t, 7 / 16), ut2 = tileUV(t, 9 / 16), vt = tileV(t, 6 / 16), vt2 = tileV(t, 8 / 16);
          mb.quad([[X0,Y1,Z1],[X1,Y1,Z1],[X1,Y1,Z0],[X0,Y1,Z0]], [ut,ut2,ut2,ut], [vt2,vt2,vt,vt], [P1,P1,P1,P1], false);
        }
      }
    }
    return {o: mb.take(), on: mb.n, wt: mw.take(), wn: mw.n};
  }
  buildChunk(cx, cz) {
    const gl = this.gl, k = cx * this.w.ccz + cz, m = this.meshChunk(cx, cz);
    let c = this.chunks[k];
    if (!c) c = this.chunks[k] = {vb: gl.createBuffer(), wb: gl.createBuffer(), n: 0, wn: 0, cx, cz, d: 0, born: performance.now()};
    gl.bindBuffer(gl.ARRAY_BUFFER, c.vb); gl.bufferData(gl.ARRAY_BUFFER, m.o, gl.STATIC_DRAW); c.n = m.on;
    gl.bindBuffer(gl.ARRAY_BUFFER, c.wb); gl.bufferData(gl.ARRAY_BUFFER, m.wt, gl.STATIC_DRAW); c.wn = m.wn;
    this.stats.meshed++;
  }
  nbReady(cx, cz) { const w = this.w; for (let a = -1; a <= 1; a++) for (let b = -1; b <= 1; b++) { const x = cx + a, z = cz + b; if (x >= 0 && z >= 0 && x < w.ccx && z < w.ccz && !w.ready[x * w.ccz + z]) return false; } return true; }
  /* nearest-first meshing inside a time budget; returns the number of chunks still waiting */
  processDirty(budgetMs, px, pz) {
    const w = this.w; if (!w.dirty.size) return 0; const ccz = w.ccz;
    const pcx = Math.floor(px) >> 4, pcz = Math.floor(pz) >> 4, R = this.renderDist + 1, R2 = R * R;
    for (const k of w.urgent) { if (w.ready[k]) this.buildChunk((k / ccz) | 0, k % ccz); w.dirty.delete(k); } w.urgent.clear();
    const el = [];
    for (const k of w.dirty) {
      if (!w.ready[k]) { w.dirty.delete(k); continue; }
      const cx = (k / ccz) | 0, cz = k % ccz, dx = cx - pcx, dz = cz - pcz, d = dx * dx + dz * dz;
      if (d > R2 || !this.nbReady(cx, cz)) continue; el.push([d, k]);
    }
    if (!el.length) return 0; el.sort((a, b) => a[0] - b[0]);
    const t0 = performance.now(); let i = 0;
    for (; i < el.length; i++) { const k = el[i][1]; this.buildChunk((k / ccz) | 0, k % ccz); w.dirty.delete(k); if (performance.now() - t0 > budgetMs) { i++; break; } }
    return el.length - i;
  }
  /* streaming hooks */
  onShift(dcx, dcz) {
    const w = this.w, gl = this.gl, ccx = w.ccx, ccz = w.ccz, old = this.chunks, nw = new Array(ccx * ccz).fill(null);
    for (let cx = 0; cx < ccx; cx++) for (let cz = 0; cz < ccz; cz++) {
      const c = old[cx * ccz + cz]; if (!c) continue; const ncx = cx - dcx, ncz = cz - dcz;
      if (ncx >= 0 && ncz >= 0 && ncx < ccx && ncz < ccz) { c.cx = ncx; c.cz = ncz; nw[ncx * ccz + ncz] = c; } else { gl.deleteBuffer(c.vb); gl.deleteBuffer(c.wb); }
    }
    this.chunks = nw; this.crackKey = '';
  }
  reset() { const gl = this.gl; for (const c of this.chunks) if (c) { gl.deleteBuffer(c.vb); gl.deleteBuffer(c.wb); } this.chunks = new Array(this.w.ccx * this.w.ccz).fill(null); this.crackKey = ''; }
  loaded() { let n = 0; for (const c of this.chunks) if (c) n++; return n; }
  /* ---------------- sky colours ---------------- */
  /* v6: eye adaptation - the iris opens slowly in the dark (cave, night interior) and closes quickly in sunlight */
  adaptEye(fr) {
    const dt = Math.min(0.1, fr.dt || 0.016), c = fr.cam, w = this.w; let s = 1;
    try { s = Math.max(0, Math.min(1, w.skyAt(Math.floor(c.x), Math.floor(c.y), Math.floor(c.z)) / 15)); } catch (e) { s = 1; }
    const sd = this.sp ? this.sp.dayF : 1;
    const tgt = fr.under ? 1 : 1 + 0.26 * (1 - s) * (0.35 + 0.65 * sd) - 0.035 * s * sd;
    if (this.expo === undefined || !isFinite(this.expo)) this.expo = tgt;
    this.expo += (tgt - this.expo) * (1 - Math.exp(-(tgt > this.expo ? 0.9 : 2.6) * dt));
  }
  skyParams(dayTime) {
    const a = dayTime / 24000 * Math.PI * 2, sx = Math.cos(a), sy = Math.sin(a);
    const sun = [sx, sy, 0.28], l = Math.hypot(...sun); sun[0] /= l; sun[1] /= l; sun[2] /= l;
    const dayF = Math.max(0, Math.min(1, (sun[1] + 0.12) / 0.4)), dusk = Math.max(0, 1 - Math.abs(sun[1]) / 0.3) * (sun[1] > -0.3 ? 1 : 0);
    const mixc = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let zen = mixc([0.012, 0.018, 0.06], [0.26, 0.50, 0.93], dayF), hor = mixc([0.04, 0.06, 0.14], [0.72, 0.85, 1.0], dayF);
    hor = mixc(hor, [1.0, 0.62, 0.38], dusk * 0.75); zen = mixc(zen, [0.35, 0.38, 0.62], dusk * 0.35);
    const tint = mixc(mixc([0.50, 0.62, 1.0], [1, 1, 1], dayF), [1.0, 0.8, 0.68], dusk * 0.6);
    return {sun, moon: [-sun[0], -sun[1], -sun[2]], zen, hor, tint, dayF, dusk, night: 1 - dayF, light: 0.17 + 0.83 * dayF, cloudL: 0.25 + 0.75 * dayF};
  }
  /* ---------------- frame ---------------- */
  frustum(vp) {
    const p = []; const r = i => [vp[i], vp[4 + i], vp[8 + i], vp[12 + i]];
    const r0 = r(0), r1 = r(1), r2 = r(2), r3 = r(3);
    for (const [a, s] of [[r0, 1], [r0, -1], [r1, 1], [r1, -1], [r2, 1], [r2, -1]]) { const q = [r3[0] + s * a[0], r3[1] + s * a[1], r3[2] + s * a[2], r3[3] + s * a[3]]; const l = Math.hypot(q[0], q[1], q[2]); p.push(q.map(v => v / l)); }
    return p;
  }
  /* ---------------- frame ---------------- */
  frustum(vp) {
    const p = []; const r = i => [vp[i], vp[4 + i], vp[8 + i], vp[12 + i]];
    const r0 = r(0), r1 = r(1), r2 = r(2), r3 = r(3);
    for (const [a, s] of [[r0, 1], [r0, -1], [r1, 1], [r1, -1], [r2, 1], [r2, -1]]) { const q = [r3[0] + s * a[0], r3[1] + s * a[1], r3[2] + s * a[2], r3[3] + s * a[3]]; const l = Math.hypot(q[0], q[1], q[2]); p.push(q.map(v => v / l)); }
    return p;
  }
  lightMatrix(eye, sun, E) {
    const f = [-sun[0], -sun[1], -sun[2]], up = Math.abs(sun[1]) > 0.97 ? [1, 0, 0] : [0, 1, 0];
    let r = [f[1] * up[2] - f[2] * up[1], f[2] * up[0] - f[0] * up[2], f[0] * up[1] - f[1] * up[0]]; const rl = Math.hypot(r[0], r[1], r[2]); r = r.map(v => v / rl);
    const u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
    const texel = 2 * E / this.sh.size, dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    const cx = Math.floor(dot(eye, r) / texel) * texel, cy = Math.floor(dot(eye, u) / texel) * texel, cf = Math.floor(dot(eye, f) / texel) * texel;
    const c = [r[0] * cx + u[0] * cy + f[0] * cf, r[1] * cx + u[1] * cy + f[1] * cf, r[2] * cx + u[2] * cy + f[2] * cf];
    const near = 1, far = 360, pos = [c[0] - f[0] * 180, c[1] - f[1] * 180, c[2] - f[2] * 180];
    const o = new Float32Array(16); o[0] = 1 / E; o[5] = 1 / E; o[10] = -2 / (far - near); o[14] = -(far + near) / (far - near); o[15] = 1;
    return M4.mul(o, M4.view(pos, f, r, u));
  }
  shadowPass(eye, sun) {
    const gl = this.gl, sh = this.sh, E = this.shE; const lvp = this.lightMatrix(eye, sun, E);
    const key = this.stats.meshed + "|" + sh.size + "|" + E; if (this.shKey === key && this.shL && this.shL.every((v, i) => v === lvp[i])) return lvp; this.shKey = key; this.shL = lvp;   /* v3: unchanged light view + geometry -> keep the shadow map */
    gl.bindFramebuffer(gl.FRAMEBUFFER, sh.fb); gl.viewport(0, 0, sh.size, sh.size); gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LESS); gl.disable(gl.CULL_FACE); gl.disable(gl.BLEND);
    const p = this.pShadow; gl.useProgram(p); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, this.tex); gl.uniform1i(p.u.uTex, 0); gl.uniformMatrix4fv(p.u.uLVP, false, lvp);
    gl.enableVertexAttribArray(0); gl.enableVertexAttribArray(1);
    const lim = (E * 1.5 + 12) * (E * 1.5 + 12);
    for (const c of this.chunks) {
      if (!c || !c.n) continue; const mx = c.cx * 16, mz = c.cz * 16, dx = mx + 8 - eye[0], dz = mz + 8 - eye[2]; if (dx * dx + dz * dz > lim) continue;
      gl.uniform3f(p.u.uMO, mx, 0, mz); gl.bindBuffer(gl.ARRAY_BUFFER, c.vb);
      gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 24, 12); gl.drawArrays(gl.TRIANGLES, 0, c.n);
    }
    gl.disableVertexAttribArray(0); gl.disableVertexAttribArray(1); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return lvp;
  }
  render(fr, drawEntities, tile) {
    const gl = this.gl, w = this.w, cam = fr.cam; if (!tile) { this.resize(); this.adapt(fr.dt || 0.016); V10.govern(this, fr.dt || 0.016); this.adaptEye(fr); this.lastFr = fr; this.lastDraw = drawEntities; }
    const sp = this.skyParams(fr.dayTime); this.sp = sp;
    const aspect = this.canvas.width / this.canvas.height;
    const cyaw = Math.cos(cam.yaw), syaw = Math.sin(cam.yaw), cp = Math.cos(cam.pitch), spch = Math.sin(cam.pitch);
    const f = [-syaw * cp, spch, -cyaw * cp], r = [cyaw, 0, -syaw], u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
    const eye = [cam.x, cam.y, cam.z];
    let proj = M4.persp(cam.fov, aspect, 0.06, 700); if (tile) proj = M4.mul(tile.m, proj); const view = M4.view(eye, f, r, u), vp = M4.mul(proj, view); this.vp = vp;
    let fog = sp.hor, fogR = this.fogR, dayMul = sp.light;
    if (fr.under === 'water') { fog = [0.06 * sp.light + 0.02, 0.2 * sp.light + 0.03, 0.42 * sp.light + 0.05]; fogR = [1, 26]; }
    else if (fr.under === 'lava') { fog = [0.8, 0.28, 0.04]; fogR = [0.2, 3]; }
    const sunI = Math.max(0, Math.min(1, (sp.sun[1] - 0.02) / 0.3)) * (fr.under ? 0.3 : 1), du = Math.min(1, sp.dusk);
    const sunCol = [1.0, 0.96 - 0.34 * du, 0.86 - 0.5 * du];
    // ---- visibility (frustum + distance)
    const planes = this.frustum(vp), vis = [], maxD = this.renderDist * 16;
    for (const c of this.chunks) {
      if (!c || (c.n === 0 && c.wn === 0)) continue;
      const mx = c.cx * 16, mz = c.cz * 16; const dx = mx + 8 - eye[0], dz = mz + 8 - eye[2]; if (dx * dx + dz * dz > (maxD + 12) * (maxD + 12)) continue;
      let ok = true;
      for (const q of planes) { const px = q[0] > 0 ? mx + 16 : mx, py = q[1] > 0 ? Math.min(w.ny, w.topY[c.cx * w.ccz + c.cz] + 2) : 0, pz = q[2] > 0 ? mz + 16 : mz; if (q[0] * px + q[1] * py + q[2] * pz + q[3] < 0) { ok = false; break; } }
      if (ok) { c.d = dx * dx + dz * dz; vis.push(c); }
    }
    vis.sort((a, b) => a.d - b.d);   // front to back for the opaque pass (less overdraw)
    // ---- sun shadow map
    const useSh = this.shadowOn && this.sh && sunI > 0.06 && !fr.under;
    if (useSh) this.lvp = this.shadowPass(eye, sp.sun);
    this.stats.shadow = !!useSh;
    // ---- scene target
    const post = this.postOn && this.scene;
    if (post) { gl.bindFramebuffer(gl.FRAMEBUFFER, this.scene.fb); gl.viewport(0, 0, this.scene.w, this.scene.h); } else { gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, this.canvas.width, this.canvas.height); }
    gl.clearColor(fog[0], fog[1], fog[2], post ? 0 : 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    // sky
    gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE); gl.disable(gl.BLEND);
    let p = this.pSky; gl.useProgram(p); const t = Math.tan(cam.fov / 2);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.skyVB); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    const U = p.u, v3 = (n, a) => gl.uniform3f(U[n], a[0], a[1], a[2]);
    v3('uF', f); gl.uniform3f(U.uR, r[0] * t * aspect, r[1] * t * aspect, r[2] * t * aspect); gl.uniform3f(U.uU, u[0] * t, u[1] * t, u[2] * t);
    v3('uSun', sp.sun); v3('uMoon', sp.moon); v3('uZen', fr.under ? fog : sp.zen); v3('uHor', fr.under ? fog : sp.hor); v3('uCam', eye); gl.uniform2f(U.uOrg, w.ox, w.oz);
    gl.uniform1f(U.uDusk, sp.dusk); gl.uniform1f(U.uNight, sp.night); gl.uniform1f(U.uStars, Math.max(0, sp.night - 0.25) * (fr.under ? 0 : 1)); gl.uniform1f(U.uTime, fr.time);
    gl.uniform1f(U.uCloudY, 70); gl.uniform1f(U.uCloudL, sp.cloudL); gl.uniform1f(U.uDayF, sp.dayF); gl.uniform1f(U.uHDR, this.hdr ? 1 : 0);
    { const tw = tile ? tile.win : [-1, -1, 1, 1]; gl.uniform4f(U.uWin, (tw[0] + tw[2]) / 2, (tw[1] + tw[3]) / 2, (tw[2] - tw[0]) / 2, (tw[3] - tw[1]) / 2); }
    gl.drawArrays(gl.TRIANGLES, 0, 3); gl.disableVertexAttribArray(0);
    // world
    gl.enable(gl.DEPTH_TEST); gl.enable(gl.CULL_FACE); gl.cullFace(gl.BACK); gl.depthFunc(gl.LEQUAL);
    p = this.pWorld; gl.useProgram(p); const W = p.u;
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, this.tex); gl.uniform1i(W.uTex, 0);
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, useSh ? this.sh.tex : this.dummy); gl.uniform1i(W.uShadow, 1);
    gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, this.nrm); gl.uniform1i(W.uNrm, 2);
    if (this.v9) { gl.activeTexture(gl.TEXTURE3); gl.bindTexture(gl.TEXTURE_2D, this.hgt || this.dummy); gl.uniform1i(W.uHgt, 3); gl.uniform1f(W.uPom, (this.pom && this.hgt && this.bump) ? 1 : 0); }
    gl.activeTexture(gl.TEXTURE0);
    gl.uniformMatrix4fv(W.uVP, false, vp); gl.uniformMatrix4fv(W.uLVP, false, this.lvp); gl.uniform1f(W.uTime, fr.time); gl.uniform3f(W.uCam, eye[0], eye[1], eye[2]); gl.uniform2f(W.uOrg, w.ox, w.oz);
    gl.uniform1f(W.uDay, dayMul); gl.uniform3f(W.uSkyTint, sp.tint[0], sp.tint[1], sp.tint[2]); gl.uniform3f(W.uFog, fog[0], fog[1], fog[2]); gl.uniform2f(W.uFogR, fogR[0], fogR[1]);
    gl.uniform3f(W.uSunDir, sp.sun[0], sp.sun[1], sp.sun[2]); gl.uniform3f(W.uSunCol, sunCol[0], sunCol[1], sunCol[2]); gl.uniform1f(W.uSunI, sunI);
    gl.uniform3f(W.uHorC, sp.hor[0], sp.hor[1], sp.hor[2]); gl.uniform3f(W.uZenC, sp.zen[0], sp.zen[1], sp.zen[2]);
    gl.uniform1f(W.uSh, useSh ? 1 : 0); const ss = this.sh ? 1 / this.sh.size : 0; gl.uniform2f(W.uShTexel, ss, ss);
    gl.uniform1f(W.uPass, 0); gl.uniform1f(W.uFade, 1); gl.uniform3f(W.uMO, 0, 0, 0); gl.uniform1f(W.uUnder, fr.under ? 1 : 0); gl.uniform1f(W.uHDR, this.hdr ? 1 : 0); gl.uniform1f(W.uBump, this.bump ? 1 : 0); gl.uniform1f(W.uBevel, this.bump ? (this.bevel || 0) : 0);
    for (let i = 0; i < 3; i++) gl.enableVertexAttribArray(i);
    const bindV = vb => { gl.bindBuffer(gl.ARRAY_BUFFER, vb); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 24, 12); gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, 24, 20); };
    let tris = 0;
    const nowMs = performance.now(), fadeOf = tile ? () => 1 : c => { const a = (nowMs - (c.born || 0)) / 650; return a >= 1 ? 1 : a <= 0 ? 0 : a * a * (3 - 2 * a); };
    for (const c of vis) if (c.n) { gl.uniform1f(W.uFade, fadeOf(c)); gl.uniform3f(W.uMO, c.cx * 16, 0, c.cz * 16); bindV(c.vb); gl.drawArrays(gl.TRIANGLES, 0, c.n); tris += c.n / 3; }
    gl.uniform1f(W.uFade, 1); gl.uniform3f(W.uMO, 0, 0, 0);
    // crack overlay
    if (fr.crack) {
      const key = fr.crack.x + ',' + fr.crack.y + ',' + fr.crack.z + ',' + fr.crack.stage;
      if (key !== this.crackKey) { this.crackKey = key; const mb = new MeshBuf(), s = 0.003; const tile = T['crack' + fr.crack.stage]; const P = pack(255, 0, 255, 96);
        for (let ff = 0; ff < 6; ff++) { const F = FACES[ff]; const pp = F.c.map(c => [fr.crack.x - s + c[0] * (1 + 2 * s), fr.crack.y - s + c[1] * (1 + 2 * s), fr.crack.z - s + c[2] * (1 + 2 * s)]); mb.quad(pp, FUV.map(a => tileUV(tile, a[0])), FUV.map(a => tileV(tile, a[1])), [P,P,P,P], false); }
        gl.bindBuffer(gl.ARRAY_BUFFER, this.crackVB); gl.bufferData(gl.ARRAY_BUFFER, mb.take(), gl.DYNAMIC_DRAW); this.crackN = mb.n; }
      bindV(this.crackVB); gl.drawArrays(gl.TRIANGLES, 0, this.crackN);
    }
    for (let i = 0; i < 3; i++) gl.disableVertexAttribArray(i);
    // entities + outline
    p = this.pEnt; gl.useProgram(p); this.ent = p; const E = p.u;
    gl.uniformMatrix4fv(E.uVP, false, vp); gl.uniform3f(E.uCam, eye[0], eye[1], eye[2]); gl.uniform3f(E.uFog, fog[0], fog[1], fog[2]); gl.uniform2f(E.uFogR, fogR[0], fogR[1]);
    gl.enableVertexAttribArray(0); gl.enableVertexAttribArray(1);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.cubeVB); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 24, 12);
    gl.uniform1f(E.uFlat, 0); gl.uniform1f(E.uAlpha, 1); gl.uniform4f(E.uFlash, 0, 0, 0, 0);
    try { V10.entFrame(this, E, sp, sunI, sunCol, dayMul, fog, fogR, eye, vp, fr.time); } catch (e10) { V10.fail(e10); }
    this.lightMul = dayMul; this.skyTint = sp.tint;
    this.vpNow = vp; if (drawEntities) drawEntities(this);
    if (this.v10) V10.flush(this);
    if (fr.sel) {
      gl.disable(gl.CULL_FACE); gl.uniform1f(E.uFlat, 1); gl.uniform3f(E.uColor, 0, 0, 0); gl.uniform3f(E.uLight, 1, 1, 1); gl.uniform1f(E.uAlpha, 0.85);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.edgeVB); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 24, 12);
      gl.uniformMatrix4fv(E.uM, false, M4.mul(M4.trans(fr.sel.x + 0.5, fr.sel.y + fr.sel.h / 2, fr.sel.z + 0.5), M4.scale(1.004, fr.sel.h * 1.004, 1.004)));
      gl.drawArrays(gl.LINES, 0, 24); gl.enable(gl.CULL_FACE);
    }
    gl.disableVertexAttribArray(1); gl.disableVertexAttribArray(0);
    // water (back to front)
    gl.enable(gl.BLEND); gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
    p = this.pWorld; gl.useProgram(p); gl.uniform1f(p.u.uPass, 1);
    for (let i = 0; i < 3; i++) gl.enableVertexAttribArray(i);
    if (fr.under === 'water') gl.disable(gl.CULL_FACE);
    for (let i = vis.length - 1; i >= 0; i--) { const c = vis[i]; if (c.wn) { gl.uniform1f(p.u.uFade, fadeOf(c)); gl.uniform3f(p.u.uMO, c.cx * 16, 0, c.cz * 16); bindV(c.wb); gl.drawArrays(gl.TRIANGLES, 0, c.wn); tris += c.wn / 3; } }
    gl.uniform1f(p.u.uFade, 1);
    gl.uniform3f(p.u.uMO, 0, 0, 0);
    gl.depthMask(true); gl.disable(gl.BLEND); gl.enable(gl.CULL_FACE);
    for (let i = 0; i < 3; i++) gl.disableVertexAttribArray(i);
    this.stats.tris = tris | 0; this.stats.chunks = vis.length; this.stats.scale = this.scale; this.stats.w = this.iw; this.stats.h = this.ih;
    if (this.v10 && fr.hand) { try { V10.hand(this, fr, sp, sunI, sunCol, tile, aspect, fog, dayMul); } catch (e10) { V10.fail(e10); } }
    if (post) this.postPass(fr, sp, vp, eye, sunI, du, tile);
  }
  postPass(fr, sp, vp, eye, sunI, du, tile) {
    const gl = this.gl, sc = this.scene; gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE); gl.disable(gl.BLEND);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.skyVB); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    const bloom = this.bloomOn && !fr.under, rays = this.raysOn && !fr.under, hdr = this.hdr ? 1 : 0;
    gl.activeTexture(gl.TEXTURE0);
    if (!tile) {
      if (bloom) {
        const A = this.bloomA, B = this.bloomB, Cc = this.bloomC, D = this.bloomD, bl = this.pBlur;
        gl.bindFramebuffer(gl.FRAMEBUFFER, A.fb); gl.viewport(0, 0, A.w, A.h); gl.useProgram(this.pBright); gl.bindTexture(gl.TEXTURE_2D, sc.tex); gl.uniform1i(this.pBright.u.uScene, 0); gl.uniform2f(this.pBright.u.uTexel, 1 / sc.w, 1 / sc.h); gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.useProgram(bl); gl.uniform1i(bl.u.uScene, 0);
        gl.bindFramebuffer(gl.FRAMEBUFFER, B.fb); gl.bindTexture(gl.TEXTURE_2D, A.tex); gl.uniform2f(bl.u.uDir, 1 / A.w, 0); gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.bindFramebuffer(gl.FRAMEBUFFER, A.fb); gl.bindTexture(gl.TEXTURE_2D, B.tex); gl.uniform2f(bl.u.uDir, 0, 1 / A.h); gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.bindFramebuffer(gl.FRAMEBUFFER, Cc.fb); gl.viewport(0, 0, Cc.w, Cc.h); gl.bindTexture(gl.TEXTURE_2D, A.tex); gl.uniform2f(bl.u.uDir, 3 / A.w, 0); gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.bindFramebuffer(gl.FRAMEBUFFER, D.fb); gl.bindTexture(gl.TEXTURE_2D, Cc.tex); gl.uniform2f(bl.u.uDir, 1.4 / Cc.w, 0); gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.bindFramebuffer(gl.FRAMEBUFFER, Cc.fb); gl.bindTexture(gl.TEXTURE_2D, D.tex); gl.uniform2f(bl.u.uDir, 0, 1.4 / Cc.h); gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
      let strength = 0, ux = 0.5, uy = 0.5;
      const sx = eye[0] + sp.sun[0] * 400, sy = eye[1] + sp.sun[1] * 400, sz = eye[2] + sp.sun[2] * 400;
      const cx = vp[0] * sx + vp[4] * sy + vp[8] * sz + vp[12], cy = vp[1] * sx + vp[5] * sy + vp[9] * sz + vp[13], cw = vp[3] * sx + vp[7] * sy + vp[11] * sz + vp[15];
      if (cw > 0.1) { const nx = cx / cw, ny = cy / cw; ux = nx * 0.5 + 0.5; uy = ny * 0.5 + 0.5; strength = sunI * Math.max(0, Math.min(1, (1.7 - Math.max(Math.abs(nx), Math.abs(ny))) / 0.7)) * (1 - du * 0.3); }
      if (rays) {
        const R = this.rays, p = this.pRays; gl.bindFramebuffer(gl.FRAMEBUFFER, R.fb); gl.viewport(0, 0, R.w, R.h); gl.useProgram(p);
        gl.bindTexture(gl.TEXTURE_2D, sc.tex); gl.uniform1i(p.u.uScene, 0); gl.uniform3f(p.u.uSun, ux, uy, fr.under ? 0 : strength); gl.uniform1f(p.u.uHDR, hdr); gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
    }
    if (tile) { gl.bindFramebuffer(gl.FRAMEBUFFER, this.outT.fb); gl.viewport(0, 0, this.outT.w, this.outT.h); }
    else { gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, this.canvas.width, this.canvas.height); }
    const p = this.pPost, P = p.u; gl.useProgram(p);
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, sc.tex); gl.uniform1i(P.uScene, 0);
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, bloom ? this.bloomA.tex : this.dummy); gl.uniform1i(P.uBloom, 1);
    gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, bloom ? this.bloomC.tex : this.dummy); gl.uniform1i(P.uBloom2, 2);
    gl.activeTexture(gl.TEXTURE3); gl.bindTexture(gl.TEXTURE_2D, rays ? this.rays.tex : this.dummy); gl.uniform1i(P.uRaysT, 3); gl.activeTexture(gl.TEXTURE0);
    gl.uniform2f(P.uTexel, 1 / sc.w, 1 / sc.h);
    if (tile) { gl.uniform2f(P.uRes, tile.W, tile.H); gl.uniform4f(P.uTile, tile.ox, tile.oy, tile.sx, tile.sy); } else { gl.uniform2f(P.uRes, this.canvas.width, this.canvas.height); gl.uniform4f(P.uTile, 0, 0, 1, 1); }
    gl.uniform1f(P.uBloomI, bloom ? 0.55 : 0); gl.uniform1f(P.uBloom2I, bloom ? (hdr ? 0.34 : 0.22) : 0);
    gl.uniform1f(P.uExposure, (1.0 + 0.06 * sp.dayF) * (this.expo || 1)); gl.uniform1f(P.uTime, fr.time);
    gl.uniform1f(P.uFxaa, !tile && this.fxaaOn && this.effScale < 1.45 ? 1 : 0); gl.uniform1f(P.uSS, tile ? 1 : this.effScale);
    gl.uniform1f(P.uVig, 0.32); gl.uniform1f(P.uSat, 1.1); gl.uniform1f(P.uRays, rays ? 1 : 0);
    gl.uniform1f(P.uGrade, this.grade); gl.uniform1f(P.uNight, sp.night); gl.uniform1f(P.uSharp, this.sharp);
    gl.drawArrays(gl.TRIANGLES, 0, 3); gl.disableVertexAttribArray(0);
  }
  /* ---------------- photo mode: tiled off-screen render (up to 16K), one global frame for bloom/rays, per-tile sub-frusta ---------------- */
  async capture(W, T, onProg) {
    const gl = this.gl, fr = this.lastFr, dr = this.lastDraw; if (!fr || !this.postOn || !this.scene) throw new Error('post chain required');
    const asp = this.canvas.width / this.canvas.height; W = Math.round(W); const H = Math.round(W / asp);
    T = Math.max(256, Math.min(T || 1536, this.maxTex, 2048));
    const out = document.createElement('canvas'); out.width = W; out.height = H; const g = out.getContext('2d'); if (!g) throw new Error('canvas too large');
    this.render(fr, dr);                                    // fresh global frame -> bloom / rays buffers
    const sv = {scene: this.scene, dr: this.dr}; const ts = this.mkTarget(T, T, true, this.hdr), to = this.mkTarget(T, T, false, false);
    if (!ts.ok || !to.ok) { this.freeTarget(ts); this.freeTarget(to); throw new Error('tile target'); }
    this.scene = ts; this.outT = to; this.dr = false;
    const cols = Math.ceil(W / T), rows = Math.ceil(H / T), buf = new Uint8Array(T * T * 4), img = new ImageData(T, T); let n = 0;
    const fxaa0 = this.fxaaOn; this.fxaaOn = false;
    try {
      for (let ty = 0; ty < rows; ty++) for (let tx = 0; tx < cols; tx++) {
        const px = tx * T, py = ty * T, tw = Math.min(T, W - px), th = Math.min(T, H - py);
        const x0 = px / W * 2 - 1, x1 = (px + T) / W * 2 - 1, y1 = 1 - py / H * 2, y0 = 1 - (py + T) / H * 2;
        const m = M4.id(); m[0] = 2 / (x1 - x0); m[5] = 2 / (y1 - y0); m[12] = -(x1 + x0) / (x1 - x0); m[13] = -(y1 + y0) / (y1 - y0);
        const tile = {m, W, H, ox: px / W, oy: 1 - (py + T) / H, sx: T / W, sy: T / H, win: [x0, y0, x1, y1]};
        this.render(fr, dr, tile);
        gl.bindFramebuffer(gl.FRAMEBUFFER, to.fb); gl.readPixels(0, 0, T, T, gl.RGBA, gl.UNSIGNED_BYTE, buf); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        for (let r = 0; r < th; r++) img.data.set(buf.subarray((T - 1 - r) * T * 4, (T - 1 - r) * T * 4 + tw * 4), r * T * 4);
        g.putImageData(img, px, py, 0, 0, tw, th);
        n++; if (onProg) onProg(n, cols * rows);
        await new Promise(res => setTimeout(res, 0));
      }
    } finally { this.scene = sv.scene; this.dr = sv.dr; this.outT = null; this.fxaaOn = fxaa0; this.freeTarget(ts); this.freeTarget(to); }
    return {canvas: out, w: W, h: H};
  }
  /* draw one box with the entity program. colour rgb 0..1, light rgb multiplier */
  box(model, color, light, flash, alpha) {
    const gl = this.gl, E = this.ent.u;
    gl.uniformMatrix4fv(E.uM, false, model); gl.uniform3f(E.uColor, color[0], color[1], color[2]); gl.uniform3f(E.uLight, light[0], light[1], light[2]);
    gl.uniform4f(E.uFlash, flash ? flash[0] : 0, flash ? flash[1] : 0, flash ? flash[2] : 0, flash ? flash[3] : 0); gl.uniform1f(E.uAlpha, alpha === undefined ? 1 : alpha);
    gl.drawArrays(gl.TRIANGLES, 0, 36);
  }
  /* v4: soft contact shadow under an entity (fades with height above the ground) */
  blob(x, y, z, rad) {
    const w = this.w, ix = Math.floor(x), iz = Math.floor(z); let gy = Math.floor(y + 0.3), n = 0;
    while (gy > 0 && n < 8 && !w.solid(ix, gy - 1, iz)) { gy--; n++; }
    if (n >= 8) return; const k = Math.max(0, 1 - Math.max(0, y - gy) / 5); if (k <= 0.03) return;
    const gl = this.gl, s = rad * 2 * (0.72 + 0.28 * k); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
    this.box(M4.mul(M4.trans(x, gy + 0.02, z), M4.scale(s, 0.01, s)), [0, 0, 0], [1, 1, 1], null, 0.36 * k);
    gl.depthMask(true); gl.disable(gl.BLEND);
  }
  /* brightness an entity should have at a world position */
  lightAt(x, y, z) {
    const w = this.w, ix = Math.floor(x), iy = Math.floor(y + 0.5), iz = Math.floor(z);
    const s = Math.pow(w.skyAt(ix, iy, iz) / 15, 1.55) * this.lightMul, b = Math.pow(w.blkAt(ix, iy, iz) / 15, 1.9), t = this.skyTint;
    return [Math.max(t[0] * s, 1.18 * b) + 0.03, Math.max(t[1] * s, 0.9 * b) + 0.03, Math.max(t[2] * s, 0.62 * b) + 0.03];
  }
}

/* ---- v10 "Cinema": real 3-D items (drops + first-person hand), cinematic entity light, frame-time governor ----
   Additive only: no world generation, save, network, recipe or input code is touched.  Every new GPU path is compile-tested at start-up
   and silently falls back to the exact v9 behaviour (flat boxes + the CSS hand) if a driver refuses it or a self-check disagrees. */
/*MK10-EXTRUDE-BEGIN*/
function v10Sides(m) {            /* m: 16x16 opacity mask (1 = opaque). Returns [x, y, dir, ...] in raster order. dir 0=-x 1=+x 2=up 3=down */
  const out = [];
  for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) {
    if (!m[y * 16 + x]) continue;
    if (x === 0 || !m[y * 16 + x - 1]) out.push(x, y, 0);
    if (x === 15 || !m[y * 16 + x + 1]) out.push(x, y, 1);
    if (y === 0 || !m[(y - 1) * 16 + x]) out.push(x, y, 2);
    if (y === 15 || !m[(y + 1) * 16 + x]) out.push(x, y, 3);
  }
  return out;
}
function v10Fnv(list, h) { h = h === undefined ? 0x811c9dc5 : h; for (const v of list) { h ^= v & 255; h = Math.imul(h, 16777619) >>> 0; } return h >>> 0; }
function v10SelfTest() {
  let st = 12345, h = 0x811c9dc5;
  for (let k = 0; k < 64; k++) {
    const m = new Uint8Array(256); let n = 0;
    for (let i = 0; i < 256; i++) { st = (Math.imul(st, 1664525) + 1013904223) >>> 0; m[i] = ((st >>> 16) & 3) !== 0 ? 1 : 0; n += m[i]; }
    const s = v10Sides(m), ns = s.length / 3;
    h = v10Fnv([n & 255, (n >> 8) & 255, ns & 255, (ns >> 8) & 255], h); h = v10Fnv(s, h);
  }
  return h >>> 0;
}
/*MK10-EXTRUDE-END*/

/* ---------------- shaders ---------------- */
const VS_ITEM = `attribute vec3 aPos; attribute vec3 aNor; attribute vec2 aUV; uniform mat4 uVP,uM;
varying vec3 vWP; varying vec3 vN; varying vec3 vLP; varying vec3 vLN; varying vec2 vUV;
void main(){ vec4 w=uM*vec4(aPos,1.0); vWP=w.xyz; vN=normalize(mat3(uM[0].xyz,uM[1].xyz,uM[2].xyz)*aNor); vLP=aPos; vLN=aNor; vUV=aUV; gl_Position=uVP*w; }`;
const FS_ITEM = `#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D uTex;
uniform vec3 uLight,uSunDir,uSunCol,uHor,uZen,uFog,uCamP; uniform vec2 uFogR;
uniform float uSunK,uSky,uDay,uRough,uMetal,uEnv,uSpark,uEmis,uBump,uEdge,uHand,uTime,uBright;
varying vec3 vWP; varying vec3 vN; varying vec3 vLP; varying vec3 vLN; varying vec2 vUV;
float luma3(vec3 c){ return dot(c,vec3(0.299,0.587,0.114)); }
#ifdef HQ
vec3 bumpN(vec3 N, vec3 p, float h, float k){
  vec3 dpx=dFdx(p), dpy=dFdy(p); float dhx=dFdx(h), dhy=dFdy(h);
  vec3 r1=cross(dpy,N), r2=cross(N,dpx); float det=dot(dpx,r1);
  vec3 g=sign(det)*(dhx*r1+dhy*r2);
  return normalize(abs(det)*N-k*g); }
#endif
void main(){
  vec4 t=texture2D(uTex,vUV); if(t.a<0.5) discard;
  vec3 alb=t.rgb*uBright; vec3 N=normalize(vN);
#ifdef HQ
  N=bumpN(N,vWP,luma3(alb),uBump);
#endif
  vec3 V=normalize(uCamP-vWP); vec3 L=normalize(uSunDir); float ndl=dot(N,L);
  float dif=clamp((ndl+0.30)/1.30,0.0,1.0); float sk=uSunK*smoothstep(0.25,0.85,uSky);
  float hm=0.80+0.20*N.y;
  vec3 a=abs(vLP); vec3 m=vec3(1.0)-abs(vLN); float e=max(max(a.x*m.x,a.y*m.y),a.z*m.z); float edge=smoothstep(0.42,0.5,e)*uEdge;
  vec3 lit=uLight*(0.84*hm)+uSunCol*sk*dif*0.52*(1.0-0.5*uMetal);
  vec3 c=alb*lit*(1.0-0.18*edge)*(1.0-0.55*uMetal);
  vec3 H=normalize(L+V); float nh=max(dot(N,H),0.0), nv=max(dot(N,V),0.001), nl=max(ndl,0.0), lh=max(dot(L,H),0.0);
  float al=max(uRough*uRough,0.035); float al2=al*al; float dn=nh*nh*(al2-1.0)+1.0; float D=al2/(3.14159265*dn*dn);
  vec3 F0=mix(vec3(0.04),alb,uMetal); vec3 F=F0+(vec3(1.0)-F0)*pow(1.0-lh,5.0); float Vis=0.25/max(lh*lh,0.04);
  c+=uSunCol*sk*min(D*Vis,8.0)*F*nl*(0.55+0.6*uMetal);
  vec3 R=reflect(-V,N); vec3 env=mix(uHor,uZen,pow(clamp(R.y,0.0,1.0),0.5))*max(uDay,0.12);
  vec3 Fe=F0+(max(vec3(1.0-uRough),F0)-F0)*pow(1.0-nv,5.0);
  c+=env*Fe*uEnv*smoothstep(0.1,0.8,uSky)*0.6*mix(vec3(1.0),alb,uMetal);
  c+=uLight*pow(1.0-nv,3.0)*0.10;
  float sw=smoothstep(0.93,1.0,sin((vUV.x+vUV.y*1.6)*8.0-uTime*2.2)); c+=sw*uSpark*vec3(1.0,0.96,0.85)*(0.25+0.9*luma3(alb))*(0.3+0.7*clamp(sk+0.3,0.0,1.0));
  c=max(c,alb*uEmis*1.25);
  float dist=length(uCamP-vWP); float fg=uHand>0.5?0.0:clamp((dist-uFogR.x)/(uFogR.y-uFogR.x),0.0,1.0); c=mix(c,uFog,fg*fg);
  gl_FragColor=vec4(c,1.0); }`;

/* ---------------- sprite source: 16 px art -> Scale2x x2 (64 px) + dilated edges + fine material grain ---------------- */
function v10Source(id) {
  try {
    if (id >= 256) return itemCanvas(id).getContext('2d').getImageData(0, 0, 16, 16).data;
    const t = BL[id].t[0];
    return ATLAS.getContext('2d').getImageData((t % 16) * 16, (t >> 4) * 16, 16, 16).data;
  } catch (e) { return null; }
}
function v10Epx(a, w, h) {       /* Scale2x / EPX on packed 0xAABBGGRR ints; never copies a transparent neighbour into an opaque pixel */
  const o = new Uint32Array(w * h * 4), W = w * 2, op = v => (v >>> 24) >= 128;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const P = a[y * w + x], A = y > 0 ? a[(y - 1) * w + x] : P, B = x < w - 1 ? a[y * w + x + 1] : P, C = x > 0 ? a[y * w + x - 1] : P, D = y < h - 1 ? a[(y + 1) * w + x] : P;
    let p1 = P, p2 = P, p3 = P, p4 = P;
    if (op(P)) {
      if (C === A && C !== D && A !== B && op(A)) p1 = A;
      if (A === B && A !== C && B !== D && op(B)) p2 = B;
      if (D === C && D !== B && C !== A && op(C)) p3 = C;
      if (B === D && B !== A && D !== C && op(D)) p4 = D;
    }
    const i = (y * 2) * W + x * 2; o[i] = p1; o[i + 1] = p2; o[i + W] = p3; o[i + W + 1] = p4;
  }
  return o;
}
function v10Sprite(id) {
  const src = v10Source(id); if (!src) return null;
  const a = new Uint32Array(256), mask = new Uint8Array(256);
  for (let i = 0; i < 256; i++) { const al = src[i * 4 + 3]; mask[i] = al >= 128 ? 1 : 0; a[i] = ((al << 24) | (src[i * 4 + 2] << 16) | (src[i * 4 + 1] << 8) | src[i * 4]) >>> 0; }
  const b = v10Epx(v10Epx(a, 16, 16), 32, 32), N = 64, out = new Uint8Array(N * N * 4), solid = new Uint8Array(N * N);
  const nz = (x, y, s) => { let h = (Math.imul(x + 1, 374761393) ^ Math.imul(y + 7, 668265263) ^ Math.imul(id + 3, 2246822519) ^ s) >>> 0; h = Math.imul(h ^ (h >>> 13), 1274126177) >>> 0; return ((h ^ (h >>> 16)) & 1023) / 1023; };
  for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
    const i = y * N + x, px = b[i], o = i * 4;
    if (!mask[(y >> 2) * 16 + (x >> 2)]) continue;
    const g = 1 + (nz(x, y, 17) - 0.5) * 0.06 + (nz(x >> 1, y >> 1, 91) - 0.5) * 0.05;       /* zero-mean grain: keeps the art's average colour */
    out[o] = Math.min(255, (px & 255) * g); out[o + 1] = Math.min(255, ((px >>> 8) & 255) * g); out[o + 2] = Math.min(255, ((px >>> 16) & 255) * g); out[o + 3] = 255; solid[i] = 1;
  }
  for (let pass = 0; pass < 2; pass++) {                      /* dilate colour into transparent texels so bilinear taps never darken the silhouette */
    const snap = solid.slice();
    for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
      const i = y * N + x; if (snap[i]) continue; let r = 0, g = 0, bl = 0, n = 0;
      for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) { const xx = x + dx, yy = y + dy; if (xx < 0 || yy < 0 || xx >= N || yy >= N) continue; const j = yy * N + xx; if (snap[j]) { r += out[j * 4]; g += out[j * 4 + 1]; bl += out[j * 4 + 2]; n++; } }
      if (n) { out[i * 4] = r / n; out[i * 4 + 1] = g / n; out[i * 4 + 2] = bl / n; solid[i] = 1; out[i * 4 + 3] = 0; }
    }
  }
  return {data: out, mask, N};
}

/* ---------------- materials (rough, metal, env, spark, emis, bump, edge, bright) ---------------- */
function v10Mat(id) {
  if (id < 256) {
    const b = BL[id], nm = b ? b.name : '', em = b && b.em ? b.em / 15 : 0;
    if (/钻石/.test(nm)) return [0.22, 0.0, 0.9, 0.7, em, 0.9, 1, 1];
    if (/金块|铁块|矿|冰|玻璃|黑曜/.test(nm)) return [0.34, /块/.test(nm) ? 0.7 : 0.0, 0.8, /金|钻/.test(nm) ? 0.5 : 0.15, em, 0.9, 1, 1];
    return [0.82, 0, 0.12, 0, em, 0.9, 1, 1];
  }
  const ti = toolInfo(id), nm = itemName(id);
  if (ti) { if (ti.tier === 0) return [0.72, 0, 0.12, 0, 0, 1, 0, 1]; if (ti.tier === 1) return [0.78, 0, 0.12, 0, 0, 1, 0, 1]; if (ti.tier === 3) return [0.16, 0.2, 1, 0.8, 0, 1, 0, 1]; return [0.30, 0.9, 1, ti.tier === 4 ? 0.5 : 0.1, 0, 1, 0, 1]; }
  if (/钻石/.test(nm)) return [0.14, 0.25, 1, 1, 0, 1, 0, 1.04];
  if (/金/.test(nm)) return [0.24, 0.95, 1, 0.55, 0, 1, 0, 1];
  if (/铁/.test(nm)) return [0.30, 0.95, 1, 0.1, 0, 1, 0, 1];
  if (/苹果|猪排|猪肉/.test(nm)) return [0.34, 0, 0.5, 0, 0, 1, 0, 1];
  if (/煤/.test(nm)) return [0.42, 0.0, 0.4, 0.05, 0, 1, 0, 1];
  return [0.66, 0, 0.22, 0, 0, 1, 0, 1];
}

const V10 = {
  on: false, handOn: false, cache: {}, tcache: {}, err: 0, swingT: -1, eq: 1, lastId: -1, hl: null, hs: 1, gv: {t: 0, bad: 0, good: 0, lvl: 0}, info: 'off', stamp: 0, ready: 0,
  enabled() { const f = window.__MK && window.__MK.flags; return !(f && f.v10 === false); },
  post(r, V6D) {          /* post-processing with the v10 branch (CAS sharpen, TPDF dither, ACES blend, halation, Karis bloom) */
    if (V10.enabled()) { try { const p = r.prog(VS_POST, FS_POST, ['aP'], V6D + '#define V10 1\n'); r.v10p = true; return p; } catch (e) { console.warn('[v10] post rejected -> v9 post', e); } }
    return r.prog(VS_POST, FS_POST, ['aP'], V6D);
  },
  attach(r) {
    r.v10 = false; r.v10F = null; if (!V10.enabled()) { V10.info = 'disabled by CONFIG'; return; }
    try {
      const want = window.__MK && window.__MK.v10 ? window.__MK.v10.fnv : null, got = v10SelfTest();
      if (want !== null && want !== undefined && (want >>> 0) !== got) throw new Error('item extruder mismatch (python ' + want + ' / js ' + got + ')');
      r.pItem = r.prog(VS_ITEM, FS_ITEM, ['aPos', 'aNor', 'aUV'], r.hq ? '#extension GL_OES_standard_derivatives : enable\n#define HQ 1\n' : '');
      r.v10 = true; V10.on = true; V10.handOn = true; V10.info = '3-D items + hand ' + (want === null || want === undefined ? '(self-check only)' : '(python == js)');
      V10.warm(r);
    } catch (e) { console.warn('[v10] 3-D items disabled -> v9 look', e); V10.info = 'fallback: ' + String(e && e.message || e).slice(0, 60); V10.on = V10.handOn = false; }
  },
  fail(e) { V10.err++; console.warn('[v10] runtime error', e); if (V10.err >= 3) { V10.on = V10.handOn = false; V10.info = 'fallback after errors'; document.body.classList.remove('v10hand'); } },
  warm(r) {                /* build the meshes + textures of every item in idle time so the first drop / first hand never hitches */
    const ids = []; for (const k in ITEMS) ids.push(+k); for (let i = 1; i < 256; i++) if (BL[i] && !BL[i].liq && SHAPE[i] !== SH.LIQ && ITEMS[i] === undefined) ids.push(i);
    let i = 0; const tick = () => { if (!V10.on) return; const t0 = performance.now(); try { while (i < ids.length && performance.now() - t0 < 4) V10.mesh(r, ids[i++]); } catch (e) { return; } if (i < ids.length) setTimeout(tick, 60); else V10.ready = ids.length; };
    setTimeout(tick, 2500);
  },
  mesh(r, id) {            /* cached GPU mesh: cube (atlas) for blocks, 3-D extruded 64 px sprite for items / plants / torches */
    let M = V10.cache[id]; if (M !== undefined) return M || null;
    const gl = r.gl; M = false;
    try {
      const b = id < 256 ? BL[id] : null, v = [];
      if (id < 256 && !b) { V10.cache[id] = false; return null; }
      if (b && (b.sh === SH.CUBE || b.sh === SH.SLAB)) {
        const hh = b.sh === SH.SLAB ? HH[id] : 1;
        for (let f = 0; f < 6; f++) {
          const F = FACES[f]; let tile = b.t[f]; if (f === 4 && b.front >= 0) tile = b.front; const side = f !== 2 && f !== 3;
          for (const k of [0, 1, 2, 0, 2, 3]) { const c = F.c[k], fv = FUV[k][1]; v.push(c[0] - 0.5, (c[1] - 0.5) * hh, c[2] - 0.5, F.n[0], F.n[1], F.n[2], tileUV(tile, FUV[k][0]), tileV(tile, side ? 1 - (1 - fv) * hh : fv)); }
        }
        M = {cube: true, n: 36, tex: null, scale: 0.34, mat: v10Mat(id)};
      } else {
        const S = v10Sprite(id); if (!S) { V10.cache[id] = false; return null; }
        const th = 0.0625 * 0.5, q = (x, y, z, nx, ny, nz, u, w) => v.push(x, y, z, nx, ny, nz, u, w);
        const quad = (p, n, uv) => { for (const k of [0, 1, 2, 0, 2, 3]) q(p[k][0], p[k][1], p[k][2], n[0], n[1], n[2], uv[k][0], uv[k][1]); };
        quad([[-.5, -.5, th], [.5, -.5, th], [.5, .5, th], [-.5, .5, th]], [0, 0, 1], [[0, 1], [1, 1], [1, 0], [0, 0]]);
        quad([[.5, -.5, -th], [-.5, -.5, -th], [-.5, .5, -th], [.5, .5, -th]], [0, 0, -1], [[1, 1], [0, 1], [0, 0], [1, 0]]);
        const sd = v10Sides(S.mask);
        for (let i = 0; i < sd.length; i += 3) {
          const x = sd[i], y = sd[i + 1], d = sd[i + 2], x0 = x / 16 - 0.5, x1 = (x + 1) / 16 - 0.5, y1 = 0.5 - y / 16, y0 = 0.5 - (y + 1) / 16, u = (x + 0.5) / 16, w = (y + 0.5) / 16, uv = [[u, w], [u, w], [u, w], [u, w]];
          if (d === 0) quad([[x0, y0, -th], [x0, y0, th], [x0, y1, th], [x0, y1, -th]], [-1, 0, 0], uv);
          else if (d === 1) quad([[x1, y0, th], [x1, y0, -th], [x1, y1, -th], [x1, y1, th]], [1, 0, 0], uv);
          else if (d === 2) quad([[x0, y1, th], [x1, y1, th], [x1, y1, -th], [x0, y1, -th]], [0, 1, 0], uv);
          else quad([[x0, y0, -th], [x1, y0, -th], [x1, y0, th], [x0, y0, th]], [0, -1, 0], uv);
        }
        const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, S.N, S.N, 0, gl.RGBA, gl.UNSIGNED_BYTE, (() => { const d = S.data; for (let i = 0; i < S.N * S.N; i++) { /* alpha from the exact 16 px mask */ d[i * 4 + 3] = S.mask[((i / S.N | 0) >> 2) * 16 + ((i % S.N) >> 2)] ? 255 : 0; } return d; })());
        gl.generateMipmap(gl.TEXTURE_2D); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
        const ea = r.ext.aniso; if (ea) gl.texParameterf(gl.TEXTURE_2D, ea.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(16, gl.getParameter(ea.MAX_TEXTURE_MAX_ANISOTROPY_EXT) || 1));
        M = {cube: false, n: v.length / 8, tex: t, scale: 0.46, mat: v10Mat(id)};
      }
      const vb = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, vb); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(v), gl.STATIC_DRAW); M.vb = vb; M.n = v.length / 8;
    } catch (e) { console.warn('[v10] mesh failed for', id, e); M = false; }
    V10.cache[id] = M; return M || null;
  },
  /* per-frame data captured by Renderer.render (called just before the entities are drawn) */
  entFrame(r, E, sp, sunI, sunCol, dayMul, fog, fogR, eye, vp, time) {
    const gl = r.gl; r.v10F = {stamp: ++V10.stamp, q: r.v10F ? r.v10F.q : [], sun: sp.sun, sunCol, sunI, dayMul, fog, fogR, eye, vp, hor: sp.hor, zen: sp.zen, time: time % 600};
    if (r.v10e) { gl.uniform3f(E.uSunDir, sp.sun[0], sp.sun[1], sp.sun[2]); gl.uniform3f(E.uSunCol, sunCol[0], sunCol[1], sunCol[2]); gl.uniform1f(E.uSunK, sunI); }
  },
  drop(r, d, lt, bob) {
    if (!V10.on || !r.v10 || !r.v10F) return false;
    try {
      const M = V10.mesh(r, d.id); if (!M) return false;
      const cnt = d.n >= 17 ? 3 : d.n >= 2 ? 2 : 1, s = M.scale, ang = d.t * 1.6, sky = Math.min(1, r.w.skyAt(Math.floor(d.x), Math.floor(d.y + 0.5), Math.floor(d.z)) / 15);
      r.blob(d.x, d.y, d.z, 0.2);
      for (let i = 0; i < cnt; i++) {
        const ox = i === 0 ? 0 : (i === 1 ? 0.07 : -0.06), oz = i === 0 ? 0 : (i === 1 ? 0.05 : -0.07), oy = i * 0.025 * 0 + (i === 0 ? 0 : (i === 1 ? 0.03 : 0.06));
        const m = M4.mul(M4.trans(d.x + ox, d.y + bob + (M.cube ? 0.0 : 0.12) + oy, d.z + oz), M4.mul(M4.rotY(ang + i * 1.3), M4.mul(M4.rotX(M.cube ? 0.0 : 0.0), M4.scale(s, s, s))));
        r.v10F.q.push({id: d.id, M, m, lt, sky, s});
      }
      return true;
    } catch (e) { V10.fail(e); return false; }
  },
  setCommon(r, p, F, camP, sunV, hand) {
    const gl = r.gl, U = p.u;
    gl.uniform3f(U.uSunDir, sunV[0], sunV[1], sunV[2]); gl.uniform3f(U.uSunCol, F.sunCol[0], F.sunCol[1], F.sunCol[2]); gl.uniform1f(U.uSunK, F.sunI);
    gl.uniform3f(U.uHor, F.hor[0], F.hor[1], F.hor[2]); gl.uniform3f(U.uZen, F.zen[0], F.zen[1], F.zen[2]); gl.uniform1f(U.uDay, F.dayMul);
    gl.uniform3f(U.uFog, F.fog[0], F.fog[1], F.fog[2]); gl.uniform2f(U.uFogR, F.fogR[0], F.fogR[1]); gl.uniform3f(U.uCamP, camP[0], camP[1], camP[2]);
    gl.uniform1f(U.uTime, F.time); gl.uniform1f(U.uHand, hand ? 1 : 0);
  },
  drawOne(r, p, M, m, lt, sky, s) {
    const gl = r.gl, U = p.u, mt = M.mat;
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, M.tex || r.tex); gl.uniform1i(U.uTex, 0);
    gl.bindBuffer(gl.ARRAY_BUFFER, M.vb); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 32, 0); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 32, 12); gl.vertexAttribPointer(2, 2, gl.FLOAT, false, 32, 24);
    gl.uniformMatrix4fv(U.uM, false, m); gl.uniform3f(U.uLight, lt[0], lt[1], lt[2]); gl.uniform1f(U.uSky, sky);
    gl.uniform1f(U.uRough, mt[0]); gl.uniform1f(U.uMetal, mt[1]); gl.uniform1f(U.uEnv, mt[2]); gl.uniform1f(U.uSpark, mt[3]); gl.uniform1f(U.uEmis, mt[4]);
    gl.uniform1f(U.uBump, (M.cube ? 0.012 : 0.02) * s * mt[5]); gl.uniform1f(U.uEdge, M.cube ? 1 : 0); gl.uniform1f(U.uBright, mt[7]);
    gl.drawArrays(gl.TRIANGLES, 0, M.n);
  },
  restoreEnt(r) {
    const gl = r.gl; gl.disableVertexAttribArray(2); gl.enable(gl.CULL_FACE); gl.useProgram(r.pEnt); r.ent = r.pEnt;
    gl.enableVertexAttribArray(0); gl.enableVertexAttribArray(1); gl.bindBuffer(gl.ARRAY_BUFFER, r.cubeVB); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 24, 12);
  },
  flush(r) {               /* draws every queued dropped item with one program setup */
    const F = r.v10F; if (!F || !F.q.length) return; const q = F.q;
    try {
      const gl = r.gl, p = r.pItem; gl.useProgram(p); gl.uniformMatrix4fv(p.u.uVP, false, F.vp);
      V10.setCommon(r, p, F, F.eye, F.sun, false);
      gl.disable(gl.CULL_FACE); gl.enableVertexAttribArray(0); gl.enableVertexAttribArray(1); gl.enableVertexAttribArray(2);
      q.sort((a, b) => a.id - b.id);
      for (const it of q) V10.drawOne(r, p, it.M, it.m, it.lt, it.sky, it.s);
    } catch (e) { V10.fail(e); }
    q.length = 0; V10.restoreEnt(r);
  },
  /* ---------------- first-person hand ---------------- */
  swing() { V10.swingT = 0; },
  handFrame(dt, p) {
    if (!V10.handOn || !G.playing || p.dead) { if (document.body.classList.contains('v10hand') && !G.playing) document.body.classList.remove('v10hand'); return null; }
    const s = G.inv.heldStack(), id = s ? s.id : 0;
    if (id !== V10.lastId) { V10.lastId = id; V10.eq = 0; }
    V10.eq = Math.min(1, V10.eq + dt / 0.24);
    let sw = -1; if (V10.swingT >= 0) { V10.swingT += dt; sw = V10.swingT / 0.34; if (sw >= 1) { V10.swingT = -1; sw = -1; } }
    const bob = p.bob || 0, wk = p.walkT || 0, e = 1 - Math.pow(1 - V10.eq, 3);
    return {id, sw, equip: e, wx: Math.sin(wk) * 0.016 * bob, wy: Math.abs(Math.cos(wk)) * 0.020 * bob + Math.sin(G.time * 1.6) * 0.0035, sx: (G.hsx || 0) * 0.0016, sy: -(G.hsy || 0) * 0.0016, creative: !!p.creative};
  },
  hand(r, fr, sp, sunI, sunCol, tile, aspect, fog, dayMul) {
    const h = fr.hand; if (!h || !V10.handOn || !r.v10) return;
    const gl = r.gl, cam = fr.cam, cy = Math.cos(cam.yaw), sy = Math.sin(cam.yaw), cp = Math.cos(cam.pitch), sp2 = Math.sin(cam.pitch);
    const f = [-sy * cp, sp2, -cy * cp], rr = [cy, 0, -sy], u = [rr[1] * f[2] - rr[2] * f[1], rr[2] * f[0] - rr[0] * f[2], rr[0] * f[1] - rr[1] * f[0]];
    const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], sv = [dot(sp.sun, rr), dot(sp.sun, u), -dot(sp.sun, f)];
    const dtk = 1 - Math.exp(-7 * Math.max(fr.dt || 0.016, 0.001)), lt = r.lightAt(cam.x, cam.y - 0.2, cam.z), sk = Math.min(1, r.w.skyAt(Math.floor(cam.x), Math.floor(cam.y), Math.floor(cam.z)) / 15);
    if (!V10.hl) { V10.hl = lt.slice(); V10.hs = sk; } else { for (let i = 0; i < 3; i++) V10.hl[i] += (lt[i] - V10.hl[i]) * dtk; V10.hs += (sk - V10.hs) * dtk; }
    let proj = M4.persp(1.02, aspect, 0.02, 10); if (tile) proj = M4.mul(tile.m, proj);
    gl.clear(gl.DEPTH_BUFFER_BIT); gl.enable(gl.DEPTH_TEST); gl.depthMask(true); gl.disable(gl.BLEND);
    const a = h.sw >= 0 ? Math.sin(Math.PI * Math.pow(h.sw, 0.72)) : 0, dn = (1 - h.equip) * 0.6;
    const px = 0.50 + h.sx + h.wx - 0.17 * a, py = -0.40 + h.sy + h.wy - dn + 0.10 * a, pz = -0.90 - 0.10 * a;
    const F = r.v10F || {}; const FF = {sunCol, sunI, dayMul, fog, fogR: [1e5, 2e5], hor: sp.hor, zen: sp.zen, time: fr.time % 600};
    const rotSw = M4.mul(M4.rotX(-0.95 * a), M4.rotZ(0.35 * a));
    if (h.id) {
      const M = V10.mesh(r, h.id);
      if (M) {
        const s = M.cube ? 0.40 : 0.78;
        const base = M.cube ? M4.mul(M4.rotY(0.62), M4.mul(M4.rotX(0.30), M4.scale(s, s, s))) : M4.mul(M4.rotY(0.52), M4.mul(M4.rotX(0.10), M4.mul(M4.rotZ(-0.10), M4.mul(M4.trans(-0.06, 0.12, 0), M4.scale(s, s, s)))));
        const m = M4.mul(M4.trans(px, py, pz), M4.mul(rotSw, base));
        const p = r.pItem; gl.useProgram(p); gl.uniformMatrix4fv(p.u.uVP, false, proj); V10.setCommon(r, p, FF, [0, 0, 0], sv, true);
        gl.disable(gl.CULL_FACE); gl.enableVertexAttribArray(0); gl.enableVertexAttribArray(1); gl.enableVertexAttribArray(2);
        V10.drawOne(r, p, M, m, V10.hl, V10.hs, s * 0.9);
        V10.restoreEnt(r);
      }
    } else {                                                                    /* empty hand: a lit forearm + sleeve */
      const E = r.pEnt.u; gl.useProgram(r.pEnt); r.ent = r.pEnt; gl.uniformMatrix4fv(E.uVP, false, proj); gl.uniform3f(E.uCam, 0, 0, 0); gl.uniform3f(E.uFog, fog[0], fog[1], fog[2]); gl.uniform2f(E.uFogR, 1e5, 2e5);
      if (r.v10e) { gl.uniform3f(E.uSunDir, sv[0], sv[1], sv[2]); gl.uniform3f(E.uSunCol, sunCol[0], sunCol[1], sunCol[2]); gl.uniform1f(E.uSunK, sunI); }
      gl.uniform1f(E.uFlat, 0); gl.uniform1f(E.uAlpha, 1); gl.uniform4f(E.uFlash, 0, 0, 0, 0);
      gl.enableVertexAttribArray(0); gl.enableVertexAttribArray(1); gl.bindBuffer(gl.ARRAY_BUFFER, r.cubeVB); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 24, 12); gl.enable(gl.CULL_FACE);
      const base = M4.mul(M4.trans(px + 0.04, py - 0.10, pz - 0.05), M4.mul(rotSw, M4.mul(M4.rotY(-0.32), M4.rotX(0.55))));
      r.box(M4.mul(base, M4.mul(M4.trans(0, 0, -0.16), M4.scale(0.17, 0.17, 0.42))), [0.80, 0.58, 0.44], V10.hl);
      r.box(M4.mul(base, M4.mul(M4.trans(0, 0, 0.20), M4.scale(0.185, 0.185, 0.36))), [0.27, 0.43, 0.74], V10.hl);
      gl.disableVertexAttribArray(1); gl.disableVertexAttribArray(0);
    }
    if (!V10.shown) { V10.shown = true; document.body.classList.add('v10hand'); }
  },
  /* ---------------- frame-time governor: when resolution scaling is already at its floor, shed the most expensive effects first ---------------- */
  govern(r, dt) {
    if (!V10.enabled() || !r.postOn || !r.dr) return;
    const g = V10.gv; g.t += dt; if (g.t < 0.5) return; g.t = 0;
    const tgt = 1000 / Math.min(r.hz, 90), ms = r.ema * 1000, atMin = r.scale <= r.scaleMin + 0.011;
    if (atMin && ms > tgt * 1.25) { g.bad++; g.good = 0; } else if (ms > 0 && ms < tgt * 0.85 && r.scale >= r.scaleMax - 0.06) { g.good++; g.bad = 0; } else { g.bad = 0; g.good = 0; }
    if (g.bad >= 3 && g.lvl < 3) { g.lvl++; g.bad = 0; V10.applyLvl(r); } else if (g.good >= 16 && g.lvl > 0) { g.lvl--; g.good = 0; V10.applyLvl(r); }
  },
  applyLvl(r) { const L = V10.gv.lvl, P = r.qp; r.pom = !!(r.hq && r.v9 && P.pom) && L < 1; r.raysOn = !!P.rays && L < 2; r.bloomOn = !!(P.bloom && r.postOn) && L < 3; }
};

/* ---- 06_entities.js ---- */
'use strict';
/* ================= MineKaggle :: inventory, player, mobs, drops, TNT, particles ================= */
const maxStack = id => (durMax(id) ? 1 : 64);
class Inventory {
  constructor() { this.slots = new Array(36).fill(null); this.sel = 0; }
  held() { const s = this.slots[this.sel]; return s ? s.id : 0; }
  heldStack() { return this.slots[this.sel]; }
  add(id, n, d) { // returns leftover count
    const ms = maxStack(id);
    if (ms > 1) for (const s of this.slots) if (s && s.id === id && s.n < ms && n > 0) { const t = Math.min(ms - s.n, n); s.n += t; n -= t; }
    for (let i = 0; i < 36 && n > 0; i++) if (!this.slots[i]) { const t = Math.min(ms, n); this.slots[i] = {id, n: t, d: d !== undefined ? d : durMax(id)}; n -= t; }
    return n;
  }
  count(id) { let c = 0; for (const s of this.slots) if (s && s.id === id) c += s.n; return c; }
  room(id) { const ms = maxStack(id); let r = 0; for (const s of this.slots) { if (!s) r += ms; else if (ms > 1 && s.id === id) r += ms - s.n; } return r; }   // v7: how many more of `id` fit
  remove(id, n) { for (let i = 35; i >= 0 && n > 0; i--) { const s = this.slots[i]; if (s && s.id === id) { const t = Math.min(s.n, n); s.n -= t; n -= t; if (!s.n) this.slots[i] = null; } } return n === 0; }
  useSelected(n) { const s = this.slots[this.sel]; if (!s) return; s.n -= n || 1; if (s.n <= 0) this.slots[this.sel] = null; }
  damageTool(amount) { const s = this.slots[this.sel]; if (!s || !durMax(s.id)) return false; s.d -= amount || 1; if (s.d <= 0) { this.slots[this.sel] = null; return true; } return false; }
  toJSON() { return this.slots.map(s => s ? [s.id, s.n, s.d] : 0); }
  load(a) { this.slots = a.map(s => s ? {id: s[0], n: s[1], d: s[2]} : null); while (this.slots.length < 36) this.slots.push(null); }
}

function stepBody(e, dt, w) {
  e.onGround = false; e.hitX = false; e.hitZ = false;
  const steps = Math.max(1, Math.ceil(Math.max(Math.abs(e.vx), Math.abs(e.vy), Math.abs(e.vz)) * dt / 0.35)), sd = dt / steps;
  for (let s = 0; s < steps; s++) {
    if (w.collideAxis(e, 'x', e.vx * sd)) { e.vx = 0; e.hitX = true; }
    if (w.collideAxis(e, 'z', e.vz * sd)) { e.vz = 0; e.hitZ = true; }
    if (w.collideAxis(e, 'y', e.vy * sd)) e.vy = 0;
  }
}

class Player {
  constructor(w) {
    this.w = w; this.x = 0; this.y = 0; this.z = 0; this.vx = 0; this.vy = 0; this.vz = 0; this.yaw = 0; this.pitch = 0;
    this.hw = 0.3; this.h = 1.8; this.onGround = false; this.flying = false; this.creative = false; this.sneak = false; this.sprint = false;
    this.health = 20; this.food = 20; this.sat = 5; this.exh = 0; this.air = 15; this.fall = 0; this.dead = false; this.hurtT = 0; this.invuln = 0; this.regen = 0; this.starve = 0;
    this.spawn = [0, 0, 0]; this.walkT = 0; this.bob = 0; this.drownT = 0; this.lavaT = 0; this.stepT = 0;
  }
  eye() { return this.y + (this.sneak ? 1.27 : 1.62); }
  teleport(p) { this.x = p[0]; this.y = p[1]; this.z = p[2]; this.vx = this.vy = this.vz = 0; this.fall = 0; }
  supported(x, z) { const r = this.hw * 0.9; for (const dx of [-r, r]) for (const dz of [-r, r]) if (this.w.solid(Math.floor(x + dx), Math.floor(this.y - 0.05), Math.floor(z + dz))) return true; return false; }
  update(dt, k) {
    const w = this.w; if (this.dead) return;
    this.hurtT = Math.max(0, this.hurtT - dt); this.invuln = Math.max(0, this.invuln - dt);
    const inWater = w.inLiquid(this, 'water'), inLava = w.inLiquid(this, 'lava'); this.inWater = inWater;
    this.sneak = !!k.sneak && !this.flying;
    const fwd = (k.f ? 1 : 0) - (k.b ? 1 : 0), side = (k.r ? 1 : 0) - (k.l ? 1 : 0);
    this.sprint = !!k.sprint && fwd > 0 && (this.food > 6 || this.creative) && !this.sneak;
    let speed = this.sneak ? 1.35 : this.sprint ? 5.9 : 4.3;
    if (this.flying) speed = this.sprint ? 21 : 10.5;
    else if (inWater) speed *= 0.55; else if (inLava) speed *= 0.35;
    let wx = -Math.sin(this.yaw) * fwd + Math.cos(this.yaw) * side, wz = -Math.cos(this.yaw) * fwd - Math.sin(this.yaw) * side;
    const wl = Math.hypot(wx, wz); if (wl > 0) { wx /= wl; wz /= wl; }
    const acc = this.flying ? 18 : this.onGround ? 14 : 4.5, a = Math.min(1, acc * dt);
    this.vx += (wx * speed - this.vx) * a; this.vz += (wz * speed - this.vz) * a;
    if (this.flying) { const ty = (k.jump ? 1 : 0) - (k.sneak ? 1 : 0); this.vy += (ty * (this.sprint ? 14 : 8.5) - this.vy) * Math.min(1, 10 * dt); }
    else if (inWater || inLava) { this.vy -= (inLava ? 6 : 9) * dt; this.vy *= (1 - Math.min(1, 3.2 * dt)); if (k.jump) this.vy += (inLava ? 14 : 20) * dt; this.vy = Math.max(-5, Math.min(this.vy, inLava ? 2.5 : 3.5)); this.fall = 0; }
    else { this.vy -= 28 * dt; if (this.vy < -55) this.vy = -55; if (k.jump && this.onGround) { this.vy = 8.4; this.exhaust(this.sprint ? 0.2 : 0.05); G.sfx && G.sfx('jump', 0.3); } }
    const ox = this.x, oz = this.z, wasGround = this.onGround;
    stepBody(this, dt, w);
    if (this.sneak && wasGround && !this.supported(this.x, this.z)) { if (!this.supported(this.x, oz)) { this.x = ox; this.vx = 0; } if (!this.supported(this.x, this.z)) { this.z = oz; this.vz = 0; } }
    // fall damage
    if (!this.onGround && this.vy < 0 && !this.flying) this.fall += -this.vy * dt;
    if (this.onGround) { if (this.fall > 3.2 && !this.creative && !inWater) { const d = Math.floor(this.fall - 3); this.hurt(d, null, 'fall'); G.sfx && G.sfx('hurt', 0.5); } this.fall = 0; }
    if (this.flying && this.onGround && !k.jump) this.flying = false;
    // walking bob + footsteps
    const sp = Math.hypot(this.vx, this.vz);
    if (this.onGround && sp > 0.5) { this.walkT += sp * dt * 1.55; this.stepT += sp * dt; if (this.stepT > 2.1) { this.stepT = 0; const id = w.get(Math.floor(this.x), Math.floor(this.y - 0.2), Math.floor(this.z)); G.sfx && G.sfx('step_' + (BL[id] ? BL[id].snd : 'stone'), 0.18); } if (!this.creative) this.exhaust(sp * dt * (this.sprint ? 0.1 : 0.0)); }
    this.bob += ((this.onGround && sp > 0.5 ? 1 : 0) - this.bob) * Math.min(1, 6 * dt);
    if (this.creative) { this.health = 20; this.food = 20; this.air = 15; return; }
    // lava
    if (inLava) { this.lavaT += dt; if (this.lavaT > 0.5) { this.lavaT = 0; this.hurt(4, null, 'lava'); } }
    // drowning
    const head = w.get(Math.floor(this.x), Math.floor(this.eye()), Math.floor(this.z));
    if (isWater(head)) { this.air -= dt; if (this.air <= 0) { this.drownT += dt; if (this.drownT > 1) { this.drownT = 0; this.hurt(2, null, 'drown'); } } } else { this.air = Math.min(15, this.air + dt * 6); this.drownT = 0; }
    // cactus
    const cx = Math.floor(this.x), cz = Math.floor(this.z), cy = Math.floor(this.y + 0.5);
    for (const [dx, dz] of [[0,0],[1,0],[-1,0],[0,1],[0,-1]]) if (w.get(cx + dx, cy, cz + dz) === B.CACTUS && Math.abs(this.x - (cx + dx + 0.5)) < 0.9 && Math.abs(this.z - (cz + dz + 0.5)) < 0.9) { if (this.invuln <= 0) this.hurt(1, null, 'cactus'); }
    // hunger
    if (this.exh >= 4) { this.exh -= 4; if (this.sat > 0) this.sat = Math.max(0, this.sat - 1); else this.food = Math.max(0, this.food - 1); }
    if (this.food >= 18 && this.health < 20) { this.regen += dt; if (this.regen >= 3.5) { this.regen = 0; this.health = Math.min(20, this.health + 1); this.exhaust(0.6); } }
    else if (this.food <= 0) { this.starve += dt; if (this.starve >= 4) { this.starve = 0; if (this.health > 1) this.hurt(1, null, 'hunger'); } } else this.regen = 0;
  }
  exhaust(v) { if (!this.creative) this.exh += v; }
  hurt(dmg, from, why) {
    if (this.creative || this.dead || dmg <= 0) return;
    if (this.invuln > 0 && why !== 'fall') return;
    dmg = ARM.absorb(dmg, why);                                  // v8: passive armour
    this.health -= dmg; this.hurtT = 0.45; this.invuln = 0.5; G.sfx && G.sfx('hurt', 0.6);
    if (from) { const dx = this.x - from[0], dz = this.z - from[2], l = Math.hypot(dx, dz) || 1; this.vx += dx / l * 6; this.vz += dz / l * 6; this.vy = Math.max(this.vy, 4.5); }
    if (this.health <= 0) { this.health = 0; this.dead = true; G.onDeath && G.onDeath(why); }
  }
  eat(food) { this.food = Math.min(20, this.food + food); this.sat = Math.min(this.food, this.sat + food * 0.6); }
}

/* ---------------- mobs ---------------- */
const MOB = {
  zombie: {hw: 0.3, h: 1.8, hp: 20, speed: 2.5, hostile: true, name: '僵尸'},
  creeper: {hw: 0.3, h: 1.7, hp: 20, speed: 2.4, hostile: true, name: '苦力怕'},
  pig: {hw: 0.42, h: 0.9, hp: 10, speed: 1.7, hostile: false, name: '猪'}
};
const C3 = (r, g, b) => [r / 255, g / 255, b / 255];
const MOB_PARTS = {
  zombie: [
    {p: [0, 1.5, 0], s: [.5, .5, .5], o: [0, .25, 0], c: C3(96, 148, 80), a: 'head'},
    {p: [-.13, 1.58, .252], s: [.1, .07, .02], o: [0, 0, 0], c: C3(20, 20, 40), a: 'head'}, {p: [.13, 1.58, .252], s: [.1, .07, .02], o: [0, 0, 0], c: C3(20, 20, 40), a: 'head'},
    {p: [0, 1.125, 0], s: [.5, .75, .26], o: [0, 0, 0], c: C3(52, 96, 160), a: ''},
    {p: [-.375, 1.45, 0], s: [.25, .75, .25], o: [0, -.33, 0], c: C3(96, 148, 80), a: 'armFwd'}, {p: [.375, 1.45, 0], s: [.25, .75, .25], o: [0, -.33, 0], c: C3(96, 148, 80), a: 'armFwd'},
    {p: [-.125, .75, 0], s: [.25, .75, .25], o: [0, -.375, 0], c: C3(62, 56, 130), a: 'legA'}, {p: [.125, .75, 0], s: [.25, .75, .25], o: [0, -.375, 0], c: C3(62, 56, 130), a: 'legB'}
  ],
  creeper: [
    {p: [0, 1.125, 0], s: [.5, .5, .5], o: [0, .25, 0], c: C3(88, 190, 76), a: 'head'},
    {p: [-.13, 1.42, .252], s: [.12, .12, .02], o: [0, 0, 0], c: C3(10, 20, 10), a: 'head'}, {p: [.13, 1.42, .252], s: [.12, .12, .02], o: [0, 0, 0], c: C3(10, 20, 10), a: 'head'},
    {p: [0, 1.28, .252], s: [.1, .2, .02], o: [0, -.1, 0], c: C3(10, 20, 10), a: 'head'},
    {p: [0, .75, 0], s: [.5, .75, .28], o: [0, 0, 0], c: C3(70, 160, 62), a: ''},
    {p: [-.15, .375, .2], s: [.24, .375, .24], o: [0, -.19, 0], c: C3(60, 140, 56), a: 'legA'}, {p: [.15, .375, .2], s: [.24, .375, .24], o: [0, -.19, 0], c: C3(60, 140, 56), a: 'legB'},
    {p: [-.15, .375, -.2], s: [.24, .375, .24], o: [0, -.19, 0], c: C3(60, 140, 56), a: 'legB'}, {p: [.15, .375, -.2], s: [.24, .375, .24], o: [0, -.19, 0], c: C3(60, 140, 56), a: 'legA'}
  ],
  pig: [
    {p: [0, .62, .5], s: [.45, .42, .42], o: [0, 0, 0], c: C3(240, 160, 168), a: 'head'},
    {p: [0, .55, .73], s: [.22, .17, .08], o: [0, 0, 0], c: C3(220, 120, 130), a: 'head'},
    {p: [-.1, .66, .711], s: [.05, .05, .02], o: [0, 0, 0], c: C3(30, 20, 30), a: 'head'}, {p: [.1, .66, .711], s: [.05, .05, .02], o: [0, 0, 0], c: C3(30, 20, 30), a: 'head'},
    {p: [0, .55, 0], s: [.56, .48, .9], o: [0, 0, 0], c: C3(236, 150, 158), a: ''},
    {p: [-.19, .3, .3], s: [.2, .3, .2], o: [0, -.15, 0], c: C3(226, 140, 148), a: 'legA'}, {p: [.19, .3, .3], s: [.2, .3, .2], o: [0, -.15, 0], c: C3(226, 140, 148), a: 'legB'},
    {p: [-.19, .3, -.3], s: [.2, .3, .2], o: [0, -.15, 0], c: C3(226, 140, 148), a: 'legB'}, {p: [.19, .3, -.3], s: [.2, .3, .2], o: [0, -.15, 0], c: C3(226, 140, 148), a: 'legA'}
  ]
};

class Mob {
  constructor(type, x, y, z) {
    const d = MOB[type]; this.type = type; this.d = d; this.x = x; this.y = y; this.z = z; this.vx = this.vy = this.vz = 0; this.yaw = Math.random() * 6.28;
    this.hw = d.hw; this.h = d.h; this.hp = d.hp; this.onGround = false; this.t = Math.random() * 10; this.flash = 0; this.atk = 0; this.fuse = -1; this.walk = 0; this.wanderT = 0; this.wdx = 0; this.wdz = 0; this.dead = false; this.deadT = 0; this.age = 0; this.panic = 0; this.burnT = 0; this.stuck = 0;
  }
  hurt(dmg, from, kb) {
    if (this.dead) return; this.hp -= dmg; this.flash = 0.35; this.panic = 4;
    if (from) { const dx = this.x - from[0], dz = this.z - from[2], l = Math.hypot(dx, dz) || 1; this.vx += dx / l * (kb || 7); this.vz += dz / l * (kb || 7); this.vy = 5; }
    G.sfx && G.sfx(this.type === 'pig' ? 'pig' : 'mobhurt', 0.5);
    if (this.hp <= 0) this.die();
  }
  die() {
    this.dead = true; this.deadT = 0.5;
    const ctx = G, rnd = Math.random;
    if (this.type === 'zombie') { if (rnd() < 0.7) G.dropItem(this.x, this.y + 0.5, this.z, I.ROTTEN, 1 + (rnd() * 2 | 0)); }
    else if (this.type === 'creeper') { if (rnd() < 0.8) G.dropItem(this.x, this.y + 0.5, this.z, I.GUNPOWDER, 1 + (rnd() * 2 | 0)); }
    else G.dropItem(this.x, this.y + 0.5, this.z, I.RAW_PORK, 1 + (rnd() * 3 | 0));
    for (let i = 0; i < 10; i++) G.particle(this.x, this.y + 0.8, this.z, this.type === 'pig' ? [0.9, 0.55, 0.6] : [0.5, 0.7, 0.4], 0.6);
  }
  update(dt) {
    const w = G.world, p = G.player; this.t += dt; this.age += dt; this.flash = Math.max(0, this.flash - dt); this.atk = Math.max(0, this.atk - dt);
    if (this.dead) { this.deadT -= dt; return; }
    const dx = p.x - this.x, dz = p.z - this.z, dist = Math.hypot(dx, dz), dy = p.y - this.y;
    let hx = 0, hz = 0, speed = this.d.speed;
    const inW = w.inLiquid(this, 'water');
    if (this.d.hostile) {
      const chase = !p.creative && !p.dead && dist < 28 && Math.abs(dy) < 14;
      if (chase) { hx = dx / (dist || 1); hz = dz / (dist || 1); this.yaw = Math.atan2(hx, hz); }
      else { this.wanderT -= dt; if (this.wanderT <= 0) { this.wanderT = 2 + Math.random() * 3; const a = Math.random() * 6.28, m = Math.random() < 0.4; this.wdx = m ? Math.cos(a) : 0; this.wdz = m ? Math.sin(a) : 0; } hx = this.wdx * 0.5; hz = this.wdz * 0.5; if (hx || hz) this.yaw = Math.atan2(hx, hz); }
      if (this.type === 'zombie') {
        if (chase && dist < 1.1 && Math.abs(dy) < 1.6 && this.atk <= 0) { this.atk = 1.0; p.hurt(3, [this.x, this.y, this.z]); }
        const day = G.dayF > 0.6 && w.skyAt(Math.floor(this.x), Math.floor(this.y + 1), Math.floor(this.z)) >= 15;
        if (day && !inW) { this.burnT += dt; if (this.burnT > 1) { this.burnT = 0; this.hurt(2, null); G.particle(this.x, this.y + 1.5, this.z, [1, 0.5, 0.1], 0.5); } }
      } else {
        if (chase && dist < 3.0 && this.fuse < 0) { this.fuse = 1.5; G.sfx && G.sfx('fuse', 0.6); }
        if (this.fuse >= 0) { hx = hz = 0; this.fuse -= dt; if (dist > 6.5) this.fuse = -1; else if (this.fuse <= 0) { this.dead = true; this.deadT = 0; G.explode(this.x, this.y + 0.8, this.z, 3.2, true); return; } }
      }
    } else {
      this.panic = Math.max(0, this.panic - dt); this.wanderT -= dt;
      if (this.wanderT <= 0) { this.wanderT = 2 + Math.random() * 4; const a = Math.random() * 6.28, m = Math.random() < 0.6; this.wdx = m ? Math.cos(a) : 0; this.wdz = m ? Math.sin(a) : 0; }
      hx = this.wdx; hz = this.wdz; if (this.panic > 0) { hx = -dx / (dist || 1); hz = -dz / (dist || 1); speed *= 1.8; }
      if (hx || hz) this.yaw = Math.atan2(hx, hz);
    }
    const a = Math.min(1, 9 * dt); this.vx += (hx * speed - this.vx) * a; this.vz += (hz * speed - this.vz) * a;
    if (inW) { this.vy += (2.5 - this.vy) * Math.min(1, 4 * dt); } else { this.vy -= 28 * dt; if (this.vy < -50) this.vy = -50; }
    stepBody(this, dt, w);
    if ((this.hitX || this.hitZ) && this.onGround && (hx || hz)) this.vy = 8.0;
    if (this.onGround && (hx || hz)) {
      // do not walk off high cliffs: look ahead
      const ax = Math.floor(this.x + hx * 0.9), az = Math.floor(this.z + hz * 0.9); let drop = 0;
      while (drop < 4 && !w.solid(ax, Math.floor(this.y) - 1 - drop, az) && !isLiquid(w.get(ax, Math.floor(this.y) - 1 - drop, az))) drop++;
      if (drop >= 4 && !this.d.hostile) { this.wdx = -this.wdx; this.wdz = -this.wdz; this.vx *= -0.2; this.vz *= -0.2; }
    }
    this.walk += Math.hypot(this.vx, this.vz) * dt * 3.2;
    if (w.inLiquid(this, 'lava')) { this.burnT += dt * 2; if (this.burnT > 1) { this.burnT = 0; this.hurt(4, null); } }
    if (this.y < -5) this.hp = 0, this.die();
  }
  draw(r) {
    const parts = MOB_PARTS[this.type], lt = r.lightAt(this.x, this.y + 0.5, this.z);
    if (!this.dead) r.blob(this.x, this.y, this.z, Math.max(this.hw, 0.32) * 1.2);
    const sw = Math.sin(this.walk) * Math.min(1, Math.hypot(this.vx, this.vz) / 2) * 0.9;
    let flash = this.flash > 0 ? [1, 0.1, 0.1, 0.55] : null;
    if (this.fuse >= 0) { const f = Math.sin(this.fuse * 28) > 0 ? 0.65 : 0; flash = [1, 1, 1, f]; }
    const base = M4.mul(M4.trans(this.x, this.y, this.z), M4.mul(M4.rotY(this.yaw), this.dead ? M4.mul(M4.trans(0, 0, 0), M4.rotZ(Math.min(1.57, (0.5 - this.deadT) * 3.14))) : M4.id()));
    const swell = this.fuse >= 0 ? 1 + (1.5 - this.fuse) * 0.12 : 1;
    for (const q of parts) {
      let ang = 0;
      if (q.a === 'legA') ang = sw; else if (q.a === 'legB') ang = -sw; else if (q.a === 'armFwd') ang = -1.45 + Math.sin(this.t * 2) * 0.05 + sw * 0.2;
      let m = M4.mul(base, M4.trans(q.p[0], q.p[1], q.p[2]));
      if (q.a === 'head') m = M4.mul(m, M4.mul(M4.rotY(Math.sin(this.t * 0.9) * 0.25 * (Math.hypot(this.vx, this.vz) < 0.3 ? 1 : 0)), M4.id()));
      if (ang) m = M4.mul(m, M4.rotX(ang));
      m = M4.mul(m, M4.trans(q.o[0], q.o[1], q.o[2])); m = M4.mul(m, M4.scale(q.s[0] * swell, q.s[1], q.s[2] * swell));
      r.box(m, q.c, lt, flash);
    }
  }
}

/* ---------------- dropped items, tnt, particles ---------------- */
const ITEMCOL = {};
function itemColor(id) {
  if (ITEMCOL[id]) return ITEMCOL[id];
  let c;
  if (id < 256) { const b = BL[id]; c = tileAvgColor(b.t[2]); }
  else { const cv = itemCanvas(id), d = cv.getContext('2d').getImageData(0, 0, 16, 16).data; let r = 0, g = 0, b = 0, n = 0; for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 100) { r += d[i]; g += d[i + 1]; b += d[i + 2]; n++; } c = n ? [r / n / 255, g / n / 255, b / n / 255] : [0.6, 0.6, 0.6]; }
  return ITEMCOL[id] = c;
}
class Drop {
  constructor(x, y, z, id, n, d) { this.x = x; this.y = y; this.z = z; this.hw = 0.13; this.h = 0.26; this.id = id; this.n = n; this.d = d; this.vx = (Math.random() - 0.5) * 3; this.vy = 4; this.vz = (Math.random() - 0.5) * 3; this.age = 0; this.delay = 0.5; this.dead = false; this.t = Math.random() * 6; }
  update(dt) {
    const w = G.world, p = G.player; this.age += dt; this.delay -= dt; this.t += dt;
    if (this.age > 300 || this.y < -5) { this.dead = true; return; }
    this.vy -= 24 * dt; if (w.inLiquid(this, 'water')) { this.vy = Math.min(this.vy + 40 * dt, 1.5); this.vx *= 0.9; this.vz *= 0.9; }
    if (w.inLiquid(this, 'lava')) { this.dead = true; return; }
    stepBody(this, dt, w); if (this.onGround) { this.vx *= 0.8; this.vz *= 0.8; }
    if (this.delay <= 0 && !p.dead) {
      const dx = p.x - this.x, dz = p.z - this.z, dy = p.y + 0.9 - this.y, d2 = dx * dx + dz * dz + dy * dy;
      if (d2 < 9) { const d = Math.sqrt(d2) || 1; if (d2 < 2.5) { this.vx += dx / d * 18 * dt; this.vz += dz / d * 18 * dt; this.vy += dy / d * 14 * dt; } }
      if (d2 < 0.9) { const left = G.inv.add(this.id, this.n, this.d); if (left < this.n) { G.sfx && G.sfx('pop', 0.3); G.invChanged && G.invChanged(); } this.n = left; if (left <= 0) this.dead = true; }
    }
  }
  draw(r) {
    const c = itemColor(this.id), lt = r.lightAt(this.x, this.y, this.z), bob = Math.sin(this.t * 2.5) * 0.05 + 0.18, s = this.id < 256 ? 0.3 : 0.26;
    const m = M4.mul(M4.trans(this.x, this.y + bob, this.z), M4.mul(M4.rotY(this.t * 1.6), M4.scale(s, s, this.id < 256 ? s : 0.07)));
    if (V10.drop(r, this, lt, bob)) return;
    r.box(m, c, lt);
  }
}
class PrimedTNT {
  constructor(x, y, z, fuse) { this.x = x; this.y = y; this.z = z; this.hw = 0.49; this.h = 0.98; this.vx = (Math.random() - 0.5) * 1.5; this.vy = 4; this.vz = (Math.random() - 0.5) * 1.5; this.fuse = fuse || 3; this.dead = false; }
  update(dt) {
    this.fuse -= dt; this.vy -= 26 * dt; stepBody(this, dt, G.world); if (this.onGround) { this.vx *= 0.7; this.vz *= 0.7; }
    if (this.fuse <= 0) { this.dead = true; G.explode(this.x, this.y + 0.5, this.z, 4.2, false); }
  }
  draw(r) {
    const lt = r.lightAt(this.x, this.y, this.z), on = Math.floor(this.fuse * 5) % 2 === 0, k = 1 + Math.max(0, (0.5 - this.fuse)) * 0.3;
    r.box(M4.mul(M4.trans(this.x, this.y + 0.49, this.z), M4.scale(0.98 * k, 0.98 * k, 0.98 * k)), [0.82, 0.2, 0.16], lt, on ? [1, 1, 1, 0.8] : null);
  }
}
class Particle {
  constructor(x, y, z, c, size, life) { this.x = x; this.y = y; this.z = z; this.vx = (Math.random() - 0.5) * 3; this.vy = Math.random() * 3 + 1; this.vz = (Math.random() - 0.5) * 3; this.c = c; this.s = size; this.life = life; this.dead = false; }
  update(dt) {
    this.life -= dt; if (this.life <= 0) { this.dead = true; return; } this.vy -= 18 * dt;
    const nx = this.x + this.vx * dt, ny = this.y + this.vy * dt, nz = this.z + this.vz * dt, w = G.world;
    if (w.solid(Math.floor(nx), Math.floor(this.y), Math.floor(this.z))) this.vx *= -0.3; else this.x = nx;
    if (w.solid(Math.floor(this.x), Math.floor(this.y), Math.floor(nz))) this.vz *= -0.3; else this.z = nz;
    if (w.solid(Math.floor(this.x), Math.floor(ny), Math.floor(this.z))) { this.vy = 0; this.vx *= 0.7; this.vz *= 0.7; } else this.y = ny;
  }
  draw(r) { const lt = r.lightAt(this.x, this.y, this.z); r.box(M4.mul(M4.trans(this.x, this.y, this.z), M4.scale(this.s, this.s, this.s)), this.c, lt); }
}


/* ---- 07_hud.js ---- */
'use strict';
/* ================= MineKaggle :: audio + HUD + minimap ================= */
const $ = id => document.getElementById(id);
const el = (tag, cls, html) => { const e = document.createElement(tag); if (cls) e.className = cls; if (html !== undefined) e.innerHTML = html; return e; };

const AUDIO = {ctx: null, vol: 0.6, noiseBuf: null};
function audioInit() {
  if (AUDIO.ctx) { if (AUDIO.ctx.state === 'suspended') AUDIO.ctx.resume(); return; }
  try {
    const C = window.AudioContext || window.webkitAudioContext; AUDIO.ctx = new C();
    const b = AUDIO.ctx.createBuffer(1, AUDIO.ctx.sampleRate * 1.5, AUDIO.ctx.sampleRate), d = b.getChannelData(0);
    for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1; AUDIO.noiseBuf = b;
  } catch (e) { AUDIO.ctx = null; }
}
function noise(dur, f0, f1, vol, type, q) {
  const a = AUDIO.ctx; if (!a) return; const s = a.createBufferSource(); s.buffer = AUDIO.noiseBuf; s.playbackRate.value = 0.8 + Math.random() * 0.5;
  const fl = a.createBiquadFilter(); fl.type = type || 'lowpass'; fl.frequency.setValueAtTime(f0, a.currentTime); fl.frequency.exponentialRampToValueAtTime(Math.max(30, f1), a.currentTime + dur); fl.Q.value = q || 1;
  const g = a.createGain(); g.gain.setValueAtTime(vol * AUDIO.vol, a.currentTime); g.gain.exponentialRampToValueAtTime(0.0001, a.currentTime + dur);
  s.connect(fl); fl.connect(g); g.connect(a.destination); s.start(a.currentTime, Math.random() * 0.5, dur + 0.05);
}
function tone(f0, f1, dur, vol, type) {
  const a = AUDIO.ctx; if (!a) return; const o = a.createOscillator(); o.type = type || 'square'; o.frequency.setValueAtTime(f0, a.currentTime); o.frequency.exponentialRampToValueAtTime(Math.max(20, f1), a.currentTime + dur);
  const g = a.createGain(); g.gain.setValueAtTime(vol * AUDIO.vol, a.currentTime); g.gain.exponentialRampToValueAtTime(0.0001, a.currentTime + dur); o.connect(g); g.connect(a.destination); o.start(); o.stop(a.currentTime + dur + 0.02);
}
const SFXMAP = {
  stone: () => noise(0.14, 1800, 300, 0.5, 'lowpass', 2), grass: () => noise(0.12, 1200, 400, 0.4, 'lowpass'), sand: () => noise(0.16, 3200, 900, 0.3, 'bandpass', 0.8),
  wood: () => { noise(0.1, 900, 200, 0.5, 'lowpass', 3); tone(160, 90, 0.08, 0.15, 'triangle'); }, glass: () => { noise(0.2, 6000, 2000, 0.4, 'highpass'); tone(2400, 1800, 0.1, 0.06, 'sine'); }
};
G_sfx_init: {
  window.__sfx = function (name, vol) {
    if (!AUDIO.ctx || AUDIO.ctx.state === 'suspended') return; vol = vol === undefined ? 0.5 : vol; const sc = vol / 0.5;
    const [kind, sub] = name.split('_');
    if (kind === 'dig' || kind === 'step') { const f = SFXMAP[sub] || SFXMAP.stone; if (kind === 'step') noise(0.06, 900, 250, vol * 0.7, 'lowpass'); else f(); return; }
    switch (name) {
      case 'place': noise(0.08, 1400, 500, 0.5 * sc, 'lowpass'); tone(220, 120, 0.06, 0.1, 'triangle'); break;
      case 'pop': tone(500, 1200, 0.08, 0.15 * sc, 'sine'); break;
      case 'hurt': tone(260, 90, 0.22, 0.28 * sc, 'sawtooth'); break;
      case 'jump': noise(0.05, 800, 400, 0.15, 'lowpass'); break;
      case 'splash': noise(0.35, 2600, 500, 0.5, 'bandpass', 0.7); break;
      case 'explode': noise(1.1, 900, 60, 1.0, 'lowpass', 0.7); tone(90, 25, 0.7, 0.5, 'sawtooth'); break;
      case 'fuse': noise(1.4, 6000, 2500, 0.25, 'highpass'); break;
      case 'pig': tone(320, 180, 0.2, 0.2 * sc, 'sawtooth'); break;
      case 'mobhurt': tone(150, 70, 0.25, 0.3 * sc, 'sawtooth'); noise(0.12, 600, 200, 0.3, 'lowpass'); break;
      case 'eat': for (let i = 0; i < 4; i++) setTimeout(() => noise(0.07, 1500, 500, 0.4, 'lowpass'), i * 110); break;
      case 'click': tone(700, 500, 0.04, 0.08, 'square'); break;
      case 'break': SFXMAP.stone(); break;
      case 'levelup': tone(520, 780, 0.15, 0.2, 'sine'); setTimeout(() => tone(780, 1040, 0.2, 0.2, 'sine'), 120); break;
    }
  };
}

/* ---------------- HUD ---------------- */
const HUD = {
  msgT: 0, mapMode: 1, mapAcc: 0, lastHealth: 20,
  init() {
    const hb = $('hotbar'); hb.innerHTML = '';
    for (let i = 0; i < 9; i++) { const s = el('div', 'hslot'); s.dataset.i = i; hb.appendChild(s); }
    this.hearts = $('hearts'); this.food = $('food'); this.air = $('airbar');
    for (let i = 0; i < 10; i++) { this.hearts.appendChild(el('span', 'ht', '❤')); this.food.appendChild(el('span', 'fd', '🍗')); this.air.appendChild(el('span', 'bb', '●')); }
    this.mini = $('mini'); this.mg = this.mini.getContext('2d'); this.mimg = this.mg.createImageData(128, 128);
    this.hand = $('hand'); this.hg = this.hand.getContext('2d'); this.hg.imageSmoothingEnabled = false;
    this.mapcol = {};
    for (const b of BL) if (b) { const c = tileAvgColor(b.t[2]); this.mapcol[b.id] = [c[0] * 255, c[1] * 255, c[2] * 255]; }
    this.mapcol[B.WATER] = this.mapcol[B.FLOW] = [40, 90, 200]; this.mapcol[B.LEAVES] = [40, 110, 30]; this.mapcol[B.PINE_LEAVES] = [24, 80, 40]; this.mapcol[B.LAVA] = [240, 110, 20];
    this.handItem = -1;
  },
  toast(t, ms) { const m = $('msg'); m.textContent = t; m.classList.add('show'); this.msgT = (ms || 2200) / 1000; },
  refreshHotbar() {
    const hb = $('hotbar').children, inv = G.inv;
    for (let i = 0; i < 9; i++) {
      const s = inv.slots[i], d = hb[i]; d.classList.toggle('sel', i === inv.sel);
      d.innerHTML = s ? `<img src="${iconURL(s.id)}">${s.n > 1 ? `<b>${s.n}</b>` : ''}${durBar(s)}` : '';
      d.title = s ? itemName(s.id) : '';
    }
    this.drawHand();
  },
  drawHand() {
    const s = G.inv.heldStack(), id = s ? s.id : 0; if (id === this.handItem) return; this.handItem = id;
    const g = this.hg; g.clearRect(0, 0, 48, 48);
    if (!id) { g.fillStyle = '#c68f6a'; g.fillRect(24, 12, 16, 40); g.fillStyle = '#b07c58'; g.fillRect(24, 12, 4, 40); g.fillStyle = '#4a73b8'; g.fillRect(24, 34, 16, 14); return; }
    const img = new Image(); img.onload = () => { if (this.handItem === id) { g.clearRect(0, 0, 48, 48); g.drawImage(img, 0, 0, 32, 32, 6, 6, 40, 40); } }; img.src = iconURL(id);
  },
  swing() { V10.swing(); const h = this.hand; h.classList.remove('swing'); void h.offsetWidth; h.classList.add('swing'); },
  update(dt, p, dayTime) {
    if (this.msgT > 0) { this.msgT -= dt; if (this.msgT <= 0) $('msg').classList.remove('show'); }
    const hs = this.hearts.children, fs = this.food.children, as = this.air.children, creative = p.creative;
    $('vitals').style.display = creative ? 'none' : 'flex';
    if (!creative) {
      for (let i = 0; i < 10; i++) { const v = p.health - i * 2; hs[i].className = 'ht ' + (v >= 2 ? 'full' : v >= 1 ? 'half' : 'empty') + (p.health <= 6 && !p.dead ? ' shake' : ''); const f = p.food - i * 2; fs[i].className = 'fd ' + (f >= 2 ? 'full' : f >= 1 ? 'half' : 'empty'); }
      const showAir = p.air < 15; this.air.style.visibility = showAir ? 'visible' : 'hidden';
      for (let i = 0; i < 10; i++) as[i].style.opacity = p.air > i * 1.5 ? 1 : 0.15;
    }
    const v = $('vig'), hurt = p.hurtT > 0;
    let bg = 'transparent';
    if (hurt) bg = `rgba(200,0,0,${Math.min(0.5, p.hurtT)})`; else if (p.headIn === 'water') bg = 'rgba(20,70,180,0.38)'; else if (p.headIn === 'lava') bg = 'rgba(230,80,10,0.8)';
    v.style.background = bg;
    const h = (6 + dayTime / 1000) % 24, hh = Math.floor(h), mm = Math.floor((h - hh) * 60);
    $('clock').textContent = (G.dayF > 0.3 ? '☀ ' : '☾ ') + String(hh).padStart(2, '0') + ':' + String(mm).padStart(2, '0') + (creative ? '  创造' : '  生存');
    // hand bob
    const hand = this.hand, bx = Math.sin(p.walkT) * 6 * p.bob, by = Math.abs(Math.cos(p.walkT)) * 5 * p.bob;
    hand.style.transform = `translate(${-bx}px,${by}px)`;
  },
  drawMinimap(p, w) {
    if (this.mapMode === 0) { this.mini.style.display = 'none'; return; }
    const big = this.mapMode === 2; this.mini.style.display = 'block'; this.mini.classList.toggle('big', big);
    const S = 128, d = this.mimg.data, px = Math.floor(p.x) - 64, pz = Math.floor(p.z) - 64, ny = w.ny;
    const topY = (x, z) => { if (x < 0 || z < 0 || x >= w.nx || z >= w.nz || !w.ready[(x >> 4) * w.ccz + (z >> 4)]) return -1; const base = (x * w.nz + z) * ny; for (let y = Math.min(ny - 1, w.topY[(x >> 4) * w.ccz + (z >> 4)]); y >= 0; y--) { const id = w.blocks[base + y]; if (id && !isPlant(id) && id !== B.TORCH) return y; } return 0; };
    for (let j = 0; j < S; j++) for (let i = 0; i < S; i++) {
      const x = px + i, z = pz + j, o = (j * S + i) * 4, y = topY(x, z);
      if (y < 0) { d[o] = 8; d[o + 1] = 10; d[o + 2] = 20; d[o + 3] = 255; continue; }
      const id = w.blocks[(x * w.nz + z) * ny + y], c = this.mapcol[id] || [128, 128, 128], yw = topY(x - 1, z), sh = 1 + Math.max(-0.35, Math.min(0.35, (y - (yw < 0 ? y : yw)) * 0.07));
      d[o] = c[0] * sh; d[o + 1] = c[1] * sh; d[o + 2] = c[2] * sh; d[o + 3] = 255;
    }
    this.mg.putImageData(this.mimg, 0, 0);
    const g = this.mg; g.save(); g.translate(64 + (p.x - Math.floor(p.x)), 64 + (p.z - Math.floor(p.z))); g.rotate(-p.yaw + Math.PI); g.fillStyle = '#fff'; g.strokeStyle = '#000'; g.lineWidth = 1.5;
    g.beginPath(); g.moveTo(0, -5); g.lineTo(4, 4); g.lineTo(0, 2); g.lineTo(-4, 4); g.closePath(); g.stroke(); g.fill(); g.restore();
    g.strokeStyle = 'rgba(0,0,0,.6)'; g.strokeRect(0.5, 0.5, 127, 127);
  },
  debug(G) {
    const p = G.player, w = G.world, r = G.renderer;
    const bio = ['海洋', '海滩', '平原', '森林', '沙漠', '苔原', '山地', '针叶林'][w.biomes ? w.biomes[Math.floor(p.x) * w.nz + Math.floor(p.z)] || 0 : 2];
    const px = Math.floor(p.x), py = Math.floor(p.y), pz = Math.floor(p.z);
    const st = G.stream.stats, rs = r.stats;
    return `MineKaggle v11  ${G.fps | 0} FPS\n全局XYZ ${(p.x + w.ox).toFixed(1)} ${p.y.toFixed(1)} ${(p.z + w.oz).toFixed(1)}  (窗口原点 ${w.ox},${w.oz})\n区块 ${(px >> 4) + w.gcx0},${(pz >> 4) + w.gcz0}  群系 ${bio}\n光照 天空${w.skyAt(px, py, pz)} 方块${w.blkAt(px, py, pz)}\n三角形 ${rs.tris}  可见区块 ${rs.chunks}  已网格化 ${r.loaded()}\n渲染 ${rs.w}×${rs.h} (×${(+rs.scale).toFixed(2)}${r.dr ? ' DRS' : ''})  阴影 ${rs.shadow ? '开' : '关'}  后期 ${r.postOn ? '开' : '关'}\n流式 ${st.mode}  生成 ${st.gen}  烘焙命中 ${st.baked}  安装 ${st.installed}\n生物 ${G.mobs.length}  掉落物 ${G.drops.length}  粒子 ${G.parts.length}\n世界高度 ${w.ny} 层 (上限 ${w.maxH}${World.UNLIM ? '' : ' · 固定'})  Y ${p.y.toFixed(1)}\n流体计划 ${w.ticks.size}  编辑 ${w.editN}\n管线 ${G.meta.pipeline || 'JS'}`;
  }
};


/* ---- 08_screens.js ---- */
'use strict';
/* ================= MineKaggle :: inventory / crafting / furnace / creative / menus ================= */
function stackHTML(st) {
  if (!st) return '';
  const dur = durBar(st);
  return `<img src="${iconURL(st.id)}">${st.n > 1 ? `<b>${st.n}</b>` : ''}${dur}`;
}
function slotClick(arr, i, btn, shift, kind) {
  const inv = G.inv; let s = arr[i], c = G.cursor; const ms = id => maxStack(id);
  if (kind === 'result') {
    if (!s) return;
    if (shift) { SCR.takeResult(true); return; }
    if (c && (c.id !== s.id || c.n + s.n > ms(s.id))) return;
    SCR.takeResult(false); return;
  }
  if (kind === 'out') { // furnace output
    if (!s) return;
    if (shift) { const left = inv.add(s.id, s.n, s.d); if (left > 0) s.n = left; else arr[i] = null; G.invChanged(); return; }
    if (c && (c.id !== s.id || c.n + s.n > ms(s.id))) return;
    G.cursor = c ? {id: c.id, n: c.n + s.n, d: c.d} : s; arr[i] = null; return;
  }
  const accept = id => kind === 'in' ? SMELT[id] !== undefined : kind === 'fuel' ? fuelOf(id) > 0 : true;
  if (shift && s) { // quick move
    let moved = false;
    if (arr === inv.slots) {
      if (SCR.type === 'furnace') { const f = SCR.furnace; const tgt = SMELT[s.id] !== undefined ? 0 : fuelOf(s.id) > 0 ? 1 : -1; if (tgt >= 0) { const d = f.slots[tgt]; if (!d || d.id === s.id) { const t = Math.min(s.n, ms(s.id) - (d ? d.n : 0)); if (t > 0) { f.slots[tgt] = d ? {id: d.id, n: d.n + t, d: d.d} : {id: s.id, n: t, d: s.d}; s.n -= t; if (!s.n) arr[i] = null; moved = true; } } } }
      if (!moved) { const range = i < 9 ? [9, 36] : [0, 9]; for (let k = range[0]; k < range[1] && s && s.n > 0; k++) { const d = inv.slots[k]; if (!d) { inv.slots[k] = s; arr[i] = null; s = null; break; } else if (d.id === s.id && d.n < ms(s.id)) { const t = Math.min(s.n, ms(s.id) - d.n); d.n += t; s.n -= t; if (!s.n) { arr[i] = null; s = null; } } } }
    } else { const left = inv.add(s.id, s.n, s.d); if (left > 0) s.n = left; else arr[i] = null; }
    G.invChanged(); return;
  }
  if (btn === 0) {
    if (!c) { if (s) { G.cursor = s; arr[i] = null; } }
    else if (!accept(c.id)) return;
    else if (!s) { arr[i] = c; G.cursor = null; }
    else if (s.id === c.id && ms(c.id) > 1) { const t = Math.min(c.n, ms(c.id) - s.n); s.n += t; c.n -= t; if (c.n <= 0) G.cursor = null; }
    else { arr[i] = c; G.cursor = s; }
  } else if (btn === 2 || btn === 1 || btn === 'right') {
    if (!c) { if (s) { const h = Math.ceil(s.n / 2); G.cursor = {id: s.id, n: h, d: s.d}; s.n -= h; if (s.n <= 0) arr[i] = null; } }
    else if (!accept(c.id)) return;
    else if (!s) { arr[i] = {id: c.id, n: 1, d: c.d}; c.n--; if (c.n <= 0) G.cursor = null; }
    else if (s.id === c.id && s.n < ms(c.id)) { s.n++; c.n--; if (c.n <= 0) G.cursor = null; }
    else { arr[i] = c; G.cursor = s; }
  }
  G.invChanged();
}

function recipePatternHTML(r, times, need) {
  let cells, w;
  if (r.list) { w = Math.min(3, r.list.length); cells = r.list; } else { w = r.w; cells = r.cells; }
  let g = `<div class="rpat" style="grid-template-columns:repeat(${w},28px)">`;
  for (const id of cells) g += id ? `<i title="${itemName(id)}"><img src="${iconURL(id)}"></i>` : '<i class="e"></i>';
  g += '</div>';
  return `<div class="rpo"><img src="${iconURL(r.out)}"><span>${itemName(r.out)} ×${r.n}${times > 0 ? `<em> · 可合成 ${Math.min(times, 64)} 次</em>` : ''}</span></div>${g}${r.list ? '<div class="rnote">无序合成：材料随意摆放</div>' : ''}`;
}

/* ================= v8 "Codex" runtime: durability bars, passive armour, icon pre-warm ================= */
function durBar(st) {
  const m = st ? durMax(st.id) : 0; if (!m || st.d >= m) return '';
  const f = Math.max(0, st.d / m); return `<i style="width:${Math.max(2, f * 100)}%;background:hsl(${f * 120},80%,50%)"></i>`;
}
const ARM = {
  /** best armour piece per slot (index into inv.slots) - armour in your inventory is worn automatically */
  worn() {
    const best = [null, null, null, null], inv = G.inv; if (!inv) return best;
    for (let i = 0; i < 36; i++) { const s = inv.slots[i], a = s && ARMOR[s.id]; if (a && s.d > 0 && (best[a.slot] === null || a.pts > ARMOR[inv.slots[best[a.slot]].id].pts)) best[a.slot] = i; }
    return best;
  },
  points() { const inv = G.inv; let n = 0; for (const i of this.worn()) if (i !== null) n += ARMOR[inv.slots[i].id].pts; return n; },
  absorb(dmg, why) {
    if (why === 'hunger' || why === 'drown' || why === 'fall' || why === 'void') return dmg;
    const w = this.worn(), inv = G.inv; let pts = 0; for (const i of w) if (i !== null) pts += ARMOR[inv.slots[i].id].pts;
    if (!pts) return dmg;
    const out = Math.max(0.5, Math.round(dmg * (1 - Math.min(20, pts) / 25) * 2) / 2), wear = Math.max(1, Math.floor(dmg / 4)); let broke = false;
    for (const i of w) if (i !== null) { const s = inv.slots[i]; s.d -= wear; if (s.d <= 0) { inv.slots[i] = null; broke = true; } }
    if (broke) { HUD.toast('护甲损坏了！'); G.sfx && G.sfx('break'); }
    HUD.refreshHotbar(); if (G.screenOpen) SCR.request();
    return out;
  },
  paint() {
    const v = document.getElementById('vitals'); if (!v) return;
    let a = document.getElementById('armor');
    if (!a) { a = document.createElement('div'); a.id = 'armor'; a.style.cssText = 'display:none;gap:1px;font-size:13px;text-shadow:0 1px 2px #000;color:#cfe3ff'; v.insertBefore(a, v.firstChild); }
    const pts = this.points(); if (a._k === pts) return; a._k = pts;
    let h = ''; for (let i = 0; i < 10; i++) { const r = pts - i * 2; h += `<span style="opacity:${r >= 2 ? 1 : r >= 1 ? 0.6 : 0.18}">🛡</span>`; }
    a.innerHTML = pts ? h : ''; a.style.display = pts ? 'flex' : 'none';
  }
};
{ const rf = HUD.refreshHotbar; HUD.refreshHotbar = function () { rf.call(this); ARM.paint(); }; }
/** pre-render every icon in idle slices so opening the recipe book never hitches */
function v8Warm() {
  const ids = []; for (const b of BL) if (b) ids.push(b.id); for (let id = 256; id < 340; id++) if (ITEMS[id]) ids.push(id);
  let k = 0; const step = () => { const t0 = performance.now(); while (k < ids.length && performance.now() - t0 < 4) { try { iconURL(ids[k]); } catch (e) {} k++; } if (k < ids.length) setTimeout(step, 16); };
  setTimeout(step, 400);
}

const SCR = {
  type: null, craft: null, furnace: null, tab: 'inv', acc: 0,
  init() {
    document.addEventListener('mousemove', e => { const c = $('cursor'); c.style.left = e.clientX + 'px'; c.style.top = e.clientY + 'px'; });
    $('screen').addEventListener('contextmenu', e => e.preventDefault());
  },
  open(type, f) {
    if (document.pointerLockElement) { G.expectUnlock = true; document.exitPointerLock(); }
    this.type = type; this.furnace = f || null; this.tab = 'inv';
    const n = type === 'craft' ? 3 : 2; this.craft = {gw: n, gh: n, grid: new Array(n * n).fill(null), recipe: null};
    G.screenOpen = true; $('screen').style.display = 'flex'; this.recalc(); this.render(); audioInit();
  },
  close() {
    if (!G.screenOpen) return;
    const inv = G.inv, p = G.player;
    if (this.craft) for (const s of this.craft.grid) if (s) { const left = inv.add(s.id, s.n, s.d); if (left > 0) G.dropItem(p.x, p.y + 1, p.z, s.id, left); }
    if (G.cursor) { const s = G.cursor, left = inv.add(s.id, s.n, s.d); if (left > 0) G.dropItem(p.x, p.y + 1, p.z, s.id, left); G.cursor = null; }
    this.craft = null; this.type = null; this.furnace = null; G.screenOpen = false; $('screen').style.display = 'none'; $('cursor').innerHTML = '';
    G.invChanged(); G.requestLock && G.requestLock();
  },
  recalc() { const c = this.craft; if (!c) return; c.recipe = matchRecipe(c.grid.map(s => s ? s.id : 0), c.gw, c.gh); },
  takeResult(shift) {
    const c = this.craft, inv = G.inv; let made = 0, blocked = false;
    for (let t = 0; t < (shift ? 64 : 1); t++) {
      const r = matchRecipe(c.grid.map(s => s ? s.id : 0), c.gw, c.gh); if (!r) break;
      const dur = durMax(r.out);
      if (shift) { if (inv.room(r.out) < r.n) { blocked = true; break; } inv.add(r.out, r.n, dur); }      // v7: never spill crafted items on the floor
      else { const cu = G.cursor; if (cu && (cu.id !== r.out || cu.n + r.n > maxStack(r.out))) break; G.cursor = cu ? {id: cu.id, n: cu.n + r.n, d: cu.d} : {id: r.out, n: r.n, d: dur}; }
      for (let i = 0; i < c.grid.length; i++) if (c.grid[i]) { c.grid[i].n--; if (c.grid[i].n <= 0) c.grid[i] = null; }
      made++;
    }
    if (blocked && !made) HUD.toast('背包已满，无法放入合成结果', 1500);
    else if (blocked) HUD.toast('背包已满，已合成 ' + made + ' 次', 1500);
    G.sfx('click', 0.3); G.invChanged();
  },
  fillRecipe(r, many) {
    const c = this.craft, inv = G.inv;
    for (let i = 0; i < c.grid.length; i++) if (c.grid[i]) { const s = c.grid[i]; const left = inv.add(s.id, s.n, s.d); if (left > 0) { s.n = left; HUD.toast('背包已满，无法清空合成格', 1500); G.invChanged(); return; } c.grid[i] = null; }
    const need = recipeNeeds(r); let m = 1;
    if (many) { m = 64; for (const id in need) m = Math.min(m, Math.floor(inv.count(+id) / need[id]), maxStack(+id)); m = Math.max(1, m); }
    const order = []; for (let k = 9; k < 36; k++) order.push(k); for (let k = 0; k < 9; k++) order.push(k);   // spend the main inventory before the hotbar
    const take = id => { let got = 0, d = 0; for (const k of order) { const s = inv.slots[k]; if (s && s.id === id && got < m) { const t = Math.min(s.n, m - got); s.n -= t; got += t; d = s.d; if (s.n <= 0) inv.slots[k] = null; } } return got ? {id, n: got, d} : null; };
    if (r.list) { r.list.forEach((id, i) => { const s = take(id); if (s) c.grid[i] = s; }); }
    else for (let y = 0; y < r.h; y++) for (let x = 0; x < r.w; x++) { const id = r.cells[y * r.w + x]; if (id) { const s = take(id); if (s) c.grid[y * c.gw + x] = s; } }
    G.sfx('click', 0.3); G.invChanged();
  },
  countAll() { const m = {}; for (const s of G.inv.slots) if (s) m[s.id] = (m[s.id] || 0) + s.n; if (this.craft) for (const s of this.craft.grid) if (s) m[s.id] = (m[s.id] || 0) + s.n; return m; },
  onlyOk: false,
  have(id) { let n = G.inv.count(id); if (this.craft) for (const s of this.craft.grid) if (s && s.id === id) n += s.n; return n; },
  slot(arr, i, kind) {
    const d = el('div', 'slot' + (kind ? ' ' + kind : '')); const st = arr[i]; d.innerHTML = stackHTML(st); if (st) d.title = itemName(st.id);
    d.onmousedown = e => { e.preventDefault(); slotClick(arr, i, e.button, e.shiftKey, kind); }; return d;
  },
  query: '', cat: 'all', bookKey: null, bookItems: [], bookUI: null, hov: null, _rq: false,
  /** v8: coalesce every inventory change of a frame into ONE render */
  request() { if (this._rq) return; this._rq = true; requestAnimationFrame(() => { if (this._rq) this.render(); }); },
  catOf(r) { if (r._cat) return r._cat; const o = r.out; return (r._cat = o < 256 ? 'build' : ARMOR[o] ? 'armor' : durMax(o) ? 'tool' : (ITEMS[o] && ITEMS[o].food) ? 'food' : 'mat'); },
  /** v8: the recipe book is built ONCE per screen; later updates only toggle classes / CSS order / display (no DOM rebuild, no icon re-decode) */
  buildBook() {
    const cr = this.craft, side = el('div', 'rbook');
    side.innerHTML = '<div class="rtitle">📖 配方书 <small>(点击摆放 · Shift = 最大份数)</small></div>';
    const q = el('input', 'rsearch'); q.type = 'text'; q.placeholder = '🔍 搜索配方 / 材料 …'; q.value = this.query; q.spellcheck = false; q.autocomplete = 'off';
    q.oninput = () => { this.query = q.value.trim().toLowerCase(); this.updateBook(); };
    q.onkeydown = e => { e.stopPropagation(); if (e.key === 'Escape') q.blur(); }; q.onkeyup = e => e.stopPropagation();
    side.appendChild(q);
    const bar = el('div', 'rbar'), tg = el('button', 'tab', '仅显示可合成'); tg.type = 'button'; tg.onclick = () => { this.onlyOk = !this.onlyOk; this.updateBook(); };
    const cnt = el('span', 'rcount'); bar.append(tg, cnt); side.appendChild(bar);
    const cats = el('div', 'rcats'), chips = {};
    [['all', '全部'], ['build', '建材'], ['tool', '工具'], ['armor', '护甲'], ['food', '食物'], ['mat', '材料']].forEach(([k, n]) => { const b = el('button', 'tab', n); b.type = 'button'; b.onclick = () => { this.cat = k; this.updateBook(); }; cats.appendChild(b); chips[k] = b; });
    side.appendChild(cats);
    const info = el('div', 'rinfo', '<small>悬停配方查看摆放方式</small>'), list = el('div', 'rlist'), empty = el('div', 'rempty', '没有符合条件的配方'); empty.style.display = 'none';
    const items = [];
    for (const r of RECIPES) {
      if (!(r.list ? r.list.length <= cr.gw * cr.gh : (r.w <= cr.gw && r.h <= cr.gh))) continue;
      const need = recipeNeeds(r), d = el('div', 'rec'); d.dataset.i = items.length;
      d.innerHTML = `<img src="${iconURL(r.out)}">${r.n > 1 ? `<b>${r.n}</b>` : ''}`;
      const ids = Object.keys(need);
      d.title = itemName(r.out) + ' ← ' + ids.map(id => itemName(+id) + '×' + need[id]).join('、');
      items.push({r, d, need, cat: this.catOf(r), text: (itemName(r.out) + ' ' + ids.map(id => itemName(+id)).join(' ')).toLowerCase(), ok: false, times: 0, vis: true, ord: -1});
      list.appendChild(d);
    }
    const pick = e => { const d = e.target.closest ? e.target.closest('.rec') : null; return d ? this.bookItems[+d.dataset.i] : null; };
    list.onmouseover = e => { const it = pick(e); if (it) { this.hov = it; info.innerHTML = recipePatternHTML(it.r, it.ok ? it.times : 0, it.need); } };
    list.onclick = e => { const it = pick(e); if (!it) return; if (it.ok) this.fillRecipe(it.r, e.shiftKey); else HUD.toast('材料不足：' + it.d.title, 1800); };
    side.append(info, list, empty);
    this.bookItems = items; this.bookUI = {tg, cnt, chips, empty, info}; this.hov = null;
    return side;
  },
  updateBook() {
    const ui = this.bookUI; if (!ui) return;
    const have = this.countAll(), items = this.bookItems, qy = this.query; let shown = 0, okN = 0;
    for (let k = 0; k < items.length; k++) {
      const it = items[k]; let times = 1e9;
      for (const id in it.need) { const t = Math.floor((have[id] || 0) / it.need[id]); if (t < times) times = t; if (!times) break; }
      const ok = times > 0; it.times = times;
      if (ok !== it.ok) { it.ok = ok; it.d.classList.toggle('ok', ok); }
      const vis = (!this.onlyOk || ok) && (this.cat === 'all' || it.cat === this.cat) && (!qy || it.text.indexOf(qy) >= 0);
      if (vis !== it.vis) { it.vis = vis; it.d.style.display = vis ? '' : 'none'; }
      const ord = ok ? k : 1000 + k; if (ord !== it.ord) { it.ord = ord; it.d.style.order = ord; }
      if (vis) { shown++; if (ok) okN++; }
    }
    ui.tg.className = 'tab' + (this.onlyOk ? ' on' : ''); ui.tg.textContent = this.onlyOk ? '✔ 仅显示可合成' : '仅显示可合成';
    for (const k in ui.chips) ui.chips[k].className = 'tab' + (this.cat === k ? ' on' : '');
    ui.cnt.textContent = okN + ' / ' + shown + ' 可合成'; ui.empty.style.display = shown ? 'none' : 'block';
    if (this.hov) ui.info.innerHTML = recipePatternHTML(this.hov.r, this.hov.ok ? this.hov.times : 0, this.hov.need);
  },
  render() {
    if (!G.screenOpen) return; this._rq = false;
    const root = $('screen'); const inv = G.inv, cr = this.craft; this.recalc();
    const panel = el('div', 'panel');
    const title = this.type === 'craft' ? '工作台' : this.type === 'furnace' ? '熔炉' : (G.player.creative && this.tab === 'creative' ? '创造模式物品栏' : '背包');
    const head = el('div', 'ptitle', `<span>${title}</span>`);
    if (G.player.creative && this.type === 'inv') { const t1 = el('button', 'tab' + (this.tab === 'inv' ? ' on' : ''), '背包合成'), t2 = el('button', 'tab' + (this.tab === 'creative' ? ' on' : ''), '全部物品'); t1.onclick = () => { this.tab = 'inv'; this.render(); }; t2.onclick = () => { this.tab = 'creative'; this.render(); }; head.append(t1, t2); }
    panel.appendChild(head);
    if (this.tab === 'creative' && G.player.creative) {
      const pal = el('div', 'palette'); const ids = [];
      for (const b of BL) if (b && b.id !== B.BEDROCK && b.id !== B.FLOW && b.id !== B.FURNACE_ON) ids.push(b.id);
      for (let id = 256; id < 340; id++) if (ITEMS[id]) ids.push(id);
      for (const id of ids) { const d = el('div', 'slot'); d.innerHTML = `<img src="${iconURL(id)}">`; d.title = itemName(id); d.onmousedown = e => { e.preventDefault(); const n = (e.button === 2 || maxStack(id) === 1) ? 1 : 64; const left = inv.add(id, n); if (left === n) G.sfx('click'); G.invChanged(); }; pal.appendChild(d); }
      panel.appendChild(pal);
      const trash = el('div', 'trash', '🗑 点击丢弃手中物品'); trash.onclick = () => { G.cursor = null; G.invChanged(); }; panel.appendChild(trash);
    } else if (this.type === 'furnace') {
      const f = this.furnace, row = el('div', 'frow');
      const col1 = el('div', 'fcol'); col1.appendChild(this.slot(f.slots, 0, 'in')); col1.appendChild(el('div', 'flame' + (f.burn > 0 ? ' on' : ''), '🔥')); col1.appendChild(this.slot(f.slots, 1, 'fuel'));
      const prog = el('div', 'fprog'); prog.innerHTML = `<div style="width:${Math.min(100, f.cook / 10 * 100)}%"></div>`;
      const out = this.slot(f.slots, 2, 'out'); out.classList.add('big');
      row.append(col1, prog, out); panel.appendChild(row);
    } else {
      const row = el('div', 'crow'); const grid = el('div', 'cgrid g' + cr.gw);
      for (let i = 0; i < cr.grid.length; i++) grid.appendChild(this.slot(cr.grid, i, 'g'));
      const arrow = el('div', 'arrow', '➜');
      const res = el('div', 'slot big result'); const rs = cr.recipe ? {id: cr.recipe.out, n: cr.recipe.n, d: durMax(cr.recipe.out)} : null;
      res.innerHTML = stackHTML(rs); if (rs) res.title = itemName(rs.id);
      res.onmousedown = e => { e.preventDefault(); if (rs) slotClick([rs], 0, e.button, e.shiftKey, 'result'); };
      row.append(grid, arrow, res); panel.appendChild(row);
    }
    const invg = el('div', 'igrid'); for (let i = 9; i < 36; i++) invg.appendChild(this.slot(inv.slots, i));
    const hot = el('div', 'igrid hot'); for (let i = 0; i < 9; i++) hot.appendChild(this.slot(inv.slots, i));
    panel.append(invg, hot);
    const oldPanel = root.querySelector('.panel'); if (oldPanel) root.replaceChild(panel, oldPanel); else root.insertBefore(panel, root.firstChild);
    const want = !!cr && !(this.tab === 'creative' && G.player.creative) && this.type !== 'furnace', bk = root.querySelector('.rbook');
    if (!want) { if (bk) bk.remove(); this.bookKey = null; this.bookUI = null; }
    else { const key = this.type + ':' + cr.gw; if (!bk || this.bookKey !== key || !this.bookUI) { if (bk) bk.remove(); root.appendChild(this.buildBook()); this.bookKey = key; } this.updateBook(); }
    this.renderCursor();
  },
  renderCursor() { const c = $('cursor'); c.innerHTML = G.cursor ? stackHTML(G.cursor) : ''; },
  tick(dt) { if (this.type === 'furnace') { this.acc += dt; if (this.acc > 0.25) { this.acc = 0; this.render(); } } }
};

/* ---------------- furnaces ---------------- */
function getFurnace(x, y, z) {
  const k = G.world.idx(x, y, z); let f = G.world.furnaces.get(k);
  if (!f) { f = {slots: [null, null, null], burn: 0, burnMax: 0, cook: 0, x, y, z}; G.world.furnaces.set(k, f); }
  return f;
}
function updateFurnaces(dt) {
  const w = G.world;
  for (const [k, f] of w.furnaces) {
    const inp = f.slots[0], fuel = f.slots[1], out = f.slots[2];
    const res = inp ? SMELT[inp.id] : undefined;
    const can = res !== undefined && (!out || (out.id === res && out.n < 64));
    if (f.burn > 0) f.burn -= dt;
    if (f.burn <= 0 && can && fuel && fuelOf(fuel.id) > 0) { f.burnMax = f.burn = fuelOf(fuel.id); fuel.n--; if (fuel.n <= 0) f.slots[1] = null; }
    if (f.burn > 0 && can) { f.cook += dt; if (f.cook >= 10) { f.cook = 0; f.slots[2] = out ? {id: out.id, n: out.n + 1, d: 0} : {id: res, n: 1, d: 0}; inp.n--; if (inp.n <= 0) f.slots[0] = null; } }
    else if (!can) f.cook = 0;
    const id = w.get(f.x, f.y, f.z);
    if (id === B.FURNACE || id === B.FURNACE_ON) { const want = f.burn > 0 ? B.FURNACE_ON : B.FURNACE; if (want !== id) { const rec = w.record; w.set(f.x, f.y, f.z, want, w.getMeta(f.x, f.y, f.z)); } }
    else if (!f.slots.some(Boolean)) w.furnaces.delete(k);
  }
}

/* ---------------- menus ---------------- */
const MENU = {
  show(html, cls) { const m = $('menu'); m.className = cls || ''; m.innerHTML = html; m.style.display = 'flex'; },
  hide() { $('menu').style.display = 'none'; $('menu').innerHTML = ''; },
  settingsHTML() {
    const s = G.settings;
    return `<div class="set"><label>视距 <b id="v_rd">${s.rd}</b> 区块<input type="range" min="3" max="12" value="${s.rd}" data-k="rd"></label>
    <label>画质 / 光影预设<select data-k="quality">${['低', '中', '高 (HDR + 软阴影)', '4K 极致 (HDR + 凹凸 + 超采样 + 调色)', '电影 8K (8K 超采样 + 4096 阴影)'].map((n, i) => `<option value="${i}" ${s.quality === i ? 'selected' : ''}>${n}</option>`).join('')}</select></label>
    <label class="chk"><input type="checkbox" ${s.drs !== false ? 'checked' : ''} data-k="drs"> 动态分辨率 (自动保持流畅)</label>
    <label>摄影分辨率 (F9 拍摄 · 分块渲染)<select data-k="photoRes">${[[3840, '4K'], [7680, '8K'], [11520, '12K'], [15360, '16K']].map(([v, n]) => `<option value="${v}" ${(s.photoRes || 15360) === v ? 'selected' : ''}>${n} · ${v}px</option>`).join('')}</select></label>
    <button class="big alt" id="b_photo" type="button">📷 立即拍摄 (F9)</button>
    <label>视野 FOV <b id="v_fov">${s.fov}</b><input type="range" min="55" max="105" value="${s.fov}" data-k="fov"></label>
    <label>鼠标灵敏度 <b id="v_sens">${s.sens}</b><input type="range" min="0.3" max="2.5" step="0.1" value="${s.sens}" data-k="sens"></label>
    <label>音量 <b id="v_vol">${s.vol}</b><input type="range" min="0" max="1" step="0.05" value="${s.vol}" data-k="vol"></label>
    <label class="chk"><input type="checkbox" ${s.keepInv ? 'checked' : ''} data-k="keepInv"> 死亡不掉落物品</label>
    <label class="chk"><input type="checkbox" ${s.peaceful ? 'checked' : ''} data-k="peaceful"> 和平模式 (无敌对生物)</label></div>`;
  },
  bindSettings(root) {
    const pb = root.querySelector('#b_photo'); if (pb) pb.onclick = () => G.photo();
    root.querySelectorAll('[data-k]').forEach(inp => inp.oninput = () => {
      const k = inp.dataset.k, v = inp.type === 'checkbox' ? inp.checked : parseFloat(inp.value); G.settings[k] = v;
      const lab = root.querySelector('#v_' + k); if (lab) lab.textContent = v; G.applySettings(); G.saveSettings();
    });
  },
  title() {
    const m = G.meta, hasSave = !!G.hasSave();
    const stages = (m.stages || []).map(s => `<tr class="${s.ok ? 'ok' : 'bad'}"><td>${s.ok ? '✔' : '✖'}</td><td><b>${s.lang}</b></td><td>${s.name}</td><td>${s.ms} ms</td><td>${s.note || ''}</td></tr>`).join('');
    const st = m.stats || {};
    this.show(`<div class="title"><div class="logo">MINE<span>KAGGLE</span></div><div class="sub">无限体素世界 · 无限高度 v11 Apex · 联机 · Python × C × C++ × Rust × JavaScript × TypeScript · 浮动原点流式引擎</div>
    <div class="tcols"><div class="tleft">
      <button class="big" id="b_surv">⛏ 生存模式</button><button class="big" id="b_crea">✨ 创造模式</button>${hasSave ? '<button class="big alt" id="b_cont">💾 继续上次存档</button>' : ''}
      <div class="mini-help">WASD 移动 · 空格 跳跃 · Shift 潜行 · Ctrl/双击W 疾跑<br>左键 挖掘/攻击 · 右键 放置/使用 · E 背包 · 1-9/滚轮 切换<br>F 飞行(创造) · M 地图 · F3 调试 · T 快进时间(创造) · Esc 暂停<br>点击画面锁定鼠标；若被沙箱阻止，可按住左键拖动视角，或用方向键转头</div>
      <details class="setd"><summary>⚙ 设置</summary>${this.settingsHTML()}</details>
    </div><div class="tright">
      <div class="prev">${m.preview ? `<img src="data:image/png;base64,${m.preview}"><div class="cap">Python + C++ 生成的出生区浮雕地图 (${m.size || ''}) · 种子 ${m.seed} · 世界在此之外无限延伸</div>` : '<div class="cap">世界将在浏览器中生成 (JS 回退管线)</div>'}</div>
      <div class="rep"><div class="rt">构建管线报告 · ${m.pipeline || ''}</div><table>${stages}</table>
      <div class="stat">${st.ores ? `出生区矿脉: 煤 ${st.ores.coal} · 铁 ${st.ores.iron} · 金 ${st.ores.gold} · 钻 ${st.ores.diamond} · 熔岩 ${st.ores.lava}<br>` : ''}${st.decor ? `地物: 橡树 ${st.decor.oaks} · 松树 ${st.decor.pines} · 仙人掌 ${st.decor.cacti} · 小屋 ${st.decor.cabins} · 废塔 ${st.decor.towers} · 洞穴蠕虫 ${st.decor.worms}` : ''}</div></div>
    </div></div></div>`, 'titlemenu');
    const root = $('menu'); this.bindSettings(root);
    $('b_surv').onclick = () => G.startGame('survival', false); $('b_crea').onclick = () => G.startGame('creative', false);
    if (hasSave) $('b_cont').onclick = () => G.startGame(null, true);
  },
  pause() {
    this.show(`<div class="pause"><h2>游戏已暂停</h2><button class="big" id="p_res">▶ 继续游戏</button><button class="big" id="p_save">💾 保存到浏览器</button>
    <button class="big" id="p_exp">⬇ 导出存档文件</button><button class="big" id="p_imp">⬆ 导入存档文件</button><input type="file" id="p_file" accept=".json" style="display:none">
    <button class="big" id="p_full">⛶ 全屏</button><button class="big alt" id="p_home">⌂ 返回标题</button>
    <details class="setd" open><summary>⚙ 设置</summary>${this.settingsHTML()}</details></div>`, 'pausemenu');
    const root = $('menu'); this.bindSettings(root);
    $('p_res').onclick = () => G.resume(); $('p_save').onclick = () => { G.save(true); };
    $('p_exp').onclick = () => G.exportSave(); $('p_imp').onclick = () => $('p_file').click(); $('p_file').onchange = e => G.importSave(e.target.files[0]);
    $('p_full').onclick = () => { const a = $('app'); (a.requestFullscreen || a.webkitRequestFullscreen || (() => {})).call(a); };
    $('p_home').onclick = () => { G.save(true); location.reload(); };
  },
  death(why) {
    const t = {fall: '摔死了', lava: '被岩浆烧死', drown: '淹死了', cactus: '被仙人掌扎死', hunger: '饿死了', mob: '被怪物杀死', boom: '被炸飞了'}[why] || '你死了';
    this.show(`<div class="pause dead"><h2>你${t}！</h2><p>坐标 ${G.player.x | 0}, ${G.player.y | 0}, ${G.player.z | 0}</p><button class="big" id="d_re">↻ 重生</button></div>`, 'deathmenu');
    $('d_re').onclick = () => G.respawn();
  }
};


/* ---- 09_main.js ---- */
'use strict';
/* ================= MineKaggle :: game core, input, main loop, boot ================= */
const MK = window.__MK || null;
const G = {
  world: null, renderer: null, player: null, inv: new Inventory(), mobs: [], drops: [], tnts: [], parts: [], cursor: null, screenOpen: false, paused: false, playing: false,
  dayTime: 1500, dayF: 1, fps: 60, keys: {}, mouseDown: [false, false, false], target: null, mine: null, noLock: false, debug: false, meta: {stages: [], pipeline: 'JS'},
  settings: {rd: 8, fov: 75, sens: 1, vol: 0.6, keepInv: false, peaceful: false, quality: 3, drs: true, photoRes: 15360}, spawnT: 0, saveT: 0, atkCd: 0, placeCd: 0, mineSnd: 0, mouseX: 0.5, mouseY: 0.5, time: 0
};
G.sfx = (n, v) => window.__sfx(n, v);
G.invChanged = () => { HUD.refreshHotbar(); if (G.screenOpen) SCR.request(); };      // v8: one render per frame, however many changes
G.dropItem = (x, y, z, id, n, d) => { if (G.drops.length > 250) G.drops.shift(); G.drops.push(new Drop(x, y, z, id, n, d !== undefined ? d : durMax(id))); };
G.particle = (x, y, z, c, life) => { if (G.parts.length > 400) return; G.parts.push(new Particle(x, y, z, c, 0.08 + Math.random() * 0.08, life || 0.7)); };
G.applySettings = () => { const s = G.settings; AUDIO.vol = s.vol; if (G.renderer) { const r = G.renderer; r.renderDist = s.rd; r.fogR = [Math.max(16, s.rd * 16 * 0.55), s.rd * 16 + 6]; r.dr = s.drs !== false; r.setQuality(s.quality === undefined ? 2 : s.quality); } if (G.stream) G.stream.R = Math.min(13, s.rd + 2); };
G.saveSettings = () => { try { localStorage.setItem('minekaggle.settings', JSON.stringify(G.settings)); } catch (e) {} };
G.loadSettings = () => { try { const s = JSON.parse(localStorage.getItem('minekaggle.settings')); if (s) Object.assign(G.settings, s); } catch (e) {} };
G.saveKey = () => 'minekaggle.save.' + G.meta.seed + '.inf2';

/* ---------------- v3 photo mode: tiled render up to 16K ---------------- */
G.photo = async (W) => {
  const r = G.renderer; if (!r || G.capturing || G.loading) return;
  if (!r.postOn) { HUD.toast('当前设备不支持后期链, 无法拍摄', 2500); return; }
  W = W || G.settings.photoRes || 15360; G.capturing = true;
  const asp = r.canvas.width / r.canvas.height, ram = navigator.deviceMemory || 4;
  const plan = typeof planPhoto === 'function' ? planPhoto(W, asp, r.maxTex, ram) : {w: W, tile: 1536};
  let res = null, w = plan.w;
  try {
    for (let k = 0; k < 5 && !res; k++) {
      try {
        const o = await r.capture(w, plan.tile, (i, n) => HUD.toast('📷 ' + w + '×' + Math.round(w / asp) + ' 渲染中 ' + i + '/' + n, 1500));
        const type = o.w <= 7680 ? 'image/png' : 'image/jpeg', blob = await new Promise(rs => o.canvas.toBlob(rs, type, 0.95));
        if (!blob) throw new Error('toBlob failed'); res = {blob, o, type};
      } catch (e) { console.warn('photo attempt failed at', w, e); w = Math.round(w * 0.7); if (w < 1280) break; }
    }
  } finally { G.capturing = false; }
  if (!res) { HUD.toast('拍摄失败: 浏览器画布内存不足, 请选择更低分辨率', 4000); return; }
  const a = document.createElement('a'); a.href = URL.createObjectURL(res.blob); a.download = 'minekaggle_' + res.o.w + 'x' + res.o.h + (res.type === 'image/png' ? '.png' : '.jpg');
  document.body.appendChild(a); a.click(); setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 4000);
  HUD.toast('📷 已保存 ' + res.o.w + '×' + res.o.h + ' (' + (res.blob.size / 1048576).toFixed(1) + ' MB)', 4500);
};

/* ---------------- boot ---------------- */
function loadStatus(t, p) { $('lt').textContent = t; if (p !== undefined) $('lbar').style.width = Math.round(p * 100) + '%'; }
async function inflateB64(b64) {
  const bin = atob(b64), u8 = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
  const ds = new DecompressionStream('deflate'); const buf = await new Response(new Blob([u8]).stream().pipeThrough(ds)).arrayBuffer(); return new Uint8Array(buf);
}
async function boot() {
  const stages = [], mk = (lang, name, ms, ok, note) => stages.push({lang, name, ms: Math.round(ms), ok, note});
  try {
    G.loadSettings(); loadStatus('生成程序化纹理…', 0.02); await new Promise(r => setTimeout(r, 20));
    let t0 = performance.now(); buildAtlas(); HUD.init(); SCR.init(); v8Warm(); mk('JS', '程序化纹理图集 + 物品图标', performance.now() - t0, true, TILE_NAMES.length + ' 个贴图');
    const meta = MK && MK.meta ? MK.meta : {}; G.meta = Object.assign({stages: [], pipeline: 'JS (浏览器回退)', seed: 20240607}, meta);
    const NY = 64, seed = G.meta.seed >>> 0, flags = MK && MK.flags || {};
    /* ---- native bake (C terrain + Rust decor), verified against the JS twin ---- */
    let bake = null;
    if (MK && MK.bake && MK.world) {
      t0 = performance.now(); loadStatus('解压 C/Rust 烘焙区域…', 0.06);
      try {
        const n = MK.bake.n, blocks = await inflateB64(MK.world), biomes = await inflateB64(MK.biomes);
        if (blocks.length !== n * n * 16384 || biomes.length !== n * n * 256) throw new Error('尺寸不符');
        const sum = MKGEN.fnv1a(blocks) >>> 0; if (MK.bake.fnv !== undefined && sum !== (MK.bake.fnv >>> 0)) throw new Error('FNV-1a 校验失败');
        mk('JS', '解压烘焙区域 + FNV-1a 校验 (Python/C++ ↔ JS)', performance.now() - t0, true, (blocks.length / 1048576).toFixed(1) + ' MB · ' + n + '×' + n + ' 区块 · 校验 ' + sum.toString(16));
        t0 = performance.now(); loadStatus('原生 ↔ JS 逐字节一致性验证…', 0.1); await new Promise(r => setTimeout(r, 10));
        const probes = [[0, 0], [n - 1, 0], [0, n - 1], [n - 1, n - 1], [n >> 1, n >> 1], [(n >> 1) - 3, (n >> 1) + 2], [n >> 2, (3 * n) >> 2]]; let bad = 0;
        for (const [i, j] of probes) {
          const g = MKGEN.genChunk(seed, MK.bake.cx0 + i, MK.bake.cz0 + j, flags.decor !== false), o = (i * n + j) * 16384;
          for (let k = 0; k < 16384; k++) if (g.blocks[k] !== blocks[o + k]) { bad++; break; }
        }
        if (bad) throw new Error(bad + '/' + probes.length + ' 个抽样区块与 JS 不一致');
        mk('JS', '一致性验证: ' + (flags.decor ? 'C 地形 + Rust 装饰' : 'C 地形') + ' ≡ JS 孪生生成器', performance.now() - t0, true, probes.length + ' 个抽样区块逐字节相同');
        bake = {cx0: MK.bake.cx0, cz0: MK.bake.cz0, n, blocks, biomes, decor: flags.decor !== false};
      } catch (e) { bake = null; mk('JS', '烘焙区域', performance.now() - t0, false, '已丢弃, 改用 JS 流式生成: ' + e.message); }
    }
    if (!bake) mk('JS', '无限世界 (gen.js 孪生生成器)', 0, true, '全部区块由 Web Worker 即时生成');
    G.meta.stages = (G.meta.stages || []).concat(stages.splice(0));
    World.UNLIM = !(MK && MK.flags && MK.flags.v11 === false);
    if (World.UNLIM) { t0 = performance.now(); const st = World.selfTest(); if (!st.ok) { World.UNLIM = false; console.warn('[v11] height audit failed -> v10 ceiling', st.err); } mk('JS', '无限高度自检 (扩展 / 收缩 / 存档 / 光照 ↔ 64 层孪生窗口)', performance.now() - t0, st.ok, st.ok ? st.note : '已回退到 v10 高度上限: ' + st.err); }
    loadStatus('创建世界窗口 (' + CC + '×' + CC + ' 区块, 浮动原点)…', 0.14); await new Promise(r => setTimeout(r, 20));
    const world = new World(CC, NY); G.world = world;
    world.onBreakNatural = (x, y, z, id) => { for (const [i, n] of dropsOf(id, 0, Math.random)) G.dropItem(x + 0.5, y + 0.5, z + 0.5, i, n); };
    loadStatus('创建 WebGL 渲染器…', 0.18);
    const r = new Renderer($('gl'), world); G.renderer = r;
    G.stream = new Streamer(world, seed, bake);
    world.onShift = (dx, dz, dcx, dcz) => { r.onShift(dcx, dcz); G.onShift(dx, dz); };
    G.applySettings();
    const sg = findGlobalSpawn(seed); t0 = performance.now();
    await G.loadAround(sg[0], sg[1], 5);
    G.meta.stages.push({lang: 'JS', name: '首批区块: 流式生成 + 光照 + 网格化 (AO)', ms: Math.round(performance.now() - t0), ok: true, note: world.ccx * 0 + r.loaded() + ' 区块 · ' + G.stream.stats.mode});
    G.player = new Player(world);
    const lx = sg[0] - world.ox, lz = sg[1] - world.oz;
    let sp = world.findSpawn(lx, lz); if (!sp) { const h = world.hmap[lx * world.nz + lz]; sp = [lx + 0.5, Math.min(h, NY - 3), lz + 0.5]; }
    G.spawn = sp; G.player.teleport(sp); G.player.spawn = [sp[0] + world.ox, sp[1], sp[2] + world.oz];
    loadStatus('完成!', 1); await new Promise(r => setTimeout(r, 150));
    $('loading').style.display = 'none'; G.booted = true; initInput(); requestAnimationFrame(loop); try { Net.start(); } catch (e) { console.warn('net', e); } MENU.title();
  } catch (e) {
    console.error(e); $('lt').innerHTML = '<span style="color:#ff6b6b">启动失败: ' + (e && e.message || e) + '<br>请确认浏览器支持 WebGL。</span>';
  }
}
/* re-centre the window on a global block position and stream the surroundings in */
G.loadAround = async (gx, gz, radius) => {
  const w = G.world, r = G.renderer, s = G.stream; G.loading = true;
  w.reset(Math.floor(gx / 16) - (CC >> 1), Math.floor(gz / 16) - (CC >> 1)); r.reset(); s.reset(); s.R = radius;
  const lx = gx - w.ox, lz = gz - w.oz, total = Math.max(1, Math.round(Math.PI * radius * radius)); let t0 = performance.now();
  $('loading').style.display = 'flex';
  for (;;) {
    const left = s.update(lx, lz, 14), back = r.processDirty(24, lx, lz);
    loadStatus('流式生成世界区块 (' + s.stats.mode + ')…', 0.2 + 0.75 * Math.min(1, 1 - left / total));
    if (left === 0 && back === 0 && !s.pending.size) break;
    await new Promise(res => setTimeout(res, 4));
    if (performance.now() - t0 > 60000) break;
  }
  s.R = Math.min(13, G.settings.rd + 2); G.loading = false; $('loading').style.display = 'none';
};
G.onShift = (dx, dz) => {
  const p = G.player; if (p) { p.x -= dx; p.z -= dz; }
  for (const arr of [G.mobs, G.drops, G.tnts, G.parts]) for (const e of arr) { e.x -= dx; e.z -= dz; }
  if (G.spawn) { G.spawn[0] -= dx; G.spawn[2] -= dz; }
  G.mine = null; G.target = null; G.crackKey = null;
};

/* ---------------- starting / saving ---------------- */
G.hasSave = () => { try { return !!localStorage.getItem(G.saveKey()); } catch (e) { return false; } };
G.startGame = async (mode, load) => {
  audioInit(); const p = G.player; let data = null;
  if (load) { try { data = JSON.parse(localStorage.getItem(G.saveKey())); } catch (e) { data = null; } }
  G.inv = new Inventory(); G.mobs = []; G.drops = []; G.tnts = []; G.parts = [];
  let awaited = false;
  if (data && data.v === 2) { MENU.hide(); await G.applySave(data); awaited = true; }
  else {
    p.creative = mode === 'creative'; p.flying = false; G.dayTime = 1500;
    if (p.creative) [B.STONE, B.COBBLE, B.PLANKS, B.GLASS, B.TORCH, B.TNT, B.DIRT, B.SAND].forEach(id => G.inv.add(id, 64));
    G.spawnInitialMobs();
    HUD.toast(p.creative ? '创造模式：双击空格飞行 · E 打开全部物品' : '生存模式：对准树木按住左键砍树 → 按 E 合成木板、工作台和工具', 6000);
  }
  G.playing = true; G.paused = false; MENU.hide(); HUD.refreshHotbar(); G.applySettings(); if (!awaited) G.requestLock(); else HUD.toast('存档已载入 · 点击画面锁定鼠标', 3500); $('hud').style.display = 'block'; G.saveT = 0; try { Net.reapply(); } catch (e) {}
};
G.save = (toast) => {
  if (!G.playing) return; const p = G.player, w = G.world;
  const data = {v: 2, seed: G.meta.seed, creative: p.creative, dayTime: G.dayTime, inv: G.inv.toJSON(), sel: G.inv.sel, edits: w.serializeEdits(),
    player: {x: p.x + w.ox, y: p.y, z: p.z + w.oz, yaw: p.yaw, pitch: p.pitch, health: p.health, food: p.food, sat: p.sat, spawn: p.spawn, flying: p.flying},
    furnaces: w.serializeFurnaces()};
  G.lastSave = data;
  try { localStorage.setItem(G.saveKey(), JSON.stringify(data)); if (toast) HUD.toast('已保存到浏览器存储 (' + w.editN + ' 处方块修改)'); }
  catch (e) { if (toast) HUD.toast('浏览器存储不可用，请用“导出存档文件”'); }
};
G.applySave = async (d) => {
  const w = G.world, p = G.player; w.editsG.clear(); w.editN = 0; w.farFurn.clear(); w.applyEdits(d.edits || []);
  for (const f of d.furnaces || []) w.stashFurnace(f[0], f[1], f[2], {slots: f[3], burn: f[4], burnMax: f[5], cook: f[6]});
  await G.loadAround(d.player.x, d.player.z, 5);
  p.creative = !!d.creative; Object.assign(p, {x: d.player.x - w.ox, y: d.player.y, z: d.player.z - w.oz, yaw: d.player.yaw, pitch: d.player.pitch, health: d.player.health, food: d.player.food, sat: d.player.sat, spawn: d.player.spawn, flying: d.player.flying}); p.dead = false;
  p.vx = p.vy = p.vz = 0; G.spawn = [p.x, p.y, p.z];
  G.inv.load(d.inv); G.inv.sel = d.sel || 0; G.dayTime = d.dayTime || 1500;
};
G.exportSave = () => { G.save(false); const blob = new Blob([JSON.stringify(G.lastSave)], {type: 'application/json'}), a = document.createElement('a'); a.href = URL.createObjectURL(blob); a.download = 'minekaggle-save.json'; a.click(); };
G.importSave = (file) => { if (!file) return; const rd = new FileReader(); rd.onload = () => { try { const d = JSON.parse(rd.result); localStorage.setItem(G.saveKey(), JSON.stringify(d)); } catch (e) { HUD.toast('存档文件无效'); return; } location.reload(); }; rd.readAsText(file); };
G.spawnInitialMobs = () => { const p = G.player; let n = 0; for (let i = 0; i < 80 && n < 9; i++) { const a = Math.random() * 6.28, d = 10 + Math.random() * 40, x = Math.floor(p.x + Math.cos(a) * d), z = Math.floor(p.z + Math.sin(a) * d); if (G.trySpawnAt(x, z, 'pig')) n++; } };
G.pause = () => { if (!G.playing || G.paused || G.player.dead) return; G.paused = true; G.save(false); MENU.pause(); };
G.resume = () => { G.paused = false; MENU.hide(); G.requestLock(); };
G.requestLock = () => { if (G.noLock) return; try { const p = $('gl').requestPointerLock(); if (p && p.catch) p.catch(() => { G.noLock = true; }); } catch (e) { G.noLock = true; } };
G.onDeath = (why) => {
  const p = G.player; if (!G.settings.keepInv) { G.inv.slots.forEach(s => { if (s) G.dropItem(p.x, p.y + 0.5, p.z, s.id, s.n, s.d); }); G.inv.slots.fill(null); }
  if (G.screenOpen) SCR.close(); document.exitPointerLock && document.exitPointerLock(); MENU.death(why); HUD.refreshHotbar();
};
G.respawn = async () => { const p = G.player, w = G.world; p.dead = false; p.health = 20; p.food = 20; p.sat = 5; p.air = 15; p.fall = 0; p.invuln = 2; MENU.hide(); G.mobs = G.mobs.filter(m => !m.d.hostile);
  const lx = p.spawn[0] - w.ox, lz = p.spawn[2] - w.oz;
  if (!w.isReady(Math.floor(lx), Math.floor(lz)) || Math.abs((Math.floor(lx) >> 4) - (CC >> 1)) > 3 || Math.abs((Math.floor(lz) >> 4) - (CC >> 1)) > 3) { G.drops = []; G.tnts = []; G.parts = []; G.mobs = []; await G.loadAround(p.spawn[0], p.spawn[2], 5); p.teleport([p.spawn[0] - w.ox, p.spawn[1] + 1, p.spawn[2] - w.oz]); } else p.teleport([lx, p.spawn[1], lz]);
  G.requestLock(); };

/* ---------------- interaction ---------------- */
function rayAABB(o, d, min, max) { let t0 = 0, t1 = 1e9; for (let i = 0; i < 3; i++) { if (Math.abs(d[i]) < 1e-9) { if (o[i] < min[i] || o[i] > max[i]) return -1; } else { let a = (min[i] - o[i]) / d[i], b = (max[i] - o[i]) / d[i]; if (a > b) { const t = a; a = b; b = t; } t0 = Math.max(t0, a); t1 = Math.min(t1, b); if (t0 > t1) return -1; } } return t0; }
function lookDir(p) { return [-Math.sin(p.yaw) * Math.cos(p.pitch), Math.sin(p.pitch), -Math.cos(p.yaw) * Math.cos(p.pitch)]; }
function updateTarget() {
  const p = G.player, w = G.world, e = [p.x, p.eye(), p.z], d = lookDir(p), reach = p.creative ? 6 : 4.8;
  let hit = w.raycast(e[0], e[1], e[2], d[0], d[1], d[2], reach), ent = null, best = hit ? hit.t : reach;
  for (const m of G.mobs) { if (m.dead) continue; const t = rayAABB(e, d, [m.x - m.hw, m.y, m.z - m.hw], [m.x + m.hw, m.y + m.h, m.z + m.hw]); if (t >= 0 && t < best && t < 3.6) { best = t; ent = m; } }
  G.target = hit; G.targetEnt = ent; if (ent) G.target = null;
  const tip = $('tip'); tip.textContent = ent ? `${ent.d.name}  ${Math.ceil(ent.hp)}/${ent.d.hp}` : (G.target ? BL[G.target.id].name : '');
}
function attack(m) {
  const p = G.player, held = G.inv.held(), ti = toolInfo(held);
  let dmg = ti ? (ti.type === 'sword' ? SWORD_DMG[ti.tier] : ti.type === 'axe' ? 3 + TIER_LVL[ti.tier] * 0.5 : 2 + TIER_LVL[ti.tier] * 0.3) : 1;
  if (!p.onGround && p.vy < -1 && !p.flying) dmg *= 1.5;
  m.hurt(dmg, [p.x, p.y, p.z], 6 + (p.sprint ? 3 : 0)); HUD.swing(); p.exhaust(0.1);
  if (ti && !p.creative && G.inv.damageTool(1)) { HUD.toast('工具损坏了！'); G.sfx('break'); } HUD.refreshHotbar();
}
G.breakBlock = (x, y, z) => {
  const w = G.world, id = w.get(x, y, z), p = G.player, held = G.inv.held(), b = BL[id]; if (!b) return;
  if (id === B.FURNACE || id === B.FURNACE_ON) { const k = w.idx(x, y, z), f = w.furnaces.get(k); if (f) { f.slots.forEach(s => { if (s) G.dropItem(x + 0.5, y + 0.5, z + 0.5, s.id, s.n, s.d); }); w.furnaces.delete(k); } }
  const col = tileAvgColor(b.t[2]); for (let i = 0; i < 10; i++) G.particle(x + Math.random(), y + Math.random(), z + Math.random(), col, 0.6);
  G.sfx('dig_' + b.snd, 0.5);
  if (!p.creative) for (const [i, n] of dropsOf(id, held, Math.random)) G.dropItem(x + 0.5, y + 0.4, z + 0.5, i, n);
  w.set(x, y, z, 0);
  if (!p.creative) { p.exhaust(0.025); if (b.hd > 0 && (toolInfo(held) || held === I.SHEARS) && G.inv.damageTool(1)) { HUD.toast('工具损坏了！'); G.sfx('break'); } HUD.refreshHotbar(); }
};
function playerOverlaps(x, y, z, hh) { const p = G.player; return p.x + p.hw > x && p.x - p.hw < x + 1 && p.y + p.h > y && p.y < y + (hh || 1) && p.z + p.hw > z && p.z - p.hw < z + 1; }
function tryPlace() {
  const t = G.target, w = G.world, p = G.player, held = G.inv.held(); if (!t || !held || held >= 256) return false;
  let x = t.x + t.nx, y = t.y + t.ny, z = t.z + t.nz; if (REPL[t.id] && !isLiquid(t.id) || (REPL[t.id] && p.creative)) { x = t.x; y = t.y; z = t.z; }
  if (!w.canBuild(x, y, z) || !REPL[w.get(x, y, z)]) return false;      /* v11: canBuild grows the window above the old ceiling */
  if (!isLiquid(held) && SOLID[held] && playerOverlaps(x, y, z, HH[held])) return false;
  let meta = 0;
  if (held === B.TORCH) {
    const nxn = x - t.x, nyn = y - t.y, nzn = z - t.z; if (x === t.x && y === t.y && z === t.z) { if (!w.solid(x, y - 1, z)) return false; }
    else if (t.ny > 0) { if (!w.solid(x, y - 1, z)) return false; } else if (t.ny < 0) return false;
    else meta = t.nx > 0 ? 1 : t.nx < 0 ? 2 : t.nz > 0 ? 3 : 4;
    if (meta && !w.solid(x + [0, -1, 1, 0, 0][meta], y, z + [0, 0, 0, -1, 1][meta])) return false;
  } else if (held === B.FLOWER_R || held === B.FLOWER_Y) { const b = w.get(x, y - 1, z); if (b !== B.GRASS && b !== B.DIRT) return false; }
  else if (held === B.DEADBUSH) { const b = w.get(x, y - 1, z); if (b !== B.SAND && b !== B.DIRT && b !== B.SANDSTONE) return false; }
  else if (held === B.CACTUS) { const b = w.get(x, y - 1, z); if ((b !== B.SAND && b !== B.CACTUS) || w.solid(x + 1, y, z) || w.solid(x - 1, y, z) || w.solid(x, y, z + 1) || w.solid(x, y, z - 1)) return false; }
  else if (held === B.FURNACE || held === B.CRAFTING) { const dx = p.x - (x + 0.5), dz = p.z - (z + 0.5); meta = Math.abs(dx) > Math.abs(dz) ? (dx > 0 ? 2 : 3) : (dz > 0 ? 0 : 1); }
  w.set(x, y, z, held, meta); G.sfx('place', 0.5); HUD.swing();
  if (!p.creative) { G.inv.useSelected(1); HUD.refreshHotbar(); }
  return true;
}
function useItemOrPlace() {
  const p = G.player, w = G.world, t = G.target, held = G.inv.held();
  if (t && !p.sneak) {
    if (t.id === B.CRAFTING) { SCR.open('craft'); return; }
    if (t.id === B.FURNACE || t.id === B.FURNACE_ON) { SCR.open('furnace', getFurnace(t.x, t.y, t.z)); return; }
    if (t.id === B.BED) { const night = G.dayF < 0.35; p.spawn = [t.x + 0.5 + w.ox, t.y + 0.6, t.z + 0.5 + w.oz]; if (night) { G.dayTime = 0; HUD.toast('你睡了一觉，天亮了。重生点已设置。'); G.sfx('levelup'); } else HUD.toast('重生点已设置 (只能在夜晚入睡)'); return; }
    if (t.id === B.TNT && held === I.FLINT_STEEL) { w.set(t.x, t.y, t.z, 0); G.tnts.push(new PrimedTNT(t.x + 0.5, t.y, t.z + 0.5, 1.5)); G.sfx('fuse', 0.6); HUD.swing(); if (!p.creative && G.inv.damageTool(1)) { HUD.toast('打火石损坏了！'); G.sfx('break'); } HUD.refreshHotbar(); return; }
    if (t.id === B.TNT) { w.set(t.x, t.y, t.z, 0); G.tnts.push(new PrimedTNT(t.x + 0.5, t.y, t.z + 0.5, 3)); G.sfx('fuse', 0.6); return; }
  }
  const it = ITEMS[held];
  if (it && it.food && (p.food < 20 || (it.heal && p.health < 20))) { p.eat(it.food); if (it.heal) p.health = Math.min(20, p.health + it.heal); G.inv.useSelected(1); G.sfx('eat', 0.6); HUD.refreshHotbar(); HUD.swing(); return; }
  tryPlace();
}
G.explode = (cx, cy, cz, r, cre) => {
  const w = G.world, p = G.player, list = [], R = Math.ceil(r), fx = Math.floor(cx), fy = Math.floor(cy), fz = Math.floor(cz);
  G.sfx('explode', 1);
  for (let i = 0; i < 40; i++) { const c = Math.random() < 0.5 ? [0.25, 0.25, 0.25] : [1, 0.55, 0.1]; G.particle(cx + (Math.random() - 0.5) * r, cy + (Math.random() - 0.5) * r, cz + (Math.random() - 0.5) * r, c, 0.9); }
  for (let dx = -R; dx <= R; dx++) for (let dy = -R; dy <= R; dy++) for (let dz = -R; dz <= R; dz++) {
    const d2 = dx * dx + dy * dy + dz * dz; if (d2 > r * r) continue;
    const x = fx + dx, y = fy + dy, z = fz + dz, id = w.get(x, y, z); if (!id || isLiquid(id) || id === B.BEDROCK || id === B.OBSIDIAN || !w.inb(x, y, z)) continue;
    const resist = Math.min(1, BL[id].hd / 12);
    if (Math.random() < 1.2 - Math.sqrt(d2) / (r + 0.6) - resist * 0.5) {
      list.push([x, y, z, 0, 0]);
      if (id === B.TNT) G.tnts.push(new PrimedTNT(x + 0.5, y, z + 0.5, 0.3 + Math.random() * 0.8));
      else if (Math.random() < 0.3) for (const [i, n] of dropsOf(id, 1000, Math.random)) G.dropItem(x + 0.5, y + 0.5, z + 0.5, i, n);
    }
  }
  w.batch(list);
  for (const m of G.mobs) { const d = Math.hypot(m.x - cx, m.y + 0.8 - cy, m.z - cz); if (d < r * 2 && !m.dead) m.hurt((1 - d / (r * 2)) * r * 5, [cx, cy, cz], 10); }
  const d = Math.hypot(p.x - cx, p.y + 0.9 - cy, p.z - cz);
  if (d < r * 2) { const k = (1 - d / (r * 2)); p.hurt(Math.round(k * r * 5), [cx, cy, cz], 'boom'); const l = d || 1; p.vx += (p.x - cx) / l * k * 14; p.vz += (p.z - cz) / l * k * 14; p.vy += k * 9; }
};

/* ---------------- mob spawning ---------------- */
G.trySpawnAt = (x, z, type, anyY) => {
  const w = G.world; if (x < 4 || z < 4 || x >= w.nx - 4 || z >= w.nz - 4 || !w.isReady(x, z)) return false;
  let y = w.hmap[x * w.nz + z]; if (y <= 22) return false;
  const g = w.get(x, y - 1, z); if (type === 'pig' && g !== B.GRASS) return false; if (!SOLID[g]) return false;
  if (w.get(x, y, z) !== 0 || w.get(x, y + 1, z) !== 0) return false;
  G.mobs.push(new Mob(type, x + 0.5, y, z + 0.5)); return true;
};
function spawnTick() {
  const p = G.player, w = G.world, hostile = G.mobs.filter(m => m.d.hostile).length, passive = G.mobs.length - hostile;
  if (hostile < 12 && !G.settings.peaceful && !p.creative) {
    for (let k = 0; k < 10; k++) {
      const a = Math.random() * 6.28, d = 16 + Math.random() * 18, x = Math.floor(p.x + Math.cos(a) * d), z = Math.floor(p.z + Math.sin(a) * d); if (x < 3 || z < 3 || x >= w.nx - 3 || z >= w.nz - 3 || !w.isReady(x, z)) continue;
      let y = Math.floor(p.y + (Math.random() * 16 - 8)); y = Math.max(3, Math.min(w.ny - 3, y)); while (y > 2 && !w.solid(x, y - 1, z)) y--;
      if (w.get(x, y, z) !== 0 || w.get(x, y + 1, z) !== 0 || !SOLID[w.get(x, y - 1, z)] || isLiquid(w.get(x, y - 1, z))) continue;
      const light = Math.max(w.blkAt(x, y, z), Math.floor(w.skyAt(x, y, z) * G.dayF)); if (light > 7) continue;
      G.mobs.push(new Mob(Math.random() < 0.62 ? 'zombie' : 'creeper', x + 0.5, y, z + 0.5)); break;
    }
  }
  if (passive < 9 && G.dayF > 0.5) { const a = Math.random() * 6.28, d = 20 + Math.random() * 25; G.trySpawnAt(Math.floor(p.x + Math.cos(a) * d), Math.floor(p.z + Math.sin(a) * d), 'pig'); }
}

/* ---------------- input ---------------- */
function initInput() {
  const cv = $('gl'), k = G.keys;
  const down = e => {
    if (!G.playing) return; if (e.target && /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName || '')) return; if (e.repeat && e.code !== 'Space') { e.preventDefault(); return; }
    const c = e.code; if (['Space', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Tab'].includes(c)) e.preventDefault();
    if (c === 'Escape') { if (G.screenOpen) SCR.close(); else if (G.paused) G.resume(); else if (G.noLock || !document.pointerLockElement) G.pause(); return; }
    if (G.paused || G.player.dead) return;
    if (c === 'KeyE') { if (G.screenOpen) SCR.close(); else SCR.open('inv'); return; }
    if (G.screenOpen) return;
    k[c] = true;
    if (c === 'KeyW') { const now = performance.now(); if (now - (G.lastW || 0) < 280) G.dblW = true; G.lastW = now; }
    if (c === 'Space') { const now = performance.now(); if (G.player.creative && now - (G.lastSpace || 0) < 300) { G.player.flying = !G.player.flying; G.player.vy = 0; HUD.toast(G.player.flying ? '飞行：开' : '飞行：关', 900); } G.lastSpace = now; }
    if (c === 'KeyF' && G.player.creative) { G.player.flying = !G.player.flying; }
    if (c === 'F3') { e.preventDefault(); G.debug = !G.debug; $('dbg').style.display = G.debug ? 'block' : 'none'; }
    if (c === 'F9') { e.preventDefault(); G.photo(); }
    if (c === 'KeyM') HUD.mapMode = (HUD.mapMode + 1) % 3;
    if (c === 'KeyT' && G.player.creative) { G.dayTime = (G.dayTime + 3000) % 24000; HUD.toast('时间已快进', 800); }
    if (c === 'KeyQ') { const s = G.inv.heldStack(); if (s) { const p = G.player, d = lookDir(p); G.dropItem(p.x + d[0] * 0.6, p.eye() - 0.3, p.z + d[2] * 0.6, s.id, 1, s.d); const dr = G.drops[G.drops.length - 1]; dr.vx = d[0] * 5; dr.vz = d[2] * 5; dr.vy = 2; dr.delay = 1.2; G.inv.useSelected(1); HUD.refreshHotbar(); } }
    if (c.startsWith('Digit')) { const n = parseInt(c.slice(5)) - 1; if (n >= 0 && n < 9) { G.inv.sel = n; HUD.refreshHotbar(); } }
  };
  const up = e => { k[e.code] = false; if (e.code === 'KeyW') G.dblW = false; };
  document.addEventListener('keydown', down); document.addEventListener('keyup', up);
  window.addEventListener('blur', () => { for (const c in k) k[c] = false; G.mouseDown = [false, false, false]; });
  document.addEventListener('pointerlockchange', () => { if (G.expectUnlock) { G.expectUnlock = false; return; } if (!document.pointerLockElement && G.playing && !G.screenOpen && !G.paused && !G.player.dead) G.pause(); });
  document.addEventListener('pointerlockerror', () => { G.noLock = true; HUD.toast('此环境禁用了鼠标锁定：移动鼠标到屏幕边缘转头，或用方向键', 4500); });
  cv.addEventListener('mousedown', e => {
    audioInit(); if (!G.playing || G.paused || G.screenOpen || G.player.dead) return;
    if (!document.pointerLockElement && !G.noLock) { G.requestLock(); }
    G.mouseDown[e.button] = true;
    if (e.button === 0) { G.leftPress = true; } if (e.button === 2) { G.rightPress = true; G.placeCd = 0; }
    e.preventDefault();
  });
  window.addEventListener('mouseup', e => { G.mouseDown[e.button] = false; if (e.button === 0) G.mine = null; });
  cv.addEventListener('contextmenu', e => e.preventDefault());
  document.addEventListener('mousemove', e => {
    G.mouseX = e.clientX / window.innerWidth; G.mouseY = e.clientY / window.innerHeight;
    if (!G.playing || G.paused || G.screenOpen || G.player.dead) return;
    if (document.pointerLockElement) { const s = 0.0022 * G.settings.sens, p = G.player; p.yaw -= e.movementX * s; p.pitch -= e.movementY * s; p.pitch = Math.max(-1.55, Math.min(1.55, p.pitch)); }
  });
  cv.addEventListener('wheel', e => { if (!G.playing || G.screenOpen || G.paused) return; G.inv.sel = (G.inv.sel + (e.deltaY > 0 ? 1 : 8)) % 9; HUD.refreshHotbar(); e.preventDefault(); }, {passive: false});
  $('hotbar').addEventListener('mousedown', e => { const s = e.target.closest('.hslot'); if (s && !G.screenOpen) { G.inv.sel = +s.dataset.i; HUD.refreshHotbar(); e.stopPropagation(); } });
  window.addEventListener('resize', () => G.renderer.resize());
  document.addEventListener('contextmenu', e => e.preventDefault());
}

/* ---------------- main loop ---------------- */
let lastT = performance.now(), fpsAcc = 0, fpsN = 0;
function loop(now) {
  requestAnimationFrame(loop);
  const raw = Math.min(0.1, (now - lastT) / 1000); lastT = now; G.dtS = G.dtS ? (Math.abs(raw - G.dtS) > G.dtS * 0.5 ? (raw > G.dtS ? G.dtS * 1.35 : G.dtS * 0.8) : G.dtS + (raw - G.dtS) * 0.35) : raw;   /* v5: a single hitch can no longer teleport the player / jerk the water clock */ let dt = Math.min(0.05, G.dtS); G.time += dt;   /* v3: de-jittered frame time */
  fpsAcc += raw; fpsN++; if (fpsAcc > 0.5) { G.fps = fpsN / fpsAcc; fpsAcc = 0; fpsN = 0; }
  const w = G.world, p = G.player, r = G.renderer, k = G.keys;
  if (G.loading || G.capturing) return;
  const active = G.playing && !G.paused && !p.dead;
  if (active && !G.screenOpen) {
    if (G.noLock) { const sx = 2.2 * G.settings.sens * dt, ex = G.mouseX < 0.1 ? 1 : G.mouseX > 0.9 ? -1 : 0, ey = G.mouseY < 0.08 ? 1 : G.mouseY > 0.92 ? -1 : 0; p.yaw += ex * sx; p.pitch = Math.max(-1.55, Math.min(1.55, p.pitch + ey * sx * 0.6)); }
    const lk = 1.8 * dt * G.settings.sens; if (k.ArrowLeft) p.yaw += lk; if (k.ArrowRight) p.yaw -= lk; if (k.ArrowUp) p.pitch = Math.min(1.55, p.pitch + lk); if (k.ArrowDown) p.pitch = Math.max(-1.55, p.pitch - lk);
  }
  if (active) {
    const input = G.screenOpen ? {} : {f: k.KeyW, b: k.KeyS, l: k.KeyA, r: k.KeyD, jump: k.Space, sneak: k.ShiftLeft || k.ShiftRight, sprint: k.ControlLeft || k.ControlRight || G.dblW};
    p.update(dt, input);
    p.headIn = w.get(Math.floor(p.x), Math.floor(p.eye()), Math.floor(p.z)); p.headIn = isWater(p.headIn) ? 'water' : p.headIn === B.LAVA ? 'lava' : null;
    if (p.inWater !== G.wasWater) { if (p.inWater && p.vy < -1) G.sfx('splash', 0.5); G.wasWater = p.inWater; }
    G.dayTime = (G.dayTime + dt * 20) % 24000; Net.tick(dt);
    if (!G.screenOpen) interact(dt);
    w.update(dt); updateFurnaces(dt);
    G.spawnT += dt; if (G.spawnT > 1.6) { G.spawnT = 0; spawnTick(); }
    for (const m of G.mobs) m.update(dt);
    G.mobs = G.mobs.filter(m => !(m.dead && m.deadT <= 0) && Math.hypot(m.x - p.x, m.z - p.z) < 90);
    for (const d of G.drops) d.update(dt); G.drops = G.drops.filter(d => !d.dead);
    for (const t of G.tnts) t.update(dt); G.tnts = G.tnts.filter(t => !t.dead);
    for (const q of G.parts) q.update(dt); G.parts = G.parts.filter(q => !q.dead);
    SCR.tick(dt);
    G.saveT += dt; if (G.saveT > 60) { G.saveT = 0; G.save(false); }
    HUD.mapAcc += dt; if (HUD.mapAcc > 0.35) { HUD.mapAcc = 0; HUD.drawMinimap(p, w); }
    if (G.debug) $('dbg').textContent = HUD.debug(G);
    G.targetEnt && 0;
  }
  // camera
  let cam;
  if (G.playing) {
    const baseFov = G.settings.fov * Math.PI / 180; G.fovCur = (G.fovCur || baseFov) + ((baseFov * (p.sprint ? 1.1 : 1) * (p.flying && p.sprint ? 1.15 : 1)) - (G.fovCur || baseFov)) * (1 - Math.exp(-9 * dt));
    const bobY = Math.abs(Math.sin(p.walkT)) * 0.045 * p.bob;
    const ey = p.eye(); G.stepOff = G.stepOff || 0;                       /* v6: stair-step / sneak / landing smoothing */
    if (G.eyeLast !== undefined) { const dy = ey - G.eyeLast; if (p.onGround && G.wasGnd && Math.abs(dy) > 0.1 && Math.abs(dy) < 1.2) G.stepOff = Math.max(-1.2, Math.min(1.2, G.stepOff - dy)); else if (Math.abs(dy) >= 1.5) G.stepOff = 0; }
    G.eyeLast = ey; G.wasGnd = p.onGround; G.stepOff *= Math.exp(-12 * dt); if (Math.abs(G.stepOff) < 0.0004) G.stepOff = 0;
    cam = {x: p.x, y: ey + bobY + G.stepOff, z: p.z, yaw: p.yaw, pitch: p.pitch, fov: G.fovCur};
  } else { const a = G.time * 0.05, c = G.spawn || [w.nx / 2, 30, w.nz / 2]; cam = {x: c[0] + Math.cos(a) * 46, y: 52, z: c[2] + Math.sin(a) * 46, yaw: -a - Math.PI / 2 + 0.0, pitch: -0.42, fov: 1.1}; cam.yaw = Math.atan2(-(c[0] - cam.x), -(c[2] - cam.z)); }
  const ref = G.playing ? p : {x: G.spawn[0], z: G.spawn[2]};
  if (!G.loading) { if (G.playing && !p.dead) G.stream.maybeShift(p); G.stream.update(ref.x, ref.z, G.playing ? 3.2 : 8); r.processDirty(G.playing ? Math.max(1.4, Math.min(7, 7 - (r.ema * 1000 - 8) * 0.55)) : 8, ref.x, ref.z); }
  const fr = {cam, dt, dayTime: G.dayTime, time: G.time, under: G.playing ? p.headIn : null, sel: null, crack: null};
  if (G.playing && G.target && !G.screenOpen && !p.dead) { const t = G.target; fr.sel = {x: t.x, y: t.y, z: t.z, h: SHAPE[t.id] === SH.SLAB ? HH[t.id] : 1}; }
  if (G.mine && G.mine.progress > 0.02) fr.crack = {x: G.mine.x, y: G.mine.y, z: G.mine.z, stage: Math.min(9, Math.floor(G.mine.progress * 10))};
  fr.hand = V10.handFrame(dt, p);
  r.render(fr, rr => { Net.draw(rr); for (const m of G.mobs) m.draw(rr); for (const d of G.drops) d.draw(rr); for (const t of G.tnts) t.draw(rr); for (const q of G.parts) q.draw(rr); });
  G.dayF = r.sp ? r.sp.dayF : 1;
  if (G.playing && !p.dead) HUD.update(dt, p, G.dayTime);
  if (G.playing && !p.dead) {                                         /* v6: inertial hand sway (look + walk + breathing) */
    const hd = G.handEl || (G.handEl = document.getElementById('hand'));
    if (hd) {
      let dyw = p.yaw - (G.hYaw === undefined ? p.yaw : G.hYaw); dyw = Math.atan2(Math.sin(dyw), Math.cos(dyw)); const dpt = p.pitch - (G.hPit === undefined ? p.pitch : G.hPit); G.hYaw = p.yaw; G.hPit = p.pitch;
      const id = Math.max(dt, 0.004), tx = Math.max(-34, Math.min(34, -dyw / id * 9)), ty = Math.max(-26, Math.min(26, dpt / id * 9)), k = 1 - Math.exp(-11 * dt);
      G.hsx = (G.hsx || 0) + (tx - (G.hsx || 0)) * k; G.hsy = (G.hsy || 0) + (ty - (G.hsy || 0)) * k;
      const wx = Math.sin(p.walkT) * 7 * p.bob, wy = Math.abs(Math.cos(p.walkT)) * 9 * p.bob + Math.sin(G.time * 1.6) * 2.2;
      hd.style.transform = 'translate3d(' + (G.hsx + wx).toFixed(2) + 'px,' + (G.hsy + wy).toFixed(2) + 'px,0)';
    }
  }
}
function interact(dt) {
  const p = G.player, w = G.world, md = G.mouseDown;
  updateTarget(); G.atkCd -= dt; G.placeCd -= dt;
  const t = G.target, ent = G.targetEnt;
  if (md[0] && !G.screenOpen) {
    if (ent) { if (G.atkCd <= 0) { attack(ent); G.atkCd = 0.45; } G.mine = null; }
    else if (t && TARGET[t.id]) {
      if (!G.mine || G.mine.x !== t.x || G.mine.y !== t.y || G.mine.z !== t.z) G.mine = {x: t.x, y: t.y, z: t.z, progress: 0, id: t.id, cd: 0};
      const mt = p.creative ? 0 : mineTime(t.id, G.inv.held());
      if (!isFinite(mt)) { G.mine.progress = 0; }
      else if (mt === 0) { if (G.leftPress || G.atkCd <= 0) { G.breakBlock(t.x, t.y, t.z); G.mine = null; G.atkCd = p.creative ? 0.2 : 0.12; HUD.swing(); } }
      else { G.mine.progress += dt / mt; G.mineSnd -= dt; if (G.mineSnd <= 0) { G.mineSnd = 0.24; G.sfx('dig_' + BL[t.id].snd, 0.3); HUD.swing(); const c = tileAvgColor(BL[t.id].t[2]); G.particle(t.x + 0.5 + t.nx * 0.5, t.y + 0.5 + t.ny * 0.5, t.z + 0.5 + t.nz * 0.5, c, 0.5); if (!p.creative) p.exhaust(0.005); }
        if (G.mine.progress >= 1) { G.breakBlock(t.x, t.y, t.z); G.mine = null; } }
    } else G.mine = null;
    if (G.leftPress && !ent && !t) HUD.swing();
  } else G.mine = null;
  G.leftPress = false;
  if (md[2] && !G.screenOpen) { if (G.rightPress || G.placeCd <= 0) { const wasPress = G.rightPress; useItemOrPlace(); G.placeCd = 0.22; if (wasPress && ent == null) {} } }
  G.rightPress = false;
}

/* ============================================================================
 *  v4 :: MKNet  -  serverless peer-to-peer multiplayer (WebRTC mesh)
 *
 *  "Copy the same Kaggle code" works because the world is a pure function of the seed:
 *    - every player runs the same notebook  ->  same seed  ->  same world, same room code;
 *    - only the DIFFERENCES travel over the network: player poses (20 Hz), block edits, chat, clock;
 *    - signalling (finding each other) uses free public MQTT-over-WebSocket brokers AND BroadcastChannel
 *      at the same time (all in the BROWSER, so the Kaggle kernel never needs inbound networking);
 *    - game traffic itself is a direct WebRTC DataChannel mesh (STUN, optional TURN);
 *    - last resort: manual copy/paste pairing (no broker needed at all).
 * ========================================================================== */
const Net = (() => {
  const cfg = Object.assign({enabled: true, room: '', name: '', brokers: [], ice: []}, (MK && MK.net) || {});
  const rnd = n => { let s = ''; while (s.length < n) s += Math.random().toString(36).slice(2); return s.slice(0, n); };
  const hash53 = str => { let h1 = 0xdeadbeef, h2 = 0x41c6ce57; for (let i = 0; i < str.length; i++) { const c = str.charCodeAt(i); h1 = Math.imul(h1 ^ c, 2654435761); h2 = Math.imul(h2 ^ c, 1597334677); }
    h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909); h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909); return (4294967296 * (2097151 & h2) + (h1 >>> 0)).toString(36); };
  const DEFAULT_ICE = [{urls: ['stun:stun.l.google.com:19302', 'stun:stun1.l.google.com:19302', 'stun:stun.cloudflare.com:3478']}];
  const DEFAULT_BROKERS = ['wss://broker.emqx.io:8084/mqtt', 'wss://broker.hivemq.com:8884/mqtt', 'wss://test.mosquitto.org:8081'];
  const N = {cfg, id: rnd(10), name: '', room: '', topic: '', seedKey: '', peers: new Map(), log: new Map(), out: [], buses: [], seen: new Set(), early: new Map(),
    on: false, acc: 0, flushT: 0, timeT: 0, manualP: null, started: false, tags: null};
  const colorOf = id => { const h = parseInt(hash53(id).slice(0, 4), 36) % 360; const f = (n, k = (n + h / 30) % 12) => 0.5 - 0.35 * Math.max(-1, Math.min(k - 3, 9 - k, 1)); return [f(0), f(8), f(4)]; };
  const esc = s => String(s).replace(/[&<>"']/g, c => ({'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'}[c]));

  /* ------------------------------------------------ minimal MQTT 3.1.1 client (QoS 0) over WebSocket */
  const enc = new TextEncoder(), dec = new TextDecoder();
  const mstr = s => { const b = enc.encode(s); const o = new Uint8Array(2 + b.length); o[0] = b.length >> 8; o[1] = b.length & 255; o.set(b, 2); return o; };
  const cat = (...a) => { let n = 0; for (const x of a) n += x.length; const o = new Uint8Array(n); let k = 0; for (const x of a) { o.set(x, k); k += x.length; } return o; };
  const mpkt = (hdr, body) => { const r = []; let n = body.length; do { let d = n % 128; n = Math.floor(n / 128); if (n > 0) d |= 128; r.push(d); } while (n > 0); return cat(new Uint8Array([hdr]), new Uint8Array(r), body); };
  class Mqtt {
    constructor(url, topic, onMsg) { this.url = url; this.topic = topic; this.onMsg = onMsg; this.ws = null; this.ok = false; this.buf = new Uint8Array(0); this.backoff = 1500; this.dead = false; this.label = url.replace(/^wss?:\/\//, '').split(/[\/:]/)[0]; this.connect(); }
    connect() {
      if (this.dead) return; let ws; try { ws = new WebSocket(this.url, 'mqtt'); } catch (e) { return this.retry(); }
      ws.binaryType = 'arraybuffer'; this.ws = ws; this.buf = new Uint8Array(0);
      ws.onopen = () => ws.send(mpkt(0x10, cat(mstr('MQTT'), new Uint8Array([4, 2, 0, 60]), mstr('mk4-' + rnd(12)))));
      ws.onmessage = e => this.data(new Uint8Array(e.data));
      ws.onclose = ws.onerror = () => { if (this.ws !== ws) return; this.ok = false; this.ws = null; this.retry(); };
      clearInterval(this.pi); this.pi = setInterval(() => { if (this.ok && this.ws && this.ws.readyState === 1) try { this.ws.send(new Uint8Array([0xC0, 0])); } catch (e) {} }, 25000);
    }
    retry() { if (this.dead) return; setTimeout(() => this.connect(), this.backoff); this.backoff = Math.min(30000, this.backoff * 1.7); }
    data(u) {
      this.buf = this.buf.length ? cat(this.buf, u) : u;
      for (;;) {
        const b = this.buf; if (b.length < 2) return; let i = 1, mul = 1, len = 0, d;
        do { if (i >= b.length) return; d = b[i++]; len += (d & 127) * mul; mul *= 128; } while (d & 128);
        if (b.length < i + len) return; const body = b.subarray(i, i + len), hdr = b[0]; this.buf = b.slice(i + len);
        const type = hdr >> 4;
        if (type === 2) { if (body[1] === 0) { this.ok = true; this.backoff = 1500; this.ws.send(mpkt(0x82, cat(new Uint8Array([0, 1]), mstr(this.topic), new Uint8Array([0])))); } else { try { this.ws.close(); } catch (e) {} } }
        else if (type === 3) { const tl = (body[0] << 8) | body[1], off = 2 + tl + (((hdr >> 1) & 3) ? 2 : 0); try { this.onMsg(dec.decode(body.subarray(off))); } catch (e) {} }
      }
    }
    send(str) { if (this.ok && this.ws && this.ws.readyState === 1) try { this.ws.send(mpkt(0x30, cat(mstr(this.topic), enc.encode(str)))); } catch (e) {} }
    get state() { return this.ok ? 'ok' : (this.ws ? 'connecting' : 'down'); }
  }

  /* ------------------------------------------------ signalling */
  function sig(msg) { msg.f = N.id; msg.m = rnd(8); N.seen.add(msg.m); const s = JSON.stringify(msg); for (const b of N.buses) b.send(s); }
  function onSig(raw) {
    let m; try { m = JSON.parse(raw); } catch (e) { return; }
    if (!m || m.f === N.id || N.seen.has(m.m) || (m.to && m.to !== N.id)) return;
    N.seen.add(m.m); if (N.seen.size > 600) N.seen = new Set([...N.seen].slice(-200));
    try {
      if (m.t === 'hi') { const P = N.peers.get(m.f); if (P && (P.open || performance.now() - P.born < 20000)) return; if (P) drop(P, null); if (!m.re) sig({t: 'hi', re: 1, to: m.f}); if (N.id > m.f) connectTo(m.f); }
      else if (m.t === 'o') handleOffer(m);
      else if (m.t === 'a') handleAnswer(m);
      else if (m.t === 'c') { const P = N.peers.get(m.f); if (P && P.rdesc) P.pc.addIceCandidate(m.c).catch(() => {}); else { const a = N.early.get(m.f) || []; a.push(m.c); N.early.set(m.f, a); } }
    } catch (e) { console.warn('signal', e); }
  }
  function flushCand(P) { P.rdesc = true; const a = N.early.get(P.id); if (a) { N.early.delete(P.id); for (const c of a) P.pc.addIceCandidate(c).catch(() => {}); } }

  /* ------------------------------------------------ peers */
  function mkPeer(rid, initiator) {
    const pc = new RTCPeerConnection({iceServers: cfg.ice.length ? cfg.ice : DEFAULT_ICE});
    const P = {id: rid, name: '玩家', pc, dc: null, open: false, hello: false, init: initiator, rdesc: false, born: performance.now(), seen: performance.now(), has: false, x: 0, y: 0, z: 0, yaw: 0, pitch: 0, tx: 0, ty: 0, tz: 0, ta: 0, tb: 0, walk: 0, spd: 0, held: 0, sneak: false, fly: false, color: colorOf(rid), tag: null, rtt: 0};
    pc.onicecandidate = e => { if (e.candidate && !P.manual) sig({t: 'c', to: P.id, c: e.candidate.toJSON()}); };
    pc.onconnectionstatechange = () => { const s = pc.connectionState; if (s === 'failed' || s === 'closed') drop(P, '连接中断'); else if (s === 'disconnected') setTimeout(() => { if (pc.connectionState === 'disconnected') drop(P, '连接丢失'); }, 7000); };
    pc.ondatachannel = e => bindDC(P, e.channel);
    if (initiator) bindDC(P, pc.createDataChannel('mk', {ordered: true}));
    N.peers.set(rid, P); return P;
  }
  function bindDC(P, dc) {
    P.dc = dc;
    dc.onopen = () => { P.open = true; P.seen = performance.now(); sendTo(P, {k: 'hello', id: N.id, n: N.name, sd: N.seedKey}); };
    dc.onclose = () => drop(P, '已离开'); dc.onmessage = e => onData(P, e.data);
  }
  async function connectTo(rid) {
    if (N.peers.has(rid)) return; const P = mkPeer(rid, true);
    const off = await P.pc.createOffer(); await P.pc.setLocalDescription(off); sig({t: 'o', to: rid, d: {type: off.type, sdp: off.sdp}});
  }
  async function handleOffer(m) {
    const old = N.peers.get(m.f); if (old) { if (old.open) return; drop(old, null); }
    const P = mkPeer(m.f, false); await P.pc.setRemoteDescription(m.d); flushCand(P);
    const ans = await P.pc.createAnswer(); await P.pc.setLocalDescription(ans); sig({t: 'a', to: m.f, d: {type: ans.type, sdp: ans.sdp}});
  }
  async function handleAnswer(m) { const P = N.peers.get(m.f); if (!P || !P.init || P.rdesc) return; await P.pc.setRemoteDescription(m.d); flushCand(P); }
  function drop(P, why) {
    if (P.dead) return; P.dead = true; if (N.peers.get(P.id) === P) N.peers.delete(P.id);
    try { P.pc.close(); } catch (e) {} if (P.tag) { P.tag.remove(); P.tag = null; }
    if (P.hello && why) addChat('', P.name + ' 离开了游戏 (' + why + ')', true); refreshPanel();
  }
  function sendTo(P, m) { if (P.open && P.dc && P.dc.readyState === 'open') { try { P.dc.send(JSON.stringify(m)); } catch (e) {} } }
  function broadcast(m, lossy) { const s = JSON.stringify(m); for (const P of N.peers.values()) if (P.open && P.hello && P.dc && P.dc.readyState === 'open') { if (lossy && P.dc.bufferedAmount > 65536) continue; try { P.dc.send(s); } catch (e) {} } }

  function onData(P, raw) {
    let m; try { m = JSON.parse(raw); } catch (e) { return; } P.seen = performance.now();
    switch (m.k) {
      case 'hello': {
        if (m.sd !== N.seedKey) { HUD.toast('⚠ ' + (m.n || '玩家') + ' 的世界种子不同, 已拒绝连接', 4000); drop(P, null); return; }
        if (m.id !== P.id) { const o = N.peers.get(m.id); if (o && o !== P) { if (o.open && o.hello) { P.dead = true; try { P.pc.close(); } catch (e) {} N.peers.delete(P.id); return; } drop(o, null); } N.peers.delete(P.id); P.id = m.id; N.peers.set(P.id, P); P.color = colorOf(P.id); }
        const first = !P.hello; P.name = String(m.n || '玩家').slice(0, 20); P.hello = true;
        if (first) { addChat('', P.name + ' 加入了游戏', true); HUD.toast('🌐 ' + P.name + ' 加入了游戏', 2500); const all = [...N.log.values()]; for (let i = 0; i < all.length; i += 300) sendTo(P, {k: 'b', e: all.slice(i, i + 300)}); sendState(true); if (isAuth()) sendTime(P); }
        refreshPanel(); break; }
      case 's': { if (!G.world) break; P.tx = m.x; P.ty = m.y; P.tz = m.z; P.ta = m.a; P.tb = m.b; P.spd = m.v || 0; P.held = m.h | 0; P.sneak = !!m.sn; P.fly = !!m.fl;
        if (!P.has || Math.hypot(P.x - P.tx, P.z - P.tz) > 10) { P.x = P.tx; P.y = P.ty; P.z = P.tz; P.yaw = P.ta; P.pitch = P.tb; P.has = true; } break; }
      case 'b': if (Array.isArray(m.e)) for (const e of m.e) applyEdit(e); break;
      case 't': if (m.id < N.id) { const d = m.d, cur = G.dayTime, diff = ((d - cur + 36000) % 24000) - 12000; if (Math.abs(diff) > 120) G.dayTime = (d + 24000) % 24000; else G.dayTime = (cur + diff * 0.25 + 24000) % 24000; } break;
      case 'c': addChat(P.name, String(m.t).slice(0, 200)); break;
      case 'pi': sendTo(P, {k: 'po', t: m.t}); break;
      case 'po': P.rtt = Math.round(performance.now() - m.t); break;
    }
  }
  function isAuth() { let min = N.id; for (const P of N.peers.values()) if (P.open && P.hello && P.id < min) min = P.id; return min === N.id; }
  function sendTime(P) { const m = {k: 't', id: N.id, d: G.dayTime}; if (P) sendTo(P, m); else broadcast(m); }

  /* ------------------------------------------------ block edits (last-writer-wins, global coordinates) */
  function localEdit(gx, y, gz, id, meta) {
    if (!N.on) return; const key = gx + ',' + y + ',' + gz, cur = N.log.get(key);
    if (cur && cur[3] === id && cur[4] === meta) return;
    const e = [gx, y, gz, id, meta, Date.now()]; N.log.set(key, e); N.out.push(e);
  }
  function applyEdit(e) {
    const w = G.world; if (!w || !Array.isArray(e) || e.length < 6) return; const gx = e[0], y = e[1], gz = e[2], id = e[3], meta = e[4], ts = e[5];
    const key = gx + ',' + y + ',' + gz, cur = N.log.get(key); if (cur && cur[5] > ts) return; N.log.set(key, e);
    if (y < 0 || y >= w.maxH) return; const lx = gx - w.ox, lz = gz - w.oz; w.netApply = true;
    try {
      if (w.isReady(lx, lz)) { const old = w.get(lx, y, lz); if (w.set(lx, y, lz, id, meta) && old !== id && old && BL[old] && G.player && Math.hypot(lx - G.player.x, lz - G.player.z) < 36) { try { const c = tileAvgColor(BL[old].t[2]); G.particle(lx + 0.5, y + 0.5, lz + 0.5, c, 0.5); G.particle(lx + 0.5, y + 0.5, lz + 0.5, c, 0.5); } catch (er) {} } }
      else w.recordEdit(lx, y, lz, id, meta);
    } finally { w.netApply = false; }
  }
  /* after a world reload (load save / respawn) the shared edit log is re-applied so everybody converges again */
  function reapply() { if (!N.on || !G.world) return; for (const e of [...N.log.values()]) applyEdit([e[0], e[1], e[2], e[3], e[4], e[5] + 0.5]); }

  /* ------------------------------------------------ per-frame */
  function sendState(force) {
    const p = G.player, w = G.world; if (!p || !w || !G.playing) return;
    broadcast({k: 's', x: +(p.x + w.ox).toFixed(2), y: +p.y.toFixed(2), z: +(p.z + w.oz).toFixed(2), a: +p.yaw.toFixed(3), b: +p.pitch.toFixed(3), v: +Math.hypot(p.vx, p.vz).toFixed(2), h: G.inv ? G.inv.held() | 0 : 0, sn: p.sneak ? 1 : 0, fl: p.flying ? 1 : 0}, !force);
  }
  function tick(dt) {
    if (!N.on) return; const p = G.player, mv = Math.hypot(p.vx, p.vz) > 0.1 || Math.abs(p.vy) > 0.1; N.acc += dt; N.flushT += dt; N.timeT += dt;
    if (N.acc >= (mv ? 0.05 : 0.25)) { N.acc = 0; sendState(false); }
    if (N.flushT >= 0.06 && N.out.length) { N.flushT = 0; broadcast({k: 'b', e: N.out.splice(0, 400)}); }
    if (N.timeT >= 3) { N.timeT = 0; if (isAuth()) sendTime(); }
  }

  /* ------------------------------------------------ avatars (humanoid built from the engine's box primitive) */
  const SKIN = [0.93, 0.74, 0.58], DARK = [0.08, 0.08, 0.12], HAIR = [0.24, 0.16, 0.1];
  const angLerp = (a, b, t) => { const d = ((b - a + Math.PI * 3) % (Math.PI * 2)) - Math.PI; return a + d * t; };
  function projectTags(r, list) {
    const vp = r.vpNow; if (!vp || !N.tags) return;
    for (const P of list) {
      const x = P.lx, y = P.y + 2.25, z = P.lz, cw = vp[3] * x + vp[7] * y + vp[11] * z + vp[15];
      let ok = cw > 0.2 && P.dist < 80;
      if (ok) { const nx = (vp[0] * x + vp[4] * y + vp[8] * z + vp[12]) / cw, ny = (vp[1] * x + vp[5] * y + vp[9] * z + vp[13]) / cw; ok = Math.abs(nx) < 1.1 && Math.abs(ny) < 1.1;
        if (ok) { if (!P.tag) { P.tag = el('div', 'mk-tag'); N.tags.appendChild(P.tag); } P.tag.textContent = P.name; P.tag.style.display = 'block'; P.tag.style.left = ((nx * 0.5 + 0.5) * 100).toFixed(2) + '%'; P.tag.style.top = ((1 - (ny * 0.5 + 0.5)) * 100).toFixed(2) + '%'; P.tag.style.opacity = String(Math.max(0.35, Math.min(1, 1.4 - P.dist / 60))); } }
      if (!ok && P.tag) P.tag.style.display = 'none';
    }
  }
  function draw(r) {
    const w = G.world; if (!w || !N.on || !N.peers.size) return; const dt = Math.min(0.1, G.dtS || 0.016), k = 1 - Math.exp(-dt * 14), vis = [];
    for (const P of N.peers.values()) {
      if (!P.open || !P.hello || !P.has) continue;
      const px = P.x, pz = P.z; P.x += (P.tx - P.x) * k; P.y += (P.ty - P.y) * k; P.z += (P.tz - P.z) * k; P.yaw = angLerp(P.yaw, P.ta, k); P.pitch += (P.tb - P.pitch) * k;
      const mvd = Math.hypot(P.x - px, P.z - pz) / Math.max(dt, 1e-3), spd = Math.max(0, Math.min(8, mvd * 0.5 + P.spd * 0.5)); P.walk += dt * spd * 1.7; P.amp = (P.amp || 0) + (Math.min(1, spd / 2.6) - (P.amp || 0)) * Math.min(1, dt * 10);
      P.lx = P.x - w.ox; P.lz = P.z - w.oz; P.dist = Math.hypot(P.lx - G.player.x, P.lz - G.player.z); if (P.dist > 140) continue; vis.push(P);
      r.blob(P.lx, P.y, P.lz, 0.5); const lt = r.lightAt(P.lx, P.y + 0.9, P.lz), t = performance.now() / 1000, sw = Math.sin(P.walk) * P.amp * 0.95, crouch = P.sneak ? 1 : 0;
      const base = M4.mul(M4.trans(P.lx, P.y - (crouch ? 0.08 : 0), P.lz), M4.rotY(P.yaw + Math.PI)), sc = P.color, shirt = sc, sleeve = [sc[0] * 0.9, sc[1] * 0.9, sc[2] * 0.9], pants = [0.2, 0.24, 0.42];
      const part = (qx, qy, qz, ox, oy, oz, sx, sy, sz, col, rx, rz) => { let m = M4.mul(base, M4.trans(qx, qy, qz)); if (rx) m = M4.mul(m, M4.rotX(rx)); if (rz) m = M4.mul(m, M4.rotZ(rz)); m = M4.mul(m, M4.trans(ox, oy, oz)); r.box(M4.mul(m, M4.scale(sx, sy, sz)), col, lt); };
      part(0, 1.125, 0, 0, 0, 0, 0.5, 0.75, 0.25, shirt, 0, 0);
      const hp = -P.pitch * 0.9 + crouch * 0.18;
      part(0, 1.5, 0, 0, 0.25, 0, 0.5, 0.5, 0.5, SKIN, hp, 0);
      part(0, 1.5, 0, 0, 0.5, 0, 0.53, 0.13, 0.53, HAIR, hp, 0); part(0, 1.5, 0, 0, 0.3, -0.22, 0.53, 0.5, 0.1, HAIR, hp, 0);
      part(0, 1.5, 0, -0.12, 0.3, 0.253, 0.1, 0.07, 0.02, DARK, hp, 0); part(0, 1.5, 0, 0.12, 0.3, 0.253, 0.1, 0.07, 0.02, DARK, hp, 0);
      const breathe = Math.sin(t * 1.7) * 0.03;
      for (const sd of [-1, 1]) {
        const a = sd * sw * 1.1, z = sd * (0.06 + breathe);
        part(sd * 0.375, 1.45, 0, 0, -0.2, 0, 0.25, 0.4, 0.25, sleeve, a, z); part(sd * 0.375, 1.45, 0, 0, -0.575, 0, 0.25, 0.35, 0.25, SKIN, a, z);
        const l = -sd * sw * 1.05;
        part(sd * 0.125, 0.75, 0, 0, -0.375, 0, 0.25, 0.75, 0.25, pants, l, 0); part(sd * 0.125, 0.75, 0, 0, -0.69, 0.015, 0.265, 0.12, 0.29, [0.12, 0.11, 0.13], l, 0);
      }
      if (P.held > 0) { const c = itemColor(P.held); part(0.375, 1.45, 0, 0, -0.78, 0.2, 0.2, 0.2, P.held < 256 ? 0.2 : 0.05, c, -sw * 1.1 - 0.6, 0); }
    }
    projectTags(r, vis);
  }

  /* ------------------------------------------------ chat + panel UI */
  function addChat(who, text, sys) {
    const box = $('mkchat-log'); if (!box) return; const d = el('div', 'mkc' + (sys ? ' sys' : '')); d.innerHTML = (who ? '<b>' + esc(who) + '</b> ' : '') + esc(text); box.appendChild(d);
    while (box.children.length > 40) box.removeChild(box.firstChild); box.scrollTop = box.scrollHeight; setTimeout(() => d.classList.add('old'), 9000);
  }
  function openChat() {
    const inp = $('mkchat-in'); if (!inp || !G.playing || G.paused || G.screenOpen) return; G.expectUnlock = !!document.pointerLockElement; try { document.exitPointerLock(); } catch (e) {}
    for (const c in G.keys) G.keys[c] = false; $('mkchat').classList.add('typing'); inp.value = ''; inp.focus();
  }
  function closeChat(send) {
    const inp = $('mkchat-in'), t = inp.value.trim(); $('mkchat').classList.remove('typing'); inp.blur();
    if (send && t) { if (t[0] === '/') command(t); else { addChat(N.name, t); broadcast({k: 'c', t}); } }
    if (G.playing && !G.paused) G.requestLock();
  }
  function command(t) {
    const parts = t.slice(1).split(/\s+/), c = parts[0], a = parts.slice(1);
    if (c === 'time') { const v = {day: 1500, noon: 6000, dusk: 12500, night: 15000}[a[0]]; if (v !== undefined) { G.dayTime = v; sendTime(); addChat('', '时间已设置: ' + a[0], true); } else addChat('', '/time day|noon|dusk|night', true); }
    else if (c === 'tp') { const P = [...N.peers.values()].find(q => q.hello && q.name === a.join(' ')); if (P && P.has) { G.player.teleport([P.x - G.world.ox, P.y + 0.2, P.z - G.world.oz]); addChat('', '已传送到 ' + P.name, true); } else addChat('', '/tp 玩家名', true); }
    else if (c === 'list') addChat('', '在线: ' + [N.name + ' (我)'].concat([...N.peers.values()].filter(q => q.hello).map(q => q.name)).join(', '), true);
    else addChat('', '可用命令: /time /tp /list', true);
  }
  function stat() {
    const peers = [...N.peers.values()].filter(q => q.open && q.hello);
    return {n: peers.length + 1, peers, buses: N.buses.map(b => ({label: b.label || '本机标签页', st: b.state || 'ok'}))};
  }
  function refreshPanel() {
    const s = stat(), badge = $('mkbadge'); if (badge) { badge.textContent = '🌐 ' + (N.on ? s.n + ' 人在线' : '联机关闭'); badge.className = s.n > 1 ? 'on' : ''; }
    const pn = $('mkpanel'); if (!pn || pn.style.display !== 'flex') return;
    $('mkp-st').innerHTML = '房间 <code>' + esc(N.room) + '</code> · 种子 ' + esc(String(G.meta.seed)) + ' · 我的 ID <code>' + N.id.slice(0, 6) + '</code><br>信令通道: ' + s.buses.map(b => '<span class="' + (b.st === 'ok' ? 'g' : b.st === 'connecting' ? 'y' : 'r') + '">' + esc(b.label) + (b.st === 'ok' ? ' ✔' : b.st === 'connecting' ? ' …' : ' ✖') + '</span>').join(' · ');
    $('mkp-list').innerHTML = '<li><i style="background:#7CFC9A"></i>' + esc(N.name) + ' <small>(你)</small></li>' + s.peers.map(q => '<li><i style="background:rgb(' + q.color.map(v => Math.round(v * 255)).join(',') + ')"></i>' + esc(q.name) + ' <small>' + (q.rtt ? q.rtt + ' ms' : '连接中') + '</small></li>').join('');
  }
  function openPanel() { if (G.playing && !G.paused) G.pause(); const pn = $('mkpanel'); if (!pn) return; pn.style.display = 'flex'; refreshPanel(); }
  const pack = o => 'MK4:' + btoa(unescape(encodeURIComponent(JSON.stringify(o))));
  const unpack = s => JSON.parse(decodeURIComponent(escape(atob(String(s).trim().replace(/^MK4:/, '')))));
  const waitIce = pc => new Promise(res => { if (pc.iceGatheringState === 'complete') return res(); const t = setTimeout(res, 6000); pc.addEventListener('icegatheringstatechange', () => { if (pc.iceGatheringState === 'complete') { clearTimeout(t); res(); } }); });
  async function manualHost() { if (N.manualP) drop(N.manualP, null); const P = mkPeer('m:' + rnd(8), true); P.manual = true; N.manualP = P; const o = await P.pc.createOffer(); await P.pc.setLocalDescription(o); await waitIce(P.pc); return pack({d: P.pc.localDescription}); }
  async function manualJoin(code) { const o = unpack(code), P = mkPeer('m:' + rnd(8), false); P.manual = true; await P.pc.setRemoteDescription(o.d); const a = await P.pc.createAnswer(); await P.pc.setLocalDescription(a); await waitIce(P.pc); return pack({d: P.pc.localDescription}); }
  async function manualFinish(code) { const o = unpack(code); if (!N.manualP) throw new Error('请先生成邀请码'); await N.manualP.pc.setRemoteDescription(o.d); }

  function buildUI() {
    const css = el('style'); css.textContent = `
#mkbadge{position:absolute;top:8px;right:8px;z-index:26;font:600 12px system-ui,sans-serif;color:#cfe;background:rgba(10,16,24,.62);border:1px solid #345;border-radius:14px;padding:4px 10px;cursor:pointer;backdrop-filter:blur(4px);user-select:none}
#mkbadge.on{color:#7CFC9A;border-color:#3a7}
#mkchat{position:absolute;left:10px;bottom:96px;width:min(440px,56%);z-index:14;font:13px/1.45 system-ui,sans-serif;color:#fff;pointer-events:none}
#mkchat-log{max-height:150px;overflow:hidden;display:flex;flex-direction:column;justify-content:flex-end}
#mkchat .mkc{background:rgba(0,0,0,.42);padding:1px 7px;margin-top:1px;text-shadow:1px 1px 0 #000;transition:opacity 1s;border-radius:2px}
#mkchat .mkc b{color:#9fe}#mkchat .mkc.sys{color:#ffd37a}#mkchat:not(.typing) .mkc.old{opacity:0}
#mkchat.typing #mkchat-log{overflow:auto}#mkchat.typing .mkc.old{opacity:1}
#mkchat-in{display:none;width:100%;box-sizing:border-box;margin-top:4px;background:rgba(0,0,0,.7);color:#fff;border:1px solid #6a8;padding:5px 8px;font:13px system-ui,sans-serif;pointer-events:auto;outline:none}
#mkchat.typing #mkchat-in{display:block}
#mktags{position:absolute;inset:0;pointer-events:none;z-index:8;overflow:hidden}
.mk-tag{position:absolute;transform:translate(-50%,-100%);font:600 12px system-ui,sans-serif;color:#fff;background:rgba(0,0,0,.5);padding:1px 7px;border-radius:9px;text-shadow:0 1px 2px #000;white-space:nowrap;display:none}
#mkpanel{display:none;position:absolute;inset:0;z-index:60;align-items:center;justify-content:center;background:rgba(3,6,12,.72);backdrop-filter:blur(3px)}
#mkpanel .box{width:min(560px,92%);max-height:92%;overflow:auto;background:#121a26;border:1px solid #3a5;border-radius:12px;padding:16px 18px;color:#dfe;font:13px/1.55 system-ui,sans-serif;pointer-events:auto}
#mkpanel h3{margin:0 0 6px;font-size:18px;color:#7CFC9A}#mkpanel code{background:#0a0f16;padding:1px 6px;border-radius:4px;color:#ffd37a}
#mkpanel ul{list-style:none;margin:8px 0;padding:0}#mkpanel li{padding:3px 0}#mkpanel li i{display:inline-block;width:12px;height:12px;border-radius:3px;margin-right:8px;vertical-align:-2px}
#mkpanel small{opacity:.6}#mkpanel .g{color:#7CFC9A}#mkpanel .y{color:#ffd37a}#mkpanel .r{color:#ff7b7b}
#mkpanel textarea{width:100%;box-sizing:border-box;height:54px;background:#0a0f16;color:#bde;border:1px solid #345;border-radius:6px;font:11px monospace;margin:4px 0}
#mkpanel button{background:#2b6b3f;color:#fff;border:0;border-radius:6px;padding:6px 12px;margin:2px 4px 2px 0;cursor:pointer;font:600 12px system-ui}
#mkpanel button:hover{background:#38905a}#mkpanel details{margin-top:10px;border-top:1px solid #234;padding-top:8px}#mkpanel summary{cursor:pointer;color:#9cf}`;
    document.head.appendChild(css); const app = $('app');
    N.tags = el('div'); N.tags.id = 'mktags'; app.appendChild(N.tags);
    const badge = el('div'); badge.id = 'mkbadge'; badge.title = '联机面板 (P)'; badge.onclick = e => { e.stopPropagation(); openPanel(); }; app.appendChild(badge);
    const chat = el('div'); chat.id = 'mkchat'; chat.innerHTML = '<div id="mkchat-log"></div><input id="mkchat-in" maxlength="200" autocomplete="off" placeholder="输入消息, Enter 发送, Esc 取消 · /time /tp /list">'; app.appendChild(chat);
    const inp = $('mkchat-in'); inp.addEventListener('keydown', e => { e.stopPropagation(); if (e.key === 'Enter') { e.preventDefault(); closeChat(true); } else if (e.key === 'Escape') { e.preventDefault(); closeChat(false); } }); inp.addEventListener('keyup', e => e.stopPropagation());
    const pn = el('div'); pn.id = 'mkpanel'; pn.innerHTML = `<div class="box"><h3>🌐 联机 · Multiplayer</h3>
<div>所有人 <b>复制同一份 Kaggle 代码并运行</b> → 同一种子 / 同一房间 → 自动互联。只同步玩家姿态、方块修改、聊天与时钟 (世界本身由种子确定, 零流量)。</div>
<div id="mkp-st" style="margin:8px 0"></div><b>在线玩家</b><ul id="mkp-list"></ul>
<div style="opacity:.8">按 <b>Enter</b> 聊天 · <b>P</b> 打开本面板 · 命令: /time day|night · /tp 玩家名 · /list</div>
<details><summary>🔧 手动配对 (信令被网络拦截时的保底方案, 无需任何服务器)</summary>
<div><b>房主</b>: <button id="mkp-gen">① 生成邀请码</button></div><textarea id="mkp-o" readonly placeholder="邀请码"></textarea>
<div><b>访客</b>: 粘贴邀请码 → <button id="mkp-join">② 生成应答码</button></div><textarea id="mkp-i" placeholder="粘贴房主的邀请码"></textarea><textarea id="mkp-a" readonly placeholder="应答码 (发回给房主)"></textarea>
<div><b>房主</b>: 粘贴应答码 → <button id="mkp-fin">③ 完成连接</button></div><textarea id="mkp-f" placeholder="粘贴访客的应答码"></textarea><div id="mkp-msg" class="y"></div></details>
<div style="margin-top:12px"><button id="mkp-close">关闭</button></div></div>`;
    app.appendChild(pn); pn.addEventListener('mousedown', e => e.stopPropagation()); pn.addEventListener('keydown', e => e.stopPropagation()); pn.addEventListener('keyup', e => e.stopPropagation());
    const msg = t => { $('mkp-msg').textContent = t; };
    $('mkp-close').onclick = () => { pn.style.display = 'none'; };
    $('mkp-gen').onclick = async () => { msg('正在收集网络候选 (最多 6 秒)…'); try { $('mkp-o').value = await manualHost(); msg('已生成: 把邀请码发给对方, 等对方回传应答码'); } catch (e) { msg('失败: ' + e.message); } };
    $('mkp-join').onclick = async () => { msg('正在生成应答码…'); try { $('mkp-a').value = await manualJoin($('mkp-i').value); msg('已生成: 把应答码发回房主, 房主点 ③ 即可连通'); } catch (e) { msg('失败: ' + e.message); } };
    $('mkp-fin').onclick = async () => { try { await manualFinish($('mkp-f').value); msg('已提交, 连接建立中…'); } catch (e) { msg('失败: ' + e.message); } };
    window.addEventListener('keydown', e => { if (e.code === 'Escape' && pn.style.display === 'flex' && e.target !== inp && !/^(TEXTAREA|INPUT)$/.test(e.target.tagName || '')) { pn.style.display = 'none'; e.stopImmediatePropagation(); e.preventDefault(); } }, true);
    window.addEventListener('keydown', e => {
      if (!G.playing || e.target === inp || /^(TEXTAREA|INPUT|SELECT)$/.test(e.target.tagName || '')) return;
      if (e.code === 'Enter' && !G.paused && !G.screenOpen && !G.player.dead) { e.preventDefault(); openChat(); }
      else if (e.code === 'KeyP' && !e.repeat && pn.style.display !== 'flex') { e.preventDefault(); openPanel(); }
    });
    const wrap = (obj, name, fn) => { const o = obj[name].bind(obj); obj[name] = function () { o.apply(obj, arguments); try { fn(); } catch (e) {} }; };
    const addBtn = (anchor, before) => { const a = $(anchor); if (!a || $('b_mp')) return; const b = el('button', 'big alt', '🌐 联机 (P)'); b.id = 'b_mp'; b.type = 'button'; b.onclick = () => openPanel(); a.parentNode.insertBefore(b, before ? a : a.nextSibling); };
    wrap(MENU, 'title', () => addBtn('b_crea', false)); wrap(MENU, 'pause', () => addBtn('p_save', true));
  }

  function start() {
    if (N.started) return; N.started = true;
    const seed = String(G.meta.seed >>> 0); N.room = cfg.room || ('seed-' + seed); N.seedKey = seed; N.topic = 'mk4/' + hash53('mk4|' + N.room + '|' + seed);
    N.name = (cfg.name || '').trim() || ('玩家' + N.id.slice(0, 3).toUpperCase());
    try { buildUI(); } catch (e) { console.warn('net ui', e); }
    if (!cfg.enabled || typeof RTCPeerConnection === 'undefined') { const b = $('mkbadge'); if (b) b.textContent = '🌐 联机不可用'; return; }
    if (G.world) G.world.onEdit = localEdit;
    try { if (typeof BroadcastChannel !== 'undefined') { const bc = new BroadcastChannel(N.topic); bc.onmessage = e => onSig(e.data); N.buses.push({label: '本机标签页', state: 'ok', send: s => { try { bc.postMessage(s); } catch (e) {} }}); } } catch (e) {}
    for (const u of (cfg.brokers && cfg.brokers.length ? cfg.brokers : DEFAULT_BROKERS)) { try { N.buses.push(new Mqtt(u, N.topic, onSig)); } catch (e) {} }
    N.on = true; refreshPanel();
    const hi = () => { if (N.peers.size < 7) sig({t: 'hi'}); }; setTimeout(hi, 1200); setTimeout(hi, 3500); setInterval(hi, 8000);
    setInterval(() => { const now = performance.now(); for (const P of [...N.peers.values()]) { if (!P.open && now - P.born > 25000) drop(P, null); else if (P.open && now - P.seen > 20000) drop(P, '超时'); }
      broadcast({k: 'pi', t: performance.now()}); if (!G.playing) sendState(true); refreshPanel(); }, 1500);
    addChat('', '联机已启用 · 房间 ' + N.room + ' · 你是 ' + N.name, true);
  }
  return Object.assign(N, {start, tick, draw, reapply, openPanel, manualHost, manualJoin, manualFinish, stat});
})();

boot();


</script>
</body>
</html>
'''

# =====================================================================================
#                                    PIPELINE  (Python)
# =====================================================================================
NY = 64
SEA = 22
PAD = 150            # column padding around the bake: cave worms reach ~133 blocks
BIOME_COLORS = [(36, 78, 160), (222, 208, 140), (120, 180, 70), (46, 124, 50), (232, 200, 110), (232, 240, 245), (130, 130, 135), (40, 100, 80)]
BIOME_NAMES = ["ocean", "beach", "plains", "forest", "desert", "tundra", "mountain", "taiga"]


class Log:
    def __init__(self):
        self.t0 = time.time()
        self.stages = []

    def say(self, msg):
        print("[%6.2fs] %s" % (time.time() - self.t0, msg))
        sys.stdout.flush()

    def stage(self, lang, name, ms, ok, note=""):
        self.stages.append({"lang": lang, "name": name, "ms": int(ms), "ok": bool(ok), "note": note})
        self.say("%-6s %-46s %s  %s" % (lang, name, "OK  " if ok else "SKIP", note))


def out_dir():
    for d in ("/kaggle/working", os.getcwd(), "/tmp"):
        try:
            if os.path.isdir(d) and os.access(d, os.W_OK):
                return d
        except Exception:
            pass
    return "."


def run(cmd, timeout=240, cwd=None):
    return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=timeout, cwd=cwd, universal_newlines=True)


def find_tool(names, extra=()):
    for n in names:
        p = shutil.which(n)
        if p:
            return p
    for p in extra:
        p = os.path.expanduser(p)
        if os.path.isfile(p) and os.access(p, os.X_OK):
            return p
    return None


def write(path, text):
    with open(path, "w") as f:
        f.write(text)


# ---------------------------------------------------------------- toolchain bootstrap (v3)
INSTALL = bool(CONFIG.get("AUTO_INSTALL", CONFIG.get("TRY_INSTALL_RUST", False))) and os.environ.get("MK_AUTO_INSTALL", "1").lower() not in ("0", "false", "no") and sys.platform != "emscripten"
EXTRA_RUSTC = ["~/.cargo/bin/rustc", "/usr/local/cargo/bin/rustc", "/opt/rust/bin/rustc"]
C_FLAGS = [["-O3", "-march=native", "-ffp-contract=off", "-fno-math-errno", "-fno-trapping-math", "-funroll-loops", "-fomit-frame-pointer", "-fno-semantic-interposition", "-pipe", "-shared", "-fPIC"],
           ["-O3", "-march=native", "-ffp-contract=off", "-fno-math-errno", "-fno-trapping-math", "-funroll-loops", "-shared", "-fPIC"],
           ["-O3", "-march=native", "-ffp-contract=off", "-shared", "-fPIC"], ["-O3", "-ffp-contract=off", "-shared", "-fPIC"], ["-O2", "-ffp-contract=off", "-shared", "-fPIC"]]
CXX_FLAGS = [["-O3", "-march=native", "-fno-math-errno", "-funroll-loops", "-std=c++17", "-shared", "-fPIC"],
            ["-O3", "-march=native", "-std=c++17", "-shared", "-fPIC"], ["-O2", "-std=c++17", "-shared", "-fPIC"]]
RUST_FLAGS = [["-C", "opt-level=3", "-C", "target-cpu=native", "-C", "codegen-units=1", "--edition", "2021"], ["-O", "--edition", "2021"]]


def sh(cmd, timeout=300):
    try:
        r = subprocess.run(["bash", "-c", cmd], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=timeout, universal_newlines=True)
        return r.returncode, r.stdout
    except Exception as e:
        return 127, str(e)


def first_line(path, args=("--version",)):
    try:
        r = run([path] + list(args), 20)
        return (r.stdout.strip().splitlines() or [""])[0][:48]
    except Exception:
        return ""


def have_internet():
    """v5: probe every host the installers need (any one reachable is enough, 2 s each)"""
    import socket
    for host in ("pypi.org", "github.com", "nodejs.org", "static.rust-lang.org"):
        try:
            socket.create_connection((host, 443), 2).close()
            return True
        except Exception:
            pass
    return False


def cgroup_cpu_limit():
    """v11: CPU quota of the container (cgroup v2 cpu.max / v1 cfs_quota) rounded up to whole cores, or 0 when unlimited / unknown."""
    try:
        with open("/sys/fs/cgroup/cpu.max") as f:
            q, p = f.read().split()[:2]
        if q != "max":
            return max(1, -(-int(q) // int(p)))
    except Exception:
        pass
    try:
        with open("/sys/fs/cgroup/cpu/cpu.cfs_quota_us") as f:
            q = int(f.read().strip())
        with open("/sys/fs/cgroup/cpu/cpu.cfs_period_us") as f:
            p = int(f.read().strip())
        if q > 0 and p > 0:
            return max(1, -(-q // p))
    except Exception:
        pass
    return 0


def hw_info():
    cpus = os.cpu_count() or 1
    try:
        cpus = len(os.sched_getaffinity(0))
    except Exception:
        pass
    lim = cgroup_cpu_limit()
    if lim:
        cpus = max(1, min(cpus, lim))
    mem = 0.0
    try:
        with open("/proc/meminfo") as f:
            for ln in f:
                if ln.startswith("MemTotal"):
                    mem = int(ln.split()[1]) / 1048576.0
                    break
    except Exception:
        pass
    return cpus, mem


def _path_add(p):
    if p and os.path.isdir(p) and p not in os.environ.get("PATH", "").split(os.pathsep):
        os.environ["PATH"] = p + os.pathsep + os.environ.get("PATH", "")


def detect_tools(work):
    for d in sorted(glob.glob(os.path.join(work, "toolchain", "node-v*", "bin")), reverse=True):
        _path_add(d)                                   # node tarball unpacked by a previous run / install lane
    _path_add(os.path.expanduser("~/.cargo/bin"))
    _path_add(os.path.join(work, "node_modules", ".bin"))
    return {"cc": find_tool(["gcc", "cc", "clang"]), "cxx": find_tool(["g++", "c++", "clang++"]), "rustc": find_tool(["rustc"], EXTRA_RUSTC),
            "node": find_tool(["node", "nodejs"]), "tsc": find_tool(["tsc"], [os.path.join(work, "node_modules", ".bin", "tsc")])}


def install_missing(log, tools, work):
    """v5: three INDEPENDENT lanes run concurrently - A: apt (gcc/g++)  B: rustup  C: node tarball + typescript.
    Nothing shares the dpkg lock except lane A, so the slowest download decides the wall time, not the sum."""
    need = [k for k in ("cc", "cxx", "rustc", "node", "tsc") if not tools[k]]
    if not need or not INSTALL:
        return tools
    t0 = time.time()
    if not have_internet():
        log.stage("Setup", "toolchain auto-install (%s missing)" % ",".join(need), 0, False, "no internet -> fallbacks stay active (switch Internet on in the Kaggle side panel to auto-install)")
        return tools
    root = getattr(os, "geteuid", lambda: 1)() == 0
    sudo = "" if root else ("sudo -n " if shutil.which("sudo") else "")
    apt = "DEBIAN_FRONTEND=noninteractive %sapt-get -o DPkg::Lock::Timeout=180 -o Dpkg::Use-Pty=0 " % sudo
    tc = os.path.join(work, "toolchain")
    try:
        os.makedirs(tc, exist_ok=True)
    except Exception:
        pass

    def lane_c():                                                   # A: C / C++ compilers
        if tools["cc"] and tools["cxx"]:
            return
        log.say("lane A | apt: gcc / g++ ...")
        pk = "gcc g++ libc6-dev make"
        code, _ = sh("%sinstall -y -qq --no-install-recommends %s >/dev/null 2>&1" % (apt, pk), 900)       # most images already have package lists
        if code != 0:
            sh("%supdate -qq >/dev/null 2>&1; %sinstall -y -qq --no-install-recommends %s >/dev/null 2>&1" % (apt, apt, pk), 900)

    def lane_rust():                                                # B: Rust
        if tools["rustc"]:
            return
        log.say("lane B | rustup: minimal profile ...")
        sh("curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path >/dev/null 2>&1", 900)
        _path_add(os.path.expanduser("~/.cargo/bin"))
        if not find_tool(["rustc"], EXTRA_RUSTC):
            log.say("lane B | rustup failed -> apt rustc")
            sh("%sinstall -y -qq --no-install-recommends rustc >/dev/null 2>&1" % apt, 900)
        if not find_tool(["rustc"], EXTRA_RUSTC):
            sh("conda install -y -q -c conda-forge rust >/dev/null 2>&1", 900)

    def lane_node():                                                # C: node (official tarball, no apt) + TypeScript
        if not tools["node"]:
            log.say("lane C | node: official tarball ...")
            sh("set -e; cd '%s'; B=https://nodejs.org/dist/latest-v20.x; "
               "F=$(curl -fsSL $B/SHASUMS256.txt | grep -o 'node-v[0-9.]*-linux-x64\\.tar\\.gz' | head -1); "
               "curl -fsSL $B/$F -o node.tgz && tar -xzf node.tgz && rm -f node.tgz" % tc, 600)
            if not detect_tools(work)["node"]:
                log.say("lane C | tarball failed -> apt / conda nodejs")
                code, _ = sh("%sinstall -y -qq --no-install-recommends nodejs npm >/dev/null 2>&1" % apt, 900)
                if code != 0 or not shutil.which("node"):
                    sh("conda install -y -q -c conda-forge nodejs >/dev/null 2>&1", 900)
        t = detect_tools(work)
        if t["node"] and not t["tsc"] and shutil.which("npm"):
            log.say("lane C | npm: typescript ...")
            sh("npm install --no-audit --no-fund --silent --prefix '%s' typescript >/dev/null 2>&1" % work, 400)

    lanes = (lane_c, lane_rust, lane_node)
    try:
        from concurrent.futures import ThreadPoolExecutor
        with ThreadPoolExecutor(3) as ex:
            for f in [ex.submit(fn) for fn in lanes]:
                try:
                    f.result()
                except Exception as e:
                    log.say("install lane error: %s" % e)
    except RuntimeError:
        for fn in lanes:
            try:
                fn()
            except Exception as e:
                log.say("install lane error: %s" % e)
    tools = detect_tools(work)
    still = [k for k in need if not tools[k]]
    log.stage("Setup", "toolchain auto-install (3 parallel lanes)", (time.time() - t0) * 1000, not still,
              "installed: %s" % (", ".join(k for k in need if tools[k]) or "-") + (" | still missing: " + ",".join(still) if still else ""))
    return tools


def _cpu_tag():
    tag = platform.machine()
    try:
        with open("/proc/cpuinfo") as f:
            for ln in f:
                if ln.startswith("model name"):
                    tag += ln.split(":", 1)[1].strip()
                    break
    except Exception:
        pass
    return tag


def build_native(cc, flag_sets, src, lib, tail, timeout):
    """v5: hash-keyed cache (source + compiler + flags + CPU model). A hit returns instantly, flags are prefixed with '(cached)'."""
    key, kf = None, lib + ".key"
    if CONFIG.get("CACHE", True):
        try:
            h = hashlib.sha1()
            with open(src, "rb") as f:
                h.update(f.read())
            h.update(repr((cc, flag_sets, tail, _cpu_tag(), first_line(cc))).encode())
            key = h.hexdigest()
            if os.path.isfile(lib) and os.path.isfile(kf):
                with open(kf) as f:
                    k, fl = json.load(f)
                if k == key:
                    return ["(cached)"] + fl
        except Exception:
            key = None
    last = ""
    for fl in flag_sets:
        r = run([cc] + fl + ["-o", lib, src] + tail, timeout)
        if r.returncode == 0:
            if key:
                try:
                    with open(kf, "w") as f:
                        json.dump([key, fl], f)
                except Exception:
                    pass
            return fl
        last = r.stdout
    raise RuntimeError("compile failed: " + last[-700:])


PRE = {}      # name -> Future of a background compile (rust / cpp)


def pre(name, fn):
    f = PRE.get(name)
    return f.result() if f is not None else fn()


def compile_rust(work, rc):
    t = time.time()
    src, exe = os.path.join(work, "decor.rs"), os.path.join(work, "decor_bin")
    write(src, RUST_SOURCE)
    fl = build_native(rc, RUST_FLAGS if CONFIG.get("NATIVE_OPT", True) else RUST_FLAGS[-1:], src, exe, [], 400)
    return fl, (time.time() - t) * 1000


def compile_cpp(work, cxx):
    t = time.time()
    src, lib = os.path.join(work, "relief.cpp"), os.path.join(work, "librelief.so")
    write(src, CPP_SOURCE)
    fl = build_native(cxx, CXX_FLAGS if CONFIG.get("NATIVE_OPT", True) else CXX_FLAGS[-1:], src, lib, [], 240)
    return fl, (time.time() - t) * 1000


def zlib_mt(data, threads, level=9, band=1 << 20):
    """v11: pigz-style multi-core zlib. Every band is an independent raw-deflate stream ended with a sync-flush (byte aligned, not final); the last band is final.
    Glued behind a zlib header and followed by the adler32 of the whole input this is ONE standard zlib stream (DecompressionStream / pako / zlib.decompress read it).
    Self-checked: any mismatch falls back to plain zlib.compress."""
    data = bytes(data)
    if threads <= 1 or len(data) < 2 * band or not CONFIG.get("PARALLEL_ZLIB", True):
        return zlib.compress(data, level)
    edges = list(range(0, len(data), band)) + [len(data)]
    nb = len(edges) - 1
    mv = memoryview(data)

    def job(k):
        c = zlib.compressobj(level, zlib.DEFLATED, -15, 9)
        part = c.compress(mv[edges[k]:edges[k + 1]])
        return part + c.flush(zlib.Z_FINISH if k == nb - 1 else zlib.Z_SYNC_FLUSH)
    try:
        from concurrent.futures import ThreadPoolExecutor
        with ThreadPoolExecutor(threads) as ex:
            parts = list(ex.map(job, range(nb)))
    except RuntimeError:
        return zlib.compress(data, level)
    out = b"\x78\xda" + b"".join(parts) + struct.pack(">I", zlib.adler32(data) & 0xFFFFFFFF)
    try:
        if zlib.decompress(out) != data:
            return zlib.compress(data, level)
    except Exception:
        return zlib.compress(data, level)
    return out


def _bands(total, threads):
    nb = max(1, min(total, threads * 4))          # 4 bands per core: cheap ocean bands free a core for expensive mountain bands
    return [total * k // nb for k in range(nb + 1)]


def _pool_map(fn, items, threads):
    if threads > 1 and len(items) > 1:
        try:
            from concurrent.futures import ThreadPoolExecutor
            with ThreadPoolExecutor(threads) as ex:
                list(ex.map(fn, items))
            return threads
        except RuntimeError:
            pass                                   # no threads available (e.g. Pyodide) -> sequential below
    for i in items:
        fn(i)
    return 1


def gen_parallel(dll, seed, cx0, cz0, n, blocks, biomes, heights, threads):
    """ctypes releases the GIL: the n x n chunk square is cut into contiguous bands that a thread pool drains dynamically"""
    import ctypes
    bb, bi, bh = ctypes.addressof(blocks), ctypes.addressof(biomes), ctypes.addressof(heights)
    edges = _bands(n, threads)

    def job(k):
        i0, i1 = edges[k], edges[k + 1]
        if i1 > i0:
            dll.gen_region(seed, cx0 + i0, cz0, i1 - i0, n, bb + i0 * n * 16384, bi + i0 * n * 256, bh + i0 * n * 256)
    return _pool_map(job, list(range(len(edges) - 1)), max(1, min(threads, n)))


def columns_parallel(dll, seed, x0, z0, w, cols, threads):
    import ctypes
    base = ctypes.addressof(cols)
    edges = _bands(w, threads)

    def job(k):
        i0, i1 = edges[k], edges[k + 1]
        if i1 > i0:
            dll.gen_columns(seed, x0 + i0, z0, i1 - i0, w, base + i0 * w * 3)
    _pool_map(job, list(range(len(edges) - 1)), max(1, min(threads, w)))


# ------------------------------------------------------------------------- TypeScript stage
PHOTO_TS = r'''// photo.ts - 16K photo-mode planner (TypeScript). tsc compiles it when present, otherwise the build strips the types.
interface PhotoPlan { w: number; h: number; tile: number; cols: number; rows: number; tiles: number; ramMB: number; }
function planPhoto(width: number, aspect: number, maxTex: number, ramGB: number): PhotoPlan {
  const areaLimit: number = ramGB >= 8 ? 268000000 : ramGB >= 4 ? 134000000 : 33000000;
  let w: number = Math.max(1280, Math.round(width));
  let h: number = Math.round(w / aspect);
  while (w * h > areaLimit && w > 1280) { w = Math.round(w * 0.92); h = Math.round(w / aspect); }
  const tile: number = Math.max(256, Math.min(1536, maxTex));
  const cols: number = Math.ceil(w / tile);
  const rows: number = Math.ceil(h / tile);
  return { w: w, h: h, tile: tile, cols: cols, rows: rows, tiles: cols * rows, ramMB: Math.round(w * h * 4 / 1048576) };
}
'''


def ts_strip(src):
    s = re.sub(r"^interface\s+\w+\s*\{.*?\}\s*$", "", src, flags=re.S | re.M)
    s = re.sub(r"\)\s*:\s*(number|string|boolean|PhotoPlan)\b", ")", s)
    s = re.sub(r"(\w+)\s*:\s*(number|string|boolean)\b", r"\1", s)
    return s


def stage_ts(log, work, tools):
    t0 = time.time()
    src, dst = os.path.join(work, "photo.ts"), os.path.join(work, "photo.js")
    write(src, PHOTO_TS)
    js, how = None, "type-strip (tsc not found)"
    if tools["tsc"]:
        try:
            r = run([tools["tsc"], "--target", "ES2019", "--outDir", work, src], 120)
            if r.returncode == 0 and os.path.isfile(dst):
                js, how = open(dst).read(), "tsc " + first_line(tools["tsc"])
            else:
                log.say("tsc reported: " + r.stdout[-300:].strip())
        except Exception as e:
            log.say("tsc failed: %s" % e)
    if js is None:
        js = ts_strip(PHOTO_TS)
    note = "16K photo planner embedded in the game"
    if tools["node"]:
        try:
            r = run([tools["node"], "-e", js + "\nconsole.log(JSON.stringify(planPhoto(15360,16/9,2048,8)))"], 30)
            p = json.loads(r.stdout.strip().splitlines()[-1])
            note = "16K plan: %dx%d px = %d tiles of %d px, canvas %d MB" % (p["w"], p["h"], p["tiles"], p["tile"], p["ramMB"])
        except Exception as e:
            note = "planner not executed by node (%s)" % e
    log.stage("TS", "photo.ts  -> %s" % how, (time.time() - t0) * 1000, True, note)
    return js


BUILD_SH = """#!/usr/bin/env bash
# rebuild every native stage by hand (same flags the notebook uses)
set -e
gcc -O3 -march=native -ffp-contract=off -shared -fPIC -o libterrain.so terrain.c -lm
g++ -O3 -march=native -std=c++17 -shared -fPIC -o librelief.so relief.cpp
rustc -C opt-level=3 -C target-cpu=native -C codegen-units=1 --edition 2021 -o decor_bin decor.rs
tsc --target ES2019 --outDir . photo.ts
echo built
"""

VERIFY_JS = r'''// verify.js: node runs the JavaScript twin (gen.js) and prints FNV-1a of probe chunks for the Python side to compare with C / Rust
const G = require('./gen.js');
const [seed, cx0, cz0, decor, probes] = process.argv.slice(2);
const out = probes.split(',').map(s => { const [i, j] = s.split(':').map(Number); return G.fnv1a(G.genChunk(Number(seed) >>> 0, Number(cx0) + i, Number(cz0) + j, decor === '1').blocks); });
console.log(JSON.stringify(out));
'''


def stage_node(log, work, tools, c, blocks, decorated, seed, n):
    t0 = time.time()
    if not tools["node"] or not CONFIG.get("VERIFY_JS", True):
        log.stage("JS", "node gen.js verification  (node not found)", 0, False, "-> the browser verifies native == JS at start-up instead")
        return
    try:
        m = re.search(r'<script id="mk-gen-src" type="text/plain">(.*?)</script>', GAME_TEMPLATE, re.S)
        write(os.path.join(work, "gen.js"), m.group(1))
        write(os.path.join(work, "verify.js"), VERIFY_JS)
        probes = [(0, 0), (n - 1, 0), (0, n - 1), (n - 1, n - 1), (n // 2, n // 2), (n // 3, (2 * n) // 3)]
        r = run([tools["node"], os.path.join(work, "verify.js"), str(seed), str(c["cx0"]), str(c["cz0"]), "1" if decorated else "0", ",".join("%d:%d" % p for p in probes)], 180)
        got = json.loads(r.stdout.strip().splitlines()[-1])
        exp = [c["dll"].fnv1a(blocks[(i * n + j) * 16384:(i * n + j + 1) * 16384], 16384) for i, j in probes]
        ok = got == exp
        log.stage("JS", "node gen.js == %s  (%d probe chunks)" % ("C + Rust" if decorated else "C", len(probes)), (time.time() - t0) * 1000, ok,
                  "byte-identical (FNV-1a)" if ok else "MISMATCH %s vs %s -> the browser will fall back to JS streaming" % (got, exp))
    except Exception as e:
        log.stage("JS", "node gen.js verification", (time.time() - t0) * 1000, False, str(e)[:160])


# ------------------------------------------------------------------------------ stage 1: C
def stage_c(log, work, seed, n, tools, threads):
    """C: terrain of an n x n chunk region around the spawn + the padded column map (multi-core). Returns a dict or None."""
    t0 = time.time()
    cc = tools["cc"]
    if not cc:
        log.stage("C", "terrain.c  (no C compiler found)", 0, False, "-> JS twin generates every chunk in the browser")
        return None
    try:
        import ctypes
        src, lib = os.path.join(work, "terrain.c"), os.path.join(work, "libterrain.so")
        write(src, C_SOURCE)
        fl = build_native(cc, C_FLAGS if CONFIG.get("NATIVE_OPT", True) else C_FLAGS[-1:], src, lib, ["-lm"], 180)
        dll = ctypes.CDLL(lib)
        dll.abi_version.restype = ctypes.c_int
        assert dll.abi_version() == 4, "ABI mismatch"
        vp = ctypes.c_void_p
        dll.fnv1a.restype = ctypes.c_uint32
        dll.fnv1a.argtypes = [vp, ctypes.c_size_t]
        dll.find_spawn.argtypes = [ctypes.c_uint32, vp, vp]
        dll.gen_region.argtypes = [ctypes.c_uint32] + [ctypes.c_int] * 4 + [vp, vp, vp]
        dll.gen_columns.argtypes = [ctypes.c_uint32] + [ctypes.c_int] * 4 + [vp]
        dll.gen_chunk.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_int, vp, vp, vp]
        sx, sz = ctypes.c_int(0), ctypes.c_int(0)
        dll.find_spawn(seed, ctypes.byref(sx), ctypes.byref(sz))
        spawn = (sx.value, sz.value)
        cx0, cz0 = (spawn[0] >> 4) - n // 2, (spawn[1] >> 4) - n // 2
        total = n * n
        blocks = (ctypes.c_uint8 * (total * 16384))()
        biomes = (ctypes.c_uint8 * (total * 256))()
        heights = (ctypes.c_uint8 * (total * 256))()
        tg = time.time()
        used = gen_parallel(dll, seed, cx0, cz0, n, blocks, biomes, heights, threads)
        tg = (time.time() - tg) * 1000
        x0, z0, w = cx0 * 16 - PAD, cz0 * 16 - PAD, n * 16 + 2 * PAD
        cols = (ctypes.c_uint8 * (w * w * 3))()
        tc = time.time()
        columns_parallel(dll, seed, x0, z0, w, cols, threads)
        tc = (time.time() - tc) * 1000
        b, bi = bytes(blocks), bytes(biomes)
        assert b[0] == 6, "bedrock row missing"
        assert 0 < b.count(b"\x01") < len(b), "no stone?"
        cb, cbi, ch = (ctypes.c_uint8 * 16384)(), (ctypes.c_uint8 * 256)(), (ctypes.c_uint8 * 256)()
        for (qi, qj) in ((n // 2, n // 2), (0, n - 1), (n - 1, 0)):      # banded multi-thread output == single-chunk call
            dll.gen_chunk(seed, cx0 + qi, cz0 + qj, ctypes.addressof(cb), ctypes.addressof(cbi), ctypes.addressof(ch))
            k = qi * n + qj
            assert bytes(cb) == b[k * 16384:(k + 1) * 16384], "region layout mismatch"
        log.stage("C", "terrain.c  %s %s -> ctypes x%d threads" % (os.path.basename(cc), " ".join(fl[:2]), used), (time.time() - t0) * 1000, True,
                  "%dx%d chunks (%.1fM voxels) in %.0f ms + %.0f ms columns | spawn %s" % (n, n, len(b) / 1e6, tg, tc, spawn))
        return {"dll": dll, "blocks": b, "biomes": bi, "cols": bytes(cols), "x0": x0, "z0": z0, "w": w, "cx0": cx0, "cz0": cz0, "spawn": spawn}
    except Exception as e:
        log.stage("C", "terrain.c", (time.time() - t0) * 1000, False, "%s -> JS twin" % e)
        return None


# ---------------------------------------------------------------------------- stage 2: Rust
def stage_rust(log, work, seed, n, c, tools, threads=1):
    t0 = time.time()
    rc = tools["rustc"]
    if not rc:
        log.stage("Rust", "decor.rs  (rustc not found)", 0, False, "-> the JS twin decorates the baked chunks in the browser")
        return None
    try:
        exe = os.path.join(work, "decor_bin")
        fl, tc = pre("rust", lambda: compile_rust(work, rc))
        win, cin, wout = [os.path.join(work, x) for x in ("w_in.bin", "c_in.bin", "w_out.bin")]
        with open(win, "wb") as f:
            f.write(c["blocks"])
        with open(cin, "wb") as f:
            f.write(c["cols"])
        tr = time.time()
        argv = [exe, str(seed), str(c["cx0"]), str(c["cz0"]), str(n), str(n), str(c["x0"]), str(c["z0"]), str(c["w"]), str(c["w"]), win, cin]
        r = run(argv + [wout, str(max(1, threads))], 240)
        if r.returncode != 0 and threads > 1:
            r = run(argv + [wout, "1"], 240)               # old rustc without scoped threads would already have failed to compile; belt and braces
        if r.returncode != 0:
            log.say(r.stdout[-1000:])
            raise RuntimeError("decor exited with %d" % r.returncode)
        tr = (time.time() - tr) * 1000
        stats = json.loads(r.stdout.strip().splitlines()[-1])
        with open(wout, "rb") as f:
            out = f.read()
        assert len(out) == len(c["blocks"]), "size mismatch"
        vnote = ""
        if threads > 1 and CONFIG.get("VERIFY_THREADS", True) and n <= 24:
            w1 = os.path.join(work, "w_out1.bin")
            r1 = run(argv + [w1, "1"], 240)
            with open(w1, "rb") as f:
                one = f.read()
            if r1.returncode == 0 and one == out:
                vnote = " | x%d cores == 1 core (byte-identical)" % threads
            else:
                out, vnote = one, " | MISMATCH vs 1 core -> 1-core output kept"
                stats = json.loads(r1.stdout.strip().splitlines()[-1])
        log.stage("Rust", "decor.rs  rustc %s -> native process x%d threads" % (" ".join(fl[:2]), max(1, threads)), (time.time() - t0) * 1000, True, "compile %.0f ms, run %.0f ms%s" % (tc, tr, vnote))
        return out, stats
    except Exception as e:
        log.stage("Rust", "decor.rs", (time.time() - t0) * 1000, False, "%s -> JS twin" % e)
        return None


# -------------------------------------------------------------------------- stage 3: C++
def png_bytes(w, h, rgb_rows):
    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + bytes(r) for r in rgb_rows)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b"")


def python_preview(cols_region, w):
    """pure-Python fallback of the relief map (flat biome colours with a little height shading)"""
    rows = []
    for z in range(w):
        row = bytearray()
        for x in range(w):
            o = (x * w + z) * 3
            h, b = cols_region[o], cols_region[o + 1]
            col = BIOME_COLORS[b if b < 8 else 0]
            k = 0.72 + 0.5 * min(1.0, max(0.0, (h - 10) / 40.0)) if b != 0 else 0.7 + 0.3 * (h / 24.0)
            row += bytes((min(255, int(col[0] * k)), min(255, int(col[1] * k)), min(255, int(col[2] * k))))
        rows.append(row)
    return png_bytes(w, w, rows)


def stage_cpp(log, work, c, n, tools):
    t0 = time.time()
    w = n * 16
    region = bytearray()
    for x in range(w):
        o = ((x + PAD) * c["w"] + PAD) * 3
        region += c["cols"][o:o + w * 3]
    region = bytes(region)
    cxx = tools["cxx"]
    scale = max(1, min(int(CONFIG["RELIEF_SCALE"]), 1024 // w))      # v11: preview <= 1024 px whatever the bake size
    if cxx:
        try:
            import ctypes
            lib = os.path.join(work, "librelief.so")
            fl, _ = pre("cpp", lambda: compile_cpp(work, cxx))
            dll = ctypes.CDLL(lib)
            dll.render_relief.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_char_p, ctypes.c_void_p]
            out = (ctypes.c_uint8 * (w * scale * w * scale * 3))()
            tr = time.time()
            assert dll.render_relief(w, w, scale, region, ctypes.addressof(out)) == 0
            tr = (time.time() - tr) * 1000
            rgb = bytes(out)
            W = w * scale
            png = png_bytes(W, W, (rgb[i * W * 3:(i + 1) * W * 3] for i in range(W)))
            log.stage("C++", "relief.cpp  %s %s -> ctypes" % (os.path.basename(cxx), " ".join(fl[:2])), (time.time() - t0) * 1000, True,
                      "%dx%d hill-shaded relief in %.0f ms" % (W, W, tr))
            return png, region
        except Exception as e:
            log.stage("C++", "relief.cpp", (time.time() - t0) * 1000, False, "%s -> pure-Python preview" % e)
    else:
        log.stage("C++", "relief.cpp  (no C++ compiler found)", 0, False, "-> pure-Python preview")
    return python_preview(region, w), region


# ------------------------------------------------------------------------ analytics (Python)
def analyse(blocks, region_cols):
    cnt = lambda i: blocks.count(bytes([i]))
    n = len(blocks)
    ores = {"coal": cnt(13), "iron": cnt(14), "gold": cnt(15), "diamond": cnt(16), "lava": cnt(25)}
    bio_bytes = region_cols[1::3]
    tot = float(len(bio_bytes))
    bio = {BIOME_NAMES[i]: round(100.0 * bio_bytes.count(bytes([i])) / tot, 1) for i in range(8)}
    return {"ores": ores, "biomes": bio, "voxels": n}


# ---------------------------------------------------------------------- v7: recipe audit (node runs the page's own recipe code, Python re-checks it independently)
# ---------------------------------------------------------------------- v8: 4th independent matcher, written in C
RECIPE_C_SOURCE = r'''/* recipes_check.c - v8: independent C implementation of crafting-grid matching (first registered recipe wins).
   stdin :  N, then N recipe lines  "S w h c0..c(w*h-1)"  or  "L k i0..i(k-1)",  then T, then T grids "gw gh v0..".   stdout: index of the match or -1 per grid */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { int list, w, h, n, c[16]; } R;
static R rs[2048]; static int nr;
static int cmpi(const void *a, const void *b) { return *(const int *)a - *(const int *)b; }
int main(void) {
  int nt;
  if (scanf("%d", &nr) != 1 || nr < 0 || nr > 2048) return 2;
  for (int i = 0; i < nr; i++) {
    char t; R *r = &rs[i]; memset(r, 0, sizeof *r);
    if (scanf(" %c", &t) != 1) return 3;
    if (t == 'L') { r->list = 1; if (scanf("%d", &r->n) != 1 || r->n > 16) return 4; for (int k = 0; k < r->n; k++) if (scanf("%d", &r->c[k]) != 1) return 4; qsort(r->c, r->n, sizeof(int), cmpi); }
    else { if (scanf("%d %d", &r->w, &r->h) != 2 || r->w * r->h > 16) return 5; for (int k = 0; k < r->w * r->h; k++) if (scanf("%d", &r->c[k]) != 1) return 5; }
  }
  if (scanf("%d", &nt) != 1) return 6;
  while (nt-- > 0) {
    int gw, gh, g[16], x0 = 99, y0 = 99, x1 = -1, y1 = -1, cnt = 0, ans = -1, flat[16], m = 0;
    if (scanf("%d %d", &gw, &gh) != 2 || gw * gh > 16) return 7;
    for (int k = 0; k < gw * gh; k++) if (scanf("%d", &g[k]) != 1) return 7;
    for (int y = 0; y < gh; y++) for (int x = 0; x < gw; x++) if (g[y * gw + x]) { cnt++; flat[m++] = g[y * gw + x]; if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
    if (cnt) {
      int w = x1 - x0 + 1, h = y1 - y0 + 1; qsort(flat, m, sizeof(int), cmpi);
      for (int i = 0; i < nr && ans < 0; i++) {
        R *r = &rs[i];
        if (r->list) { if (r->n == cnt && memcmp(flat, r->c, cnt * sizeof(int)) == 0) ans = i; }
        else if (r->w == w && r->h == h) for (int mir = 0; mir < 2 && ans < 0; mir++) {
          int ok = 1;
          for (int y = 0; y < h && ok; y++) for (int x = 0; x < w; x++) if (g[(y0 + y) * gw + x0 + x] != r->c[y * w + (mir ? w - 1 - x : x)]) { ok = 0; break; }
          if (ok) ans = i;
        }
      }
    }
    printf("%d\n", ans);
  }
  return 0;
}
'''


def _recipe_tests(table):
    """every recipe x every offset x both mirrors (+ shapeless permutations) + one-cell mutations + random grids"""
    import random
    rnd = random.Random(8)
    pool = sorted({v for r in table for v in (r["l"] if "l" in r else r["c"]) if v})
    tests = []
    for rc in table:
        if "l" in rc:
            for gs in (2, 3):
                if len(rc["l"]) > gs * gs:
                    continue
                for _ in range(6):
                    order = rc["l"][:]
                    rnd.shuffle(order)
                    g = [0] * (gs * gs)
                    slots = rnd.sample(range(gs * gs), len(order))
                    for s, v in zip(slots, order):
                        g[s] = v
                    tests.append((gs, g))
            continue
        for gs in (2, 3):
            if rc["w"] > gs or rc["h"] > gs:
                continue
            for oy in range(gs - rc["h"] + 1):
                for ox in range(gs - rc["w"] + 1):
                    for mir in (0, 1):
                        g = [0] * (gs * gs)
                        for y in range(rc["h"]):
                            for x in range(rc["w"]):
                                g[(oy + y) * gs + ox + x] = rc["c"][y * rc["w"] + (rc["w"] - 1 - x if mir else x)]
                        tests.append((gs, g))
    base = list(tests)
    for gs, g in base:                                   # near misses: one cell swapped / removed / added
        h = g[:]
        k = rnd.randrange(len(h))
        h[k] = rnd.choice(pool + [0])
        tests.append((gs, h))
    for _ in range(4000):
        gs = 2 + rnd.randrange(2)
        fill = 0.2 + rnd.random() * 0.6
        tests.append((gs, [rnd.choice(pool) if rnd.random() < fill else 0 for _ in range(gs * gs)]))
    return tests


def c_recipe_cross_check(work, cc, table):
    """compile recipes_check.c, feed it the table + test grids, compare with the Python matcher. returns (ok, grids) or raises"""
    src, exe = os.path.join(work, "recipes_check.c"), os.path.join(work, "recipes_check")
    write(src, RECIPE_C_SOURCE)
    r = run([cc, "-O2", "-o", exe, src], 120)
    if r.returncode != 0:
        raise RuntimeError("compile failed: " + r.stdout[-300:])
    lines = [str(len(table))]
    for rc in table:
        lines.append(("L %d %s" % (len(rc["l"]), " ".join(map(str, rc["l"])))) if "l" in rc else ("S %d %d %s" % (rc["w"], rc["h"], " ".join(map(str, rc["c"])))))
    tests = _recipe_tests(table)
    lines.append(str(len(tests)))
    for gs, g in tests:
        lines.append("%d %d %s" % (gs, gs, " ".join(map(str, g))))
    p = subprocess.run([exe], input="\n".join(lines) + "\n", stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, timeout=60)
    got = [int(x) for x in p.stdout.split()]
    if p.returncode != 0 or len(got) != len(tests):
        raise RuntimeError("C checker exited %s with %d/%d answers" % (p.returncode, len(got), len(tests)))
    bad = [i for i, (gs, g) in enumerate(tests) if got[i] != _py_first_match(table, g, gs, gs)]
    return (not bad), len(tests), len(bad)


def _py_first_match(table, grid, gw, gh):
    """independent third implementation of crafting-grid matching (no hashing, no mirrors table: plain row comparison)"""
    cells = [(i % gw, i // gw, v) for i, v in enumerate(grid) if v]
    if not cells:
        return -1
    x0, x1 = min(c[0] for c in cells), max(c[0] for c in cells)
    y0, y1 = min(c[1] for c in cells), max(c[1] for c in cells)
    w, h = x1 - x0 + 1, y1 - y0 + 1
    rows = [[grid[(y0 + y) * gw + x0 + x] for x in range(w)] for y in range(h)]
    flat = sorted(c[2] for c in cells)
    for i, r in enumerate(table):
        if "l" in r:
            if sorted(r["l"]) == flat:
                return i
        elif r["w"] == w and r["h"] == h:
            pat = [r["c"][y * w:(y + 1) * w] for y in range(h)]
            if pat == rows or [row[::-1] for row in pat] == rows:
                return i
    return -1


def stage_recipes(log, work, tools):
    t0 = time.time()
    node = tools.get("node")
    name = "recipe audit  JS + Python + C (4 matchers)"
    if not node:
        log.stage("Python", name, 0, False, "node missing -> the page still audits its recipes itself at start-up (v6 scanner is the automatic fallback)")
        return None
    try:
        a = GAME_TEMPLATE.index("/* ================= MineKaggle :: blocks, items, recipes ================= */")
        b = GAME_TEMPLATE.index("/* ---- 02_stream.js ---- */")
        js = ("(function(){\n" + GAME_TEMPLATE[a:b] + "\nconsole.log('@@' + JSON.stringify({report: RX.report, table: RECIPES.map(function(r){"
              " return r.list ? {l: r.list, o: r.out, n: r.n} : {w: r.w, h: r.h, c: r.cells, o: r.out, n: r.n}; })}));\n})();\n")
        path = os.path.join(work, "recipes_audit.js")
        write(path, js)
        r = run([node, path], 60)
        line = [ln for ln in r.stdout.splitlines() if ln.startswith("@@")]
        if not line:
            raise RuntimeError("node produced no report: " + r.stdout[-200:])
        data = json.loads(line[-1][2:])
        rep, table = data["report"], data["table"]
        checks, bad = 0, []
        for i, rc in enumerate(table):
            if "l" in rc:
                for gs in (2, 3):
                    for order in (rc["l"], rc["l"][::-1]):
                        g = [0] * (gs * gs)
                        for k, v in enumerate(order[:gs * gs]):
                            g[k] = v
                        checks += 1
                        if _py_first_match(table, g, gs, gs) != i:
                            bad.append(i)
                continue
            for gs in (2, 3):
                if rc["w"] > gs or rc["h"] > gs:
                    continue
                for oy in range(gs - rc["h"] + 1):
                    for ox in range(gs - rc["w"] + 1):
                        for mir in (0, 1):
                            g = [0] * (gs * gs)
                            for y in range(rc["h"]):
                                for x in range(rc["w"]):
                                    g[(oy + y) * gs + ox + x] = rc["c"][y * rc["w"] + (rc["w"] - 1 - x if mir else x)]
                            checks += 1
                            if _py_first_match(table, g, gs, gs) != i:
                                bad.append(i)
        cnote = ""
        if tools.get("cc"):
            try:
                cok, cn, cbad = c_recipe_cross_check(work, tools["cc"], table)
                cnote = " | C %d grids %s" % (cn, "agree" if cok else "MISMATCH x%d" % cbad)
                if not cok:
                    bad.append(-1)
            except Exception as e:
                cnote = " | C check skipped (%s)" % str(e)[:60]
        ok = bool(rep.get("ok")) and not bad
        note = "%d recipes | JS %d grids fast==ref | Python %d grids | shadowed %d | unreachable %d%s" % (
            rep["recipes"], rep["checks"], checks, len(rep["shadowed"]), len(rep["unreachable"]), cnote + ("" if ok else " | MISMATCH %s" % sorted(set(bad))[:8]))
        log.stage("Python", name, (time.time() - t0) * 1000, ok, note)
        return {"recipes": rep["recipes"], "ok": ok}
    except Exception as e:
        log.stage("Python", name, (time.time() - t0) * 1000, False, "%s" % e)
        return None


# ----------------------------------------------------------------------------------- page
# ---------------------------------------------------------------------- v9 "Photon": C <-> JS noise audit + Windows Ultra launcher
V9_C_SOURCE = r'''/* noise_check.c - v9: independent C implementation of the tile-able noise behind the photoreal material synthesiser.
   Prints the FNV-1a of 4096 fbm samples.  node prints the same number from the page's own JavaScript (extracted verbatim);
   the two must agree to the last bit or the game keeps its v8 atlas.   gcc -O2 -ffp-contract=off noise_check.c -lm */
#include <stdio.h>
#include <stdint.h>
#include <math.h>
static double hh(int x, int y, int s) {
  uint32_t h = (((uint32_t)x * 73856093u) ^ ((uint32_t)y * 19349663u) ^ ((uint32_t)s * 83492791u)) * 0x9E3779B1u;
  h ^= h >> 15; h *= 0x85EBCA6Bu; h ^= h >> 13; return (double)h / 4294967296.0;
}
static double nz(double x, double y, int px, int py, int s) {
  double fx = floor(x), fy = floor(y); int xi = (int)fx, yi = (int)fy; double u = x - fx, v = y - fy;
  int x0 = ((xi % px) + px) % px, x1 = (x0 + 1) % px, y0 = ((yi % py) + py) % py, y1 = (y0 + 1) % py;
  double a = hh(x0, y0, s), b = hh(x1, y0, s), c = hh(x0, y1, s), d = hh(x1, y1, s);
  double su = u * u * u * (u * (u * 6 - 15) + 10), sv = v * v * v * (v * (v * 6 - 15) + 10);
  return a + (b - a) * su + (c - a) * sv + (a - b - c + d) * su * sv;
}
static double fb(double u, double v, int f, int oct, int s) {
  double sum = 0, amp = 1, tot = 0; int fr = f;
  for (int o = 0; o < oct; o++) { sum += amp * nz(u * fr, v * fr, fr, fr, s + o * 17); tot += amp; amp *= 0.5; fr *= 2; }
  return sum / tot;
}
int main(void) {
  uint32_t fnv = 2166136261u;
  for (int i = 0; i < 4096; i++) {
    double u = ((i * 7919) % 1000) / 1000.0, v = ((i * 104729) % 1000) / 1000.0;
    uint32_t q = (uint32_t)floor(fb(u, v, 4, 5, 17) * 1e6 + 0.5);
    for (int k = 0; k < 4; k++) { fnv ^= (q >> (8 * k)) & 255u; fnv *= 16777619u; }
  }
  printf("%08x\n", fnv); return 0;
}
'''

V9_JS_TAIL = r'''
let fnv = 2166136261 >>> 0;
for (let i = 0; i < 4096; i++) {
  const u = ((i * 7919) % 1000) / 1000, v = ((i * 104729) % 1000) / 1000;
  const q = Math.floor(mk9f(u, v, 4, 5, 17) * 1e6 + 0.5) >>> 0;
  for (let k = 0; k < 4; k++) { fnv ^= (q >>> (8 * k)) & 255; fnv = Math.imul(fnv, 16777619) >>> 0; }
}
console.log((fnv >>> 0).toString(16).padStart(8, "0"));
'''

WIN_BAT = r'''@echo off
rem MineKaggle v11 Apex - Windows Ultra launcher.  Double-click it next to minekaggle_v11.html.
rem Opens the game in Edge / Chrome with the Direct3D 11 (ANGLE) backend, GPU rasterisation and the high-performance GPU.
title MineKaggle v11 Apex - Windows Ultra
set "HTML=%~dp0minekaggle_v11.html"
set "EXE="
if exist "%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe" set "EXE=%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe"
if exist "%ProgramFiles%\Microsoft\Edge\Application\msedge.exe" set "EXE=%ProgramFiles%\Microsoft\Edge\Application\msedge.exe"
if exist "%LocalAppData%\Google\Chrome\Application\chrome.exe" set "EXE=%LocalAppData%\Google\Chrome\Application\chrome.exe"
if exist "%ProgramFiles(x86)%\Google\Chrome\Application\chrome.exe" set "EXE=%ProgramFiles(x86)%\Google\Chrome\Application\chrome.exe"
if exist "%ProgramFiles%\Google\Chrome\Application\chrome.exe" set "EXE=%ProgramFiles%\Google\Chrome\Application\chrome.exe"
if not defined EXE goto fallback
reg add "HKCU\Software\Microsoft\DirectX\UserGpuPreferences" /v "%EXE%" /t REG_SZ /d "GpuPreference=2;" /f >nul 2>&1
start "" "%EXE%" --new-window --user-data-dir="%TEMP%\minekaggle_v11_profile" --use-angle=d3d11 --ignore-gpu-blocklist --enable-gpu-rasterization --enable-zero-copy --disable-features=CalculateNativeWinOcclusion "--app=file:///%HTML:\=/%"
exit /b 0
:fallback
echo Edge / Chrome not found - opening the default browser.
start "" "%HTML%"
exit /b 0
'''


def stage_v9(log, work, tools, out):
    """v9: (1) prove the JS noise == an independent C implementation (when gcc + node exist); (2) write the Windows launcher."""
    t0 = time.time()
    try:
        m = re.search(r"/\*MK9-NOISE-BEGIN\*/(.*?)/\*MK9-NOISE-END\*/", GAME_TEMPLATE, re.S)
        if not (tools.get("cc") and tools.get("node") and m):
            log.stage("C", "noise_check.c  (v9 material noise audit)", 0, False, "needs gcc + node -> the page self-checks every material tile instead (colour identity + seams)")
        else:
            write(os.path.join(work, "noise_check.c"), V9_C_SOURCE)
            write(os.path.join(work, "noise_check.js"), m.group(1) + V9_JS_TAIL)
            exe = os.path.join(work, "noise_check")
            r = run([tools["cc"], "-O2", "-ffp-contract=off", "-o", exe, os.path.join(work, "noise_check.c"), "-lm"], timeout=120)
            if r.returncode != 0:
                raise RuntimeError("gcc: " + r.stdout[-200:])
            a = run([exe], timeout=60).stdout.strip()
            b = run([tools["node"], os.path.join(work, "noise_check.js")], timeout=60).stdout.strip()
            ok = bool(a) and a == b
            log.stage("C", "noise_check.c  (JS noise == C noise)", (time.time() - t0) * 1000, ok, "fnv C %s | JS %s%s" % (a, b, "" if ok else "  MISMATCH - investigate"))
    except Exception as e:
        log.stage("C", "noise_check.c  (v9 material noise audit)", 0, False, "skipped: %s" % str(e)[:120])
    try:
        bat = os.path.join(out, "MineKaggle_v11_Windows.bat")
        with open(bat, "wb") as f:
            f.write(WIN_BAT.replace("\r\n", "\n").replace("\n", "\r\n").encode("ascii", "replace"))
        log.stage("Python", "Windows Ultra launcher (.bat)", 0, True, "%s  -> double-click on Windows: Edge / Chrome + D3D11 + high-performance GPU" % bat)
    except Exception as e:
        log.stage("Python", "Windows Ultra launcher (.bat)", 0, False, "could not write: %s" % str(e)[:100])


# ---------------------------------------------------------------------- v10 "Cinema": Python <-> C <-> JS audit of the 3-D item extruder
V10_STATE = {"fnv": None}
V10_C_SOURCE = r'''/* item_check.c - v10: independent C implementation of the sprite extruder's side-wall enumeration (the geometry behind every 3-D item).
   Prints FNV-1a over 64 pseudo-random 16x16 masks; Python and the page's JS must print the same 8 hex digits. */
#include <stdio.h>
#include <stdint.h>
static uint32_t H = 0x811c9dc5u;
static void fnv(uint32_t v) { H ^= (v & 255u); H *= 16777619u; }
int main(void) {
    uint32_t st = 12345u;
    for (int k = 0; k < 64; k++) {
        unsigned char m[256]; int n = 0;
        for (int i = 0; i < 256; i++) { st = st * 1664525u + 1013904223u; m[i] = (unsigned char)(((st >> 16) & 3u) != 0u); n += m[i]; }
        int s[256 * 4 * 3], c = 0;
        for (int y = 0; y < 16; y++) for (int x = 0; x < 16; x++) {
            if (!m[y * 16 + x]) continue;
            if (x == 0  || !m[y * 16 + x - 1]) { s[c++] = x; s[c++] = y; s[c++] = 0; }
            if (x == 15 || !m[y * 16 + x + 1]) { s[c++] = x; s[c++] = y; s[c++] = 1; }
            if (y == 0  || !m[(y - 1) * 16 + x]) { s[c++] = x; s[c++] = y; s[c++] = 2; }
            if (y == 15 || !m[(y + 1) * 16 + x]) { s[c++] = x; s[c++] = y; s[c++] = 3; }
        }
        int ns = c / 3;
        fnv((uint32_t)(n & 255)); fnv((uint32_t)((n >> 8) & 255)); fnv((uint32_t)(ns & 255)); fnv((uint32_t)((ns >> 8) & 255));
        for (int i = 0; i < c; i++) fnv((uint32_t)s[i]);
    }
    printf("%08x\n", H);
    return 0;
}
'''
V10_JS_TAIL = r'''
console.log(v10SelfTest().toString(16).padStart(8, "0"));
'''


def v10_sides(m):
    out = []
    for y in range(16):
        for x in range(16):
            if not m[y * 16 + x]:
                continue
            if x == 0 or not m[y * 16 + x - 1]:
                out += [x, y, 0]
            if x == 15 or not m[y * 16 + x + 1]:
                out += [x, y, 1]
            if y == 0 or not m[(y - 1) * 16 + x]:
                out += [x, y, 2]
            if y == 15 or not m[(y + 1) * 16 + x]:
                out += [x, y, 3]
    return out


def v10_fnv(vals, h=0x811C9DC5):
    for v in vals:
        h ^= v & 255
        h = (h * 16777619) & 0xFFFFFFFF
    return h


def v10_selftest():
    st, h = 12345, 0x811C9DC5
    for _ in range(64):
        m, n = [0] * 256, 0
        for i in range(256):
            st = (st * 1664525 + 1013904223) & 0xFFFFFFFF
            m[i] = 1 if ((st >> 16) & 3) != 0 else 0
            n += m[i]
        s = v10_sides(m)
        ns = len(s) // 3
        h = v10_fnv([n & 255, (n >> 8) & 255, ns & 255, (ns >> 8) & 255], h)
        h = v10_fnv(s, h)
    return h


def stage_v10(log, work, tools, out):
    """v10: Python twin of the item extruder (always runs, also in the browser simulator) + C <-> JS audit when gcc and node exist."""
    t0 = time.time()
    py = v10_selftest()
    V10_STATE["fnv"] = py
    log.stage("Python", "item extruder twin (v10)", (time.time() - t0) * 1000, True, "fnv %08x  -> the page recomputes it with the JS extruder before it enables 3-D items / hand" % py)
    t0 = time.time()
    try:
        m = re.search(r"/\*MK10-EXTRUDE-BEGIN\*/(.*?)/\*MK10-EXTRUDE-END\*/", GAME_TEMPLATE, re.S)
        if not (tools.get("cc") and tools.get("node") and m):
            log.stage("C", "item_check.c  (v10 extruder audit)", 0, False, "needs gcc + node -> Python == JS is still verified inside the page")
            return
        write(os.path.join(work, "item_check.c"), V10_C_SOURCE)
        write(os.path.join(work, "item_check.js"), m.group(1) + V10_JS_TAIL)
        exe = os.path.join(work, "item_check")
        r = run([tools["cc"], "-O2", "-o", exe, os.path.join(work, "item_check.c")], timeout=120)
        if r.returncode != 0:
            raise RuntimeError("gcc: " + r.stdout[-200:])
        c_out = run([exe], timeout=60).stdout.strip()
        j_out = run([tools["node"], os.path.join(work, "item_check.js")], timeout=60).stdout.strip()
        ok = bool(c_out) and c_out == j_out == ("%08x" % py)
        log.stage("C", "item_check.c  (Python == C == JS)", (time.time() - t0) * 1000, ok,
                  "fnv py %08x | C %s | JS %s%s" % (py, c_out, j_out, "" if ok else "  MISMATCH - the page will keep the v9 boxes"))
        if not ok:
            V10_STATE["fnv"] = (py ^ 0xFFFFFFFF)          # guarantees the page-side check fails -> exact v9 look
    except Exception as e:
        log.stage("C", "item_check.c  (v10 extruder audit)", 0, False, "skipped: %s" % str(e)[:120])


# ---------------------------------------------------------------------- v11 "Apex": node audit of the unlimited-height World
def stage_v11(log, work, tools):
    t0 = time.time()
    name = "unlimited height: World audit (grow / shrink / save / light)"
    node = tools.get("node")
    if not node:
        log.stage("Python", name, 0, False, "node missing -> the page runs the same audit itself at start-up (v10 ceiling stays if it fails)")
        return None
    try:
        a = GAME_TEMPLATE.index("/* ================= MineKaggle :: blocks, items, recipes ================= */")
        b = GAME_TEMPLATE.index("/* ---- 02_stream.js ---- */")
        c = GAME_TEMPLATE.index("/* ---- 04_world.js ---- */")
        d = GAME_TEMPLATE.index("/* ---- 05_render.js ---- */")
        js = ("(function(){\n" + GAME_TEMPLATE[a:b] + "\nconst chunkKey = (cx, cz) => (cx + 33554432) * 67108864 + (cz + 33554432);\n" + GAME_TEMPLATE[c:d]
              + "\nconsole.log('@@' + JSON.stringify(World.selfTest()));\n})();\n")
        path = os.path.join(work, "height_audit.js")
        write(path, js)
        r = run([node, path], 120)
        line = [ln for ln in r.stdout.splitlines() if ln.startswith("@@")]
        if not line:
            raise RuntimeError("node produced no report: " + r.stdout[-300:])
        rep = json.loads(line[-1][2:])
        log.stage("Python", name, (time.time() - t0) * 1000, bool(rep.get("ok")), rep.get("note") or rep.get("err") or "")
        return rep
    except Exception as e:
        log.stage("Python", name, (time.time() - t0) * 1000, False, "%s" % e)
        return None


def build_page(meta, world_b64, biomes_b64, bake, flags, photo_js=""):
    data = {"meta": meta, "world": world_b64, "biomes": biomes_b64, "bake": bake, "flags": flags, "v10": {"fnv": V10_STATE["fnv"]}, "height": {"max": int(CONFIG.get("MAX_HEIGHT") or 0), "mb": int(CONFIG.get("HEIGHT_MEMORY_MB") or 0)},
            "net": {"enabled": bool(CONFIG.get("MULTIPLAYER", True)), "room": str(CONFIG.get("ROOM", "") or ""), "name": str(CONFIG.get("PLAYER_NAME", "") or ""),
                    "brokers": [str(x) for x in (CONFIG.get("BROKERS") or [])], "ice": list(CONFIG.get("ICE") or [])}}
    payload = json.dumps(data, separators=(",", ":")).replace("</", "<\\/")
    return GAME_TEMPLATE.replace("/*__MK_DATA__*/null", payload).replace("/*__MK_PHOTO__*/", photo_js.replace("</", "<\\/"))


def show(page, info_html, height):
    from IPython.display import display, HTML
    srcdoc = _html.escape(page, quote=True)
    frame = (
        '<div style="font:13px/1.5 system-ui,sans-serif;color:#cfe;background:#10151c;border-radius:10px 10px 0 0;padding:8px 14px">%s</div>'
        '<iframe srcdoc="%s" style="width:100%%;height:%dpx;border:0;border-radius:0 0 10px 10px;background:#000;display:block" '
        'allow="fullscreen; autoplay; pointer-lock; clipboard-write; gamepad" allowfullscreen '
        'sandbox="allow-scripts allow-same-origin allow-pointer-lock allow-modals allow-downloads allow-popups"></iframe>'
    ) % (info_html, srcdoc, height)
    display(HTML(frame))


def main():
    log = Log()
    seed = int(CONFIG["SEED"]) & 0xFFFFFFFF
    n = max(8, min(48, int(CONFIG["BAKE_CHUNKS"])))
    cpus, mem = hw_info()
    threads = max(1, int(CONFIG.get("THREADS") or 0) or cpus)
    log.say("MineKaggle v11  |  Python %s  |  %s  |  %d CPU  |  %.1f GB RAM  |  infinite world, seed %d, native bake %dx%d chunks" % (platform.python_version(), platform.system(), cpus, mem, seed, n, n))
    if sys.platform == "emscripten":
        log.say("browser simulator detected (Pyodide / WebAssembly): gcc / g++ / rustc cannot exist inside a tab -> the bit-identical JS twin builds the SAME world; all v6 light + motion features and the v7/v8 crafting engine are unaffected")
    out = out_dir()
    work = os.path.join(out, "minekaggle_build")
    try:
        os.makedirs(work, exist_ok=True)
    except Exception:
        work = out
    tools = install_missing(log, detect_tools(work), work)
    vers = {k: (first_line(v) if v else "") for k, v in tools.items()}
    log.stage("Setup", "toolchains", 0, True, "gcc %s | g++ %s | rustc %s | node %s | tsc %s" % tuple(("ok" if vers[k] else "-") for k in ("cc", "cxx", "rustc", "node", "tsc")))
    write(os.path.join(work, "build.sh"), BUILD_SH)
    pre_ex = None
    if CONFIG.get("PARALLEL_BUILD", True) and (tools["rustc"] or tools["cxx"]):
        try:
            from concurrent.futures import ThreadPoolExecutor
            pre_ex = ThreadPoolExecutor(2)
            if tools["rustc"]:
                PRE["rust"] = pre_ex.submit(compile_rust, work, tools["rustc"])
            if tools["cxx"]:
                PRE["cpp"] = pre_ex.submit(compile_cpp, work, tools["cxx"])
            log.say("overlap: rustc + g++ compile in the background while gcc builds and bakes the terrain")
        except Exception:
            PRE.clear()

    # v11: the independent audit stages (TS, recipes, noise, extruder, height) overlap with the native compile + bake instead of running before them
    side = [("ts", lambda: stage_ts(log, work, tools)), ("recipes", lambda: stage_recipes(log, work, tools)), ("v9", lambda: stage_v9(log, work, tools, out)),
            ("v10", lambda: stage_v10(log, work, tools, out)), ("v11", lambda: stage_v11(log, work, tools))]
    side_f, side_r, side_ex = None, {}, None
    try:
        from concurrent.futures import ThreadPoolExecutor
        side_ex = ThreadPoolExecutor(2)
        side_f = {k: side_ex.submit(fn) for k, fn in side}
        log.say("overlap: 5 audit stages (TS / recipes / noise / extruder / height) run beside the native compile + bake")
    except RuntimeError:
        side_f = None
        for k, fn in side:
            side_r[k] = fn()

    def side_get(k):
        return side_f[k].result() if side_f else side_r.get(k)
    flags = {"terrain": False, "decor": False, "v10": bool(CONFIG.get("CINEMA", True)), "v11": bool(CONFIG.get("UNLIMITED_HEIGHT", True))}
    meta = {"seed": seed, "size": "%dx%d" % (n * 16, n * 16), "stages": [], "stats": {}}
    bake, world_b64, biomes_b64 = None, None, None
    c = stage_c(log, work, seed, n, tools, threads)
    if c:
        flags["terrain"] = True
        blocks = c["blocks"]
        rr = stage_rust(log, work, seed, n, c, tools, threads)
        decor_stats = None
        if rr:
            blocks, decor_stats = rr
            flags["decor"] = True
        else:
            log.stage("Rust", "decor.rs  (JS twin decorates in the browser)", 0, False, "bake carries terrain only")
        png, region = stage_cpp(log, work, c, n, tools)
        stage_node(log, work, tools, c, blocks, flags["decor"], seed, n)
        t0 = time.time()
        st = analyse(blocks, region)
        meta["preview"] = base64.b64encode(png).decode()
        meta["stats"] = {"ores": st["ores"]}
        if decor_stats:
            meta["stats"]["decor"] = decor_stats
        meta["spawn"] = list(c["spawn"])
        fnv = c["dll"].fnv1a(blocks, len(blocks))
        log.stage("Python", "analysis + integrity FNV-1a", (time.time() - t0) * 1000, True,
                  "ores %s | biomes %s | fnv %08x" % (st["ores"], st["biomes"], fnv))
        t0 = time.time()
        zb, zi = zlib_mt(blocks, threads), zlib.compress(c["biomes"], 9)
        world_b64, biomes_b64 = base64.b64encode(zb).decode(), base64.b64encode(zi).decode()
        bake = {"cx0": c["cx0"], "cz0": c["cz0"], "n": n, "fnv": fnv}
        log.stage("Python", "zlib level 9 x%d cores + base64 packing" % (threads if (CONFIG.get("PARALLEL_ZLIB", True) and len(blocks) >= (2 << 20)) else 1), (time.time() - t0) * 1000, True, "%.2f MB -> %.0f KB" % (len(blocks) / 1048576.0, len(zb) / 1024.0))
    langs = ["Python"] + ([("C"), ("C++")] if flags["terrain"] else []) + (["Rust"] if flags["decor"] else []) + ["JS", "TS"]
    meta["pipeline"] = " + ".join(langs) + ("" if flags["terrain"] else "  (native stages unavailable -> pure-JS twin)")
    meta["stages"] = log.stages

    photo_js = side_get("ts") or ""
    for k in ("recipes", "v9", "v10", "v11"):
        side_get(k)
    page = build_page(meta, world_b64, biomes_b64, bake, flags, photo_js)
    path = os.path.join(out, "minekaggle_v11.html")
    try:
        with open(path, "w", encoding="utf-8") as f:
            f.write(page)
        log.say("standalone page written: %s (%.0f KB)  -> download it and open in any browser for fullscreen" % (path, len(page) / 1024.0))
    except Exception as e:
        log.say("could not write html: %s" % e)
    log.say("v11 wall-clock %.1fs  (CACHE=%s: unchanged native builds are reused on the next Run)" % (time.time() - log.t0, CONFIG.get("CACHE", True)))
    log.say("pipeline: %s" % meta["pipeline"])
    if CONFIG.get("MULTIPLAYER", True):
        room = str(CONFIG.get("ROOM", "") or "") or ("seed-%d" % seed)
        log.say("multiplayer ON | room '%s' | every friend just pastes this same cell (same SEED%s) and presses Run - they meet automatically" % (room, " + same ROOM" if CONFIG.get("ROOM") else ""))
    info = ("<b style='color:#7CFC9A'>MineKaggle v11 Apex</b> &nbsp;·&nbsp; pipeline: <b>%s</b> &nbsp;·&nbsp; seed %d &nbsp;·&nbsp; infinite world, no height limit"
            " &nbsp;·&nbsp; <span style='opacity:.75'>click the game to capture the mouse &nbsp;|&nbsp; F9 = 16K photo &nbsp;|&nbsp; build as high as you like (v11) &nbsp;|&nbsp; P = multiplayer &nbsp;|&nbsp; Enter = chat &nbsp;|&nbsp; file: minekaggle_v11.html</span>") % (meta["pipeline"], seed)
    if CONFIG["SHOW"]:
        try:
            show(page, info, int(CONFIG["IFRAME_HEIGHT"]))
        except Exception as e:
            log.say("IPython display unavailable (%s). Open %s in a browser." % (e, path))
    return path


GAME_PATH = main()
