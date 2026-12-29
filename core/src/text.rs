//! 按键、本地直达指令、记忆摘要、脱敏、边思考边执行。
use regex::Regex;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::LazyLock;

pub fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

/// 模型常把组合键拆成两项（["ctrl","l"]）；单独的修饰键并到下一项。
pub fn join_combos(keys: &[String]) -> Vec<String> {
    let list: Vec<&str> = keys.iter().map(|k| k.trim()).filter(|k| !k.is_empty()).collect();
    let mut out = Vec::new();
    let mut held = String::new();
    for (i, key) in list.iter().enumerate() {
        let k = key.to_lowercase();
        let next = list.get(i + 1);
        let modifier = matches!(k.as_str(), "ctrl" | "control" | "shift" | "alt")
            || (k == "win" && next.is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_alphabetic())));
        if modifier && next.is_some() {
            held.push_str(key);
            held.push('+');
            continue;
        }
        out.push(format!("{held}{key}"));
        held.clear();
    }
    out
}

pub fn virtual_key(name: &str) -> Option<u16> {
    Some(match name {
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "esc" | "escape" => 0x1B,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" => 0x2D,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "printscreen" => 0x2C,
        "capslock" => 0x14,
        "ctrl" | "control" => 0x11,
        "shift" => 0x10,
        "alt" => 0x12,
        "win" | "meta" | "cmd" => 0x5B,
        "apps" => 0x5D,
        "plus" | "=" => 0xBB,
        "minus" | "-" => 0xBD,
        "," => 0xBC,
        "." => 0xBE,
        "/" => 0xBF,
        ";" => 0xBA,
        "`" => 0xC0,
        "[" => 0xDB,
        "\\" => 0xDC,
        "]" => 0xDD,
        "'" => 0xDE,
        s if s.len() == 1 && s.chars().all(|c| c.is_ascii_alphanumeric()) => s.to_ascii_uppercase().as_bytes()[0] as u16,
        s => {
            let n: u16 = s.strip_prefix('f')?.parse().ok()?;
            if !(1..=24).contains(&n) {
                return None;
            }
            0x6F + n
        }
    })
}

pub fn is_extended(vk: u16) -> bool {
    matches!(vk, 0x2E | 0x2D | 0x26 | 0x28 | 0x25 | 0x27 | 0x24 | 0x23 | 0x21 | 0x22 | 0x5B | 0x5D)
}

pub fn key_codes(combo: &str) -> Result<Vec<u16>, String> {
    let mut c = combo.trim().to_lowercase();
    if c.ends_with("++") || c == "+" {
        c.pop();
        c.push_str("plus");
    }
    let mut codes = Vec::new();
    for part in c.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        codes.push(virtual_key(part).ok_or_else(|| format!("Unknown key: {part}"))?);
    }
    if codes.is_empty() { Err("Empty key combo".into()) } else { Ok(codes) }
}

static DESTRUCTIVE: LazyLock<Regex> = LazyLock::new(|| {
    // 原版用前后环视；这里用“非单词或连字符”边界做等价匹配
    Regex::new(r"(?i)(?:^|[^-\w])(?:Remove-Item|ri|rm|del|rmdir|rd|erase|format|Format-Volume|Clear-Disk|diskpart|shutdown|Stop-Computer|Restart-Computer|Remove-ItemProperty|Clear-RecycleBin|Remove-Partition|Initialize-Disk|Remove-LocalUser|Set-MpPreference|vssadmin|wbadmin|sdelete|fsutil|wmic|Clear-Content|Invoke-Expression|iex|cipher|takeown|icacls|Set-ExecutionPolicy|Stop-Process|taskkill|kill|spps|clc|Remove-[A-Za-z]+|Stop-Service|Disable-[A-Za-z]+|bcdedit|schtasks|DownloadString|EncodedCommand)(?:[^-\w]|$)|reg(?:\.exe)?\s+(?:delete|add)|net1?(?:\.exe)?\s+(?:user|localgroup|stop)|-Verb\s+RunAs|(?:\.|::)Delete\(").unwrap()
});

