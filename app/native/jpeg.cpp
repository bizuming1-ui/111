// libjpeg-turbo（SIMD）直接编码 BGRA。每线程复用一个压缩器。
#include <stddef.h>
#include <stdint.h>
#include <turbojpeg.h>

extern "C" size_t nb_jpeg_bound(int width, int height, int full_chroma) {
    const unsigned long n = tjBufSize(width, height, full_chroma ? TJSAMP_444 : TJSAMP_420);
    return n == static_cast<unsigned long>(-1) ? 0 : n;
}

// out 至少 nb_jpeg_bound 字节。返回编码长度，0 表示失败。
extern "C" size_t nb_jpeg_encode(const uint8_t* bgra, int width, int height, int quality, int full_chroma, uint8_t* out, size_t capacity) {
    // 线程结束时析构需要 libstdc++ 运行时，这里每次新建（开销远小于一次编码）
    tjhandle handle = tjInitCompress();
    if (!handle) return 0;
    unsigned char* target = out;
    unsigned long size = capacity;
    const int failed = tjCompress2(handle, bgra, width, 0, height, TJPF_BGRA, &target, &size,
                                   full_chroma ? TJSAMP_444 : TJSAMP_420, quality, TJFLAG_NOREALLOC | TJFLAG_ACCURATEDCT);
    tjDestroy(handle);
    return failed ? 0 : size;
}
