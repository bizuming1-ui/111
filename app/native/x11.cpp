// Linux 热路径：原生 XCB 截屏（MIT-SHM 共享内存）与 XTEST 鼠标键盘注入。
// 不启动任何外部进程；不依赖 libstdc++。连接线程安全由 libxcb 保证，共享内存段用互斥锁保护。
#include <pthread.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <xcb/shm.h>
#include <xcb/xcb.h>
#include <xcb/xtest.h>

namespace {

struct Display {
    xcb_connection_t* conn = nullptr;
    xcb_window_t root = 0;
    bool shm = false;
};

Display g_display;
pthread_once_t g_once = PTHREAD_ONCE_INIT;

void open_display() {
    int number = 0;
    xcb_connection_t* c = xcb_connect(nullptr, &number);
    if (xcb_connection_has_error(c)) {
        xcb_disconnect(c);
        return;
    }
    xcb_screen_iterator_t it = xcb_setup_roots_iterator(xcb_get_setup(c));
    for (int i = 0; i < number && it.rem; ++i) xcb_screen_next(&it);
    const xcb_query_extension_reply_t* test = xcb_get_extension_data(c, &xcb_test_id);
    if (!it.rem || !test || !test->present) {
        xcb_disconnect(c);
        return;
    }
    const xcb_query_extension_reply_t* shm = xcb_get_extension_data(c, &xcb_shm_id);
    if (shm && shm->present) {
        xcb_shm_query_version_reply_t* v = xcb_shm_query_version_reply(c, xcb_shm_query_version(c), nullptr);
        // 1.2 起支持用文件描述符挂载（memfd）
        g_display.shm = v && (v->major_version > 1 || (v->major_version == 1 && v->minor_version >= 2));
        free(v);
    }
    g_display.conn = c;
    g_display.root = it.data->root;
}

Display* display() {
    pthread_once(&g_once, open_display);
    return g_display.conn ? &g_display : nullptr;
}

struct Segment {
    xcb_shm_seg_t id = 0;
    uint8_t* data = nullptr;
    size_t size = 0;
};

Segment g_segment;
pthread_mutex_t g_segment_lock = PTHREAD_MUTEX_INITIALIZER;

void release(Display* d) {
    if (!g_segment.data) return;
    xcb_shm_detach(d->conn, g_segment.id);
    munmap(g_segment.data, g_segment.size);
    g_segment = Segment{};
}

bool reserve(Display* d, size_t size) {
    if (g_segment.size >= size) return true;
    release(d);
    int fd = memfd_create("nimbus-frame", MFD_CLOEXEC);
    if (fd < 0) return false;
    if (ftruncate(fd, static_cast<off_t>(size)) != 0) {
        close(fd);
        return false;
    }
    void* at = mmap(nullptr, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (at == MAP_FAILED) {
        close(fd);
        return false;
    }
    const xcb_shm_seg_t id = xcb_generate_id(d->conn);
    // xcb 接管并关闭 fd
    xcb_generic_error_t* error = xcb_request_check(d->conn, xcb_shm_attach_fd_checked(d->conn, id, fd, 0));
    if (error) {
        free(error);
        munmap(at, size);
        return false;
    }
    g_segment = Segment{id, static_cast<uint8_t*>(at), size};
    return true;
}

// 复制像素并补不透明度：一遍完成
void copy_opaque(uint8_t* out, const uint8_t* in, size_t pixels) {
    for (size_t i = 0; i < pixels; ++i) {
        uint32_t p;
        memcpy(&p, in + i * 4, 4);
        p |= 0xFF000000u;
        memcpy(out + i * 4, &p, 4);
    }
}

// 1 = 成功；0 = 本次走 GetImage
int grab_shared(Display* d, int16_t x, int16_t y, uint16_t w, uint16_t h, size_t want_capacity, uint8_t* out) {
    const size_t size = static_cast<size_t>(w) * h * 4;
    pthread_mutex_lock(&g_segment_lock);
    int ok = 0;
    const bool reserved = reserve(d, size > want_capacity ? size : want_capacity);
    // 服务端挂载失败（远程显示等）：记住，以后直接走 GetImage
    if (!reserved) __atomic_store_n(&d->shm, false, __ATOMIC_RELAXED);
    if (reserved) {
        xcb_generic_error_t* error = nullptr;
        xcb_shm_get_image_reply_t* reply = xcb_shm_get_image_reply(
            d->conn, xcb_shm_get_image(d->conn, d->root, x, y, w, h, ~0u, XCB_IMAGE_FORMAT_Z_PIXMAP, g_segment.id, 0), &error);
        // 只接受 32 位像素；分辨率中途变化等错误本次回退
        if (reply && reply->size == size) {
            copy_opaque(out, g_segment.data, size / 4);
            ok = 1;
        }
        free(reply);
        free(error);
    }
    pthread_mutex_unlock(&g_segment_lock);
    return ok;
}

}  // namespace

struct NbEvent {
    uint8_t kind;    // XTEST 事件类型：2/3 键按下抬起，4/5 鼠标按下抬起，6 移动
    uint8_t detail;  // 键码或按钮号
    int16_t x, y;    // 仅移动事件使用
};

// 一组事件连续发出，只做一次往返确认。返回 0 成功；-1 无法连接；>0 为 X 错误码。
extern "C" int nb_x_input(const NbEvent* events, size_t count) {
    Display* d = display();
    if (!d) return -1;
    if (!count) return 0;
    xcb_void_cookie_t small[64];
    xcb_void_cookie_t* sent = count <= 64 ? small : static_cast<xcb_void_cookie_t*>(malloc(count * sizeof(*sent)));
    if (!sent) return -1;
    for (size_t i = 0; i < count; ++i) {
        const NbEvent& e = events[i];
        sent[i] = xcb_test_fake_input_checked(d->conn, e.kind, e.detail, XCB_CURRENT_TIME, e.kind == XCB_MOTION_NOTIFY ? d->root : XCB_NONE, e.x, e.y, 0);
    }
    // 先检查最后一个：一次往返后，前面各项的结果随之确定
    int result = 0;
    for (size_t i = count; i-- > 0;) {
        xcb_generic_error_t* error = xcb_request_check(d->conn, sent[i]);
        if (error) {
            result = error->error_code;
            free(error);
        }
    }
    if (sent != small) free(sent);
    return xcb_connection_has_error(d->conn) ? -1 : result;
}

// 截取屏幕内的矩形到 out（w*h*4 字节，BGRA，A=255）。capacity_hint 为整屏字节数，避免反复重建共享段。
// mode：0 自动，1 只用 GetImage，2 只用共享内存。返回 1 共享内存，2 GetImage，0 失败。
extern "C" int nb_x_grab(int x, int y, int w, int h, size_t capacity_hint, int mode, uint8_t* out) {
    Display* d = display();
    if (!d || w <= 0 || h <= 0 || w > 0xFFFF || h > 0xFFFF) return 0;
    const int16_t px = static_cast<int16_t>(x), py = static_cast<int16_t>(y);
    const uint16_t pw = static_cast<uint16_t>(w), ph = static_cast<uint16_t>(h);
    if (mode != 1 && __atomic_load_n(&d->shm, __ATOMIC_RELAXED) && grab_shared(d, px, py, pw, ph, capacity_hint, out)) return 1;
    if (mode == 2) return 0;
    const size_t size = static_cast<size_t>(w) * h * 4;
    xcb_generic_error_t* error = nullptr;
    xcb_get_image_reply_t* reply = xcb_get_image_reply(d->conn, xcb_get_image(d->conn, XCB_IMAGE_FORMAT_Z_PIXMAP, d->root, px, py, pw, ph, ~0u), &error);
    int result = 0;
    if (reply && static_cast<size_t>(xcb_get_image_data_length(reply)) >= size) {
        copy_opaque(out, xcb_get_image_data(reply), size / 4);
        result = 2;
    }
    free(reply);
    free(error);
    return result;
}