/// 返回需要确认的原因；None 表示可直接执行。
pub fn risk(name: &str, a: &Value, approval: &str, process: &str) -> Option<&'static str> {
    if matches!(name, "observe" | "zoom" | "wait" | "task_done" | "ask_user" | "list_windows" | "wait_for" | "load_skill" | "watch" | "recall" | "delegate") {
        return None;
    }
    let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("");
    if name == "run_powershell" {
        if DESTRUCTIVE.is_match(s("command")) {
            return Some("This command may delete or modify system data");
        }
        return (approval != "auto").then_some("Run PowerShell command");
    }
    if name == "press_keys" {
        let keys: Vec<String> = a.get("keys").and_then(Value::as_array).map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        let joined = join_combos(&keys).join(" ").to_lowercase().replace(' ', "");
        if joined.contains("shift+del") {
            return Some("Permanent delete");
        }
    }
    if approval == "strict" {
        return Some("Strict mode: every action needs approval");
    }
    if approval == "auto" {
        return None;
    }
    if a.get("sensitive").and_then(Value::as_bool) == Some(true) {
        return Some("The model marked this as sensitive");
    }
    static SCRIPT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(powershell|pwsh|\bcmd\b|regedit|\.(ps1|bat|cmd|vbs|reg|msi|scr|js)\b)").unwrap());
    if name == "open_app" && SCRIPT.is_match(&format!("{} {}", s("target"), s("arguments"))) {
        return Some("Launching a script or system tool");
    }
    if matches!(name, "type_text" | "press_keys") && matches!(process.to_lowercase().as_str(), "cmd" | "powershell" | "pwsh" | "windowsterminal" | "conhost" | "regedit") {
        return Some("Typing into a terminal or system tool");
    }
    None
}

pub fn protect(text: &str) -> String {
    static KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bsk-[A-Za-z0-9_\-]+(?:\.[A-Za-z0-9_\-]+)*").unwrap());
    KEY.replace_all(text, "sk-***").into_owned()
}

