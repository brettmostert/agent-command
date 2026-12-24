//! Mouse reports for programs that ask for the mouse.

/// Which mouse events the program asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MouseTracking {
    #[default]
    Off,
    /// Presses only (mode 9).
    Presses,
    /// Presses and releases (mode 1000).
    Buttons,
    /// And moves with a button down (mode 1002).
    Drag,
    /// And every move (mode 1003).
    Any,
}

/// How the program wants them written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MouseFormat {
    #[default]
    X10,
    Utf8,
    Urxvt,
    Sgr,
    SgrPixels,
}

/// What the program asked for of the mouse and the arrow keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProgramModes {
    pub mouse: MouseTracking,
    pub format: MouseFormat,
    /// The wheel types arrow keys: a full-screen program that didn't ask for
    /// the mouse, such as a pager.
    pub wheel_types_arrows: bool,
    pub application_cursor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Move,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

/// A mouse event over the terminal, from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseEvent {
    pub action: MouseAction,
    /// None for a move with no button down.
    pub button: Option<MouseButton>,
    pub cell: (u16, u16),
    pub pixel: (u16, u16),
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl ProgramModes {
    /// The bytes that report an event, or None when the program didn't ask for it.
    #[must_use]
    pub fn report(&self, ev: MouseEvent) -> Option<Vec<u8>> {
        let least = match (ev.action, ev.button) {
            (MouseAction::Press, _) => MouseTracking::Presses,
            (MouseAction::Release, _) => MouseTracking::Buttons,
            (MouseAction::Move, Some(_)) => MouseTracking::Drag,
            (MouseAction::Move, None) => MouseTracking::Any,
        };
        if self.mouse < least {
            return None;
        }
        let sgr = matches!(self.format, MouseFormat::Sgr | MouseFormat::SgrPixels);
        let mut code: u16 = match ev.button {
            // Only SGR says which button came up.
            _ if ev.action == MouseAction::Release && !sgr => 3,
            Some(MouseButton::Left) => 0,
            Some(MouseButton::Middle) => 1,
            Some(MouseButton::Right) => 2,
            None => 3,
            Some(MouseButton::WheelUp) => 64,
            Some(MouseButton::WheelDown) => 65,
        };
        if ev.action == MouseAction::Move {
            code += 32;
        }
        if self.mouse != MouseTracking::Presses {
            code += u16::from(ev.shift) * 4 + u16::from(ev.alt) * 8 + u16::from(ev.ctrl) * 16;
        }
        let (x, y) = (ev.cell.0 + 1, ev.cell.1 + 1);
        let end = if ev.action == MouseAction::Release {
            'm'
        } else {
            'M'
        };
        match self.format {
            MouseFormat::Sgr => Some(format!("\x1b[<{code};{x};{y}{end}").into_bytes()),
            MouseFormat::SgrPixels => {
                let (x, y) = (ev.pixel.0 + 1, ev.pixel.1 + 1);
                Some(format!("\x1b[<{code};{x};{y}{end}").into_bytes())
            }
            MouseFormat::Urxvt => Some(format!("\x1b[{};{x};{y}M", code + 32).into_bytes()),
            MouseFormat::X10 => {
                // One byte each: it can't say a cell further out.
                let byte = |n: u16| u8::try_from(n + 32).ok();
                Some([b"\x1b[M".as_slice(), &[byte(code)?, byte(x)?, byte(y)?]].concat())
            }
            MouseFormat::Utf8 => {
                let mut out = String::from("\x1b[M");
                for n in [code, x, y] {
                    out.push(char::from_u32(u32::from(n) + 32)?);
                }
                Some(out.into_bytes())
            }
        }
    }

    /// What turning the wheel by a line types in a program that takes arrow
    /// keys for it.
    #[must_use]
    pub const fn arrow(&self, up: bool) -> &'static [u8] {
        match (self.application_cursor, up) {
            (true, true) => b"\x1bOA",
            (true, false) => b"\x1bOB",
            (false, true) => b"\x1b[A",
            (false, false) => b"\x1b[B",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_what_the_program_asked_for_as_it_asked() {
        let ev = |action, button| MouseEvent {
            action,
            button,
            cell: (4, 9),
            pixel: (40, 180),
            shift: false,
            alt: false,
            ctrl: true,
        };
        let press = ev(MouseAction::Press, Some(MouseButton::Left));
        let release = ev(MouseAction::Release, Some(MouseButton::Left));
        let drag = ev(MouseAction::Move, Some(MouseButton::Left));
        let hover = ev(MouseAction::Move, None);
        let modes = |mouse, format| ProgramModes {
            mouse,
            format,
            ..ProgramModes::default()
        };
        let text = |m: ProgramModes, e| {
            m.report(e)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
        };
        let some = |s: &str| Some(s.to_string());

        let buttons = modes(MouseTracking::Buttons, MouseFormat::Sgr);
        assert_eq!(text(buttons, press), some("\x1b[<16;5;10M"));
        assert_eq!(text(buttons, release), some("\x1b[<16;5;10m"));
        assert_eq!(text(buttons, drag), None);
        assert_eq!(text(ProgramModes::default(), press), None);

        let any = |format| modes(MouseTracking::Any, format);
        assert_eq!(text(any(MouseFormat::Sgr), drag), some("\x1b[<48;5;10M"));
        assert_eq!(text(any(MouseFormat::Sgr), hover), some("\x1b[<51;5;10M"));
        assert_eq!(
            text(any(MouseFormat::SgrPixels), press),
            some("\x1b[<16;41;181M")
        );
        assert_eq!(
            text(any(MouseFormat::Urxvt), release),
            some("\x1b[51;5;10M")
        );
        assert_eq!(text(any(MouseFormat::X10), press), some("\x1b[M0%*"));
        assert_eq!(text(any(MouseFormat::Utf8), press), some("\x1b[M0%*"));
        let far = MouseEvent {
            cell: (300, 0),
            ..press
        };
        assert_eq!(text(any(MouseFormat::X10), far), None);
        let presses = modes(MouseTracking::Presses, MouseFormat::X10);
        assert_eq!(text(presses, press), some("\x1b[M %*"));
        assert_eq!(text(presses, release), None);
    }
}
