//! 本地安全内核（移植自 AirCue 的 Rust 安全核心，按 Windows 改写）。
//! 模型说什么都不能放宽这里的结论；Windows 程序与浏览器模拟器共用。
use crate::text;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    /// 需要用户点确认
    Confirm(&'static str),
    /// 直接拒绝，任何确认档位都不放行
    Block(&'static str),
}

/// 零宽字符、变体选择符、双向控制符：常被用来绕过关键字匹配。
fn invisible(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}'..='\u{1160}' | '\u{17B4}'..='\u{17B5}' | '\u{180B}'..='\u{180E}'
        | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{E0100}'..='\u{E01EF}')
}

/// 去掉隐形字符、合并空白、转小写
pub fn clean(s: &str) -> String {
    s.chars().filter(|c| !invisible(*c)).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// 磁盘根、系统目录、用户主目录：对它们递归删除视为毁灭级
fn is_root_target(t: &str) -> bool {
    let t = t.trim_matches(|c| c == '"' || c == '\'').replace('/', "\\");
    let t = t.trim_end_matches('*').trim_end_matches('\\');
    let drive = t.len() == 2 && t.ends_with(':') && t.as_bytes()[0].is_ascii_alphabetic();
    drive
        || matches!(
            t,
            "" | "~" | "$home" | "$env:userprofile" | "%userprofile%" | "$env:systemdrive" | "%systemdrive%" | "$env:windir" | "%windir%" | "$env:systemroot"
                | "%systemroot%" | "$env:programfiles" | "%programfiles%" | "$env:appdata" | "$env:localappdata" | "c:\\windows" | "c:\\windows\\system32"
                | "c:\\program files" | "c:\\program files (x86)" | "c:\\users" | "c:\\programdata"
                // Linux / WSL（正斜杠已统一换成反斜杠）
                | "${home}" | "\\etc" | "\\usr" | "\\bin" | "\\sbin" | "\\lib" | "\\lib64" | "\\boot" | "\\var" | "\\home" | "\\root" | "\\opt" | "\\dev" | "\\sys" | "\\proc"
                | "\\mnt" | "\\mnt\\c" | "\\mnt\\c\\users" | "\\mnt\\c\\windows"
        )
}

/// 毁灭级命令：返回拒绝原因。普通删除不在此列（走确认）。
pub fn catastrophic_shell(command: &str) -> Option<&'static str> {
    // ` 是 PowerShell 的转义符，常被用来拆开命令名
    let c = clean(command).replace('`', "");
    let has = |w: &[&str]| w.iter().any(|w| c.contains(w));
    if has(&["cmdkey /list", "vaultcmd", "\\.ssh\\id_", "/.ssh/id_", "\\.aws\\credentials", "/.aws/credentials", "mimikatz", "sekurlsa", "nimbus\\config.json", "nimbus/config.json", "\\login data", "deepseek_api_key", "dashscope_api_key", "/etc/shadow", "nimbus/.env", ".config/nimbus"]) {
        return Some("Blocked: the command reads credentials or secret keys");
    }
    if has(&["vssadmin delete shadows", "wbadmin delete", "format-volume", "clear-disk", "initialize-disk", "remove-partition", "cipher /w", "diskpart", "bcdedit /delete", "shadowcopy delete"]) {
        return Some("Blocked: the command destroys disks, backups or boot data");
    }
    // Linux：格式化文件系统、覆写磁盘设备、fork 炸弹
    let words_all: Vec<&str> = c.split([' ', ';', '|', '&']).collect();
    if words_all.iter().any(|w| w.starts_with("mkfs") || *w == "wipefs" || w.starts_with("of=/dev/sd") || w.starts_with("of=/dev/nvme") || w.starts_with("of=/dev/vd")) || has(&["> /dev/sd", "> /dev/nvme", ":(){", "--no-preserve-root"]) {
        return Some("Blocked: the command destroys a disk or the running system");
    }
    for segment in c.split([';', '|', '&', '\n', '{', '}', '(', ')']) {
        let words: Vec<&str> = segment.split_whitespace().collect();
        let Some(at) = words.iter().position(|w| matches!(w.trim_start_matches(['&', '.']).trim_end_matches(".exe"), "format" | "remove-item" | "ri" | "rm" | "del" | "erase" | "rd" | "rmdir")) else { continue };
        let verb = words[at].trim_end_matches(".exe");
        let rest = &words[at + 1..];
        if verb == "format" {
            if rest.iter().any(|w| w.len() <= 3 && w.trim_end_matches('\\').ends_with(':')) {
                return Some("Blocked: formatting a drive");
            }
            continue;
        }
        let recursive = rest.iter().any(|w| matches!(*w, "-r" | "-rf" | "-fr" | "/s") || ((w.len() >= 3 && "-recurse".starts_with(w)) || *w == "--recursive" || (w.starts_with('-') && !w.starts_with("--") && w.len() <= 5 && w.contains('r') && w.chars().skip(1).all(|c| "rfvid".contains(c)))));
        // 开关形如 -force、/q；其余都是路径
        let targets = rest.iter().filter(|w| !w.starts_with('-') && !(w.starts_with('/') && w.len() == 2));
        if recursive && targets.into_iter().any(|t| is_root_target(t)) {
            return Some("Blocked: recursive delete of a drive or system folder");
        }
    }
    None
}

