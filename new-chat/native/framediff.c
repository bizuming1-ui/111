/*
 * framediff.c — 瓦片级帧差分（C99）
 *
 * 把整帧切成 tile×tile 的瓦片，对每个瓦片做 64 位哈希，与上一帧比较：
 *   · 返回变化瓦片数（0 表示画面完全静止，可直接跳帧）
 *   · 输出脏矩形（所有变化瓦片的包围盒，供局部编码 / 统计）
 * 帧格式：任意 4 字节像素（BGRA / RGBA），行优先，stride 以字节计。
 */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    int32_t x0, y0, x1, y1; /* x1/y1 为开区间；x1<=x0 表示空 */
} fd_rect;

typedef struct {
    int w, h, tile, tx, ty;
    uint64_t *hashes;
    int primed;
} fd_ctx;

#define FD_PRIME 0x100000001b3ULL

static inline uint64_t rotl64(uint64_t v, int r) { return (v << r) | (v >> (64 - r)); }

fd_ctx *fd_new(int w, int h, int tile) {
    if (w <= 0 || h <= 0 || tile < 4) return NULL;
    fd_ctx *c = (fd_ctx *)calloc(1, sizeof(fd_ctx));
    if (!c) return NULL;
    c->w = w;
    c->h = h;
    c->tile = tile;
    c->tx = (w + tile - 1) / tile;
    c->ty = (h + tile - 1) / tile;
    c->hashes = (uint64_t *)calloc((size_t)c->tx * (size_t)c->ty, sizeof(uint64_t));
    if (!c->hashes) {
        free(c);
        return NULL;
    }
    return c;
}

void fd_free(fd_ctx *c) {
    if (!c) return;
    free(c->hashes);
    free(c);
}

void fd_reset(fd_ctx *c) {
    if (c) c->primed = 0;
}

int fd_tiles(const fd_ctx *c) { return c ? c->tx * c->ty : 0; }

static uint64_t hash_tile(const uint8_t *base, int stride, int tw_px, int th_px) {
    uint64_t h = 0xcbf29ce484222325ULL;
    const size_t row_bytes = (size_t)tw_px * 4;
    for (int y = 0; y < th_px; y++) {
        const uint8_t *p = base + (size_t)y * (size_t)stride;
        size_t i = 0;
        for (; i + 8 <= row_bytes; i += 8) {
            uint64_t v;
            memcpy(&v, p + i, 8);
            h = (rotl64(h, 5) ^ v) * FD_PRIME;
        }
        for (; i < row_bytes; i++) h = (rotl64(h, 5) ^ p[i]) * FD_PRIME;
    }
    return h;
}

/* 返回变化瓦片数；首帧（或 reset 之后）视为全部变化 */
int fd_diff(fd_ctx *c, const uint8_t *frame, int stride, fd_rect *bbox) {
    if (!c || !frame || stride < c->w * 4) return -1;
    int changed = 0;
    int minx = c->tx, miny = c->ty, maxx = -1, maxy = -1;
    for (int ty = 0; ty < c->ty; ty++) {
        for (int tx = 0; tx < c->tx; tx++) {
            int px = tx * c->tile, py = ty * c->tile;
            int tw = c->w - px < c->tile ? c->w - px : c->tile;
            int th = c->h - py < c->tile ? c->h - py : c->tile;
            uint64_t h = hash_tile(frame + (size_t)py * (size_t)stride + (size_t)px * 4, stride, tw, th);
            uint64_t *slot = &c->hashes[(size_t)ty * (size_t)c->tx + (size_t)tx];
            if (!c->primed || *slot != h) {
                changed++;
                if (tx < minx) minx = tx;
                if (ty < miny) miny = ty;
                if (tx > maxx) maxx = tx;
                if (ty > maxy) maxy = ty;
            }
            *slot = h;
        }
    }
    c->primed = 1;
    if (bbox) {
        if (changed == 0) {
            bbox->x0 = bbox->y0 = bbox->x1 = bbox->y1 = 0;
        } else {
            bbox->x0 = minx * c->tile;
            bbox->y0 = miny * c->tile;
            bbox->x1 = (maxx + 1) * c->tile < c->w ? (maxx + 1) * c->tile : c->w;
            bbox->y1 = (maxy + 1) * c->tile < c->h ? (maxy + 1) * c->tile : c->h;
        }
    }
    return changed;
}
