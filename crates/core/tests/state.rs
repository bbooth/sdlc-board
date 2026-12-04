use board_api::{Checks, Pr, Rollout, Ticket, TicketState};
use board_core::state::{self, AGENT_STAGES};
use board_core::Thresholds;

const NOW: i64 = 1_800_000_000;
const MIN: i64 = 60;

fn ticket(stage: &str, quiet: Option<i64>) -> Ticket {
    Ticket { id: "TRU-1".into(), stage: stage.into(), last_activity: quiet.map(|q| NOW - q), ..Ticket::default() }
}

fn of(t: &Ticket) -> (String, String) {
    let s = state::of(t, None, NOW, &Thresholds::default());
    (s.kind, s.reason)
}

fn pair(kind: &str, reason: &str) -> (String, String) {
    (kind.into(), reason.into())
}

#[test]
fn an_agent_stage_moved_recently_is_working_and_quiet_too_long_is_stuck() {
    for stage in AGENT_STAGES {
        assert_eq!(of(&ticket(stage, Some(29 * MIN))), pair("working", "moved"), "{stage}");
        assert_eq!(of(&ticket(stage, Some(31 * MIN))), pair("working", "quiet"), "{stage}");
        assert_eq!(of(&ticket(stage, Some(121 * MIN))), pair("stuck", "no_activity"), "{stage}");
        assert_eq!(of(&ticket(stage, None)), pair("stuck", "no_activity"), "{stage}: nothing on record");
    }
    let s = state::of(&ticket("Build", Some(29 * MIN)), None, NOW, &Thresholds::default());
    assert_eq!(s.since, Some(NOW - 29 * MIN));
}

#[test]
fn outside_an_agents_stages_a_ticket_waits() {
    for stage in ["Intake", "Outcome"] {
        assert_eq!(of(&ticket(stage, Some(10 * 3600))), pair("waiting", stage));
    }
}

#[test]
fn what_the_owner_must_do_wins() {
    let t = ticket("Build", Some(5 * 3600));
    let s = state::of(&t, Some("ask"), NOW, &Thresholds::default());
    assert_eq!((s.kind.as_str(), s.reason.as_str()), ("needs_you", "ask"));
}

fn with_pr(checks: Checks, since: i64, head: i64) -> Ticket {
    let pr = Pr { number: 1, checks, checks_since: Some(NOW - since), head_at: Some(NOW - head), ..Pr::default() };
    Ticket { pr: Some(pr), ..ticket("PR review", Some(MIN)) }
}

#[test]
fn a_failure_nobody_fixes_is_stuck_even_with_recent_activity() {
    assert_eq!(of(&with_pr(Checks::Fail, 61 * MIN, 70 * MIN)), pair("stuck", "ci_red"));
    assert_eq!(of(&with_pr(Checks::Pending, 61 * MIN, 70 * MIN)), pair("stuck", "checks_pending"));
    // Pushed after it went red: a fix is on its way, so the hour starts again.
    assert_eq!(of(&with_pr(Checks::Fail, 3 * 3600, 10 * MIN)), pair("working", "moved"));
    // Red for under an hour, or green, is still Working.
    assert_eq!(of(&with_pr(Checks::Fail, 59 * MIN, 70 * MIN)), pair("working", "moved"));
    assert_eq!(of(&with_pr(Checks::Pass, 5 * 3600, 5 * 3600)), pair("working", "moved"));
    let mut merged = with_pr(Checks::Fail, 5 * 3600, 5 * 3600);
    merged.pr.as_mut().unwrap().merged = true;
    assert_eq!(of(&merged), pair("working", "moved"));
    let aborted =
        Rollout { name: "web".into(), step: 2, steps: 5, weight: 20, phase: "Aborted".into(), analysis: None };
    let t = Ticket { rollouts: vec![aborted], ..ticket("Rollout", Some(MIN)) };
    let s = state::of(&t, None, NOW, &Thresholds::default());
    assert_eq!((s.kind.as_str(), s.reason.as_str(), s.subject.as_deref()), ("stuck", "rollout_failed", Some("web")));
}

