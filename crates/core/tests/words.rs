//! The card wording every client shows. The egui render tests check it
//! drawn; these pin it for the clients that draw it themselves (Android).

use board_api::{Checks, Gate, NeedsYou, Pr, Rollout, SourceStatus};
use board_core::words;

#[test]
fn ages_read_in_seconds_minutes_or_hours() {
    assert_eq!(words::ago(-5), "0 s ago");
    assert_eq!(words::ago(59), "59 s ago");
    assert_eq!(words::ago(600), "10 min ago");
    assert_eq!(words::ago(7200), "2 h ago");
    assert_eq!(words::ago(47 * 3600), "47 h ago");
    assert_eq!(words::ago(238 * 3600), "9 d ago");
    assert_eq!(words::span(61 * 60), "1 h");
}

fn source(name: &str, last_good: Option<i64>, last_error: Option<&str>) -> SourceStatus {
    SourceStatus { name: name.into(), last_good, last_error: last_error.map(Into::into) }
}

#[test]
fn sources_say_how_old_their_data_is_and_why_they_are_stale() {
    let sources = [
        source("linear", Some(1000), None),
        source("github", Some(400), Some("403")),
        source("k8s", None, Some("down")),
    ];
    assert_eq!(words::refreshed(&sources, 1000), "Last refreshed: linear 0 s ago, github 10 min ago, k8s never");
    assert_eq!(words::stale(&sources[0], 1000), None);
    assert_eq!(words::stale(&sources[1], 1000).unwrap(), "github is stale (last good read 00:06 UTC, 10 min ago): 403");
    assert_eq!(words::stale(&sources[2], 1000).unwrap(), "k8s is stale (no good read yet): down");
}

#[test]
fn needs_you_lines_name_what_to_do() {
    let item = |kind: &str| NeedsYou {
        kind: kind.into(),
        id: "TRU-1".into(),
        title: "T".into(),
        url: "u".into(),
        detail: None,
    };
    let items: Vec<_> = ["approve", "merge", "blocked", "watch"].map(item).into();
    assert_eq!(words::needs_you_heading(&items), "Needs you (4)");
    let lines: Vec<_> = items.iter().map(words::needs_you).collect();
    assert_eq!(lines, ["Approve the spec: TRU-1 T", "Merge: TRU-1 T", "Blocked: TRU-1 T", "watch: TRU-1 T"]);
}

#[test]
fn columns_gates_and_prs_read_as_on_the_board() {
    assert_eq!(words::column("Build", 3), "Build (3)");
    assert_eq!(words::gate(&Gate { stage: "Plan".into(), round: 1, pass: true, at: None }), "Plan round 1: pass");
    assert_eq!(words::gate(&Gate { stage: "Verify".into(), round: 2, pass: false, at: None }), "Verify round 2: fail");
    let pr = |checks, merged| {
        words::pr(&Pr { number: 4, title: "t".into(), url: "u".into(), checks, merged, ..Default::default() })
    };
    assert_eq!(pr(Checks::Pass, false), "PR #4 checks pass");
    assert_eq!(pr(Checks::Fail, false), "PR #4 checks fail");
    assert_eq!(pr(Checks::Pending, false), "PR #4 checks pending");
    assert_eq!(pr(Checks::Unknown, false), "PR #4 checks unknown");
    assert_eq!(pr(Checks::Fail, true), "PR #4 merged");
}

#[test]
fn rollouts_show_their_step_and_whether_they_are_failing() {
    let r = |phase: &str, analysis: Option<&str>| Rollout {
        name: "web".into(),
        step: 2,
        steps: 5,
        weight: 20,
        phase: phase.into(),
        analysis: analysis.map(Into::into),
    };
    assert_eq!(words::rollout(&r("Paused", Some("Running"))), "web: step 2 of 5 at 20%, Paused, analysis Running");
    assert_eq!(words::rollout(&r("Aborted", None)), "web: step 2 of 5 at 20%, Aborted");
    assert!(!words::rollout_failing(&r("Paused", Some("Running"))));
    assert!(words::rollout_failing(&r("Aborted", None)));
    assert!(words::rollout_failing(&r("Degraded", None)));
    assert!(words::rollout_failing(&r("Progressing", Some("Failed"))));
}

#[test]
fn an_agents_ask_says_what_it_needs() {
    let ask = NeedsYou {
        kind: "ask".into(),
        id: "TRU-13".into(),
        title: "Android app".into(),
        url: "u".into(),
        detail: Some("Try the APK on your phone".into()),
    };
    assert_eq!(words::needs_you(&ask), "Asked: TRU-13 Android app · Try the APK on your phone");
}

