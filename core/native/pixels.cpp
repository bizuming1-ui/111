// Nimbus 像素内核（BGRA）。运行时按 CPU 选择 AVX-512 / AVX2 / SSE2，结果与定义逐字节一致。
// 只处理调用方给定的行区间（线程由 Rust 分配），不依赖 libstdc++，Linux 与 MinGW 通用。
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(__x86_64__) && defined(__GNUC__)
#define NB_X86 1
#include <immintrin.h>
#endif

namespace {

// ── 纵向累加：把一行字节加进 16 位列和（框高 ≤ 256 时不会溢出） ──
void add_row_base(uint16_t* sum, const uint8_t* src, size_t n) {
    for (size_t i = 0; i < n; ++i) sum[i] = static_cast<uint16_t>(sum[i] + src[i]);
}

#ifdef NB_X86
__attribute__((target("avx2"))) void add_row_avx2(uint16_t* sum, const uint8_t* src, size_t n) {
    size_t i = 0;
    for (; i + 16 <= n; i += 16) {
        __m256i v = _mm256_cvtepu8_epi16(_mm_loadu_si128(reinterpret_cast<const __m128i*>(src + i)));
        __m256i* at = reinterpret_cast<__m256i*>(sum + i);
        _mm256_storeu_si256(at, _mm256_add_epi16(_mm256_loadu_si256(at), v));
    }
    add_row_base(sum + i, src + i, n - i);
}

__attribute__((target("avx512f,avx512bw"))) void add_row_avx512(uint16_t* sum, const uint8_t* src, size_t n) {
    size_t i = 0;
    for (; i + 32 <= n; i += 32) {
        __m512i v = _mm512_maskz_cvtepu8_epi16(0xFFFFFFFFu, _mm256_loadu_si256(reinterpret_cast<const __m256i*>(src + i)));
        _mm512_storeu_si512(sum + i, _mm512_add_epi16(_mm512_loadu_si512(sum + i), v));
    }
    add_row_base(sum + i, src + i, n - i);
}
#endif

using AddRow = void (*)(uint16_t*, const uint8_t*, size_t);

AddRow pick_add_row() {
#ifdef NB_X86
    __builtin_cpu_init();
    if (__builtin_cpu_supports("avx512bw")) return add_row_avx512;
    if (__builtin_cpu_supports("avx2")) return add_row_avx2;
#endif
    return add_row_base;
}

// 超大缩小倍数（框高 > 256）的直接定义写法
void resize_wide(const uint8_t* src, size_t sw, size_t sh, size_t dw, size_t dh, size_t top, size_t rows, uint8_t* out) {
    for (size_t i = 0; i < rows; ++i) {
        size_t y = top + i, y0 = y * sh / dh, y1 = (y + 1) * sh / dh;
        if (y1 <= y0) y1 = y0 + 1;
        for (size_t x = 0; x < dw; ++x) {
            size_t x0 = x * sw / dw, x1 = (x + 1) * sw / dw;
            if (x1 <= x0) x1 = x0 + 1;
            uint64_t sum[3] = {0, 0, 0};
            for (size_t yy = y0; yy < y1; ++yy)
                for (size_t xx = x0; xx < x1; ++xx)
                    for (int c = 0; c < 3; ++c) sum[c] += src[(yy * sw + xx) * 4 + c];
            uint8_t* o = out + (i * dw + x) * 4;
            const uint64_t n = (y1 - y0) * (x1 - x0);
            for (int c = 0; c < 3; ++c) o[c] = static_cast<uint8_t>(sum[c] / n);
            o[3] = 255;
        }
    }
}

// ── 变化像素计数 ──
size_t count_base(const uint8_t* a, const uint8_t* b, size_t len, uint8_t threshold) {
    size_t count = 0;
    size_t i = 0;
    // 屏幕大部分区域逐帧相同：整块相等直接跳过
    while (i + 4 <= len) {
        if (i + 64 <= len && memcmp(a + i, b + i, 64) == 0) {
            i += 64;
            continue;
        }
        bool differs = false;
        for (int c = 0; c < 3; ++c) differs |= abs(int(a[i + c]) - int(b[i + c])) > threshold;
        count += differs;
        i += 4;
    }
    return count;
}

#ifdef NB_X86
__attribute__((target("avx2,popcnt"))) size_t count_avx2(const uint8_t* a, const uint8_t* b, size_t len, uint8_t threshold) {
    const __m256i limit = _mm256_set1_epi8(static_cast<char>(threshold));
    const __m256i colour = _mm256_set1_epi32(0x00FFFFFF);
    size_t count = 0, i = 0;
    for (; i + 32 <= len; i += 32) {
        __m256i x = _mm256_loadu_si256(reinterpret_cast<const __m256i*>(a + i));
        __m256i y = _mm256_loadu_si256(reinterpret_cast<const __m256i*>(b + i));
        __m256i changed = _mm256_xor_si256(x, y);
        if (_mm256_testz_si256(changed, changed)) continue;
        __m256i d = _mm256_or_si256(_mm256_subs_epu8(x, y), _mm256_subs_epu8(y, x));
        __m256i over = _mm256_and_si256(_mm256_subs_epu8(d, limit), colour);
        if (_mm256_testz_si256(over, over)) continue;
        __m256i same = _mm256_cmpeq_epi32(over, _mm256_setzero_si256());
        count += 8 - static_cast<size_t>(__builtin_popcount(_mm256_movemask_ps(_mm256_castsi256_ps(same))));
    }
    return count + count_base(a + i, b + i, len - i, threshold);
}

__attribute__((target("avx512f,avx512bw,popcnt"))) size_t count_avx512(const uint8_t* a, const uint8_t* b, size_t len, uint8_t threshold) {
    const __m512i limit = _mm512_set1_epi8(static_cast<char>(threshold));
    const __m512i colour = _mm512_set1_epi32(0x00FFFFFF);
    size_t count = 0, i = 0;
    for (; i + 64 <= len; i += 64) {
        __m512i x = _mm512_loadu_si512(a + i);
        __m512i y = _mm512_loadu_si512(b + i);
        if (_mm512_cmpneq_epi32_mask(x, y) == 0) continue;
        __m512i d = _mm512_or_si512(_mm512_subs_epu8(x, y), _mm512_subs_epu8(y, x));
        count += static_cast<size_t>(__builtin_popcount(_mm512_test_epi32_mask(_mm512_subs_epu8(d, limit), colour)));
    }
    return count + count_base(a + i, b + i, len - i, threshold);
}
#endif

}  // namespace

