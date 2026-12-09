/* ======================================================================================================================
 *  MineKaggle v15 "Helios II"  -  forge15.c   (C99 + pthreads, no libm: INTEGER-ONLY, so Rust (forge15.rs) and JS (forge15.js) give the same bytes)
 *
 *  Same atlas layout as v14 (the page and the V14 shader keep working unchanged), three things are deeper:
 *    1. ROW-VECTORISED RAY MARCH. v14 marched one texel / one ray at a time (random loads, an integer division per sample).  Here a
 *       ray direction is fixed for a whole texel row, so every step is one contiguous slice of the height map:
 *           best[tz] = max(best[tz], ((hs[sx][tz+oz] - h0[tz]) * RQ[k]) >> 10)       (reciprocal table, no division)
 *       gcc / LLVM turn that loop into AVX2 / AVX-512 byte-widen + mul + max.  Measured 10-20x per core versus forge.c (v14).
 *    2. WIDE SKY VISIBILITY (new, tile 3 alpha).  Horizon AO over 144 blocks (v14: 64) with a quadratic falloff = valley-scale
 *       darkening / bounce loss. v14 pages ignore alpha (it was a constant 255), the v15 shader multiplies it into the ambient.
 *    3. MEASURED CONVERGENCE. Every 64 passes the RMS change of the AO channel is printed, so you can SEE when more CPU stops
 *       changing a single pixel (and `stoprms=` can end the daemon then).  Memory: 64-byte aligned arenas, transparent huge
 *       pages (madvise) and pre-faulting -> no page-fault stalls inside the hot loop.
 *
 *  Layout (RGBA, 2T x 2T):  tile 0..2 = horizon slope towards 12 azimuths (30 deg apart)
 *                            tile 3   = R ground height*4 | G sky visibility 64 blocks | B convexity | A sky visibility 144 blocks
 *  Commands (key=value):   forge15 bake     cols= out= w= pad= size= [threads= passes= minpasses= seconds= target= state=]
 *                          forge15 daemon   cols= w= pad= size= state= [threads= target= seconds= stoprms=]    (SIGTERM = save + exit)
 *                          forge15 selftest                                                                      FNV-1a of a built-in fixture
 *  Build:  gcc -O3 -march=native -pthread -o forge15 forge15.c
 * ====================================================================================================================== */
#define _POSIX_C_SOURCE 200809L
#define _DEFAULT_SOURCE
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <pthread.h>
#include <time.h>
#include <signal.h>
#include <unistd.h>
#ifdef __linux__
#include <sys/mman.h>
#endif

#define NSUN 12
#define NDIR 1024
#define AODIRS 8
#define WDIRS 4
#define RADIUS 144
#define AO_R 64
#define SEA 22
#define MAXSTEP 96
#define MAXT 1024
#define SLOPE_LO (-512)
#define SLOPE_HI 4096
#define ROT_C 1073721611LL
#define ROT_S 6588356LL
#define M_SUN 0
#define M_AO 1
#define M_WIDE 2

static int32_t DX[NDIR], DZ[NDIR];
static int DIST[MAXSTEP], NSTEP, NAO;
static int32_t RQ[MAXSTEP], FALLN[MAXSTEP], FALLW[MAXSTEP];
static uint16_t SIN256[8193];

static uint32_t isqrt64(uint64_t v) {
  uint64_t r = 0, b = 1ULL << 62;
  while (b > v) b >>= 2;
  while (b) { if (v >= r + b) { v -= r + b; r = (r >> 1) + b; } else r >>= 1; b >>= 2; }
  return (uint32_t)r;
}

static void init_tables(void) {
  int64_t x = 1LL << 30, z = 0;
  for (int i = 0; i < NDIR; i++) {
    DX[i] = (int32_t)((x + 8192) >> 14); DZ[i] = (int32_t)((z + 8192) >> 14);
    int64_t nx = (x * ROT_C - z * ROT_S) >> 30, nz = (x * ROT_S + z * ROT_C) >> 30; x = nx; z = nz;
  }
  int d = 1; NSTEP = 0; NAO = 0;
  while (d <= RADIUS && NSTEP < MAXSTEP) {
    DIST[NSTEP] = d;
    RQ[NSTEP] = (1 << 20) / d;                                   /* ~ 1024 / d in Q10 */
    FALLN[NSTEP] = d < AO_R ? 4096 - d * d : 0;                  /* (1 - d^2 / 64^2) in Q12 */
    FALLW[NSTEP] = ((RADIUS * RADIUS - d * d) * 4096) / (RADIUS * RADIUS);
    if (d < AO_R) NAO = NSTEP + 1;
    NSTEP++;
    int nd = d * 17 / 16; d = nd > d ? nd : d + 1;
  }
  for (int s = 0; s <= 8192; s++) {      /* 256 * sin(atan(s / 1024)) */
    uint64_t s2 = (uint64_t)s * (uint64_t)s;
    SIN256[s] = (uint16_t)isqrt64((s2 << 16) / (1048576ULL + s2));
  }
}