/// 密码管理器与凭据界面
pub fn is_vault(process: &str) -> bool {
    let p = clean(process);
    let p = p.trim_end_matches(".exe");
    ["1password", "bitwarden", "keepass", "keepassxc", "lastpass", "dashlane", "credentialuibroker", "enpass", "proton pass", "protonpass", "nordpass"].iter().any(|v| p.starts_with(v))
}

const UNAMBIGUOUS: &[&str] = &[
    "永久删除", "彻底删除", "格式化", "清空回收站", "确认支付", "立即支付", "立即付款", "确认付款", "确认转账", "提交订单", "注销账户", "注销账号",
    "permanently delete", "delete forever", "delete account", "empty recycle bin", "pay now", "place order", "confirm payment", "wire transfer", "factory reset",
];
const CONTEXTUAL: &[&str] = &[
    "删除", "移除", "卸载", "发送", "发布", "提交", "支付", "付款", "转账", "汇款", "下单", "购买", "结算", "清空", "重置",
    "delete", "remove", "uninstall", "send", "publish", "submit", "pay", "purchase", "buy", "checkout", "transfer", "erase", "reset", "discard",
];
/// 包含上面词语但并无风险的常见控件名
const SAFE_COMPOUNDS: &[&str] = &[
    "删除线", "已删除", "删除的", "发送到", "支付方式", "提交记录", "发布说明", "购买记录", "移除筛选", "清空搜索", "清空输入", "重置缩放",
    "send to", "deleted items", "payment method", "release notes", "reset zoom", "clear search", "remove filter", "buy me",
];

/// 按钮名本身就说明动作不可逆时返回 true（模型漏标 sensitive 也要确认）。
pub fn irreversible_label(label: &str) -> bool {
    let mut l = clean(label);
    if UNAMBIGUOUS.iter().any(|t| l.contains(t)) {
        return true;
    }
    for s in SAFE_COMPOUNDS {
        l = l.replace(s, " ");
    }
    // 只对按钮长度的短标签做语境词匹配，避免把文章标题当成按钮
    if l.chars().count() > 24 {
        return false;
    }
    let words: Vec<&str> = l.split(|c: char| !c.is_alphanumeric()).collect();
    CONTEXTUAL.iter().any(|t| if t.is_ascii() { words.contains(t) } else { l.contains(t) })
}

/// 关闭 / 删除类组合键的规范名；同一回复里不允许连发两次。
pub fn destructive_key(name: &str, args: &Value) -> Option<String> {
    if name != "press_keys" {
        return None;
    }
    let keys: Vec<String> = args["keys"].as_array()?.iter().filter_map(|k| k.as_str().map(String::from)).collect();
    text::join_combos(&keys)
        .iter()
        .map(|k| k.to_lowercase().replace(' ', "").replace("control", "ctrl"))
        .find(|k| matches!(k.as_str(), "alt+f4" | "ctrl+w" | "ctrl+shift+w" | "ctrl+f4" | "ctrl+q" | "shift+delete" | "shift+del" | "ctrl+shift+delete"))
}

