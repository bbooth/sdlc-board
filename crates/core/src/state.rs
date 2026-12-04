//! Whose turn each ticket is: the owner's, an agent's that is moving or
//! stuck, or nobody's yet. The server works it out with its thresholds and
//! puts it in the snapshot, so every client shows the same.

use crate::words::rollout_failing;
use board_api::{Checks, Snapshot, Ticket, TicketState};

/// Every state's kind, in the order the board counts them.
pub const KINDS: [&str; 4] = ["needs_you", "working", "stuck", "waiting"];

/// The stages where an agent has the ticket.
pub const AGENT_STAGES: [&str; 7] = ["Spec", "Plan", "Build", "Verify", "Adversarial review", "PR review", "Rollout"];

/// Seconds after which a ticket's quiet means something.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    /// Activity newer than this is Working.
    pub working: i64,
    /// No activity for longer than this is Stuck.
    pub stuck: i64,
    /// Checks red or pending for longer than this are Stuck.
    pub ci: i64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self { working: 30 * 60, stuck: 2 * 3600, ci: 3600 }
    }
}

fn state(kind: &str, reason: &str, subject: Option<String>, since: Option<i64>) -> TicketState {
    TicketState { kind: kind.into(), reason: reason.into(), subject, since }
}

/// The ticket's state at `now` (Unix seconds). `owner` is its Needs you
/// kind when it's listed there. A ticket with open sub-tickets is worked on
/// through them, so its state is theirs: Stuck if one is, else Working if
/// one is, else Waiting. Their own states must be filled in first.
pub fn of(t: &Ticket, owner: Option<&str>, now: i64, th: &Thresholds) -> TicketState {
    if let Some(kind) = owner {
        return state("needs_you", kind, None, t.last_activity);
    }
    if !t.children.is_empty() {
        let kids: Vec<(&str, &TicketState)> =
            t.children.iter().filter_map(|c| Some((c.id.as_str(), c.state.as_ref()?))).collect();
        let first = |kind: &str| kids.iter().find(|(_, s)| s.kind == kind);
        let (kind, child) = match (first("stuck"), first("working")) {
            (Some(c), _) => ("stuck", Some(c)),
            (None, Some(c)) => ("working", Some(c)),
            _ => ("waiting", None),
        };
        let subject = child.map(|(id, _)| (*id).to_string());
        return state(kind, "sub_tickets", subject, last_activity(t));
    }
    if !AGENT_STAGES.contains(&t.stage.as_str()) {
        return state("waiting", &t.stage, None, t.last_activity);
    }
    // Quiet is measured up to when this ticket's data was read, so data a
    // failing source kept doesn't make it look idle.
    let now = t.read_at.map_or(now, |r| r.min(now));
    // A failure nobody fixes is Stuck however busy the ticket looks.
    if let Some(pr) = t.pr.as_ref().filter(|p| !p.merged) {
        let long = |since: Option<i64>| since.is_some_and(|s| now - s > th.ci);
        // Red checks belong to the head commit, so red for an hour means no push since.
        if pr.checks == Checks::Fail && long(pr.checks_since.max(pr.head_at)) {
            return state("stuck", "ci_red", None, pr.checks_since.max(pr.head_at));
        }
        if pr.checks == Checks::Pending && long(pr.checks_since) {
            return state("stuck", "checks_pending", None, pr.checks_since);
        }
    }
    if let Some(r) = t.rollouts.iter().find(|r| rollout_failing(r)) {
        return state("stuck", "rollout_failed", Some(r.name.clone()), None);
    }
    // A planned sub-ticket waits its turn; a Spec nobody started still needs
    // writing, and a PR means work began even if Linear wasn't moved. The
    // reason stays the stage so an older client reads "Waiting · in Build".
    if t.not_started && t.stage != "Spec" && t.pr.is_none() {
        return state("waiting", &t.stage, None, t.last_activity);
    }
    let last = t.last_activity;
    match last.map(|at| now - at) {
        Some(quiet) if quiet <= th.working => state("working", "moved", None, last),
        // Still the agent's turn and not yet Stuck: CI running, a long build.
        Some(quiet) if quiet <= th.stuck => state("working", "quiet", None, last),
        _ => state("stuck", "no_activity", None, last),
    }
}

/// The newest activity on the ticket or any of its sub-tickets.
pub fn last_activity(t: &Ticket) -> Option<i64> {
    t.children.iter().map(last_activity).fold(t.last_activity, Option::max)
}

/// Fills in the state of the ticket and its sub-tickets. `owner` gives a
/// ticket's Needs you kind by its id.
pub fn fill<'a>(t: &mut Ticket, owner: &impl Fn(&str) -> Option<&'a str>, now: i64, th: &Thresholds) {
    for c in &mut t.children {
        fill(c, owner, now, th);
    }
    t.state = Some(of(t, owner(&t.id), now, th));
}

/// The sources a ticket's state is worked out from.
pub const STATE_SOURCES: [&str; 2] = ["linear", "github"];

/// Whether the snapshot's states can be trusted: Linear and GitHub have
/// each read once, as the server waits for before counting. Before that a
/// ticket can look idle only because its PR isn't read yet. A source
/// missing from the list hasn't read; others, such as the cluster, aren't waited for.
pub fn settled(snap: &Snapshot) -> bool {
    unread(snap).is_empty()
}

/// The [`STATE_SOURCES`] that haven't read yet.
pub fn unread(snap: &Snapshot) -> Vec<&'static str> {
    let read = |name: &str| snap.sources.iter().any(|s| s.name == name && s.last_good.is_some());
    STATE_SOURCES.into_iter().filter(|n| !read(n)).collect()
}

/// Whether the server worked out states at all: an older one sends none.
pub fn known(snap: &Snapshot) -> bool {
    counted(snap).iter().any(|t| t.state.is_some())
}

/// The tickets the board counts: each ticket without sub-tickets once, an
/// epic through its sub-tickets, unless the epic itself is in Needs you, so
/// the count agrees with that list.
pub fn counted(snap: &Snapshot) -> Vec<&Ticket> {
    fn walk<'a>(t: &'a Ticket, out: &mut Vec<&'a Ticket>) {
        let owner = t.state.as_ref().is_some_and(|s| s.kind == "needs_you");
        if (t.children.is_empty() || owner) && !out.iter().any(|o| o.id == t.id) {
            out.push(t);
        }
        t.children.iter().for_each(|c| walk(c, out));
    }
    let mut out = Vec::new();
    snap.columns.iter().flat_map(|c| &c.tickets).for_each(|t| walk(t, &mut out));
    out
}

/// How many counted tickets are in each of [`KINDS`], in that order.
pub fn counts(snap: &Snapshot) -> [(&'static str, usize); 4] {
    let tickets = counted(snap);
    KINDS.map(|k| (k, tickets.iter().filter(|t| t.state.as_ref().is_some_and(|s| s.kind == k)).count()))
}

/// The counted tickets that are Stuck, for the Stuck list under Needs you.
pub fn stuck(snap: &Snapshot) -> Vec<&Ticket> {
    counted(snap).into_iter().filter(|t| t.state.as_ref().is_some_and(|s| s.kind == "stuck")).collect()
}
