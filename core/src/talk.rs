//! 按住空格说话的手势判定（纯逻辑）。
//! 短按照常打出空格；按住超过阈值才开始说话；打字时抢先按下的其他键按原顺序补发。

pub const HOLD_MS: u64 = 350;
pub const SPACE: u16 = 0x20;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Off,
    /// 长按空格
    Space,
    /// Ctrl+空格立即说话
    CtrlSpace,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        match s {
            "off" => Mode::Off,
            "ctrl+space" => Mode::CtrlSpace,
            _ => Mode::Space,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Start,
    End,
    /// 补发一次完整的空格
    TapSpace,
    /// 补发被暂扣的那个键（按下）
    PressKey(u16),
}

#[derive(Default, PartialEq, Debug)]
enum State {
    #[default]
    Idle,
    Pending(u64),
    Talking,
    Replayed,
}

#[derive(Default)]
pub struct Gesture {
    state: State,
}

/// `swallow`：这个按键事件不再传给其他程序。
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub swallow: bool,
    pub actions: Vec<Action>,
}

fn out(swallow: bool, actions: &[Action]) -> Outcome {
    Outcome { swallow, actions: actions.to_vec() }
}

impl Gesture {
    pub fn talking(&self) -> bool {
        self.state == State::Talking
    }

    /// `ctrl` / `other_modifier`：按下时其他修饰键的状态。
    pub fn key(&mut self, mode: Mode, now: u64, vk: u16, down: bool, ctrl: bool, other_modifier: bool) -> Outcome {
        if vk != SPACE {
            if down && matches!(self.state, State::Pending(_)) {
                self.state = State::Replayed;
                return out(true, &[Action::TapSpace, Action::PressKey(vk)]);
            }
            return Outcome::default();
        }
        match (&self.state, down) {
            (State::Idle, true) => match mode {
                Mode::Space if !ctrl && !other_modifier => {
                    self.state = State::Pending(now);
                    out(true, &[])
                }
                Mode::CtrlSpace if ctrl && !other_modifier => {
                    self.state = State::Talking;
                    out(true, &[Action::Start])
                }
                _ => Outcome::default(),
            },
            (State::Pending(_), true) => {
                let mut o = out(true, &[]);
                o.actions = self.tick(now);
                o
            }
            (State::Pending(_), false) => {
                self.state = State::Idle;
                out(true, &[Action::TapSpace])
            }
            (State::Talking, true) => out(true, &[]),
            (State::Talking, false) => {
                self.state = State::Idle;
                out(true, &[Action::End])
            }
            (State::Replayed, false) => {
                self.state = State::Idle;
                Outcome::default()
            }
            _ => Outcome::default(),
        }
    }

    pub fn tick(&mut self, now: u64) -> Vec<Action> {
        match self.state {
            State::Pending(since) if now.saturating_sub(since) >= HOLD_MS => {
                self.state = State::Talking;
                vec![Action::Start]
            }
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const M: Mode = Mode::Space;

    #[test]
    fn a_tap_still_types_a_space() {
        let mut g = Gesture::default();
        assert!(g.key(M, 0, SPACE, true, false, false).swallow);
        assert_eq!(g.key(M, 90, SPACE, false, false, false), out(true, &[Action::TapSpace]));
    }

    #[test]
    fn holding_starts_and_releasing_ends() {
        let mut g = Gesture::default();
        g.key(M, 0, SPACE, true, false, false);
        assert!(g.tick(349).is_empty());
        assert_eq!(g.tick(350), [Action::Start]);
        assert_eq!(g.key(M, 2000, SPACE, false, false, false), out(true, &[Action::End]));
    }

    #[test]
    fn fast_typing_keeps_the_order() {
        let mut g = Gesture::default();
        g.key(M, 0, SPACE, true, false, false);
        assert_eq!(g.key(M, 40, 0x42, true, false, false), out(true, &[Action::TapSpace, Action::PressKey(0x42)]));
        assert!(!g.key(M, 60, SPACE, false, false, false).swallow);
        assert!(g.tick(5000).is_empty());
    }

    #[test]
    fn shortcuts_pass_through() {
        let mut g = Gesture::default();
        assert!(!g.key(M, 0, SPACE, true, true, false).swallow);
        assert!(!g.key(Mode::Off, 0, SPACE, true, false, false).swallow);
        assert_eq!(g.key(Mode::CtrlSpace, 0, SPACE, true, true, false).actions, [Action::Start]);
    }
}
