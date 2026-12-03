//! The colors every client paints, checked to read in both themes.

use board_api::{Checks, STAGES};
use board_core::palette::{self, contrast, BACKGROUND};
use board_core::state::KINDS;

// AC-7: each state's stripe and words read against its own card tint and
// the board's background, in light and dark, and no two states share a color.
#[test]
fn each_state_has_its_own_color_that_reads_on_its_card_in_both_themes() {
    for dark in [false, true] {
        let inks: Vec<_> = KINDS.iter().map(|k| palette::state(k).ink.pick(dark)).collect();
        let tints: Vec<_> = KINDS.iter().map(|k| palette::state(k).tint.pick(dark)).collect();
        for (i, k) in KINDS.iter().enumerate() {
            let c = palette::state(k);
            let on_tint = contrast(c.ink.pick(dark), c.tint.pick(dark));
            assert!(on_tint >= 3.0, "{k} dark={dark}: {on_tint:.2}");
            assert!(contrast(c.ink.pick(dark), BACKGROUND.pick(dark)) >= 3.0, "{k} dark={dark} on the background");
            assert!(!inks[..i].contains(&inks[i]) && !tints[..i].contains(&tints[i]), "{k} dark={dark} repeats");
        }
        assert_ne!(palette::state("working").ink.light, palette::state("working").ink.dark);
    }
}

// The body text (near black on light, near white on dark) reads on every tint.
#[test]
fn card_text_reads_on_every_tint() {
    let text = palette::Pair { light: palette::Rgb(0x3C, 0x3C, 0x3C), dark: palette::Rgb(0xD2, 0xD2, 0xD2) };
    for dark in [false, true] {
        for k in KINDS {
            let ratio = contrast(text.pick(dark), palette::state(k).tint.pick(dark));
            assert!(ratio >= 4.5, "{k} dark={dark}: {ratio:.2}");
        }
    }
}

// AC-7: green pass, red fail, yellow pending, and a color per stage header.
#[test]
fn checks_gates_and_stages_have_their_colors_and_read_on_the_background() {
    let all = [Checks::Pass, Checks::Fail, Checks::Pending, Checks::Unknown];
    for dark in [false, true] {
        let bg = BACKGROUND.pick(dark);
        let checks: Vec<_> = all.iter().map(|c| palette::checks(*c).pick(dark)).collect();
        for (i, c) in checks.iter().enumerate() {
            assert!(contrast(*c, bg) >= 3.0, "{:?} dark={dark}", all[i]);
            assert!(!checks[..i].contains(c));
        }
        assert_eq!(palette::gate(true), palette::checks(Checks::Pass));
        assert_eq!(palette::gate(false), palette::checks(Checks::Fail));
        let stages: Vec<_> = STAGES.iter().map(|s| palette::stage(s).pick(dark)).collect();
        for (i, s) in stages.iter().enumerate() {
            assert!(contrast(*s, bg) >= 3.0, "{} dark={dark}", STAGES[i]);
            assert!(!stages[..i].contains(s), "{} repeats a color", STAGES[i]);
        }
        for t in ["Feature", "Bug", "Chore"] {
            assert!(contrast(palette::type_label(t).pick(dark), bg) >= 3.0, "{t} dark={dark}");
        }
    }
}

#[test]
fn a_kind_from_a_newer_server_is_grey() {
    assert_eq!(palette::state("later"), palette::state("waiting"));
}

#[test]
fn a_merged_pr_is_green_and_an_open_one_has_its_checks_color() {
    let pr = |checks, merged| board_api::Pr { checks, merged, ..Default::default() };
    assert_eq!(palette::pr(&pr(Checks::Fail, true)), palette::checks(Checks::Pass));
    assert_eq!(palette::pr(&pr(Checks::Pending, false)), palette::checks(Checks::Pending));
}
