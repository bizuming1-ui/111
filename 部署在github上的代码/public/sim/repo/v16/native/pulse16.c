/* pulse16.c - MineKaggle v16 "Vanguard" throughput governor (C, pthreads, auto-vectorised).
 *
 * What it does, exactly (nothing hidden):
 *   * threads=N   N worker threads, each pinned to SCHED_IDLE (the kernel runs them ONLY when nothing else wants the core,
 *                 so your notebook, the game build and the Forge daemon always win), alternating two kernels:
 *                   - an FMA-bound kernel (16 independent float lanes, compiled with -O3 -march=native -> AVX2 / AVX-512 FMA)
 *                   - a STREAM-triad over a resident working set (a[i] = b[i] + s*c[i]) -> real memory-bandwidth traffic, pages stay hot
 *   * target=0.97 a duty-cycle governor reads the real utilisation (cgroup cpu.stat when present, else /proc/stat) every 250 ms
 *                 and moves the duty so the machine sits at `target` - it fills idle capacity, it never takes it from somebody else.
 *   * mem_mb=M    resident working set of up to M MB (touched, therefore really resident). floor_mb=F: when MemAvailable (or the
 *                 cgroup headroom) drops below F MB the set shrinks at once and regrows when memory is free again -> no OOM.
 *   * seconds=S   stops by itself.   SIGTERM / SIGINT: clean exit.   One status line every 10 s on stdout.
 * Build: gcc -O3 -march=native -pthread -o pulse16 pulse16.c -lm
 */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <math.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdatomic.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <time.h>
#include <unistd.h>

static atomic_int g_stop;
static atomic_int g_duty = 900;                 /* permille */
static atomic_ullong g_live;                    /* live bytes PER THREAD region */
static atomic_ullong g_flops, g_bytes;
static unsigned char *g_buf;
static size_t g_region;                         /* capacity per thread */
static int g_threads = 1;

static double now_s(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }
static void on_sig(int s) { (void)s; atomic_store(&g_stop, 1); }

static void *worker(void *arg) {
    int id = (int)(intptr_t)arg;
    struct sched_param sp; memset(&sp, 0, sizeof sp);
    sched_setscheduler(0, SCHED_IDLE, &sp);     /* per calling thread on Linux; failure is harmless */
    float acc[16]; for (int j = 0; j < 16; j++) acc[j] = 1.0f + 0.01f * j;
    const float m = 0.9999991f, x = 1e-7f, s = 1.0000001f;
    size_t pos = 0; unsigned long long fl = 0, by = 0;
    while (!atomic_load(&g_stop)) {
        double t0 = now_s(), duty = atomic_load(&g_duty) / 1000.0, until = t0 + 0.020 * duty;
        while (now_s() < until && !atomic_load(&g_stop)) {
            for (int it = 0; it < 1024; it++) for (int j = 0; j < 16; j++) acc[j] = acc[j] * m + x;
            fl += 1024ull * 16 * 2;
            size_t live = (size_t)atomic_load(&g_live) & ~(size_t)4095;
            size_t n = live / 12;                                    /* floats per array: three arrays share the region */
            if (n >= 65536) {
                float *a = (float *)(g_buf + (size_t)id * g_region), *b = a + n, *c = b + n;
                size_t W = 32768; if (pos + W > n) pos = 0;
                for (size_t i = pos; i < pos + W; i++) a[i] = b[i] + s * c[i];
                pos += W; by += W * 12ull;
            }
        }
        atomic_fetch_add(&g_flops, fl); atomic_fetch_add(&g_bytes, by); fl = by = 0;
        double rest = t0 + 0.020 - now_s();
        if (rest > 0) { struct timespec ts = {0, (long)(rest * 1e9)}; nanosleep(&ts, NULL); }
    }
    volatile float sink = 0; for (int j = 0; j < 16; j++) sink += acc[j]; (void)sink;
    return NULL;
}

