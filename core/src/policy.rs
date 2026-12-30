//! 卡死检测（移植自 Guard.psm1）。
use regex::Regex;
use std::sync::LazyLock;

#[derive(Default)]
pub struct Guard {
    history: Vec<(String, String, f64)>,
    strikes: u32,
    clean: u32,
}

#[derive(Debug, PartialEq)]
pub struct Stall {
    pub kind: &'static str,
    pub level: &'static str,
    pub tool: String,
}

// 正则只编译一次（卡死检测每步都要比较三次观察）
static FRAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)\r?\n#frame\d+$").unwrap());
static CLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{1,2}:\d{2}(:\d{2})?\b").unwrap());

fn fingerprint(obs: &str) -> String {
    let a = FRAME.replace_all(obs, "").into_owned();
    CLOCK.replace_all(&a, "<time>").into_owned()
}

fn still(prev: &(String, String, f64), cur: &(String, String, f64)) -> bool {
    if cur.2 < 0.0 {
        prev.1 == cur.1
    } else if cur.2 <= 0.0002 {
        true
    } else if cur.2 >= 0.02 {
        false
    } else {
        fingerprint(&prev.1) == fingerprint(&cur.1)
    }
}

impl Guard {
    fn detect(&mut self, kind: &'static str, tool: &str) -> Option<Stall> {
        self.clean = 0;
        self.strikes += 1;
        let level = match self.strikes {
            1 => "hint",
            2 => "disable",
            _ => "abort",
        };
        Some(Stall { kind, level, tool: tool.into() })
    }

    pub fn step(&mut self, tool: &str, args: &str, observation: &str, ratio: f64) -> Option<Stall> {
        if matches!(tool, "wait" | "wait_for" | "watch" | "observe" | "zoom") {
            return None;
        }
        self.history.push((format!("{tool} {args}"), observation.to_string(), ratio));
        if self.history.len() > 8 {
            self.history.remove(0);
        }
        let n = self.history.len();
        if n >= 3 {
            let (a, b, c) = (&self.history[n - 3], &self.history[n - 2], &self.history[n - 1]);
            let same = a.0 == b.0 && b.0 == c.0;
            let quiet = !c.1.is_empty() && still(a, b) && still(b, c);
            let pingpong = c.0 == a.0 && c.0 != b.0 && c.1 == a.1 && c.1 != b.1;
            if same && (quiet || !matches!(tool, "scroll" | "press_keys")) {
                return self.detect("repeat", tool);
            }
            if pingpong {
                return self.detect("pingpong", tool);
            }
            if quiet {
                return self.detect("noop", tool);
            }
        }
        self.clean += 1;
        if self.clean >= 3 {
            self.strikes = 0;
        }
        None
    }

    pub fn hint(found: &Stall) -> String {
        let what = match found.kind {
            "repeat" => "The same action was repeated several times",
            "pingpong" => "You are switching back and forth between two states",
            _ => "The UI has not changed for several steps",
        };
        let advice = match found.level {
            "hint" => "Try another way: a different element, a shortcut, zoom for a closer look, or ask_user.".to_string(),
            "disable" => format!("Stop calling {} that way; use a completely different route (shortcut, open_app, a shell command).", found.tool),
            _ => "Still no progress: explain with ask_user now, or report failure honestly with task_done.".to_string(),
        };
        format!("[Hint] {what}. {advice}")
    }
}

/// 停滞落点（移植自 AirCue 的 ProgressGuard）：点了没有任何反应的位置，原样再点会先拦一次。
#[derive(Default)]
pub struct Stagnant {
    spots: Vec<(i32, i32, bool)>,
}

impl Stagnant {
    const NEAR: i32 = 8;

    /// 记录一次“点击后画面毫无变化”
    pub fn dead(&mut self, x: i32, y: i32) {
        self.spots.retain(|s| (s.0 - x).abs() > Self::NEAR || (s.1 - y).abs() > Self::NEAR);
        self.spots.push((x, y, false));
        if self.spots.len() > 6 {
            self.spots.remove(0);
        }
    }

    /// 最近是否出现过点了没反应
    pub fn any(&self) -> bool {
        !self.spots.is_empty()
    }

    /// 画面发生了变化：旧结论作废
    pub fn clear(&mut self) {
        self.spots.clear();
    }

    /// 每个停滞点只拦一次：模型看到提示后仍坚持再点就放行，不会把它锁死。
    pub fn intercept(&mut self, x: i32, y: i32) -> bool {
        match self.spots.iter_mut().find(|s| (s.0 - x).abs() <= Self::NEAR && (s.1 - y).abs() <= Self::NEAR && !s.2) {
            Some(s) => {
                s.2 = true;
                true
            }
            None => false,
        }
    }
}

/// 是否要为这次点击额外请求一次模型“放大二次指认”（约 1–3 秒，且有把正确落点改偏的风险）。
/// `max` 档按原行为每次复核；`auto` 档只在控件认不出、且刚出现过点击无反应时复核。
pub fn should_refine(precision: &str, resolved: bool, recent_dead_click: bool) -> bool {
    match precision {
        "max" => true,
        "off" => false,
        _ => !resolved && recent_dead_click,
    }
}

