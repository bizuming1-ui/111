// Nimbus 本地 OCR 热路径（Linux）：
//   1. 进程内常驻 libtesseract 引擎：旧实现每条横带启动一个 tesseract 进程，光加载中英文模型就要上百毫秒。
//   2. 灰度放大与局部对比度二值化：按行区间处理，线程由 Rust 分配，输出与原 Rust 实现逐字节一致。
// 只用 Tesseract / Leptonica 的 C 接口，不依赖 libstdc++。没装开发包时不编译本文件的引擎部分（NB_LIBTESS）。
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

#ifdef NB_LIBTESS
#include <leptonica/allheaders.h>
#include <tesseract/capi.h>

extern "C" void omp_set_max_active_levels(int);

// 新建一个引擎；失败返回 nullptr（调用方退回命令行 tesseract）。
extern "C" void* nb_ocr_new(const char* languages) {
    // 横带已经是一核一条：库内部的 OpenMP 并行只会互相抢核（与旧版 OMP_THREAD_LIMIT=1 等价，且不污染环境变量）
    omp_set_max_active_levels(0);
    TessBaseAPI* api = TessBaseAPICreate();
    if (!api) return nullptr;
    TessBaseAPISetVariable(api, "debug_file", "/dev/null");
    if (TessBaseAPIInit3(api, nullptr, languages) != 0) {
        TessBaseAPIDelete(api);
        return nullptr;
    }
    TessBaseAPISetPageSegMode(api, tesseract::PSM_SPARSE_TEXT);  // 即命令行的 --psm 11
    return api;
}

// 识别一张 PNM（P5）图像，返回 TSV（无表头）；用 nb_ocr_free_text 释放。
extern "C" char* nb_ocr_run(void* handle, const uint8_t* pnm, size_t len) {
    TessBaseAPI* api = static_cast<TessBaseAPI*>(handle);
    omp_set_max_active_levels(0);
    Pix* pix = pixReadMem(pnm, len);
    if (!pix) return nullptr;
    TessBaseAPISetImage2(api, pix);
    char* text = TessBaseAPIGetTsvText(api, 0);
    // 不让上一张图的自适应学习影响下一张：同样的像素永远得到同样的结果
    TessBaseAPIClearAdaptiveClassifier(api);
    TessBaseAPIClear(api);
    pixDestroy(&pix);
    return text;
}

extern "C" void nb_ocr_free_text(char* text) { TessDeleteText(text); }
#endif

// 双线性放大 k 倍：只写第 top 行起的 rows 行到 out（out 指向第 top 行）。
extern "C" void nb_ocr_upscale(const uint8_t* src, size_t w, size_t h, size_t k, size_t top, size_t rows, uint8_t* out) {
    if (!w || !h || !k) return;
    const size_t bw = w * k;
    for (size_t i = 0; i < rows; ++i) {
        const size_t y = top + i;
        size_t fy = (y * 256 + 128) / k;
        fy = fy > 128 ? fy - 128 : 0;
        const size_t y0 = fy / 256, ty = fy % 256;
        const size_t y1 = y0 + 1 < h ? y0 + 1 : h - 1;
        const uint8_t* a = src + y0 * w;
        const uint8_t* b = src + y1 * w;
        uint8_t* o = out + i * bw;
        for (size_t x = 0; x < bw; ++x) {
            size_t fx = (x * 256 + 128) / k;
            fx = fx > 128 ? fx - 128 : 0;
            const size_t x0 = fx / 256, tx = fx % 256;
            const size_t x1 = x0 + 1 < w ? x0 + 1 : w - 1;
            const size_t upper = a[x0] * (256 - tx) + a[x1] * tx;
            const size_t lower = b[x0] * (256 - tx) + b[x1] * tx;
            o[x] = static_cast<uint8_t>((upper * (256 - ty) + lower * ty) >> 16);
        }
    }
}

// 局部对比度二值化 [top, top+rows)：dark = 比周围暗的笔画，light = 比周围亮的笔画（都输出为白底黑字）。
// 返回 0 表示内存不足。积分图用 32 位回绕运算：窗口和最大 35×35×255，差值一定精确。
extern "C" int nb_ocr_layers(const uint8_t* gray, size_t w, size_t h, size_t top, size_t rows, uint8_t* dark, uint8_t* light) {
    const size_t R = 17;
    const uint32_t CONTRAST = 36;
    if (!w || !h || !rows) return 1;
    const size_t from = top > R ? top - R : 0;
    const size_t to = top + rows + R < h ? top + rows + R : h;
    const size_t stride = w + 1;
    uint32_t* sum = static_cast<uint32_t*>(calloc(stride * (to - from + 1), sizeof(uint32_t)));
    if (!sum) return 0;
    for (size_t y = from; y < to; ++y) {
        uint32_t row = 0;
        const uint32_t* above = sum + (y - from) * stride;
        uint32_t* here = sum + (y - from + 1) * stride;
        const uint8_t* g = gray + y * w;
        for (size_t x = 0; x < w; ++x) {
            row += g[x];
            here[x + 1] = above[x + 1] + row;
        }
    }
    for (size_t i = 0; i < rows; ++i) {
        const size_t y = top + i;
        const size_t y0 = y > R ? y - R : 0;
        const size_t y1 = y + R + 1 < h ? y + R + 1 : h;
        const uint32_t* upper = sum + (y0 - from) * stride;
        const uint32_t* lower = sum + (y1 - from) * stride;
        const uint8_t* g = gray + y * w;
        uint8_t* d = dark + i * w;
        uint8_t* l = light + i * w;
        for (size_t x = 0; x < w; ++x) {
            const size_t x0 = x > R ? x - R : 0;
            const size_t x1 = x + R + 1 < w ? x + R + 1 : w;
            const uint32_t total = lower[x1] + upper[x0] - upper[x1] - lower[x0];
            const uint32_t mean = total / static_cast<uint32_t>((x1 - x0) * (y1 - y0));
            const uint32_t v = g[x];
            d[x] = v + CONTRAST < mean ? 0 : 255;
            l[x] = v > mean + CONTRAST ? 0 : 255;
        }
    }
    free(sum);
    return 1;
}
