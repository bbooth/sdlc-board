//! The signals a ticket's state is worked out from (TRU-45).

use board_api::{Checks, Gate, NeedsYou, Pr, Snapshot};
use board_server::{board, board::Issue, github, github::PrInfo, linear::parse_page, time::unix};
use serde_json::json;

// A page as Linear sends it, trimmed to what the board asks for.
fn page(nodes: serde_json::Value) -> String {
    json!({"data": {"issues": {"pageInfo": {"hasNextPage": false, "endCursor": null}, "nodes": nodes}}}).to_string()
}

fn node(id: &str, labels: &[(&str, Option<&str>)], comments: &[(&str, &str)]) -> serde_json::Value {
    let labels: Vec<_> =
        labels.iter().map(|(n, p)| json!({"name": n, "parent": p.map(|p| json!({"name": p}))})).collect();
    let comments: Vec<_> = comments.iter().map(|(b, at)| json!({"body": b, "createdAt": at})).collect();
    json!({"identifier": id, "title": format!("{id} title"), "url": format!("https://linear.app/t/{id}"),
           "updatedAt": "2026-12-03T01:00:00.000Z", "priority": 2, "assignee": {"name": "Brad"},
           "state": {"type": "started"}, "parent": null,
           "labels": {"nodes": labels}, "comments": {"nodes": comments},
           "children": {"nodes": [{"state": {"type": "completed"}}, {"state": {"type": "canceled"}},
                                  {"state": {"type": "completed"}}, {"state": {"type": "started"}}]}})
}