static inline uint32_t hmix(uint32_t p, uint32_t x, uint32_t z) {
  uint32_t h = p * 0x9E3779B1u ^ x * 0x85EBCA6Bu ^ z * 0xC2B2AE35u;
  h ^= h >> 15; h *= 0x2C1B3C6Du; h ^= h >> 12; h *= 0x297A2D39u; h ^= h >> 15;
  return h;
}

static uint32_t fnv1a(const uint8_t *b, size_t n) {
  uint32_t h = 0x811C9DC5u;
  for (size_t i = 0; i < n; i++) { h ^= b[i]; h *= 16777619u; }
  return h;
}

static void *amalloc(size_t n, int zero) {
  void *p = NULL; size_t sz = (n + 63) & ~(size_t)63; if (!sz) sz = 64;
  if (posix_memalign(&p, sz >= (4u << 20) ? (2u << 20) : 64, sz)) return NULL;
#if defined(__linux__) && defined(MADV_HUGEPAGE)
  if (sz >= (4u << 20)) madvise(p, sz, MADV_HUGEPAGE);
#endif
  if (zero) memset(p, 0, sz); else { volatile uint8_t *q = (volatile uint8_t *)p; for (size_t i = 0; i < sz; i += 4096) q[i] = 0; }   /* pre-fault */
  return p;
}

typedef struct {
  int w, pad, size;
  const uint8_t *hs;          /* w*w   ground height, water flattened to sea level */
  uint8_t *sun;               /* size*size*NSUN  encoded horizon slopes */
  uint8_t *h0, *cav;          /* size*size */
  uint32_t *acc, *accw;       /* size*size  sky visibility accumulators (256 per direction) */
  uint32_t pass;
  int phase;                  /* 0 = static maps, 1 = AO pass */
  int nthreads, rows_per_job;
  volatile int next_row;
} Job;

/* one ray direction for a whole texel row: best[tz] = running horizon over the steps.  A texel whose ray leaves the window stops
   contributing for good: its valid tz range only ever shrinks with the step (offsets are monotone), so clipping the range per step
   is identical to v14's per-texel `break`. */
static void march(const uint8_t *restrict hs, int w, int pad, int size, int px, int dir, int nsteps, int mode, int32_t *restrict best) {
  const int64_t dx = DX[dir], dz = DZ[dir];
  const uint8_t *restrict h0p = hs + (size_t)px * w + pad;
  const int32_t init = mode == M_SUN ? SLOPE_LO : 0;
  for (int tz = 0; tz < size; tz++) best[tz] = init;
  for (int k = 0; k < nsteps; k++) {
    const int d = DIST[k];
    const int ox = (int)((dx * d) >> 16), oz = (int)((dz * d) >> 16);
    const int sx = px + ox;
    if (sx < 0 || sx >= w) break;
    int lo = -pad - oz; if (lo < 0) lo = 0;
    int hi = w - pad - oz; if (hi > size) hi = size;
    if (lo >= hi) break;
    const uint8_t *restrict src = hs + ((ptrdiff_t)sx * w + pad + oz);
    const int32_t rq = RQ[k];
    if (mode == M_SUN) {
      for (int tz = lo; tz < hi; tz++) {
        int32_t s = (((int32_t)src[tz] - (int32_t)h0p[tz]) * rq) >> 10;
        best[tz] = s > best[tz] ? s : best[tz];
      }
    } else {
      const int32_t fall = mode == M_AO ? FALLN[k] : FALLW[k];
      for (int tz = lo; tz < hi; tz++) {
        int32_t s = (((int32_t)src[tz] - (int32_t)h0p[tz]) * rq) >> 10;
        s = (s * fall) >> 12;
        best[tz] = s > best[tz] ? s : best[tz];
      }
    }
  }
}

