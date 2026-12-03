use board_api::{Checks, Pr, Snapshot};
use board_core::palette::{self, Pair};
use eframe::egui;
use egui::epaint::Shape;
use egui_kittest::{kittest::Queryable, Harness};

// The snapshots live in fixtures/ so the Android app's BoardScreenTest draws the same ones.
const SNAPSHOT: &str = include_str!("fixtures/sub_tickets.json");

// AC-1, app side: each stage gets a column and a ticket's sub-tickets are
// drawn under it with their own stages.
#[test]
fn sub_tickets_are_drawn_under_their_ticket_with_their_stages() {
    let snap: Snapshot = serde_json::from_str(SNAPSHOT).unwrap();
    let mut harness = Harness::new_ui(|ui| board_app::board(ui, &snap, 1000));
    // Folded under their count until opened (AC-8 of TRU-44).
    harness.get_by_label("1 open sub-ticket").click();
    harness.run();
    for text in ["Spec (0)", "Build (1)", "TRU-8", "One board", "TRU-9", "· Verify", "TRU-10", "· Plan"] {
        harness.get_by_label(text);
    }
    // Sub-tickets in their parent's repo don't repeat it: only the card names "r".
    assert_eq!(harness.query_all_by_label("r").count(), 1);
}

const NEEDS_YOU: &str = include_str!("fixtures/needs_you.json");

// AC-2 and AC-3, app side: what needs the owner is listed above the columns
// with links, a sub-ticket's row shows its latest gate and its PR, and a
// source whose read failed says so with the age of its data.
#[test]
fn needs_you_is_listed_first_and_cards_show_their_gate_and_pr() {
    let snap: Snapshot = serde_json::from_str(NEEDS_YOU).unwrap();
    let mut harness = Harness::new_ui(|ui| board_app::board(ui, &snap, 1000));
    harness.get_by_label("2 open sub-tickets").click();
    harness.run();
    let top = |text: &str| harness.get_by_label(text).rect().top();
    let column = top("Build (1)");
    let items = [
        "Approve the spec: TRU-20 A spec",
        "Merge: TRU-6 TRU-6: fields",
        "Blocked: TRU-11 Stuck",
        "watch: TRU-30 Later",
    ];
    for text in items {
        assert!(top(text) < column, "{text} is not above the columns");
    }
    harness.get_by_label("Plan round 1: pass");
    harness.get_by_label("Adversarial review round 2: pass");
    harness.get_by_label("PR #4 checks pending");
    harness.get_by_label("PR #2 merged");
    // AC-7, app side: a failing source is marked stale with when it was last read and why.
    let stale = "github is stale (last good read 00:06 UTC, 10 min ago): GitHub /repos/b/s/pulls: 403 rate limited";
    assert!(top(stale) < column);
    assert!(harness.query_by_label_contains("linear is stale").is_none());
    // AC-6, app side: when each source's data was last refreshed.
    harness.get_by_label("Last refreshed: linear 0 s ago, github 10 min ago");
    // AC-5, app side: the card names its repo, and a sub-ticket from another repo names its own.
    // The card names its repo without the owner; a sub-ticket elsewhere names it in full.
    harness.get_by_label("sdlc-board");
    harness.get_by_label("bbooth/booking");
}

// A check state from a newer server reads as unknown rather than failing the whole snapshot.
#[test]
fn an_unknown_check_state_reads_as_unknown() {
    let pr: Pr = serde_json::from_str(r#"{"number": 1, "title": "t", "url": "u", "checks": "neutral"}"#).unwrap();
    assert_eq!(pr.checks, Checks::Unknown);
}

const ROLLOUT: &str = include_str!("fixtures/rollouts.json");

// AC-4, app side: a card shows each of its rollouts in flight with its
// canary step, weight and analysis; a card with none shows no rollout.
#[test]
fn a_card_shows_its_rollouts_step_weight_and_analysis() {
    let snap: Snapshot = serde_json::from_str(ROLLOUT).unwrap();
    let harness = Harness::new_ui(|ui| board_app::board(ui, &snap, 0));
    harness.get_by_label("web: step 2 of 5 at 20%, Paused, analysis Running");
    harness.get_by_label("identity: step 1 of 3 at 0%, Aborted");
    assert_eq!(harness.query_all_by_label_contains(": step ").count(), 2);
}

const STATES: &str = include_str!("fixtures/states.json");

/// The states fixture drawn in a wide window, in the light or the dark theme.
fn states(dark: bool) -> Harness<'static> {
    let snap: Snapshot = serde_json::from_str(STATES).unwrap();
    let now = snap.generated_at;
    let visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    Harness::builder().with_size(egui::vec2(2400.0, 900.0)).build_ui(move |ui| {
        ui.ctx().set_visuals(visuals.clone());
        board_app::board(ui, &snap, now)
    })
}

