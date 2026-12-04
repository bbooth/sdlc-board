//! How the board's lines are worded, so every client says the same thing.

use crate::REFRESH;
use board_api::{Checks, Gate, NeedsYou, Pr, Rollout, Snapshot, SourceStatus, Ticket};

/// "Couldn't refresh from https://board.trulinc.com: no answer in time".
pub fn couldnt_refresh(url: &str, problem: &str) -> String {
    format!("Couldn't refresh from {url}: {problem}")
}

/// What shows before the first board: that it's loading, or, after a
/// failed read, when the next is due.
pub fn no_board(url: &str, failed: bool) -> String {
    match failed {
        true => format!("No board yet: the next read is due within {} s.", REFRESH.as_secs()),
        false => format!("Loading from {url}…"),
    }
}

/// `secs` as "12 s ago", "5 min ago", "3 h ago" or, from two days, "4 d ago".
pub fn ago(secs: i64) -> String {
    format!("{} ago", span(secs))
}

/// "Last refreshed: linear 0 s ago, github 10 min ago". `now` is Unix seconds.
pub fn refreshed(sources: &[SourceStatus], now: i64) -> String {
    let read = |s: &SourceStatus| format!("{} {}", s.name, s.last_good.map_or("never".into(), |t| ago(now - t)));
    format!("Last refreshed: {}", sources.iter().map(read).collect::<Vec<_>>().join(", "))
}

/// A failing source with its last good read and error, or `None` if it's fine.
pub fn stale(s: &SourceStatus, now: i64) -> Option<String> {
    let err = s.last_error.as_ref()?;
    let when = match s.last_good {
        Some(t) => format!("last good read {:02}:{:02} UTC, {}", t % 86400 / 3600, t % 3600 / 60, ago(now - t)),
        None => "no good read yet".into(),
    };
    Some(format!("{} is stale ({when}): {err}", s.name))
}

/// "Needs you (3)".
pub fn needs_you_heading(items: &[NeedsYou]) -> String {
    format!("Needs you ({})", items.len())
}

/// "Approve the spec: TRU-20 A spec", or for an agent's ask
/// "Asked: TRU-13 Android app · Try the APK on your phone".
pub fn needs_you(n: &NeedsYou) -> String {
    let what = match n.kind.as_str() {
        "approve" => "Approve the spec",
        "merge" => "Merge",
        "blocked" => "Blocked",
        "ask" => "Asked",
        // A kind from a newer server: show it as it is rather than mislabel it.
        other => other,
    };
    let detail = n.detail.as_ref().map_or(String::new(), |d| format!(" · {d}"));
    format!("{what}: {} {}{detail}", n.id, n.title)
}

/// "Build (3)".
pub fn column(stage: &str, tickets: usize) -> String {
    format!("{stage} ({tickets})")
}

/// "Plan round 1: pass".
pub fn gate(g: &Gate) -> String {
    format!("{} round {}: {}", g.stage, g.round, if g.pass { "pass" } else { "fail" })
}

/// "PR #4 checks pending", or "PR #2 merged".
pub fn pr(p: &Pr) -> String {
    let state = match (p.merged, p.checks) {
        (true, _) => "merged",
        (_, Checks::Pass) => "checks pass",
        (_, Checks::Fail) => "checks fail",
        (_, Checks::Pending) => "checks pending",
        (_, Checks::Unknown) => "checks unknown",
    };
    format!("PR #{} {state}", p.number)
}

/// "booking: step 2 of 5 at 20%, Paused, analysis Running".
pub fn rollout(r: &Rollout) -> String {
    let analysis = r.analysis.as_ref().map_or(String::new(), |a| format!(", analysis {a}"));
    format!("{}: step {} of {} at {}%, {}{analysis}", r.name, r.step, r.steps, r.weight, r.phase)
}

/// Whether a rollout is going wrong, so it's drawn as an error.
pub fn rollout_failing(r: &Rollout) -> bool {
    matches!(r.phase.as_str(), "Aborted" | "Degraded")
        || matches!(r.analysis.as_deref(), Some("Failed" | "Error" | "Inconclusive"))
}

/// `secs` as "12 s", "5 min", "3 h" or, from two days, "4 d".
pub fn span(secs: i64) -> String {
    match secs.max(0) {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s if s < 2 * 86400 => format!("{} h", s / 3600),
        s => format!("{} d", s / 86400),
    }
}

/// A state's name: "Needs you", "Working", "Stuck" or "Waiting".
pub fn state_name(kind: &str) -> &str {
    match kind {
        "needs_you" => "Needs you",
        "working" => "Working",
        "stuck" => "Stuck",
        "waiting" => "Waiting",
        other => other,
    }
}

