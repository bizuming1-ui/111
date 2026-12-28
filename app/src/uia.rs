//! UI Automation：一次缓存读取整棵可见控件树；点击前读实时位置、可点击点、遮挡检查。
use crate::win::{self, R};
use nimbus_core::geom::{Point, Rect};
use nimbus_core::target::{Element, is_action, probe_points, select_candidates};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

pub struct Ui {
    auto: Option<IUIAutomation>,
}

#[derive(Clone)]
pub struct Node {
    pub el: Element,
    source: Option<IUIAutomationElement>,
    value: String,
    password: bool,
}

#[derive(Default, Clone)]
pub struct Tree {
    pub window: isize,
    pub nodes: Vec<Node>,
    pub text: String,
}

impl Tree {
    pub fn elements(&self) -> Vec<Element> {
        self.nodes.iter().map(|n| n.el.clone()).collect()
    }
    pub fn get(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.el.id == id)
    }
}

#[allow(non_upper_case_globals)]
fn role_name(t: UIA_CONTROLTYPE_ID) -> Option<&'static str> {
    Some(match t {
        UIA_ButtonControlTypeId => "Button",
        UIA_EditControlTypeId => "Edit",
        UIA_ComboBoxControlTypeId => "ComboBox",
        UIA_CheckBoxControlTypeId => "CheckBox",
        UIA_RadioButtonControlTypeId => "RadioButton",
        UIA_HyperlinkControlTypeId => "Hyperlink",
        UIA_ListItemControlTypeId => "ListItem",
        UIA_MenuItemControlTypeId => "MenuItem",
        UIA_TabItemControlTypeId => "TabItem",
        UIA_TreeItemControlTypeId => "TreeItem",
        UIA_SliderControlTypeId => "Slider",
        UIA_SplitButtonControlTypeId => "SplitButton",
        UIA_DataItemControlTypeId => "DataItem",
        UIA_DocumentControlTypeId => "Document",
        UIA_TextControlTypeId => "Text",
        _ => return None,
    })
}