// 面积平均缩小：目标第 top 行起的 rows 行写入 out。要求 dw <= sw 且 dh <= sh。
extern "C" void nb_resize_area_rows(const uint8_t* src, size_t sw, size_t sh, size_t dw, size_t dh, size_t top, size_t rows, uint8_t* out) {
    if (!sw || !sh || !dw || !dh) return;
    static const AddRow add_row = pick_add_row();
    if (sh / dh + 1 > 256) return resize_wide(src, sw, sh, dw, dh, top, rows, out);
    uint16_t* col = static_cast<uint16_t*>(malloc(sw * 4 * sizeof(uint16_t)));
    size_t* edge = static_cast<size_t*>(malloc(dw * 2 * sizeof(size_t)));
    if (!col || !edge) {
        free(col);
        free(edge);
        return resize_wide(src, sw, sh, dw, dh, top, rows, out);
    }
    for (size_t x = 0; x < dw; ++x) {
        size_t x0 = x * sw / dw, x1 = (x + 1) * sw / dw;
        edge[2 * x] = x0;
        edge[2 * x + 1] = x1 > x0 ? x1 : x0 + 1;
    }
    for (size_t i = 0; i < rows; ++i) {
        size_t y = top + i, y0 = y * sh / dh, y1 = (y + 1) * sh / dh;
        if (y1 <= y0) y1 = y0 + 1;
        const size_t bh = y1 - y0;
        memset(col, 0, sw * 4 * sizeof(uint16_t));
        for (size_t yy = y0; yy < y1; ++yy) add_row(col, src + yy * sw * 4, sw * 4);
        uint8_t* row = out + i * dw * 4;
        // 一行里框面积只有一两种取值：定点倒数代替除法（n < 4096 时与整数除法完全相同）
        size_t last_n = 0;
        uint64_t inverse = 0;
        for (size_t x = 0; x < dw; ++x) {
            const size_t x0 = edge[2 * x], x1 = edge[2 * x + 1], n = bh * (x1 - x0);
            uint32_t sum[4] = {0, 0, 0, 0};
#ifdef NB_X86
            const __m128i zero = _mm_setzero_si128();
            __m128i acc = zero;
            size_t xx = x0;
            for (; xx + 2 <= x1; xx += 2) {
                __m128i v = _mm_loadu_si128(reinterpret_cast<const __m128i*>(col + xx * 4));
                acc = _mm_add_epi32(acc, _mm_add_epi32(_mm_unpacklo_epi16(v, zero), _mm_unpackhi_epi16(v, zero)));
            }
            if (xx < x1) acc = _mm_add_epi32(acc, _mm_unpacklo_epi16(_mm_loadl_epi64(reinterpret_cast<const __m128i*>(col + xx * 4)), zero));
            _mm_storeu_si128(reinterpret_cast<__m128i*>(sum), acc);
#else
            for (size_t xx = x0; xx < x1; ++xx)
                for (int c = 0; c < 3; ++c) sum[c] += col[xx * 4 + c];
#endif
            if (n != last_n) {
                last_n = n;
                inverse = n < 4096 ? ((1ull << 32) + n - 1) / n : 0;
            }
            for (int c = 0; c < 3; ++c)
                row[x * 4 + c] = static_cast<uint8_t>(inverse ? (sum[c] * inverse) >> 32 : sum[c] / n);
            row[x * 4 + 3] = 255;
        }
    }
    free(col);
    free(edge);
}

// 任一颜色通道差值 > threshold 的像素个数
extern "C" size_t nb_count_changed(const uint8_t* a, const uint8_t* b, size_t len, uint8_t threshold) {
#ifdef NB_X86
    __builtin_cpu_init();
    if (__builtin_cpu_supports("avx512bw")) return count_avx512(a, b, len, threshold);
    if (__builtin_cpu_supports("avx2")) return count_avx2(a, b, len, threshold);
#endif
    return count_base(a, b, len, threshold);
}

extern "C" const char* nb_simd_name() {
#ifdef NB_X86
    __builtin_cpu_init();
    if (__builtin_cpu_supports("avx512bw")) return "AVX-512";
    if (__builtin_cpu_supports("avx2")) return "AVX2";
    return "SSE2";
#else
    return "scalar";
#endif
}
