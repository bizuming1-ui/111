//! 目标解析：把模型给出的“大概位置 + 想点什么”落到真实控件的可点位置上。
use crate::geom::{Point, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Element {
    pub id: u32,
    pub rect: Rect,
    pub name: String,
    pub role: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub focused: bool,
}

fn yes() -> bool {
    true
}

pub const ACTION_ROLES: &[&str] = &[
    "Button", "Edit", "ComboBox", "CheckBox", "RadioButton", "Hyperlink", "ListItem", "MenuItem", "TabItem",
    "TreeItem", "Slider", "SplitButton", "DataItem", "Document",
];

pub fn is_action(role: &str) -> bool {
    ACTION_ROLES.contains(&role)
}

/// 覆盖大片区域的容器不参与吸附判断。
fn is_container(e: &Element, screen_h: i32) -> bool {
    e.role == "Document" || e.role == "Text" || e.rect.h > screen_h / 2
}

/// 超过上限时按价值挑选：焦点 > 主控件 > 链接/列表项 > 禁用 > 纯文字；保持文档顺序。
pub fn select_candidates(items: &[Element], limit: usize) -> (Vec<usize>, bool) {
    let tier = |e: &Element| -> u8 {
        if !is_action(&e.role) {
            4
        } else if e.focused {
            0
        } else if !e.enabled {
            3
        } else if matches!(e.role.as_str(), "Button" | "Edit" | "ComboBox" | "CheckBox" | "RadioButton" | "TabItem" | "MenuItem" | "SplitButton" | "Slider") {
            1
        } else {
            2
        }
    };
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| tier(&items[i]));
    let overflow = order.len() > limit;
    order.truncate(limit);
    order.sort_unstable();
    (order, overflow)
}