static void row_static(Job *J, int tx) {
  const int w = J->w, size = J->size, pad = J->pad, px = tx + pad;
  int32_t best[MAXT];
  for (int tz = 0; tz < size; tz++) {
    const int pz = tz + pad; const size_t t = (size_t)tx * size + tz;
    const int h0 = J->hs[(size_t)px * w + pz];
    J->h0[t] = (uint8_t)(h0 * 4 > 255 ? 255 : h0 * 4);
    const int nb = J->hs[(size_t)(px + 1) * w + pz] + J->hs[(size_t)(px - 1) * w + pz] + J->hs[(size_t)px * w + pz + 1] + J->hs[(size_t)px * w + pz - 1];
    int c = 128 + (4 * h0 - nb) * 24; J->cav[t] = (uint8_t)(c < 0 ? 0 : c > 255 ? 255 : c);
  }
  for (int k = 0; k < NSUN; k++) {
    march(J->hs, w, pad, size, px, (k * NDIR) / NSUN, NSTEP, M_SUN, best);
    for (int tz = 0; tz < size; tz++) {
      int32_t s = best[tz]; if (s > SLOPE_HI) s = SLOPE_HI;
      J->sun[((size_t)tx * size + tz) * NSUN + k] = (uint8_t)(((s - SLOPE_LO) * 255) / (SLOPE_HI - SLOPE_LO));
    }
  }
}

static void row_ao(Job *J, int tx) {
  const int w = J->w, size = J->size, pad = J->pad, px = tx + pad;
  int32_t best[MAXT]; uint32_t a[MAXT], aw[MAXT];
  memset(a, 0, sizeof(uint32_t) * size); memset(aw, 0, sizeof(uint32_t) * size);
  const uint32_t base = hmix(J->pass, (uint32_t)tx, 0x51u) & (NDIR - 1);
  for (int j = 0; j < AODIRS; j++) {
    march(J->hs, w, pad, size, px, (int)((base + (uint32_t)j * (NDIR / AODIRS)) & (NDIR - 1)), NAO, M_AO, best);
    for (int tz = 0; tz < size; tz++) { int32_t s = best[tz] > 8192 ? 8192 : best[tz]; uint32_t sn = SIN256[s]; a[tz] += 256u - ((sn * sn) >> 8); }
  }
  const uint32_t basew = hmix(J->pass, (uint32_t)tx, 0x77u) & (NDIR - 1);
  for (int j = 0; j < WDIRS; j++) {
    march(J->hs, w, pad, size, px, (int)((basew + (uint32_t)j * (NDIR / WDIRS)) & (NDIR - 1)), NSTEP, M_WIDE, best);
    for (int tz = 0; tz < size; tz++) { int32_t s = best[tz] > 8192 ? 8192 : best[tz]; uint32_t sn = SIN256[s]; aw[tz] += 256u - ((sn * sn) >> 8); }
  }
  uint32_t *ra = J->acc + (size_t)tx * size, *rw = J->accw + (size_t)tx * size;
  for (int tz = 0; tz < size; tz++) { ra[tz] += a[tz]; rw[tz] += aw[tz]; }
}

static void *worker(void *arg) {
  Job *J = (Job *)arg;
  for (;;) {
    int r0 = __sync_fetch_and_add(&J->next_row, J->rows_per_job);
    if (r0 >= J->size) break;
    int r1 = r0 + J->rows_per_job; if (r1 > J->size) r1 = J->size;
    for (int r = r0; r < r1; r++) { if (J->phase == 0) row_static(J, r); else row_ao(J, r); }
  }
  return NULL;
}

static void run_phase(Job *J, int phase, uint32_t pass) {
  J->phase = phase; J->pass = pass; J->next_row = 0; J->rows_per_job = 2;
  int n = J->nthreads; if (n < 1) n = 1; if (n > 64) n = 64;
  pthread_t th[64]; int made = 0;
  for (int i = 1; i < n; i++) { if (pthread_create(&th[made], NULL, worker, J) == 0) made++; }
  worker(J);
  for (int i = 0; i < made; i++) pthread_join(th[i], NULL);
}

static double now_wall(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }
static double now_cpu(void) { struct timespec t; clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &t); return t.tv_sec + t.tv_nsec * 1e-9; }