#[test]
fn other_thresholds_move_the_lines() {
    let th = Thresholds { working: 5 * MIN, stuck: 10 * MIN, ci: 2 * MIN };
    let at = |quiet| state::of(&ticket("Build", Some(quiet)), None, NOW, &th).kind;
    let reason = |quiet| state::of(&ticket("Build", Some(quiet)), None, NOW, &th).reason;
    assert_eq!([at(4 * MIN), at(6 * MIN), at(11 * MIN)], ["working", "working", "stuck"]);
    assert_eq!([reason(4 * MIN), reason(6 * MIN)], ["moved", "quiet"]);
    let s = state::of(&with_pr(Checks::Fail, 3 * MIN, 3 * MIN), None, NOW, &th);
    assert_eq!(s.reason, "ci_red");
}

#[test]
fn an_epic_takes_its_state_from_its_sub_tickets() {
    let sub = |id: &str, stage: &str, quiet: i64| Ticket { id: id.into(), ..ticket(stage, Some(quiet)) };
    let epic = |kids: Vec<Ticket>| {
        // Quiet itself for ten hours: its tasks carry the work.
        let mut e = Ticket { id: "TRU-44".into(), children: kids, ..ticket("Build", Some(10 * 3600)) };
        state::fill(&mut e, &|id| (id == "TRU-13").then_some("ask"), NOW, &Thresholds::default());
        let s = e.state.unwrap();
        (s.kind, s.subject)
    };
    let both = vec![sub("TRU-2", "Build", 5 * MIN), sub("TRU-3", "Verify", 10 * 3600)];
    assert_eq!(epic(both), ("stuck".into(), Some("TRU-3".into())));
    assert_eq!(epic(vec![sub("TRU-2", "Build", 5 * MIN)]), ("working".into(), Some("TRU-2".into())));
    // Only the owner's ask left: the epic waits, and the ask is listed once, on its task.
    assert_eq!(epic(vec![sub("TRU-13", "Outcome", 5 * MIN)]), ("waiting".into(), None));
    let s = |t: &Ticket| t.state.as_ref().map(|s: &TicketState| s.kind.clone());
    let mut e = Ticket { children: vec![sub("TRU-13", "Outcome", 5 * MIN)], ..ticket("Build", None) };
    state::fill(&mut e, &|id| (id == "TRU-13").then_some("ask"), NOW, &Thresholds::default());
    assert_eq!(s(&e.children[0]).as_deref(), Some("needs_you"));
}

#[test]
fn a_planned_ticket_nobody_started_waits_rather_than_sticks() {
    let planned = |stage: &str| Ticket { not_started: true, ..ticket(stage, Some(3 * 3600)) };
    for stage in AGENT_STAGES.iter().filter(|s| **s != "Spec") {
        let s = state::of(&planned(stage), None, NOW, &Thresholds::default());
        // The reason is the stage, as for any Waiting ticket, so an older client still reads it.
        assert_eq!((s.kind.as_str(), s.reason.as_str()), ("waiting", *stage), "{stage}");
        assert_eq!(s.since, Some(NOW - 3 * 3600));
        // Once begun, the same quiet is Stuck.
        assert_eq!(of(&ticket(stage, Some(3 * 3600))), pair("stuck", "no_activity"), "{stage}");
    }
    // A spec nobody started still needs an agent to write it.
    assert_eq!(of(&planned("Spec")), pair("stuck", "no_activity"));
}

#[test]
fn a_planned_ticket_with_a_pr_or_a_failure_is_judged_as_started() {
    let planned = |t: Ticket| Ticket { not_started: true, ..t };
    // A failure nobody fixes is Stuck whatever Linear says.
    assert_eq!(of(&planned(with_pr(Checks::Fail, 61 * MIN, 70 * MIN))), pair("stuck", "ci_red"));
    assert_eq!(of(&planned(with_pr(Checks::Pending, 61 * MIN, 70 * MIN))), pair("stuck", "checks_pending"));
    let rollout =
        Rollout { name: "web".into(), step: 1, steps: 5, weight: 0, phase: "Degraded".into(), analysis: None };
    let failing = Ticket { rollouts: vec![rollout], ..ticket("Rollout", Some(MIN)) };
    assert_eq!(of(&planned(failing)), pair("stuck", "rollout_failed"));
    // A PR means work began though nobody moved the Linear status: quiet too long is Stuck.
    let pr = Pr { number: 1, checks: Checks::Pass, ..Pr::default() };
    let opened = Ticket { pr: Some(pr), ..ticket("Build", Some(3 * 3600)) };
    assert_eq!(of(&planned(opened)), pair("stuck", "no_activity"));
}