const STATES: &str = include_str!("../../app/tests/fixtures/states.json");

fn states() -> board_api::Snapshot {
    serde_json::from_str(STATES).unwrap()
}

fn find<'a>(snap: &'a board_api::Snapshot, id: &str) -> &'a board_api::Ticket {
    fn walk<'a>(t: &'a board_api::Ticket, id: &str) -> Option<&'a board_api::Ticket> {
        (t.id == id).then_some(t).or_else(|| t.children.iter().find_map(|c| walk(c, id)))
    }
    snap.columns.iter().flat_map(|c| &c.tickets).find_map(|t| walk(t, id)).unwrap()
}

// AC-6: one line counts each state, each ticket once and an epic through its sub-tickets.
#[test]
fn the_summary_counts_each_state() {
    let snap = states();
    assert_eq!(words::summary(&snap), "2 need you · 2 working · 3 stuck · 1 waiting");
    let kinds: Vec<_> = words::summary_parts(&snap).into_iter().map(|(k, _)| k).collect();
    assert_eq!(kinds, board_core::state::KINDS);
    let mut one = snap.clone();
    one.columns.retain(|c| c.stage == "Ready for approval");
    assert_eq!(words::summary(&one), "1 needs you · 0 working · 0 stuck · 0 waiting");
}

// AC-2, AC-3, AC-4 and AC-9: each card's state line, worded once for every client.
#[test]
fn each_state_and_reason_is_worded_with_its_time() {
    let snap = states();
    let now = snap.generated_at;
    let line = |id: &str| words::state_line(find(&snap, id), now).unwrap();
    assert_eq!(line("TRU-60"), "Working · moved 4 min ago");
    assert_eq!(line("TRU-64"), "Working · quiet for 45 min");
    assert_eq!(line("TRU-67"), "Stuck · no activity for 3 h");
    assert_eq!(line("TRU-63"), "Stuck · CI red for 1 h, no push");
    assert_eq!(line("TRU-65"), "Stuck · rollout web aborted");
    assert_eq!(line("TRU-62"), "Stuck · TRU-63 is stuck");
    assert_eq!(line("TRU-61"), "Needs you · approve the spec · moved 10 min ago");
    assert_eq!(line("TRU-68"), "Needs you · merge the PR · moved 15 min ago");
    assert_eq!(line("TRU-66"), "Waiting · in Outcome · moved 3 h ago");
    let stuck: Vec<_> = board_core::state::stuck(&snap).iter().map(|t| words::stuck_item(t, now)).collect();
    assert_eq!(
        stuck,
        [
            "TRU-67 An idle plan · no activity for 3 h",
            "TRU-63 Draw the states · CI red for 1 h, no push",
            "TRU-65 A failed rollout · rollout web aborted"
        ]
    );
    assert_eq!(words::stuck_heading(3), "Stuck (3)");
}

#[test]
fn reasons_without_a_time_or_from_a_newer_server_still_read() {
    use board_api::{Ticket, TicketState};
    let t = |kind: &str, reason: &str| Ticket {
        state: Some(TicketState { kind: kind.into(), reason: reason.into(), subject: None, since: None }),
        ..Ticket::default()
    };
    assert_eq!(words::state_line(&t("stuck", "no_activity"), 0).unwrap(), "Stuck · no activity on record");
    assert_eq!(words::state_line(&t("stuck", "checks_pending"), 0).unwrap(), "Stuck · checks pending a while");
    assert_eq!(words::state_line(&t("paused", "later"), 0).unwrap(), "paused · later");
    assert_eq!(words::state_line(&Ticket::default(), 0), None);
    let rollout = |phase: &str, analysis: Option<&str>| Ticket {
        state: Some(TicketState {
            kind: "stuck".into(),
            reason: "rollout_failed".into(),
            subject: Some("web".into()),
            since: None,
        }),
        rollouts: vec![Rollout {
            name: "web".into(),
            step: 1,
            steps: 3,
            weight: 0,
            phase: phase.into(),
            analysis: analysis.map(Into::into),
        }],
        ..Ticket::default()
    };
    assert_eq!(words::reason(&rollout("Degraded", None), 0).unwrap(), "rollout web degraded");
    assert_eq!(words::reason(&rollout("Paused", Some("Failed")), 0).unwrap(), "rollout web analysis failed");
}