fn clean(s: String) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Ui {
    /// 每个使用线程各自创建。无障碍组件不可用时退化为纯视觉。
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            Self { auto: CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok() }
        }
    }

    pub fn read(&self, window: &win::Window, limit: usize) -> Tree {
        let screen = win::screen();
        let mut tree = Tree { window: window.handle, ..Default::default() };
        let mut lines = vec![format!("Active window: \"{}\" [{}]", window.title, win::process_name(window.pid))];
        // 无障碍接口读不到可操作控件或直接报错时（老式程序、组件缺失），枚举 Win32 子控件
        let collected = match self.collect(window.handle) {
            Ok((found, truncated)) if found.iter().any(|n| is_action(&n.el.role)) => Ok((found, truncated)),
            other => {
                let fallback = win32_controls(window.handle);
                if fallback.is_empty() { other } else { Ok((fallback, false)) }
            }
        };
        match collected {
            Ok((found, truncated)) => {
                let elements: Vec<Element> = found.iter().map(|n| n.el.clone()).collect();
                let (keep, overflow) = select_candidates(&elements, limit);
                for (index, i) in keep.iter().enumerate() {
                    let mut node = found[*i].clone();
                    node.el.id = index as u32 + 1;
                    let (nx, ny) = win::space().from_screen(screen, node.el.rect.center());
                    let mut line = format!("[{}] {} \"{}\" @({},{})", node.el.id, node.el.role, nimbus_core::text::cut(&node.el.name, 80), nx.round(), ny.round());
                    if !node.value.is_empty() && !node.password {
                        line += &format!(" value=\"{}\"", nimbus_core::text::cut(&node.value, 120));
                    }
                    if node.password {
                        line += " (password)";
                    }
                    if node.el.focused {
                        line += " (focused)";
                    }
                    if !node.el.enabled {
                        line += " (disabled)";
                    }
                    lines.push(line);
                    tree.nodes.push(node);
                }
                if overflow || truncated {
                    lines.push("…(too many elements, truncated; scroll or use the screenshot)".into());
                }
            }
            Err(e) => lines.push(format!("(cannot read accessibility tree: {e}; rely on the screenshot)")),
        }
        tree.text = lines.join("\n");
        tree
    }

    fn collect(&self, window: isize) -> windows::core::Result<(Vec<Node>, bool)> {
        let Some(auto) = &self.auto else { return Ok((vec![], false)) };
        unsafe {
            let root = auto.ElementFromHandle(win::hwnd(window))?;
            let cache = auto.CreateCacheRequest()?;
            for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsEnabledPropertyId, UIA_IsPasswordPropertyId, UIA_HasKeyboardFocusPropertyId, UIA_ValueValuePropertyId, UIA_IsOffscreenPropertyId] {
                cache.AddProperty(p)?;
            }
            cache.AddPattern(UIA_ValuePatternId)?;
            // 在目标进程侧过滤屏外元素，大页面读取明显更快
            let onscreen = auto.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
            let condition = auto.CreateAndCondition(&onscreen, &auto.ControlViewCondition()?)?;
            let found = root.FindAllBuildCache(TreeScope_Descendants, &condition, &cache)?;
            let screen = win::screen();
            let mut nodes = Vec::new();
            let count = found.Length()?;
            for i in 0..count {
                if nodes.len() >= 3000 {
                    return Ok((nodes, true));
                }
                let Ok(el) = found.GetElement(i) else { continue };
                let Some(role) = el.CachedControlType().ok().and_then(role_name) else { continue };
                let name = clean(el.CachedName().map(|b| b.to_string()).unwrap_or_default());
                if !is_action(role) && name.is_empty() {
                    continue;
                }
                let Ok(r) = el.CachedBoundingRectangle() else { continue };
                let rect = Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
                if rect.w < 2 || rect.h < 2 || !screen.contains(rect.center()) {
                    continue;
                }
                let password = el.CachedIsPassword().map(|b| b.as_bool()).unwrap_or(false);
                let value = if matches!(role, "Edit" | "ComboBox" | "Document") && !password {
                    el.GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok().and_then(|p| p.CachedValue().ok()).map(|v| clean(v.to_string())).unwrap_or_default()
                } else {
                    String::new()
                };
                nodes.push(Node {
                    el: Element {
                        id: 0,
                        rect,
                        name,
                        role: role.into(),
                        enabled: el.CachedIsEnabled().map(|b| b.as_bool()).unwrap_or(true),
                        focused: el.CachedHasKeyboardFocus().map(|b| b.as_bool()).unwrap_or(false),
                    },
                    source: Some(el),
                    value,
                    password,
                });
            }
            Ok((nodes, false))
        }
    }

    /// 点击前读取元素实时位置；优先系统给出的可点击点，并确认落点没有被别的东西盖住。
    /// 返回 (落点, 提示, 是否已确认为实时位置)。读不到实时信息时第三项为 false，调用方必须先做画面复核。
    pub fn live_point(&self, node: &Node) -> R<(Point, String, bool)> {
        let cached = node.el.rect.center();
        let Some(source) = &node.source else { return Ok((cached, String::new(), false)) };
        unsafe {
            let (Ok(r), Ok(name)) = (source.CurrentBoundingRectangle(), source.CurrentName()) else { return Ok((cached, String::new(), false)) };
            let rect = Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
            if rect.w < 2 || rect.h < 2 || clean(name.to_string()) != node.el.name {
                return Ok((cached, String::new(), false));
            }
            if !win::screen().contains(rect.center()) {
                return Err(format!("Element '{}' moved off screen; retry from the new observation", node.el.name));
            }
            let Some(auto) = &self.auto else { return Ok((rect.center(), String::new(), true)) };
            let mut candidates = Vec::new();
            let mut p = POINT::default();
            if source.GetClickablePoint(&mut p).map(|b| b.as_bool()).unwrap_or(false) && rect.contains(Point { x: p.x, y: p.y }) {
                candidates.push(Point { x: p.x, y: p.y });
            }
            candidates.extend(probe_points(rect));
            let walker = auto.RawViewWalker().ok();
            for c in &candidates {
                let Ok(hit) = auto.ElementFromPoint(POINT { x: c.x, y: c.y }) else { return Ok((candidates[0], String::new(), true)) };
                // 命中元素或其祖先就是目标 → 没被遮挡
                let mut current = Some(hit);
                for _ in 0..8 {
                    let Some(e) = current else { break };
                    if auto.CompareElements(&e, source).map(|b| b.as_bool()).unwrap_or(false) {
                        return Ok((*c, String::new(), true));
                    }
                    current = walker.as_ref().and_then(|w| w.GetParentElement(&e).ok());
                }
            }
            Ok((candidates[0], " (note: the element may be covered by something else; verify the result)".into(), true))
        }
    }

    /// 控件此刻的矩形（屏幕像素）。读不到返回 None。
    pub fn live_rect(&self, node: &Node) -> Option<Rect> {
        let r = unsafe { node.source.as_ref()?.CurrentBoundingRectangle().ok()? };
        Some(Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top))
    }

    /// 坐标处的实际控件（即使它没进控件树，例如列表被截断时）。
    pub fn element_at(&self, p: Point) -> Option<Element> {
        let auto = self.auto.as_ref()?;
        unsafe {
            let el = auto.ElementFromPoint(POINT { x: p.x, y: p.y }).ok()?;
            let role = role_name(el.CurrentControlType().ok()?)?;
            let r = el.CurrentBoundingRectangle().ok()?;
            Some(Element {
                id: 0,
                rect: Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top),
                name: clean(el.CurrentName().map(|b| b.to_string()).unwrap_or_default()),
                role: role.into(),
                enabled: el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true),
                focused: false,
            })
        }
    }
}

fn win32_controls(window: isize) -> Vec<Node> {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::BOOL;
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(l.0 as *mut Vec<Node>);
            let mut class = [0u16; 64];
            let n = GetClassNameW(h, &mut class).max(0) as usize;
            let class = String::from_utf16_lossy(&class[..n]).to_lowercase();
            let style = GetWindowLongW(h, GWL_STYLE) as u32 & 0xF;
            let role = match class.as_str() {
                "button" => match style { 2 | 3 | 5 | 6 => "CheckBox", 4 | 9 => "RadioButton", 7 => "", _ => "Button" },
                "edit" | "richedit20w" | "richedit50w" => "Edit",
                "combobox" => "ComboBox",
                _ => "",
            };
            let mut r = RECT::default();
            if !role.is_empty() && IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && list.len() < 500 {
                let w = win::describe(h);
                let rect = Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
                if win::screen().contains(rect.center()) {
                    let el = Element { id: 0, rect, name: clean(w.title.replace('&', "")), role: role.into(), enabled: windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h).as_bool(), focused: false };
                    list.push(Node { el, source: None, value: String::new(), password: GetWindowLongW(h, GWL_STYLE) & 0x20 != 0 && role == "Edit" });
                }
            }
            true.into()
        }
    }
    let mut list: Vec<Node> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(Some(win::hwnd(window)), Some(each), LPARAM(&mut list as *mut _ as isize));
    }
    list
}
