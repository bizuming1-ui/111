//! Linux 版“控件树”：窗口标题 + 后台 OCR 得到的屏幕文字行。
//! 文字行让“按钮名像删除 / 支付就确认”的安全检查在没有无障碍接口时照样生效，且不增加点击延迟。
use crate::win::{self, R};
use nimbus_core::geom::{Point, Rect};
use nimbus_core::target::Element;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

type Lines = Arc<(Mutex<Option<Vec<Element>>>, Condvar)>;

pub struct Ui;

#[derive(Clone)]
pub struct Node {
    pub el: Element,
}

#[derive(Default, Clone)]
pub struct Tree {
    pub window: isize,
    pub nodes: Vec<Node>,
    pub text: String,
    screen_text: Option<Lines>,
}

impl Tree {
    pub fn elements(&self) -> Vec<Element> {
        let Some(lines) = &self.screen_text else { return Vec::new() };
        let guard = lines.0.lock().unwrap();
        // OCR 通常早于模型回复完成；偶尔没好时最多等 4 s（安全审查宁可稍等也不漏判）
        let (guard, _) = lines.1.wait_timeout_while(guard, Duration::from_millis(4000), |v| v.is_none()).unwrap();
        guard.clone().unwrap_or_default()
    }
    pub fn get(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.el.id == id)
    }
}

impl Ui {
    pub fn new() -> Self {
        Ui
    }

    pub fn read(&self, window: &win::Window, _limit: usize) -> Tree {
        let text = format!("Active window: \"{}\" [{}]\n(no accessibility element numbers on Linux; give coordinates from the screenshot)", window.title, win::process_name(window.pid));
        let shared: Lines = Default::default();
        let out = shared.clone();
        std::thread::spawn(move || {
            let screen = win::screen();
            let elements = win::capture(screen).ok().and_then(|f| crate::ocr::recognize(&f, screen, 2)).unwrap_or_default();
            let elements = elements
                .into_iter()
                .filter_map(|words| {
                    let rect = words.iter().map(|w| w.1).reduce(|a, b| {
                        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                        Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
                    })?;
                    // 按钮的可点区域比文字大一圈
                    let rect = Rect::new(rect.x - 8, rect.y - 6, rect.w + 16, rect.h + 12);
                    let name = words.into_iter().map(|w| w.0).collect::<Vec<_>>().join(" ");
                    Some(Element { id: 0, rect, name, role: "Text".into(), enabled: true, focused: false })
                })
                .collect();
            *out.0.lock().unwrap() = Some(elements);
            out.1.notify_all();
        });
        Tree { window: window.handle, nodes: Vec::new(), text, screen_text: Some(shared) }
    }

    pub fn live_point(&self, node: &Node) -> R<(Point, String, bool)> {
        Ok((node.el.rect.center(), String::new(), false))
    }

    pub fn live_rect(&self, _node: &Node) -> Option<Rect> {
        None
    }

    pub fn element_at(&self, _p: Point) -> Option<Element> {
        None
    }
}