/* ---- telemetry --------------------------------------------------------------------------------------------------------------------- */
static int read_ull(const char *p, unsigned long long *v) { FILE *f = fopen(p, "r"); if (!f) return 0; int ok = fscanf(f, "%llu", v) == 1; fclose(f); return ok; }
static long long meminfo_kb(const char *key) {
    FILE *f = fopen("/proc/meminfo", "r"); if (!f) return -1; char ln[256]; size_t kl = strlen(key); long long v = -1;
    while (fgets(ln, sizeof ln, f)) if (!strncmp(ln, key, kl)) { v = atoll(ln + kl); break; }
    fclose(f); return v;
}
static double avail_mb(void) {                  /* min(MemAvailable, cgroup headroom) */
    double a = meminfo_kb("MemAvailable:") / 1024.0; unsigned long long lim = 0, cur = 0;
    if (read_ull("/sys/fs/cgroup/memory.max", &lim) && read_ull("/sys/fs/cgroup/memory.current", &cur)) { double h = ((double)lim - (double)cur) / 1048576.0; if (lim < (1ull << 60) && h < a) a = h; }
    else if (read_ull("/sys/fs/cgroup/memory/memory.limit_in_bytes", &lim) && read_ull("/sys/fs/cgroup/memory/memory.usage_in_bytes", &cur)) { double h = ((double)lim - (double)cur) / 1048576.0; if (lim < (1ull << 60) && h < a) a = h; }
    return a;
}
static int cpu_cores_arg = 1;
static double util_sample(double *prev_busy, double *prev_t, int *mode) {
    /* mode 1: cgroup v2 cpu.stat usage_usec / quota cores; mode 2: /proc/stat (whole VM) */
    double t = now_s(); double u = -1;
    FILE *f = fopen("/sys/fs/cgroup/cpu.stat", "r");
    if (f) { char ln[128]; unsigned long long us = 0; int ok = 0; while (fgets(ln, sizeof ln, f)) if (!strncmp(ln, "usage_usec", 10)) { us = strtoull(ln + 10, NULL, 10); ok = 1; } fclose(f);
        if (ok) { double busy = us * 1e-6; if (*mode == 1 && *prev_t > 0) u = (busy - *prev_busy) / ((t - *prev_t) * cpu_cores_arg); *prev_busy = busy; *prev_t = t; *mode = 1; if (u >= 0) return u > 1 ? 1 : u; return -1; } }
    f = fopen("/proc/stat", "r");
    if (f) { unsigned long long v[8] = {0}; char tag[8]; if (fscanf(f, "%7s %llu %llu %llu %llu %llu %llu %llu %llu", tag, v, v + 1, v + 2, v + 3, v + 4, v + 5, v + 6, v + 7) >= 5) {
            double tot = 0; for (int i = 0; i < 8; i++) tot += (double)v[i]; double idle = (double)v[3] + (double)v[4], busy = tot - idle;
            if (*mode == 2 && *prev_t > 0) { double dt = tot - *prev_t; if (dt > 0) u = (busy - *prev_busy) / dt; }
            *prev_busy = busy; *prev_t = tot; *mode = 2; }
        fclose(f); }
    return u < 0 ? -1 : (u > 1 ? 1 : u);
}

static void touch(size_t from, size_t to) {            /* make [from,to) of every region really resident */
    for (int i = 0; i < g_threads; i++) { unsigned char *p = g_buf + (size_t)i * g_region; for (size_t o = from; o < to; o += 4096) p[o] = (unsigned char)(o >> 12) | 1; }
}