#[test]
fn rfc3339_times_become_unix_seconds() {
    assert_eq!(unix("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(unix("2026-12-03T05:00:32.767Z"), Some(1_796_274_032));
    assert_eq!(unix("2024-02-29T12:00:00Z"), Some(1_709_208_000));
    assert_eq!(unix("2026-12-03T05:00:32+01:00"), None);
    assert_eq!(unix("yesterday"), None);
}

#[test]
fn a_ticket_reads_its_type_priority_assignee_sub_tickets_and_newest_activity() {
    let n = node(
        "TRU-44",
        &[("Feature", None), ("Build", Some("Stage"))],
        &[("Looks good", "2026-12-03T02:00:00.000Z"), ("### Gate: Plan (pass) · round 1", "2026-12-03T00:30:00.000Z")],
    );
    let issues = parse_page(&page(json!([n])), "bbooth/sdlc-board").unwrap().issues;
    let i = &issues[0];
    assert_eq!(i.type_label.as_deref(), Some("Feature"));
    assert_eq!((i.priority, i.assignee.as_deref()), (2, Some("Brad")));
    // Cancelled sub-tickets count as done, as Linear's own progress does.
    assert_eq!((i.children_done, i.children_total), (3, 4));
    // The comment at 02:00 is newer than the update at 01:00.
    assert_eq!(i.updated_at, unix("2026-12-03T02:00:00Z"));
    assert_eq!(i.ask, None);
}

#[test]
fn the_waiting_on_owner_label_carries_what_the_comment_naming_it_asks() {
    let comments = [
        ("### Gate: Build (pass) · round 1", "2026-12-03T03:00:00.000Z"),
        ("**Waiting on owner:** try the APK on your phone\nIt's at https://example", "2026-12-03T02:00:00.000Z"),
        ("Older", "2026-12-03T01:00:00.000Z"),
    ];
    let asked = node("TRU-13", &[("Waiting on owner", None)], &comments);
    let bare = node("TRU-32", &[("Waiting on owner", None)], &[("Run board-setup on Omarchy", "2026-12-03T01:00:00Z")]);
    let silent = node("TRU-33", &[("Waiting on owner", None)], &[]);
    let issues = parse_page(&page(json!([asked, bare, silent])), "r").unwrap().issues;
    let asks: Vec<Option<&str>> = issues.iter().map(|i| i.ask.as_deref()).collect();
    assert_eq!(
        asks,
        [Some("try the APK on your phone"), Some("Run board-setup on Omarchy"), Some("no comment says what")]
    );

    // The label alone on its line, then what's asked; and the label in lower case.
    let comment = [("**Waiting on owner**\n\nPaste the key", "2026-12-03T01:00:00Z")];
    let alone = node("TRU-34", &[("waiting on owner", None)], &comment);
    let issues = parse_page(&page(json!([alone])), "r").unwrap().issues;
    assert_eq!(issues[0].ask.as_deref(), Some("Paste the key"));
}

fn issue(id: &str, stage: &str, ask: Option<&str>, open: bool) -> Issue {
    let url = format!("https://linear.app/t/{id}");
    let (stage, ask) = (Some(stage.into()), ask.map(String::from));
    Issue { id: id.into(), title: format!("{id} title"), url, repo: "r".into(), stage, open, ask, ..Issue::default() }
}

#[test]
fn an_ask_shows_in_needs_you_until_the_label_comes_off() {
    let issues = [
        issue("TRU-8", "Ready for approval", None, true),
        issue("TRU-13", "Outcome", Some("try the APK on your phone"), true),
        // The label came off: Linear sends no ask.
        issue("TRU-32", "Outcome", None, true),
        issue("TRU-3", "Outcome", Some("long done"), false),
        // Already listed as blocked: listed once.
        issue("TRU-11", "Blocked", Some("pick a fix"), true),
    ];
    let items = board::needs_you(&issues, &[]);
    let got: Vec<(&str, &str, Option<&str>)> =
        items.iter().map(|n| (n.kind.as_str(), n.id.as_str(), n.detail.as_deref())).collect();
    let ask = ("ask", "TRU-13", Some("try the APK on your phone"));
    // The blocked entry carries the ask's words rather than losing them.
    assert_eq!(got, [("approve", "TRU-8", None), ("blocked", "TRU-11", Some("pick a fix")), ask]);
}

#[test]
fn last_activity_is_the_newest_of_the_ticket_its_pushes_and_its_gate() {
    // A comment on the PR moves its update time at 09:00; that's not the agent moving it.
    let pr = |pushed: &str| PrInfo {
        repo: "r".into(),
        ticket: "TRU-45".into(),
        pr: Pr {
            number: 1,
            checks: Checks::Pending,
            head_at: unix(pushed),
            updated_at: unix("2026-12-03T09:00:00Z"),
            ..Pr::default()
        },
        draft: false,
        by_branch: true,
        gate: Some(Gate { stage: "Build".into(), round: 1, pass: true, at: Some("2026-12-03T04:00:00.000Z".into()) }),
        at: "sha1".into(),
        gate_read: true,
        read_at: 0,
    };
    let mut i = issue("TRU-45", "Build", None, true);
    i.updated_at = unix("2026-12-03T01:00:00Z");
    let at = |prs: &[PrInfo]| board::columns(std::slice::from_ref(&i), prs, &[])[4].tickets[0].last_activity;
    assert_eq!(at(&[]), unix("2026-12-03T01:00:00Z"));
    // The gate at the PR's head was recorded at 04:00, after the push at 03:00.
    assert_eq!(at(&[pr("2026-12-03T03:00:00Z")]), unix("2026-12-03T04:00:00Z"));
    assert_eq!(at(&[pr("2026-12-03T05:00:00Z")]), unix("2026-12-03T05:00:00Z"));
}

#[test]
fn checks_say_since_when_they_are_red_pending_or_green() {
    let run = |status: &str, conclusion: Option<&str>, started: &str, done: Option<&str>| json!({"status": status, "conclusion": conclusion, "started_at": started, "completed_at": done});
    let runs = |rs: Vec<serde_json::Value>| json!({"check_runs": rs});
    let red = runs(vec![
        run("completed", Some("success"), "2026-12-03T01:00:00Z", Some("2026-12-03T01:05:00Z")),
        run("completed", Some("failure"), "2026-12-03T01:00:00Z", Some("2026-12-03T01:10:00Z")),
        run("completed", Some("failure"), "2026-12-03T01:00:00Z", Some("2026-12-03T01:20:00Z")),
    ]);
    assert_eq!(github::checks_and_since(&red), (Checks::Fail, unix("2026-12-03T01:10:00Z")));
    let pending = runs(vec![
        run("completed", Some("success"), "2026-12-03T01:00:00Z", Some("2026-12-03T01:05:00Z")),
        run("in_progress", None, "2026-12-03T01:02:00Z", None),
    ]);
    assert_eq!(github::checks_and_since(&pending), (Checks::Pending, unix("2026-12-03T01:00:00Z")));
    let green = runs(vec![
        run("completed", Some("success"), "2026-12-03T01:00:00Z", Some("2026-12-03T01:05:00Z")),
        run("completed", Some("skipped"), "2026-12-03T01:00:00Z", Some("2026-12-03T01:07:00Z")),
    ]);
    assert_eq!(github::checks_and_since(&green), (Checks::Pass, unix("2026-12-03T01:07:00Z")));
    assert_eq!(github::checks_and_since(&runs(vec![])), (Checks::Pending, None));
}

#[test]
fn a_snapshot_from_before_these_fields_still_reads() {
    let old = r#"{"generated_at":1,"sources":[],"columns":[{"stage":"Build","tickets":[{"id":"TRU-9","title":"t",
        "url":"u","repo":"r","stage":"Build","children":[],"pr":{"number":1,"title":"t","url":"u","checks":"pass"}}]}],
        "needs_you":[{"kind":"merge","id":"TRU-9","title":"t","url":"u"}]}"#;
    let snap: Snapshot = serde_json::from_str(old).unwrap();
    let t = &snap.columns[0].tickets[0];
    assert_eq!((t.last_activity, t.priority, t.children_total, t.ask.as_ref()), (None, 0, 0, None));
    assert_eq!(t.pr.as_ref().unwrap().checks_since, None);
    assert!(!t.not_started, "an older server's ticket counts as started");
    assert_eq!(
        snap.needs_you[0],
        NeedsYou { kind: "merge".into(), id: "TRU-9".into(), title: "t".into(), url: "u".into(), detail: None }
    );
}

#[test]
fn a_ticket_in_backlog_todo_or_triage_has_not_started() {
    let with_state = |id: &str, kind: &str| {
        let mut n = node(id, &[("Plan", Some("Stage"))], &[]);
        n["state"]["type"] = json!(kind);
        n
    };
    let kinds = ["backlog", "unstarted", "triage", "started"];
    let nodes: Vec<_> = kinds.iter().enumerate().map(|(i, k)| with_state(&format!("TRU-{i}"), k)).collect();
    let issues = parse_page(&page(json!(nodes)), "r").unwrap().issues;
    let got: Vec<bool> = issues.iter().map(|i| i.not_started).collect();
    assert_eq!(got, [true, true, true, false]);
    // The board carries it onto the ticket the clients see.
    let cols = board::columns(&issues, &[], &[]);
    let plan = cols.iter().find(|c| c.stage == "Plan").unwrap();
    let carried: Vec<bool> = plan.tickets.iter().map(|t| t.not_started).collect();
    assert_eq!(carried, [true, true, true, false]);
}