// AC-6 and AC-3 of TRU-44, app side: the counts, then Needs you, then the
// Stuck list (the server lists no Stuck tickets in needs_you), then the columns.
#[test]
fn the_summary_and_stuck_list_come_before_the_columns() {
    let harness = states(false);
    let top = |text: &str| harness.get_by_label(text).rect().top();
    let summary = top("2 need you · 2 working · 3 stuck · 1 waiting");
    let needs = top("Needs you (2)");
    let stuck = top("Stuck (3)");
    assert!(summary < needs && needs < stuck && stuck < top("Build (1)"));
    for item in [
        "TRU-67 An idle plan · no activity for 3 h",
        "TRU-63 Draw the states · CI red for 1 h, no push",
        "TRU-65 A failed rollout · rollout web aborted",
    ] {
        assert!(top(item) > stuck && top(item) < top("Build (1)"), "{item}");
    }
}

// AC-2, AC-3, AC-4, AC-7 and AC-9 of TRU-44, app side: each card says its
// state from the shared wording, and is painted in its state's colors from
// the shared palette, in both themes.
#[test]
fn each_card_shows_its_state_in_its_colors_in_both_themes() {
    for dark in [false, true] {
        let harness = states(dark);
        for line in [
            "Working · moved 4 min ago",
            "Working · quiet for 45 min",
            "Stuck · no activity for 3 h",
            "Stuck · rollout web aborted",
            "Stuck · TRU-63 is stuck",
            "Needs you · approve the spec · moved 10 min ago",
            "Waiting · in Outcome · moved 3 h ago",
        ] {
            harness.get_by_label(line);
        }
        let painted = Painted::of(&harness);
        let pick = |p: Pair| {
            let c = p.pick(dark);
            egui::Color32::from_rgb(c.0, c.1, c.2)
        };
        // Each card's stripe and tint in its state's colors.
        for (id, kind) in [("TRU-60", "working"), ("TRU-61", "needs_you"), ("TRU-67", "stuck"), ("TRU-66", "waiting")] {
            let c = palette::state(kind);
            let card = painted.card(id).unwrap_or_else(|| panic!("{id} has no stripe, dark={dark}"));
            assert_eq!(card.stripe, pick(c.ink), "{id} stripe, dark={dark}");
            assert_eq!(card.tint, Some(pick(c.tint)), "{id} tint, dark={dark}");
        }
        // The state line, gate, checks, stage headers and summary counts in their colors.
        let text = |t: &str| painted.color(t).unwrap_or_else(|| panic!("{t} isn't painted, dark={dark}"));
        assert_eq!(text("Stuck · no activity for 3 h"), pick(palette::state("stuck").ink));
        assert_eq!(text("Plan round 1: pass"), pick(palette::gate(true)));
        assert_eq!(text("Adversarial review round 1: fail"), pick(palette::gate(false)));
        assert_eq!(text("PR #22 checks pending"), pick(palette::checks(Checks::Pending)));
        assert_eq!(text("PR #23 checks pass"), pick(palette::checks(Checks::Pass)));
        assert_eq!(text("Feature"), pick(palette::type_label("Feature")));
        for stage in ["Intake (0)", "Build (1)", "Outcome (1)"] {
            let name = stage.split(" (").next().unwrap();
            assert_eq!(text(stage), pick(palette::stage(name)), "{stage}");
        }
        for (kind, part) in
            [("needs_you", "2 need you"), ("working", "2 working"), ("stuck", "3 stuck"), ("waiting", "1 waiting")]
        {
            assert_eq!(text(part), pick(palette::state(kind).ink), "{part}");
        }
    }
}

// AC-8 of TRU-44, app side: an empty stage is a narrow column, and a card
// carries Type, priority, assignee and sub-ticket progress with its
// sub-tickets folded until opened.
#[test]
fn empty_stages_are_narrow_and_sub_tickets_fold_under_their_count() {
    let mut harness = states(false);
    let left = |h: &Harness, text: &str| h.get_by_label(text).rect().left();
    // Intake and Spec are side by side: Intake is empty, Spec has a card.
    let empty = left(&harness, "Spec (1)") - left(&harness, "Intake (0)");
    let full = left(&harness, "Ready for approval (1)") - left(&harness, "Spec (1)");
    assert!(empty < 100.0 && full > 200.0, "empty {empty}, full {full}");
    assert_eq!(harness.query_all_by_label("Brad Booth").count(), 2);
    for text in ["Feature", "High", "Bug", "Urgent", "Chore", "Medium"] {
        harness.get_by_label(text);
    }
    harness.get_by_label("Plan round 1: pass");
    harness.get_by_label("Adversarial review round 1: fail");
    harness.get_by_label("PR #22 checks pending");
    assert!(harness.query_by_label("Stuck · CI red for 1 h, no push").is_none(), "TRU-63 should start folded");
    harness.get_by_label("3/4 sub-tickets done").click();
    harness.run();
    harness.get_by_label("Stuck · CI red for 1 h, no push");
    harness.get_by_label("PR #21 checks fail");
}

