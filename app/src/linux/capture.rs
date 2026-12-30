//! 截屏：X11 `GetImage`。Windows 版的 DXGI 相关接口在这里是等价的空实现。
use crate::win::{self, Frame, R};

pub fn force_gdi(_on: bool) {}

/// 没有“画面代号”：每次都重新抓取比较
pub fn poll() -> Option<u64> {
    None
}

pub fn screen() -> R<Frame> {
    win::capture(win::screen())
}