/// 整句就是一个确定动作时，本地直接执行。返回 (工具名, 参数)。
pub fn instant(task: &str) -> Option<(&'static str, Value)> {
    let text = task.trim().trim_end_matches(['。', '.', '!', '！', ' ']);
    let apps: &[(&str, &str)] = &[
        ("记事本", "notepad"), ("notepad", "notepad"), ("计算器", "calc"), ("calc", "calc"), ("calculator", "calc"),
        ("画图", "mspaint"), ("mspaint", "mspaint"), ("paint", "mspaint"), ("资源管理器", "explorer"), ("文件资源管理器", "explorer"),
        ("explorer", "explorer"), ("fileexplorer", "explorer"), ("任务管理器", "taskmgr"), ("taskmanager", "taskmgr"),
        ("设置", "ms-settings:"), ("windows设置", "ms-settings:"), ("settings", "ms-settings:"), ("edge", "msedge"), ("edge浏览器", "msedge"),
        ("浏览器", "msedge"), ("browser", "msedge"), ("控制面板", "control"), ("controlpanel", "control"), ("截图工具", "ms-screenclip:"),
        ("chrome", "chrome"), ("谷歌浏览器", "chrome"), ("回收站", "shell:RecycleBinFolder"), ("recyclebin", "shell:RecycleBinFolder"),
        ("下载", "shell:Downloads"), ("下载文件夹", "shell:Downloads"), ("downloads", "shell:Downloads"), ("应用商店", "ms-windows-store:"), ("时钟", "ms-clock:"),
    ];
    let combos: &[(&str, &str)] = &[
        ("复制", "ctrl+c"), ("粘贴", "ctrl+v"), ("全选", "ctrl+a"), ("撤销", "ctrl+z"), ("重做", "ctrl+y"), ("保存", "ctrl+s"), ("刷新", "f5"),
        ("刷新页面", "f5"), ("新建标签页", "ctrl+t"), ("关闭标签页", "ctrl+w"), ("关闭当前标签页", "ctrl+w"), ("关闭窗口", "alt+f4"),
        ("关闭当前窗口", "alt+f4"), ("最小化窗口", "win+down"), ("最小化当前窗口", "win+down"), ("切换窗口", "alt+tab"), ("返回上一页", "alt+left"),
        ("后退", "alt+left"), ("前进", "alt+right"), ("新建窗口", "ctrl+n"), ("查找", "ctrl+f"), ("回到顶部", "ctrl+home"), ("滚动到顶部", "ctrl+home"),
        ("到底部", "ctrl+end"), ("滚动到底部", "ctrl+end"), ("切换标签页", "ctrl+tab"), ("下一个标签页", "ctrl+tab"), ("上一个标签页", "ctrl+shift+tab"),
        ("恢复标签页", "ctrl+shift+t"), ("打开开始菜单", "win"), ("copy", "ctrl+c"), ("paste", "ctrl+v"), ("select all", "ctrl+a"), ("undo", "ctrl+z"),
        ("redo", "ctrl+y"), ("save", "ctrl+s"), ("refresh", "f5"), ("new tab", "ctrl+t"), ("close tab", "ctrl+w"), ("close window", "alt+f4"),
        ("minimize window", "win+down"), ("switch window", "alt+tab"), ("go back", "alt+left"), ("go forward", "alt+right"), ("new window", "ctrl+n"),
        ("find", "ctrl+f"), ("scroll to top", "ctrl+home"), ("scroll to bottom", "ctrl+end"), ("next tab", "ctrl+tab"), ("previous tab", "ctrl+shift+tab"),
        ("reopen tab", "ctrl+shift+t"), ("open start menu", "win"),
    ];
    let re = |p: &str| Regex::new(p).unwrap();
    if let Some(c) = re(r"(?i)^(?:请)?(?:帮我)?\s*(?:打开一下|打开|启动|open\s|launch\s)\s*(.+)$").captures(text) {
        let target = c[1].trim();
        let key = target.replace(char::is_whitespace, "").to_lowercase();
        if let Some((_, app)) = apps.iter().find(|a| a.0 == key) {
            return Some(("open_app", json!({ "target": app })));
        }
        if re(r"^https?://[A-Za-z0-9\-._~:/?#\[\]@!$&()*+,;=%]+$").is_match(target) {
            return Some(("open_app", json!({ "target": target })));
        }
        if re(r"(?i)^[a-z0-9-]+(\.[a-z0-9-]+)*\.(com|cn|org|net|io|ai|dev|edu|gov)(/[a-z0-9\-._~/?#=&%+]*)?$").is_match(target) {
            return Some(("open_app", json!({ "target": format!("https://{target}") })));
        }
        return None;
    }
    // 听写直达：必须带引号或冒号，避免把“输入框在哪”之类的话当成内容
    if let Some(c) = re(r#"(?is)^(?:请)?(?:帮我)?\s*(?:输入|键入|打字|type)\s*(?:[:：]\s*(.+)|[“"「](.+)[”"」])$"#).captures(task.trim()) {
        let content = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
        return Some(("type_text", json!({ "text": content })));
    }
    if let Some(c) = re(r"(?is)^(?:请)?(?:帮我)?\s*(?:记住|记一下|remember)\s*[:：,，]\s*(.+)$").captures(text) {
        return Some(("remember", json!({ "text": c[1].trim() })));
    }
    let bare = re(r"^(?:请)?(?:帮我)?\s*").replace(text, "").to_lowercase();
    // “再滚一下”沿用 AirCue 的续滚口令
    if let Some(c) = re(r"^(?:再|继续)?(?:向|往)?(下|上)(?:滚动|滚|翻)(?:一下|一点|一页|页)?$|^scroll (down|up)(?: a bit| more)?$").captures(&bare) {
        let down = c.get(1).is_some_and(|m| m.as_str() == "下") || c.get(2).is_some_and(|m| m.as_str() == "down");
        return Some(("scroll", json!({ "direction": if down { "down" } else { "up" }, "amount": 5 })));
    }
    if let Some((_, combo)) = combos.iter().find(|c| c.0 == bare) {
        let mut a = json!({ "keys": [combo] });
        if matches!(*combo, "alt+f4" | "ctrl+w") {
            a["sensitive"] = json!(true);
        }
        return Some(("press_keys", a));
    }
    if let Some(c) = re(r"(?i)^(?:按下|按|press\s)\s*([a-z0-9]+(?:\s*\+\s*[a-z0-9]+)*)$").captures(text) {
        let combo = c[1].replace(char::is_whitespace, "");
        key_codes(&combo).ok()?;
        let mut a = json!({ "keys": [combo] });
        if re(r"(?i)alt\+f4|(^|\+)del(ete)?$|^(ctrl|control)\+w$").is_match(&combo) {
            a["sensitive"] = json!(true);
        }
        return Some(("press_keys", a));
    }
    if re(r"(?i)^(?:显示桌面|最小化所有窗口|show desktop|minimize all( windows)?)$").is_match(text) {
        return Some(("press_keys", json!({ "keys": ["win+d"] })));
    }
    if re(r"(?i)^(?:最大化(?:当前)?窗口|maximize( the)?( current)? window)$").is_match(text) {
        return Some(("press_keys", json!({ "keys": ["win+up"] })));
    }
    if let Some(c) = re(r"(?i)^(?:(?:向|往)?(上|下)(?:滚动|翻页|滚)|(?:scroll|page) (up|down))$").captures(text) {
        let d = c.get(1).or(c.get(2)).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
        return Some(("scroll", json!({ "direction": if d == "上" || d == "up" { "up" } else { "down" } })));
    }
    None
}