/// The summary's parts with the kind each counts, so a client can color
/// them: "2 need you", "3 working", "1 stuck", "4 waiting".
pub fn summary_parts(snap: &Snapshot) -> Vec<(&'static str, String)> {
    crate::state::counts(snap)
        .into_iter()
        .map(|(kind, n)| {
            let what = match (kind, n) {
                ("needs_you", 1) => "needs you",
                ("needs_you", _) => "need you",
                (k, _) => k,
            };
            (kind, format!("{n} {what}"))
        })
        .collect()
}

/// "2 need you · 3 working · 1 stuck · 4 waiting".
pub fn summary(snap: &Snapshot) -> String {
    summary_parts(snap).into_iter().map(|(_, p)| p).collect::<Vec<_>>().join(" · ")
}

/// What shows in place of the summary until every source has read once.
pub fn unsettled(snap: &Snapshot) -> String {
    let unread = crate::state::unread(snap);
    format!("States show once {} {} read", unread.join(" and "), if unread.len() == 1 { "has" } else { "have" })
}

/// The repo's name without its owner, "sdlc-board", for the card's first line.
pub fn repo_name(repo: &str) -> &str {
    repo.rsplit('/').next().unwrap_or(repo)
}

/// Why the ticket is in its state, at `now`: "moved 4 min ago", "no
/// activity for 3 h", "CI red for 1 h, no push", "rollout web aborted".
/// A state that names no time of its own ends with the last activity.
pub fn reason(t: &Ticket, now: i64) -> Option<String> {
    let s = t.state.as_ref()?;
    let since = |what: &str| s.since.map(|at| format!("{what} {}", span(now - at)));
    let moved = || t.last_activity.map(|at| format!(" · moved {}", ago(now - at))).unwrap_or_default();
    let subject = s.subject.as_deref().unwrap_or("a sub-ticket");
    Some(match (s.kind.as_str(), s.reason.as_str()) {
        ("needs_you", kind) => {
            let what = match kind {
                "approve" => "approve the spec",
                "merge" => "merge the PR",
                "blocked" => "blocked",
                "ask" => "asked you",
                other => other,
            };
            format!("{what}{}", moved())
        }
        (_, "moved") => s.since.map_or("moved".into(), |at| format!("moved {}", ago(now - at))),
        (_, "quiet") => since("quiet for").unwrap_or("quiet".into()),
        (_, "no_activity") => since("no activity for").unwrap_or("no activity on record".into()),
        (_, "ci_red") => format!("CI red for {}, no push", s.since.map_or("a while".into(), |at| span(now - at))),
        (_, "checks_pending") => format!("checks pending {}", s.since.map_or("a while".into(), |at| span(now - at))),
        (_, "rollout_failed") => {
            let r = t.rollouts.iter().find(|r| Some(&r.name) == s.subject.as_ref());
            let how = match r {
                Some(r) if matches!(r.phase.as_str(), "Aborted" | "Degraded") => r.phase.to_lowercase(),
                Some(Rollout { analysis: Some(a), .. }) => format!("analysis {}", a.to_lowercase()),
                _ => "failed".into(),
            };
            format!("rollout {subject} {how}")
        }
        ("stuck", "sub_tickets") => format!("{subject} is stuck"),
        ("working", "sub_tickets") => format!("{subject} is moving"),
        ("waiting", "sub_tickets") => format!("on its sub-tickets{}", moved()),
        ("waiting", _) if t.not_started => "not started".into(),
        ("waiting", stage) => format!("in {stage}{}", moved()),
        (_, other) => other.into(),
    })
}

/// "Working · moved 4 min ago": the card's state line.
pub fn state_line(t: &Ticket, now: i64) -> Option<String> {
    let s = t.state.as_ref()?;
    Some(format!("{} · {}", state_name(&s.kind), reason(t, now)?))
}

/// "Stuck (2)".
pub fn stuck_heading(n: usize) -> String {
    format!("Stuck ({n})")
}

/// "TRU-11 Stuck build · CI red for 1 h, no push".
pub fn stuck_item(t: &Ticket, now: i64) -> String {
    format!("{} {} · {}", t.id, t.title, reason(t, now).unwrap_or_default())
}

/// Linear's priority by name, or `None` for no priority.
pub fn priority(p: u8) -> Option<&'static str> {
    match p {
        1 => Some("Urgent"),
        2 => Some("High"),
        3 => Some("Medium"),
        4 => Some("Low"),
        _ => None,
    }
}

/// "3/4 sub-tickets done", or from a server that doesn't count them, "2
/// open sub-tickets". `None` for a ticket with none.
pub fn sub_tickets(t: &Ticket) -> Option<String> {
    match (t.children_total, t.children.len()) {
        (0, 0) => None,
        (0, 1) => Some("1 open sub-ticket".into()),
        (0, n) => Some(format!("{n} open sub-tickets")),
        (total, _) => Some(format!("{}/{total} sub-tickets done", t.children_done)),
    }
}
