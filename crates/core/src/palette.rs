//! The board's colors, so every client paints a state, a check or a stage
//! the same. Each comes as a pair for the light and the dark theme.

use board_api::Checks;

/// A color as red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// One color for each theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub light: Rgb,
    pub dark: Rgb,
}

impl Pair {
    pub fn pick(self, dark: bool) -> Rgb {
        if dark {
            self.dark
        } else {
            self.light
        }
    }
}

const fn pair(light: u32, dark: u32) -> Pair {
    const fn rgb(c: u32) -> Rgb {
        Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
    }
    Pair { light: rgb(light), dark: rgb(dark) }
}

/// A state's colors: `ink` for its stripe and words, `tint` behind its card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateColors {
    pub ink: Pair,
    pub tint: Pair,
}

/// Amber Needs you, blue Working, red Stuck, grey Waiting. A kind from a
/// newer server is grey too.
pub fn state(kind: &str) -> StateColors {
    let (ink, tint) = match kind {
        "needs_you" => (pair(0xB45309, 0xFBBF24), pair(0xFEF3C7, 0x3A2A0C)),
        "working" => (pair(0x1D4ED8, 0x60A5FA), pair(0xDBEAFE, 0x172554)),
        "stuck" => (pair(0xB91C1C, 0xF87171), pair(0xFEE2E2, 0x450A0A)),
        _ => (pair(0x4B5563, 0x9CA3AF), pair(0xF3F4F6, 0x262A31)),
    };
    StateColors { ink, tint }
}

/// Green pass, red fail, yellow pending, grey unknown.
pub fn checks(c: Checks) -> Pair {
    match c {
        Checks::Pass => pair(0x15803D, 0x4ADE80),
        Checks::Fail => pair(0xB91C1C, 0xF87171),
        Checks::Pending => pair(0xA16207, 0xFACC15),
        Checks::Unknown => pair(0x4B5563, 0x9CA3AF),
    }
}

/// A PR's color: its checks', or green once merged.
pub fn pr(p: &board_api::Pr) -> Pair {
    checks(if p.merged { Checks::Pass } else { p.checks })
}

/// A gate's result: green pass, red fail.
pub fn gate(pass: bool) -> Pair {
    checks(if pass { Checks::Pass } else { Checks::Fail })
}

/// The Type chip: purple Feature, red Bug, teal Chore, grey otherwise.
pub fn type_label(t: &str) -> Pair {
    match t {
        "Feature" => pair(0x7C3AED, 0xC4B5FD),
        "Bug" => pair(0xDC2626, 0xFCA5A5),
        "Chore" => pair(0x0F766E, 0x5EEAD4),
        _ => pair(0x4B5563, 0x9CA3AF),
    }
}

/// Each stage's header color, in board order; one not in
/// [`board_api::STAGES`] is grey.
pub fn stage(name: &str) -> Pair {
    match name {
        "Intake" => pair(0x475569, 0xCBD5E1),
        "Spec" => pair(0x6D28D9, 0xC4B5FD),
        "Ready for approval" => pair(0xB45309, 0xFCD34D),
        "Plan" => pair(0x4338CA, 0xA5B4FC),
        "Build" => pair(0x1D4ED8, 0x93C5FD),
        "Verify" => pair(0x0E7490, 0x67E8F9),
        "Adversarial review" => pair(0xA21CAF, 0xF0ABFC),
        "PR review" => pair(0x0F766E, 0x5EEAD4),
        "Rollout" => pair(0x15803D, 0x86EFAC),
        "Outcome" => pair(0x4D7C0F, 0xBEF264),
        "Blocked" => pair(0xB91C1C, 0xFCA5A5),
        _ => pair(0x4B5563, 0x9CA3AF),
    }
}

/// The background a client draws the board on, which the colors above are
/// chosen to read against.
pub const BACKGROUND: Pair = pair(0xF8F8F8, 0x1B1B1B);

/// WCAG's contrast ratio between two colors, from 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    fn luminance(c: Rgb) -> f64 {
        let ch = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c.0) + 0.7152 * ch(c.1) + 0.0722 * ch(c.2)
    }
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