static inline uint8_t ao_byte(uint32_t acc, uint32_t passes, uint32_t dirs) {
  if (!passes) return 255;
  uint64_t v = (uint64_t)acc * 255ULL / (256ULL * dirs * passes); return (uint8_t)(v > 255 ? 255 : v);
}

/* ------------------------------------------------------------------------------------------------ atlas */
static uint8_t *build_atlas(const Job *J, uint32_t passes, size_t *len) {
  const int T = J->size, A = 2 * T;
  *len = (size_t)A * A * 4;
  uint8_t *img = (uint8_t *)calloc(*len, 1);
  if (!img) return NULL;
  for (int tx = 0; tx < T; tx++) for (int tz = 0; tz < T; tz++) {
    const size_t t = (size_t)tx * T + tz;
    for (int q = 0; q < 3; q++) {
      uint8_t *p = img + (((size_t)((q >> 1) * T + tz)) * A + (size_t)((q & 1) * T + tx)) * 4;
      for (int c = 0; c < 4; c++) p[c] = J->sun[t * NSUN + q * 4 + c];
    }
    uint8_t *p = img + (((size_t)(T + tz)) * A + (size_t)(T + tx)) * 4;
    p[0] = J->h0[t]; p[1] = ao_byte(J->acc[t], passes, AODIRS); p[2] = J->cav[t]; p[3] = ao_byte(J->accw[t], passes, WDIRS);
  }
  return img;
}

static void delta_code(uint8_t *img, int A) {          /* PNG "Sub" filter along x per channel (the page undoes it with a running sum) */
  for (int r = 0; r < A; r++) { uint8_t *row = img + (size_t)r * A * 4; for (int i = A * 4 - 1; i >= 4; i--) row[i] = (uint8_t)(row[i] - row[i - 4]); }
}

/* RMS change (in 1/255 units) of the G channel since `snap`; refreshes snap */
static double converge_rms(const Job *J, uint32_t passes, uint8_t *snap) {
  size_t n = (size_t)J->size * J->size; uint64_t s = 0; int have = snap[0] != 0 || snap[n - 1] != 0 || snap[n / 2] != 0;
  for (size_t i = 0; i < n; i++) { uint8_t v = ao_byte(J->acc[i], passes, AODIRS); int d = (int)v - (int)snap[i]; s += (uint64_t)(d * d); snap[i] = v; }
  return have ? (double)isqrt64(s * 1000000ULL / n) / 1000.0 : -1.0;     /* integer sqrt: no libm */
}

/* ------------------------------------------------------------------------------------------------ state */
typedef struct { char magic[8]; uint32_t w, pad, size, cols_fnv, passes, reserved; } StateHdr;

static uint32_t state_load(const char *path, Job *J, uint32_t cfnv) {
  FILE *f = path && *path ? fopen(path, "rb") : NULL; if (!f) return 0;
  StateHdr h; uint32_t passes = 0;
  size_t n = (size_t)J->size * J->size;
  if (fread(&h, sizeof h, 1, f) == 1 && memcmp(h.magic, "MKFORGE2", 8) == 0 && h.w == (uint32_t)J->w && h.pad == (uint32_t)J->pad && h.size == (uint32_t)J->size && h.cols_fnv == cfnv) {
    if (fread(J->acc, 4, n, f) == n && fread(J->accw, 4, n, f) == n) passes = h.passes; else { memset(J->acc, 0, n * 4); memset(J->accw, 0, n * 4); }
  }
  fclose(f); return passes;
}

static void state_save(const char *path, const Job *J, uint32_t cfnv, uint32_t passes) {
  if (!path || !*path) return;
  char tmp[1024]; snprintf(tmp, sizeof tmp, "%s.tmp", path);
  FILE *f = fopen(tmp, "wb"); if (!f) return;
  StateHdr h; memset(&h, 0, sizeof h); memcpy(h.magic, "MKFORGE2", 8); h.w = J->w; h.pad = J->pad; h.size = J->size; h.cols_fnv = cfnv; h.passes = passes;
  size_t n = (size_t)J->size * J->size; int ok = fwrite(&h, sizeof h, 1, f) == 1 && fwrite(J->acc, 4, n, f) == n && fwrite(J->accw, 4, n, f) == n;
  fclose(f); if (ok) rename(tmp, path); else remove(tmp);
}

