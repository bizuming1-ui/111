// qos.cpp — 自适应码率控制器（C++17，C ABI 导出给 Python ctypes）
//
// 输入每一帧的 发送耗时 / 字节数 / 是否成功 / 画面变化比例，
// 用 AIMD（加性增、乘性减）+ 延迟 EWMA 调整 JPEG 质量、目标帧率与缩放比例。
#include <algorithm>
#include <cmath>
#include <cstdint>

namespace {
class Controller {
public:
    Controller(double maxFps, double targetKbps) : maxFps_(std::max(1.0, maxFps)), budgetBytes_(targetKbps * 1000.0 / 8.0 / std::max(1.0, maxFps)) {
        fps_ = std::min(maxFps_, 8.0);
    }

    void update(double latencyMs, double bytes, bool ok, double dirtyRatio) {
        ewma_ = ewma_ == 0.0 ? latencyMs : 0.8 * ewma_ + 0.2 * latencyMs;
        const bool congested = !ok || ewma_ > 450.0 || bytes > budgetBytes_ * 3.0;
        if (congested) {
            quality_ = std::max(30.0, quality_ * 0.85);
            fps_ = std::max(1.0, fps_ * 0.75);
            if (++bad_ >= 3) scale_ = std::max(0.5, scale_ - 0.1);
        } else {
            bad_ = 0;
            if (ewma_ < 150.0) {
                quality_ = std::min(88.0, quality_ + 2.0);
                fps_ = std::min(maxFps_, fps_ + 0.5 + (dirtyRatio > 0.3 ? 0.5 : 0.0));
                if (quality_ > 80.0) scale_ = std::min(1.0, scale_ + 0.05);
            }
        }
    }

    int quality() const { return static_cast<int>(std::lround(quality_)); }
    double fps() const { return fps_; }
    double scale() const { return scale_; }
    double latency() const { return ewma_; }

private:
    double maxFps_;
    double budgetBytes_;
    double quality_ = 70.0;
    double fps_;
    double scale_ = 1.0;
    double ewma_ = 0.0;
    int bad_ = 0;
};
} // namespace

extern "C" {
void *qos_new(double max_fps, double target_kbps) { return new Controller(max_fps, target_kbps); }
void qos_free(void *q) { delete static_cast<Controller *>(q); }
void qos_update(void *q, double latency_ms, double bytes, int ok, double dirty_ratio) {
    static_cast<Controller *>(q)->update(latency_ms, bytes, ok != 0, dirty_ratio);
}
int qos_quality(void *q) { return static_cast<Controller *>(q)->quality(); }
double qos_fps(void *q) { return static_cast<Controller *>(q)->fps(); }
double qos_scale(void *q) { return static_cast<Controller *>(q)->scale(); }
double qos_latency(void *q) { return static_cast<Controller *>(q)->latency(); }
}