fn normalize(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// 目标描述与控件名称的匹配度 0..1。
pub fn name_score(target: &str, name: &str) -> f64 {
    let (t, n) = (normalize(target), normalize(name));
    if t.is_empty() || n.is_empty() {
        return 0.0;
    }
    if t == n {
        return 1.0;
    }
    // 去掉常见的泛称后再比一次
    let mut core = t.clone();
    for w in ["button", "icon", "link", "tab", "menu", "item", "checkbox", "field", "box", "the", "按钮", "图标", "链接", "选项", "输入框"] {
        core = core.replace(w, "");
    }
    if !core.is_empty() && core == n {
        return 0.95;
    }
    let (long, short) = if t.chars().count() >= n.chars().count() { (&t, &n) } else { (&n, &t) };
    let ratio = short.chars().count() as f64 / long.chars().count() as f64;
    if long.contains(short.as_str()) && (short.chars().count() >= 2) {
        return 0.55 + 0.4 * ratio;
    }
    0.0
}

/// 翻译官只给出控件文字时，找到本次控件树里唯一对应的控件编号；有重名或不确定就返回 None。
pub fn find_label(label: &str, elements: &[Element]) -> Option<u32> {
    let mut best: Option<(u32, f64)> = None;
    let mut tied = false;
    for e in elements.iter().filter(|e| is_action(&e.role) && e.enabled) {
        let score = name_score(label, &e.name);
        if score < 0.9 {
            continue;
        }
        match best {
            Some((_, s)) if score < s => {}
            Some((_, s)) if score == s => tied = true,
            _ => {
                best = Some((e.id, score));
                tied = false;
            }
        }
    }
    best.filter(|_| !tied).map(|b| b.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// 原坐标已在控件内部
    Inside,
    /// 原坐标贴着控件边缘，收进内部
    Inset,
    /// 按目标名称匹配到控件
    Semantic,
    /// 偏出几像素，吸附到紧邻小控件
    Snapped,
    /// 没有可依据的控件
    Raw,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Resolution {
    pub point: Point,
    pub element: Option<u32>,
    pub how: How,
}

/// 控件内最合适的落点：普通控件取中心，很宽/很高的控件保留模型意图（收进内部）。
pub fn aim_in(rect: Rect, hint: Point) -> Point {
    if rect.w <= 240 && rect.h <= 80 { rect.center() } else { rect.inset_point(hint, 6) }
}

pub fn resolve(p: Point, target: Option<&str>, elements: &[Element], screen_h: i32) -> Resolution {
    let reach = (screen_h / 108).max(10) as f64;
    let wide = (screen_h / 16).max(48) as f64;
    let usable = |e: &&Element| is_action(&e.role) && e.enabled && e.rect.w > 1 && e.rect.h > 1 && !is_container(e, screen_h);
    // 1. 名称匹配：同名控件里离模型坐标最近的那个
    if let Some(t) = target.filter(|t| !t.trim().is_empty()) {
        let best = elements
            .iter()
            .filter(usable)
            .filter_map(|e| {
                let s = name_score(t, &e.name);
                let g = e.rect.gap(p);
                (s >= 0.7 && g <= wide).then_some((e, s - g / wide * 0.25))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((e, _)) = best {
            // 模型坐标已经落在另一个同样匹配的控件里时，以坐标为准
            let inside_other = elements.iter().filter(usable).any(|o| o.id != e.id && o.rect.contains(p) && name_score(t, &o.name) >= name_score(t, &e.name));
            if !inside_other {
                let point = if e.rect.contains(p) { e.rect.inset_point(p, 3) } else { aim_in(e.rect, p) };
                let how = if e.rect.contains(p) && point == p { How::Inside } else { How::Semantic };
                return Resolution { point, element: Some(e.id), how };
            }
        }
    }
    // 2. 落在控件内部：取最小的那个，贴边时收进去
    if let Some(e) = elements.iter().filter(usable).filter(|e| e.rect.contains(p)).min_by_key(|e| e.rect.area()) {
        let point = if matches!(e.role.as_str(), "Edit" | "Slider") { p } else { e.rect.inset_point(p, 3) };
        return Resolution { point, element: Some(e.id), how: if point == p { How::Inside } else { How::Inset } };
    }
    // 3. 偏出几像素
    let near = elements
        .iter()
        .filter(usable)
        .filter(|e| e.rect.w <= 240 && e.rect.h <= 80 && !matches!(e.role.as_str(), "Edit" | "Slider"))
        .map(|e| (e, e.rect.gap(p)))
        .filter(|(_, g)| *g <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((e, _)) = near {
        return Resolution { point: e.rect.center(), element: Some(e.id), how: How::Snapped };
    }
    Resolution { point: p, element: None, how: How::Raw }
}

/// 原版 Find-NimbusSnapElement 的等价实现（仅用于基准对比）。
pub fn legacy_resolve(p: Point, elements: &[Element], screen_h: i32) -> Point {
    let reach = (screen_h / 108).max(10) as f64;
    let mut best: Option<(&Element, f64)> = None;
    for e in elements.iter().filter(|e| is_action(&e.role) && e.role != "Document") {
        let c = e.rect.center();
        let dx = ((p.x - c.x).abs() as f64 - e.rect.w as f64 / 2.0).max(0.0);
        let dy = ((p.y - c.y).abs() as f64 - e.rect.h as f64 / 2.0).max(0.0);
        if dx == 0.0 && dy == 0.0 {
            return p;
        }
        if e.rect.w > 240 || e.rect.h > 80 || matches!(e.role.as_str(), "Edit" | "Slider") {
            continue;
        }
        let g = (dx * dx + dy * dy).sqrt();
        if g <= reach && best.is_none_or(|b| g < b.1) {
            best = Some((e, g));
        }
    }
    best.map_or(p, |b| b.0.rect.center())
}

/// 控件中心被遮挡时依次尝试的备用落点。
pub fn probe_points(rect: Rect) -> Vec<Point> {
    let at = |fx: f64, fy: f64| Point { x: rect.x + (rect.w as f64 * fx) as i32, y: rect.y + (rect.h as f64 * fy) as i32 };
    vec![at(0.5, 0.5), at(0.25, 0.5), at(0.75, 0.5), at(0.5, 0.25), at(0.5, 0.75), at(0.15, 0.2), at(0.85, 0.8)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: u32, name: &str, x: i32, y: i32, w: i32, h: i32) -> Element {
        Element { id, rect: Rect::new(x, y, w, h), name: name.into(), role: "Button".into(), enabled: true, focused: false }
    }

    #[test]
    fn name_beats_a_wrong_neighbour() {
        let els = [el(1, "Delete", 100, 100, 60, 24), el(2, "Save", 164, 100, 60, 24)];
        // 模型想点 Save，坐标却偏进了 Delete
        let r = resolve(Point { x: 157, y: 112 }, Some("Save button"), &els, 1080);
        assert_eq!(r.element, Some(2));
        assert_eq!(legacy_resolve(Point { x: 157, y: 112 }, &els, 1080), Point { x: 157, y: 112 });
    }

    #[test]
    fn edge_points_move_inside() {
        let els = [el(1, "OK", 100, 100, 40, 20)];
        let r = resolve(Point { x: 100, y: 119 }, None, &els, 1080);
        assert!(els[0].rect.inset_point(r.point, 3) == r.point);
    }

    #[test]
    fn far_points_stay() {
        let els = [el(1, "OK", 100, 100, 40, 20)];
        assert_eq!(resolve(Point { x: 600, y: 600 }, Some("canvas spot"), &els, 1080).how, How::Raw);
    }
}

#[cfg(test)]
mod label_tests {
    use super::*;

    #[test]
    fn next_target_label_maps_to_exactly_one_control() {
        let e = |id, name: &str, role: &str| Element { id, rect: Rect::new(0, id as i32 * 30, 80, 24), name: name.into(), role: role.into(), enabled: true, focused: false };
        let list = [e(1, "Save", "Button"), e(2, "Save as", "Button"), e(3, "Open", "Button"), e(4, "Open", "Button"), e(5, "Title", "Text")];
        assert_eq!(find_label("Save", &list), Some(1));
        assert_eq!(find_label("Save button", &list), Some(1));
        assert_eq!(find_label("Open", &list), None, "duplicate names are ambiguous");
        assert_eq!(find_label("Title", &list), None, "plain text is not clickable");
        assert_eq!(find_label("Quit", &list), None);
    }
}