/// 思考流中的 `@do` 行：只放行可逆的导航键与滚动。
pub fn inline_actions(buffer: &mut String) -> Vec<(String, String)> {
    let Some(end) = buffer.rfind('\n') else { return vec![] };
    let done: String = buffer.drain(..=end).collect();
    let re = Regex::new(r"^\s*@do\s+(press_keys|scroll)\s+(\{.*\})\s*$").unwrap();
    let allowed = ["left", "right", "up", "down", "pageup", "pagedown", "tab", "home", "end"];
    done.lines()
        .filter_map(|line| {
            let c = re.captures(line)?;
            let a: Value = serde_json::from_str(&c[2]).ok()?;
            let ok = if &c[1] == "press_keys" {
                a["keys"].as_array().is_some_and(|k| !k.is_empty() && k.iter().all(|k| k.as_str().is_some_and(|k| allowed.contains(&k))))
            } else {
                matches!(a["direction"].as_str(), Some("up" | "down" | "left" | "right")) && a.get("modifiers").is_none()
            };
            ok.then(|| (c[1].to_string(), c[2].to_string()))
        })
        .collect()
}

// 每次观察都要做摘要：正则只编译一次
static TREE_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^\[\d+\] (\w+) "(.+?)" @"#).unwrap());
static ELEMENT_INDEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[\d+\] ").unwrap());
static ELEMENT_AT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" @\(-?[\d.]+,-?[\d.]+\)").unwrap());
static IMPORTANT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#" value="| \(focused\)| \(password\)|^\[\d+\] (Text|DataItem) ".*\d"#).unwrap());

fn tree_keys(tree: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    TREE_KEY.captures_iter(tree).map(|c| format!("{} \"{}\"", &c[1], &c[2])).filter(|k| seen.insert(k.clone())).collect()
}

/// 旧观察压成带指针的摘要。
pub fn digest(tree: &str, previous: &str, id: usize) -> String {
    let header = cut(tree.lines().next().unwrap_or(""), 160);
    let (index, strip, important) = (&*ELEMENT_INDEX, &*ELEMENT_AT, &*IMPORTANT);
    let elements: Vec<&str> = tree.lines().filter(|l| index.is_match(l)).collect();
    let key: Vec<String> = elements.iter().filter(|l| important.is_match(l)).take(8).map(|l| cut(&strip.replace_all(&index.replace(l, ""), ""), 110)).collect();
    let mut text = format!("[Memory #M{id}] {header}, {} elements", elements.len());
    if !key.is_empty() {
        text += &format!("\nKey: {}", key.join("; "));
    }
    if !previous.is_empty() {
        let (before, now) = (tree_keys(previous), tree_keys(tree));
        let added: Vec<_> = now.iter().filter(|k| !before.contains(k)).take(6).cloned().collect();
        let gone: Vec<_> = before.iter().filter(|k| !now.contains(k)).take(4).cloned().collect();
        if !added.is_empty() {
            text += &format!("\nAdded: {}", added.join(", "));
        }
        if !gone.is_empty() {
            text += &format!("\nRemoved: {}", gone.join(", "));
        }
        if added.is_empty() && gone.is_empty() {
            text += "\nNo element changes since last observation";
        }
    }
    format!("{}\n(screenshot and full tree archived; call recall id={id} for details)", cut(&text, 900))
}

#[cfg(test)]
mod instant_extra_tests {
    use super::*;

    #[test]
    fn scroll_dictation_and_memory_run_locally() {
        assert_eq!(instant("再往下滚一下").unwrap().1["direction"], "down");
        assert_eq!(instant("scroll up").unwrap().1["direction"], "up");
        assert_eq!(instant("输入：你好，世界。").unwrap(), ("type_text", json!({ "text": "你好，世界。" })));
        assert_eq!(instant("type \"Hello.\"").unwrap().1["text"], "Hello.");
        assert_eq!(instant("记住：我常用的浏览器是 Edge").unwrap().0, "remember");
        assert!(instant("输入框在哪里").is_none());
        assert!(instant("记住密码那个框帮我勾上").is_none());
        assert!(instant("往下滚动到评论区然后点赞").is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_behaviours() {
        assert_eq!(join_combos(&["ctrl".into(), "l".into()]), ["ctrl+l"]);
        for c in ["vssadmin delete shadows", "net user x /add", "Start-Process pwsh -Verb RunAs", "Remove-Service x", "Stop-Service spooler", "Disable-NetAdapter *"] {
            assert!(risk("run_powershell", &json!({ "command": c }), "auto", "").is_some(), "{c}");
        }
        assert!(risk("run_powershell", &json!({ "command": "Get-ChildItem" }), "auto", "").is_none());
        assert_eq!(instant("打开一下记事本").unwrap().0, "open_app");
        assert_eq!(instant("最大化窗口").unwrap().1["keys"][0], "win+up");
        assert!(instant("打开 report.docx 然后打印").is_none());
        assert_eq!(protect("key sk-abcdefghijkl"), "key sk-***");
        assert_eq!(protect("sk-ws-H.RYxx.abc123 end."), "sk-*** end.");
    }
}