// Until GitHub has read once, ticket states could call a ticket idle that
// isn't, so the board says it's waiting instead of counting and coloring.
#[test]
fn states_are_not_drawn_before_every_source_has_read() {
    let mut snap: Snapshot = serde_json::from_str(STATES).unwrap();
    snap.sources[1].last_good = None;
    let harness = Harness::new_ui(|ui| board_app::board(ui, &snap, snap.generated_at));
    harness.get_by_label("States show once github has read");
    assert!(harness.query_by_label_contains("2 need you").is_none());
    assert!(harness.query_by_label("Stuck (3)").is_none());
    assert!(harness.query_by_label("Working · moved 4 min ago").is_none());
}

/// A card as painted: its stripe's color and rect, and its fill.
struct Card {
    stripe: egui::Color32,
    rect: egui::Rect,
    tint: Option<egui::Color32>,
}

/// What a frame painted: each run of text with its color and rect, and each
/// filled rect, so tests check the colors drawn rather than the code that picks them.
struct Painted {
    texts: Vec<(String, egui::Color32, egui::Rect)>,
    fills: Vec<(egui::Rect, egui::Color32)>,
}

impl Painted {
    fn of(harness: &Harness) -> Self {
        let mut p = Painted { texts: Vec::new(), fills: Vec::new() };
        fn walk(shape: &Shape, p: &mut Painted) {
            match shape {
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, p)),
                Shape::Rect(r) if r.fill != egui::Color32::TRANSPARENT => p.fills.push((r.rect, r.fill)),
                Shape::Text(t) => {
                    let job = &t.galley.job;
                    for row in &t.galley.rows {
                        let rect = row.rect().translate(t.pos.to_vec2());
                        for section in &job.sections {
                            let r = &section.byte_range;
                            let text = job.text[r.start.0..r.end.0].trim().to_string();
                            let color = t.override_text_color.unwrap_or(section.format.color);
                            if !text.is_empty() {
                                p.texts.push((text, color, rect));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        harness.output().shapes.iter().for_each(|c| walk(&c.shape, &mut p));
        p
    }

    fn color(&self, text: &str) -> Option<egui::Color32> {
        self.texts.iter().find(|(t, ..)| t == text).map(|(_, c, _)| *c)
    }

    /// The card whose id is painted at its top: a stripe 4 px wide down its
    /// left edge, and the fill behind it.
    fn card(&self, id: &str) -> Option<Card> {
        let (_, _, at) = self.texts.iter().find(|(t, ..)| t == id)?;
        let (rect, stripe) = self.fills.iter().find(|(r, _)| {
            (r.width() - 4.0).abs() < 0.5
                && r.height() > 20.0
                && r.y_range().contains(at.center().y)
                && r.left() < at.left()
                && at.left() - r.left() < 20.0
        })?;
        // The smallest fill around the stripe is the card's; larger ones are the panels behind.
        let tint = self
            .fills
            .iter()
            .filter(|(r, c)| c != stripe && r.contains(rect.center()) && r.width() > 100.0)
            .min_by(|a, b| a.0.area().total_cmp(&b.0.area()))
            .map(|(_, c)| *c);
        Some(Card { stripe: *stripe, rect: *rect, tint })
    }

    /// How many lines of text a card's rect holds, counting text side by
    /// side as one line.
    fn lines(&self, card: &Card) -> usize {
        let mut tops: Vec<f32> = self
            .texts
            .iter()
            .filter(|(_, _, r)| {
                card.rect.y_range().contains(r.center().y)
                    && r.left() > card.rect.left()
                    && r.left() < card.rect.left() + 270.0
            })
            .map(|(_, _, r)| r.center().y)
            .collect();
        tops.sort_by(f32::total_cmp);
        tops.dedup_by(|a, b| (*a - *b).abs() < 6.0);
        tops.len()
    }
}

// AC-8 of TRU-44: every card, the epic with Type, priority, assignee, gate,
// PR and sub-tickets included, fits in at most five lines in both themes.
#[test]
fn every_card_fits_in_five_lines() {
    for dark in [false, true] {
        let harness = states(dark);
        let painted = Painted::of(&harness);
        for id in ["TRU-60", "TRU-61", "TRU-62", "TRU-64", "TRU-65", "TRU-66", "TRU-67", "TRU-68"] {
            let card = painted.card(id).unwrap_or_else(|| panic!("{id} not painted"));
            let lines = painted.lines(&card);
            assert!(lines <= 5, "{id} takes {lines} lines, dark={dark}");
        }
        let epic = painted.card("TRU-62").unwrap();
        assert_eq!(painted.lines(&epic), 5, "TRU-62 carries every field");
    }
}

// A snapshot from a server older than TRU-47 has no states: the board counts
// nothing rather than "0 need you" above a Needs you list.
#[test]
fn a_board_without_states_shows_no_summary() {
    let snap: Snapshot = serde_json::from_str(NEEDS_YOU).unwrap();
    let harness = Harness::new_ui(|ui| board_app::board(ui, &snap, 1000));
    assert!(harness.query_by_label_contains("need you ·").is_none());
    assert!(harness.query_by_label_contains("States show once").is_none());
    harness.get_by_label("Needs you (4)");
}