/* ------------------------------------------------------------------------------------------------ CLI */
static const char *arg_s(int ac, char **av, const char *k, const char *def) {
  size_t n = strlen(k);
  for (int i = 2; i < ac; i++) if (strncmp(av[i], k, n) == 0 && av[i][n] == '=') return av[i] + n + 1;
  return def;
}
static double arg_d(int ac, char **av, const char *k, double def) { const char *s = arg_s(ac, av, k, NULL); return s ? atof(s) : def; }

static volatile sig_atomic_t g_stop = 0;
static void on_term(int s) { (void)s; g_stop = 1; }

static int setup(Job *J, const uint8_t *cols, int w, int pad, int size, int threads) {
  memset(J, 0, sizeof *J); J->w = w; J->pad = pad; J->size = size; J->nthreads = threads;
  size_t n = (size_t)size * size;
  uint8_t *hs = (uint8_t *)amalloc((size_t)w * w, 0);
  J->sun = (uint8_t *)amalloc(n * NSUN, 0); J->h0 = (uint8_t *)amalloc(n, 0); J->cav = (uint8_t *)amalloc(n, 0);
  J->acc = (uint32_t *)amalloc(n * 4, 1); J->accw = (uint32_t *)amalloc(n * 4, 1);
  if (!hs || !J->sun || !J->h0 || !J->cav || !J->acc || !J->accw) return 0;
  for (size_t i = 0; i < (size_t)w * w; i++) { int h = cols[i * 3]; hs[i] = (uint8_t)(h < SEA ? SEA : h); }
  J->hs = hs;
  return 1;
}

static uint8_t *read_file(const char *p, size_t *n) {
  FILE *f = fopen(p, "rb"); if (!f) return NULL;
  fseek(f, 0, SEEK_END); long L = ftell(f); fseek(f, 0, SEEK_SET);
  uint8_t *b = (uint8_t *)malloc((size_t)L + 1); if (!b) { fclose(f); return NULL; }
  if (fread(b, 1, (size_t)L, f) != (size_t)L) { fclose(f); free(b); return NULL; }
  fclose(f); *n = (size_t)L; return b;
}

static uint8_t *fixture(int w) {                       /* deterministic synthetic terrain (integers only) */
  uint8_t *c = (uint8_t *)calloc((size_t)w * w * 3, 1);
  for (int x = 0; x < w; x++) for (int z = 0; z < w; z++) {
    uint32_t a = hmix(7u, (uint32_t)(x >> 3), (uint32_t)(z >> 3)) & 31u, b = hmix(9u, (uint32_t)(x >> 4), (uint32_t)(z >> 4)) & 31u;
    int h = 14 + (int)((a + b) >> 1) + (int)(((x * 5 + z * 3) >> 2) & 7) + ((x > 20 && x < 26) ? 22 : 0);
    c[((size_t)x * w + z) * 3] = (uint8_t)(h > 63 ? 63 : h);
  }
  return c;
}