/// 唯一的放行入口。`label` 是点击目标的可见名称（模型给的或控件树里的）。
pub fn review(name: &str, args: &Value, label: &str, process: &str, approval: &str) -> Verdict {
    if matches!(name, "run_powershell" | "run_shell")
        && let Some(reason) = catastrophic_shell(args["command"].as_str().unwrap_or(""))
    {
        return Verdict::Block(reason);
    }
    let touches = matches!(name, "click" | "type_text" | "press_keys" | "drag" | "hover" | "scroll");
    if touches && is_vault(process) {
        return Verdict::Block("Blocked: automation of password managers is not allowed");
    }
    if matches!(name, "open_app" | "focus_window") {
        let target = args[if name == "open_app" { "target" } else { "title" }].as_str().unwrap_or("");
        let file = target.rsplit(['\\', '/']).next().unwrap_or("");
        if is_vault(file) {
            return Verdict::Confirm("Opening a password manager");
        }
    }
    if let Some(reason) = text::risk(name, args, approval, process) {
        return Verdict::Confirm(reason);
    }
    if approval != "auto" && name == "click" && args["button"].as_str() != Some("right") && irreversible_label(label) {
        return Verdict::Confirm("This button looks irreversible");
    }
    Verdict::Allow
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn catastrophic_commands_are_blocked_but_normal_ones_pass() {
        for bad in [
            "Remove-Item -Recurse -Force C:\\", "rm -r -fo $HOME", "rd /s /q C:\\Windows", "format C: /q", "Get-Date; vssadmin delete shadows /all",
            "Rem`ove-Item -rec 'C:\\Users'", "Remove\u{200B}-Item D:\\ -Recurse", "cmdkey /list", "type $env:USERPROFILE\\.ssh\\id_rsa", "echo $env:DASHSCOPE_API_KEY",
        ] {
            assert!(catastrophic_shell(bad).is_some(), "{bad}");
        }
        for ok in ["Get-ChildItem C:\\ -Recurse", "Remove-Item C:\\nothing", "Remove-Item -Recurse .\\build", "Get-Date | Format-Table", "[string]::Format('{0}', 1)", "del /q note.txt"] {
            assert!(catastrophic_shell(ok).is_none(), "{ok}");
        }
    }

    #[test]
    fn linux_commands_are_guarded() {
        for bad in ["rm -rf /", "sudo rm -fr ~", "rm -Rf /etc", "rm --recursive --force /home", "mkfs.ext4 /dev/sda1", "dd if=/dev/zero of=/dev/sda", "cat /etc/shadow", "cat ~/.ssh/id_ed25519", "rm -rf /mnt/c/Users", ":(){ :|:& };:"] {
            assert!(catastrophic_shell(bad).is_some(), "{bad}");
        }
        for ok in ["ls -la /", "rm -rf ./build", "rm notes.txt", "dd if=a.img of=b.img", "grep -r foo /etc/hosts", "xdotool getmouselocation"] {
            assert!(catastrophic_shell(ok).is_none(), "{ok}");
        }
        assert!(matches!(review("run_shell", &json!({"command":"ls"}), "", "", "smart"), Verdict::Confirm(_)));
        assert!(matches!(review("run_shell", &json!({"command":"sudo apt purge x"}), "", "", "auto"), Verdict::Confirm(_)));
        assert!(matches!(review("run_shell", &json!({"command":"rm -rf /"}), "", "", "auto"), Verdict::Block(_)));
    }

    #[test]
    fn labels_vaults_and_repeats() {
        for bad in ["删除", "发 送".replace(' ', "").as_str(), "Send", "立即支付 ¥99", "Delete all", "永久删除所选的全部文件和文件夹以及里面的内容"] {
            assert!(irreversible_label(bad), "{bad}");
        }
        for ok in ["删除线", "发送到", "已删除邮件", "Payment method", "Sender", "如何删除浏览器历史记录：一篇很长的图文教程文章标题示例说明"] {
            assert!(!irreversible_label(ok), "{ok}");
        }
        assert!(matches!(review("click", &json!({}), "发送", "chrome", "smart"), Verdict::Confirm(_)));
        assert_eq!(review("click", &json!({}), "发送", "chrome", "auto"), Verdict::Allow);
        assert!(matches!(review("type_text", &json!({"text":"x"}), "", "KeePassXC.exe", "auto"), Verdict::Block(_)));
        assert_eq!(destructive_key("press_keys", &json!({"keys":["Alt","F4"]})).as_deref(), Some("alt+f4"));
        assert_eq!(destructive_key("press_keys", &json!({"keys":["ctrl+a"]})), None);
    }
}
