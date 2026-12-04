//! The board snapshot: what the server serves at `/v1/snapshot` and every
//! build of the app draws. Shared so the two can't drift apart.

use serde::{Deserialize, Serialize};

/// The pipeline's stages in board order, as named by the Stage label group.
#[rustfmt::skip]
pub const STAGES: [&str; 11] = [
    "Intake", "Spec", "Ready for approval", "Plan", "Build", "Verify",
    "Adversarial review", "PR review", "Rollout", "Outcome", "Blocked",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Unix seconds when the server built this snapshot.
    pub generated_at: i64,
    pub sources: Vec<SourceStatus>,
    /// One per entry of [`STAGES`], in that order.
    pub columns: Vec<Column>,
    /// What waits on the owner, shown above the columns.
    #[serde(default)]
    pub needs_you: Vec<NeedsYou>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceStatus {
    pub name: String,
    /// Unix seconds when the oldest data shown was read: the last read that
    /// succeeded, or older parts of it kept after their reads failed.
    pub last_good: Option<i64>,
    /// What failed in the last read, in whole or in part.
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub stage: String,
    pub tickets: Vec<Ticket>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ticket {
    /// The tracker's identifier, e.g. `TRU-8`.
    pub id: String,
    pub title: String,
    pub url: String,
    /// The repo from the board's settings this ticket belongs to.
    pub repo: String,
    pub stage: String,
    pub children: Vec<Ticket>,
    #[serde(default)]
    pub gate: Option<Gate>,
    #[serde(default)]
    pub pr: Option<Pr>,
    /// Canary rollouts in flight that release this ticket.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rollouts: Vec<Rollout>,
    /// Unix seconds of the newest Linear update or comment, PR update or
    /// gate record: the last time anyone moved it.
    #[serde(default)]
    pub last_activity: Option<i64>,
    /// Its Type label: `Feature`, `Bug` or `Chore`.
    #[serde(default)]
    pub type_label: Option<String>,
    /// Linear's priority: 0 none, 1 urgent, 2 high, 3 medium, 4 low.
    #[serde(default)]
    pub priority: u8,
    #[serde(default)]
    pub assignee: Option<String>,
    /// Its sub-tickets in Linear, done ones included (the board shows only
    /// the open ones as children).
    #[serde(default)]
    pub children_done: u32,
    #[serde(default)]
    pub children_total: u32,
    /// What an agent asked the owner for, while the ticket has the
    /// `Waiting on owner` label.
    #[serde(default)]
    pub ask: Option<String>,
    /// Whose turn it is, worked out by the server; `None` from an older one.
    #[serde(default)]
    pub state: Option<TicketState>,
    /// Unix seconds the oldest data on the card was read: older than the
    /// snapshot when a source keeps failing and its last data is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_at: Option<i64>,
    /// Planned but not begun: Linear's Backlog, Todo or Triage. `false`
    /// from an older server.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_started: bool,
}

/// One of `needs_you`, `working`, `stuck` or `waiting`, why, and since
/// when. The clients word it against their own clock.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TicketState {
    pub kind: String,
    /// Needs you: the Needs you kind (`approve`, `merge`, `blocked`, `ask`).
    /// Working: `moved`, or `quiet` (no move within the working threshold,
    /// not yet Stuck). Stuck: `no_activity`, `ci_red`, `checks_pending` or
    /// `rollout_failed`. Waiting: the stage it waits in, or `not_started`
    /// for a planned ticket in an agent stage nobody has begun. A ticket with open sub-tickets:
    /// `sub_tickets`, with the one that set it as the subject.
    pub reason: String,
    /// What the reason is about, e.g. the failed rollout's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// Unix seconds the reason holds since: the last activity, the first
    /// failure, the first pending run. `None` when that isn't known: no
    /// activity on record, or a failed rollout (Argo gives no time).
    #[serde(default)]
    pub since: Option<i64>,
}

// Fields added to /v1 later carry #[serde(default)], so an app can read an
// older server.

/// A gate record's result: `stage` is a gate name such as `Verify`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub stage: String,
    pub round: u32,
    pub pass: bool,
    /// When it was recorded (RFC 3339, UTC), if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pr {
    pub number: u64,
    pub title: String,
    pub url: String,
    /// Its checks while open; meaningless once `merged`.
    pub checks: Checks,
    #[serde(default)]
    pub merged: bool,
    /// Unix seconds GitHub last updated it (a push, a review, a comment).
    #[serde(default)]
    pub updated_at: Option<i64>,
    /// Unix seconds its checks have been in their state since: the first
    /// failure, the first run started, or the last to pass.
    #[serde(default)]
    pub checks_since: Option<i64>,
    /// Unix seconds of its head commit: a push, unlike `updated_at`, which a
    /// comment or a label also moves.
    #[serde(default)]
    pub head_at: Option<i64>,
}

/// An Argo canary rollout that hasn't finished: a new version is partway
/// out, paused, or aborted back to the stable one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rollout {
    /// The Rollout's name, e.g. `web`.
    pub name: String,
    /// The canary step it's on, counted from 1, of `steps`.
    pub step: u32,
    pub steps: u32,
    /// Percent of traffic on the new version.
    pub weight: u32,
    /// Argo's phase (`Progressing`, `Paused`, `Degraded`), or `Aborted`.
    pub phase: String,
    /// The state of its latest analysis run (`Running`, `Successful`,
    /// `Failed`, `Error`, `Inconclusive`), if one has started.
    #[serde(default)]
    pub analysis: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Checks {
    Pass,
    Fail,
    Pending,
    /// Not read (its read failed with nothing earlier to keep), or a state
    /// from a newer server.
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NeedsYou {
    /// `approve` (a spec), `merge` (a green PR), `blocked`, or `ask`
    /// (an agent's ask, in `detail`).
    pub kind: String,
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}