// AC-8: the card's fields from Linear, worded like Linear's.
#[test]
fn priority_and_sub_ticket_progress_read_like_linear() {
    let snap = states();
    assert_eq!(words::sub_tickets(find(&snap, "TRU-62")).unwrap(), "3/4 sub-tickets done");
    assert_eq!(words::sub_tickets(find(&snap, "TRU-60")), None);
    let older = board_api::Ticket { children: vec![board_api::Ticket::default(); 2], ..Default::default() };
    assert_eq!(words::sub_tickets(&older).unwrap(), "2 open sub-tickets");
    let names: Vec<_> = (0..=4).map(words::priority).collect();
    assert_eq!(names, [None, Some("Urgent"), Some("High"), Some("Medium"), Some("Low")]);
}

// Until every source has read, the board says so instead of counting states.
#[test]
fn states_wait_for_every_sources_first_read() {
    let mut snap = states();
    assert!(board_core::state::settled(&snap));
    snap.sources[1].last_good = None;
    assert!(!board_core::state::settled(&snap));
    assert_eq!(words::unsettled(&snap), "States show once github has read");
}

// A source the snapshot doesn't list hasn't read: states wait for it too.
#[test]
fn a_source_missing_from_the_snapshot_holds_states_back() {
    let mut snap = states();
    snap.sources.retain(|s| s.name == "linear");
    assert!(!board_core::state::settled(&snap));
    assert_eq!(words::unsettled(&snap), "States show once github has read");
    snap.sources.clear();
    assert_eq!(words::unsettled(&snap), "States show once linear and github have read");
}

// The server counts once Linear and GitHub have read; a cluster that never
// reads (no RBAC, API down) mustn't hide the states for good.
#[test]
fn a_third_source_that_never_reads_does_not_hold_states_back() {
    let mut snap = states();
    snap.sources.push(board_api::SourceStatus {
        name: "cluster".into(),
        last_good: None,
        last_error: Some("403".into()),
    });
    assert!(board_core::state::settled(&snap));
}

// An older server sends no states, so there are none to count.
#[test]
fn a_snapshot_without_states_has_none_known() {
    let mut snap = states();
    assert!(board_core::state::known(&snap));
    fn clear(t: &mut board_api::Ticket) {
        t.state = None;
        t.children.iter_mut().for_each(clear);
    }
    snap.columns.iter_mut().flat_map(|c| &mut c.tickets).for_each(clear);
    assert!(!board_core::state::known(&snap));
}

#[test]
fn a_card_names_its_repo_without_the_owner() {
    assert_eq!(words::repo_name("bbooth/sdlc-board"), "sdlc-board");
    assert_eq!(words::repo_name("local"), "local");
}

// An epic that is itself Blocked or asked about is in Needs you, so the
// summary counts it there too, alongside its sub-tickets.
#[test]
fn an_epic_in_needs_you_is_counted_there() {
    let mut snap = states();
    let epic = snap.columns.iter_mut().flat_map(|c| &mut c.tickets).find(|t| t.id == "TRU-62").unwrap();
    epic.state =
        Some(board_api::TicketState { kind: "needs_you".into(), reason: "blocked".into(), ..Default::default() });
    assert_eq!(words::summary(&snap), "3 need you · 2 working · 3 stuck · 1 waiting");
}

#[test]
fn a_planned_ticket_reads_as_waiting_and_leaves_the_stuck_list() {
    let mut snap = states();
    let idle = snap.columns.iter_mut().flat_map(|c| &mut c.tickets).find(|t| t.id == "TRU-67").unwrap();
    idle.not_started = true;
    idle.state = Some(board_core::state::of(idle, None, snap.generated_at, &board_core::Thresholds::default()));
    let now = snap.generated_at;
    assert_eq!(words::state_line(find(&snap, "TRU-67"), now).unwrap(), "Waiting · not started");
    assert_eq!(words::summary(&snap), "2 need you · 2 working · 2 stuck · 2 waiting");
    let stuck: Vec<_> = board_core::state::stuck(&snap).iter().map(|t| t.id.as_str()).collect();
    assert_eq!(stuck, ["TRU-63", "TRU-65"]);

    // A client from before not_started drops the field it doesn't know, and
    // words the same state as any ticket waiting in its stage.
    let mut json = serde_json::to_value(find(&snap, "TRU-67")).unwrap();
    json.as_object_mut().unwrap().remove("not_started");
    let old: board_api::Ticket = serde_json::from_value(json).unwrap();
    assert_eq!(words::state_line(&old, now).unwrap(), "Waiting · in Plan · moved 3 h ago");
}
