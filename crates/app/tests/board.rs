use board_api::{Checks, Pr, Snapshot};
use egui_kittest::{kittest::Queryable, Harness};

// The snapshots live in fixtures/ so the Android app's BoardScreenTest draws the same ones.
const SNAPSHOT: &str = include_str!("fixtures/sub_tickets.json");

// AC-1, app side: each stage gets a column and a ticket's sub-tickets are
// drawn under it with their own stages.
#[test]
fn sub_tickets_are_drawn_under_their_ticket_with_their_stages() {
    let snap: Snapshot = serde_json::from_str(SNAPSHOT).unwrap();
    let harness = Harness::new_ui(|ui| board_app::board(ui, &snap, 1000));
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
    let harness = Harness::new_ui(|ui| board_app::board(ui, &snap, 1000));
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
    harness.get_by_label("bbooth/sdlc-board");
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