int main(int argc, char **argv) {
    int threads = 1; double target = 0.95, mem_mb = 0, floor_mb = 2048, seconds = 11 * 3600;
    for (int i = 1; i < argc; i++) {
        if (!strncmp(argv[i], "threads=", 8)) threads = atoi(argv[i] + 8);
        else if (!strncmp(argv[i], "target=", 7)) target = atof(argv[i] + 7);
        else if (!strncmp(argv[i], "mem_mb=", 7)) mem_mb = atof(argv[i] + 7);
        else if (!strncmp(argv[i], "floor_mb=", 9)) floor_mb = atof(argv[i] + 9);
        else if (!strncmp(argv[i], "seconds=", 8)) seconds = atof(argv[i] + 8);
        else if (!strcmp(argv[i], "selftest")) { /* one short pass, deterministic exit code */ threads = 1; seconds = 1; mem_mb = 64; floor_mb = 0; target = 1.0; }
    }
    if (threads < 1) threads = 1; if (threads > 256) threads = 256;
    if (target < 0.05) target = 0.05; if (target > 1.0) target = 1.0;
    g_threads = threads; cpu_cores_arg = threads;
    signal(SIGTERM, on_sig); signal(SIGINT, on_sig);
    setpriority(PRIO_PROCESS, 0, 19);
    size_t want = (size_t)(mem_mb > 0 ? mem_mb : 0) * 1048576ull / threads; want &= ~(size_t)4095;
    g_region = want ? want : 4096;
    if (want) {
        g_buf = mmap(NULL, g_region * (size_t)threads, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
        if (g_buf == MAP_FAILED) { g_buf = NULL; want = 0; g_region = 4096; }
    }
    if (!g_buf) { g_buf = mmap(NULL, 4096 * (size_t)threads, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); }
    atomic_store(&g_live, 0);
    pthread_t th[256];
    for (int i = 0; i < threads; i++) pthread_create(&th[i], NULL, worker, (void *)(intptr_t)i);
    printf("pulse16 start | %d threads | target %.0f%% | resident set up to %.0f MB (floor %.0f MB free) | SCHED_IDLE + nice 19\n", threads, target * 100, mem_mb, floor_mb);
    fflush(stdout);
    double t_start = now_s(), t_log = t_start, pb = 0, pt = 0, duty = 0.9, util = 0; int mode = 0; size_t live = 0, step = 0;
    if (want) step = (size_t)(256.0 * 1048576.0 / threads) & ~(size_t)4095;
    double u_avg = -1;
    while (!atomic_load(&g_stop) && now_s() - t_start < seconds) {
        struct timespec ts = {0, 250 * 1000000L}; nanosleep(&ts, NULL);
        util = util_sample(&pb, &pt, &mode);
        if (util >= 0) { u_avg = u_avg < 0 ? util : 0.6 * u_avg + 0.4 * util; duty += 0.6 * (target - u_avg); if (duty < 0.02) duty = 0.02; if (duty > 1.0) duty = 1.0; atomic_store(&g_duty, (int)(duty * 1000)); }
        if (want) {
            double av = avail_mb();
            if (av >= 0 && av < floor_mb && live > 0) {                      /* memory pressure: give back at once */
                size_t give = (size_t)((floor_mb - av) * 1048576.0 / threads) + live / 16; if (give > live) give = live; give &= ~(size_t)4095;
                size_t nl = live - give; atomic_store(&g_live, nl); struct timespec w = {0, 60 * 1000000L}; nanosleep(&w, NULL);
                for (int i = 0; i < threads; i++) madvise(g_buf + (size_t)i * g_region + nl, live - nl, MADV_DONTNEED);
                live = nl;
            } else if (live < g_region && (av < 0 || av > floor_mb + 2.0 * step * threads / 1048576.0)) {   /* room: grow 256 MB per cycle */
                size_t nl = live + step; if (nl > g_region) nl = g_region; touch(live, nl); live = nl; atomic_store(&g_live, live);
            }
        }
        double t = now_s();
        if (t - t_log >= 10.0) {
            unsigned long long fl = atomic_exchange(&g_flops, 0), by = atomic_exchange(&g_bytes, 0);
            printf("pulse: util %3.0f%% (target %.0f%%) duty %3.0f%% | resident %.2f GB | free %.1f GB | %.1f GFLOP/s + %.1f GB/s\n", util < 0 ? 0 : util * 100, target * 100, duty * 100,
                   (double)live * threads / 1073741824.0, avail_mb() / 1024.0, fl / (t - t_log) * 1e-9, by / (t - t_log) * 1e-9);
            fflush(stdout); t_log = t;
        }
    }
    atomic_store(&g_stop, 1);
    for (int i = 0; i < threads; i++) pthread_join(th[i], NULL);
    printf("pulse16 stop | ran %.0f s\n", now_s() - t_start); fflush(stdout);
    return 0;
}
