//! 卡死检测（移植自 Guard.psm1）。
use regex::Regex;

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

fn fingerprint(obs: &str) -> String {
    let a = Regex::new(r"(?m)\r?\n#frame\d+$").unwrap().replace_all(obs, "").into_owned();
    Regex::new(r"\b\d{1,2}:\d{2}(:\d{2})?\b").unwrap().replace_all(&a, "<time>").into_owned()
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
            "disable" => format!("Stop calling {} that way; use a completely different route (shortcut, open_app, run_powershell).", found.tool),
            _ => "Still no progress: explain with ask_user now, or report failure honestly with task_done.".to_string(),
        };
        format!("[Hint] {what}. {advice}")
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