int main(int ac, char **av) {
  if (ac < 2) { fprintf(stderr, "usage: forge15 bake|daemon|selftest key=value ...\n"); return 2; }
  init_tables();
  const char *cmd = av[1];
  const int selftest = strcmp(cmd, "selftest") == 0;
  int w = (int)arg_d(ac, av, "w", 0), pad = (int)arg_d(ac, av, "pad", 0), size = (int)arg_d(ac, av, "size", 0);
  int threads = (int)arg_d(ac, av, "threads", 1);
  uint32_t maxp = (uint32_t)arg_d(ac, av, "passes", 32), minp = (uint32_t)arg_d(ac, av, "minpasses", 4);
  double secs = arg_d(ac, av, "seconds", 0), target = arg_d(ac, av, "target", 1.0), stoprms = arg_d(ac, av, "stoprms", 0);
  const char *state = arg_s(ac, av, "state", "");
  uint8_t *cols = NULL; size_t cn = 0;
  if (selftest) { w = 76; pad = 18; size = 40; maxp = minp = 3; threads = 2; secs = 0; state = ""; cols = fixture(w); }
  else {
    const char *cp = arg_s(ac, av, "cols", ""); cols = read_file(cp, &cn);
    if (!cols || w <= 0 || size <= 0 || size > MAXT || pad < 1 || w < size + 2 * pad || cn < (size_t)w * w * 3) { fprintf(stderr, "forge: bad input (cols/w/pad/size)\n"); return 3; }
  }
  Job J;
  if (!setup(&J, cols, w, pad, size, threads)) { fprintf(stderr, "forge: out of memory\n"); return 4; }
  const uint32_t cfnv = fnv1a(cols, (size_t)w * w * 3);
  double t0 = now_wall(), c0 = now_cpu();
  run_phase(&J, 0, 0);
  double tstat = now_wall() - t0;
  uint32_t passes = selftest ? 0 : state_load(state, &J, cfnv);
  const uint32_t start = passes;
  size_t nn = (size_t)size * size;
  uint8_t *snap = (uint8_t *)calloc(nn, 1);
  printf("forge: %s  %dx%d texels  %d threads  %d+%d steps/ray  radius %d  static maps %.0f ms  resumed at pass %u  arena %.1f MB\n", cmd, size, size, threads, NAO, NSTEP, RADIUS, tstat * 1000.0, passes,
         ((double)w * w + (double)nn * (NSUN + 2 + 8)) / 1048576.0); fflush(stdout);
  const int daemon = strcmp(cmd, "daemon") == 0;
  if (daemon) { signal(SIGTERM, on_term); signal(SIGINT, on_term); }
  double lastSave = now_wall();
  for (;;) {
    if (!daemon && passes >= (selftest ? maxp : (start > maxp ? start : maxp))) break;
    if (!daemon && !selftest && secs > 0 && passes - start >= minp && now_wall() - t0 > secs) break;
    if (daemon && (g_stop || (secs > 0 && now_wall() - t0 > secs))) break;
    double tp = now_wall(), cp0 = now_cpu();
    run_phase(&J, 1, passes);
    passes++;
    double wall = now_wall() - tp;
    double cpu = now_cpu() - cp0;
    if (target < 0.995 && target > 0.05) { double sl = wall * (1.0 - target) / target; if (sl > 0.5) sl = 0.5; struct timespec ts; ts.tv_sec = (time_t)sl; ts.tv_nsec = (long)((sl - (double)(time_t)sl) * 1e9); nanosleep(&ts, NULL); }
    if (!selftest && ((passes - start) % 32 == 0 || (passes - start) <= 2)) {
      printf("forge: pass %u  %.1f ms  cpu %.0f%% of %d cores\n", passes, wall * 1000.0, 100.0 * cpu / (wall > 1e-9 ? wall : 1e-9) / (threads > 0 ? threads : 1), threads); fflush(stdout);
    }
    if (!selftest && passes % 64 == 0) {
      double r = converge_rms(&J, passes, snap);
      if (r >= 0) { printf("forge: converge pass %u  rms change of the AO channel over the last 64 passes: %.3f / 255\n", passes, r); fflush(stdout); if (daemon && stoprms > 0 && r < stoprms) { printf("forge: converged below %.3f -> stopping\n", stoprms); break; } }
    }
    if (daemon && now_wall() - lastSave > 20.0) { state_save(state, &J, cfnv, passes); lastSave = now_wall(); }
  }
  if (!selftest) state_save(state, &J, cfnv, passes);
  size_t len = 0; uint8_t *img = build_atlas(&J, passes, &len);
  if (!img) { fprintf(stderr, "forge: out of memory\n"); return 4; }
  uint32_t fn = fnv1a(img, len);
  double wall = now_wall() - t0, cpu = now_cpu() - c0;
  if (selftest) { printf("fnv=%08x passes=%u size=%d\n", fn, passes, size); return 0; }
  if (!daemon) {
    const char *op = arg_s(ac, av, "out", "");
    delta_code(img, 2 * size);
    FILE *f = fopen(op, "wb"); if (!f || fwrite(img, 1, len, f) != len) { fprintf(stderr, "forge: cannot write %s\n", op); return 5; }
    fclose(f);
    printf("forge: done  passes=%u (+%u)  atlas=%dx%d  fnv=%08x  wall=%.2fs cpu=%.2fs (%.0f%% of %d cores)\n", passes, passes - start, 2 * size, 2 * size, fn, wall, cpu, 100.0 * cpu / (wall > 1e-9 ? wall : 1e-9) / threads, threads);
  } else printf("forge: daemon stopped after %u passes\n", passes);
  return 0;
}