/// 设置版本
pub const CONFIG_VERSION: i64 = 6;

/// 一次性升级旧设置（升级后在设置里手动改回会被保留）：
/// v2：`deliberate`（每次点击 0.2–0.9 秒移动 + 至少 0.5 秒等待）改为 `fast`；
/// v3：换用千问 GUI-Plus，它按 0-1000 归一化坐标输出；旧模型校准出的像素坐标系作废。
/// v4：换用 qwen3.8-flash。旧模型校准的坐标系作废；仍是旧默认值的思考档、输出上限、历史截图数改用新默认。
/// v5：换用 DeepSeek-V4.1-Flash-1214。坐标系重新按 0-1000；仍是旧默认值的历史截图数与画质改用新默认。
/// v6：历史窗口步长改为 4，历史截图默认 4 → 3（单次请求最多仍是 6 张，缓存重算更少）。
pub fn migrate_config(saved: &mut serde_json::Map<String, serde_json::Value>) {
    let version = saved.get("configVersion").and_then(serde_json::Value::as_i64).unwrap_or(1);
    if version >= CONFIG_VERSION {
        return;
    }
    if version < 5 {
        saved.remove("coordSpace");
    }
    if version < 2 && saved.get("speed").and_then(serde_json::Value::as_str) == Some("deliberate") {
        saved.remove("speed");
    }
    if version < 4 {
        // 设置页保存时会把默认值一起写盘；只清掉和旧默认完全相同的值，用户改过的保留
        if saved.get("thinking").and_then(serde_json::Value::as_str) == Some("auto") {
            saved.remove("thinking");
        }
        for (key, old) in [("maxTokens", 1024), ("historyImages", 2)] {
            if saved.get(key).and_then(serde_json::Value::as_i64) == Some(old) {
                saved.remove(key);
            }
        }
    }
    if version < 5 {
        for (key, old) in [("historyImages", 3), ("imageQuality", 80), ("maxTokens", 4096)] {
            if saved.get(key).and_then(serde_json::Value::as_i64) == Some(old) {
                saved.remove(key);
            }
        }
    }
    if version < 6 && saved.get("historyImages").and_then(serde_json::Value::as_i64) == Some(4) {
        saved.remove("historyImages");
    }
    saved.insert("configVersion".into(), CONFIG_VERSION.into());
}

#[cfg(test)]
mod upgrade_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn migrates_once_and_keeps_later_choices() {
        let mut m = json!({ "coordSpace": "pixel", "speed": "deliberate", "approval": "auto" }).as_object().unwrap().clone();
        migrate_config(&mut m);
        assert_eq!(serde_json::Value::Object(m.clone()), json!({ "approval": "auto", "configVersion": 6 }));
        // 从 v2 升级只清坐标系，保留用户后来选的速度
        let mut v2 = json!({ "configVersion": 2, "coordSpace": "pixel", "speed": "deliberate" }).as_object().unwrap().clone();
        migrate_config(&mut v2);
        assert_eq!(serde_json::Value::Object(v2), json!({ "configVersion": 6, "speed": "deliberate" }));
        // 从 GUI-Plus 版升级：旧默认值换新，手动改过的保留
        let mut v3 = json!({ "configVersion": 3, "thinking": "auto", "maxTokens": 1024, "historyImages": 4 }).as_object().unwrap().clone();
        migrate_config(&mut v3);
        assert_eq!(serde_json::Value::Object(v3), json!({ "configVersion": 6 }));
        let mut v5 = json!({ "configVersion": 5, "historyImages": 5, "coordSpace": "pixel" }).as_object().unwrap().clone();
        migrate_config(&mut v5);
        assert_eq!(serde_json::Value::Object(v5), json!({ "configVersion": 6, "historyImages": 5, "coordSpace": "pixel" }));
        m.insert("speed".into(), json!("deliberate"));
        migrate_config(&mut m);
        assert_eq!(m["speed"], "deliberate");
        assert!(!should_refine("auto", false, false) && should_refine("auto", false, true) && should_refine("max", true, false));
    }
}

#[cfg(test)]
mod stagnant_tests {
    use super::*;

    #[test]
    fn dead_spot_is_intercepted_once() {
        let mut s = Stagnant::default();
        s.dead(100, 100);
        assert!(!s.intercept(200, 100));
        assert!(s.intercept(103, 97));
        assert!(!s.intercept(100, 100));
        s.dead(5, 5);
        s.clear();
        assert!(!s.intercept(5, 5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escalates() {
        let mut g = Guard::default();
        let levels: Vec<_> = (0..5).filter_map(|_| g.step("click", "x", "same", -1.0).map(|s| s.level)).collect();
        assert_eq!(levels, ["hint", "disable", "abort"]);
        let mut g = Guard::default();
        assert!((0..4).all(|i| g.step("scroll", "down", &format!("page{i}"), -1.0).is_none()));
    }
}
