# Glossary

The board's words for what it shows. The pipeline's own words (stage,
gate, spec, Outcome) are in bbooth/agentic-sdlc.

- **Card:** one ticket on the board, in its stage's column, colored by its
  state, with its sub-tickets folded under it.
- **Summary:** the line at the top counting tickets in each state. A ticket
  with open sub-tickets is counted through them, not itself.
- **Needs you:** what waits on the owner: a spec to approve, a green PR to
  merge, a blocked ticket, or an **ask**.
- **Ask:** something an agent asked the owner for outside a sign-off (try
  an APK, run a setup command). The agent sets the Linear label
  `Waiting on owner` and starts a comment with "Waiting on owner:" saying
  what; the board shows it until the label comes off.
- **Last activity:** the newest of a Linear update or comment on the
  ticket, a push to its PR, and a gate recorded for it.
- **State:** whose turn a ticket is, one of the four below. The server
  works it out with the thresholds in `board.toml` (`[thresholds]`).
- **Working:** an agent's turn (Spec through Rollout) and not Stuck. It
  "moved" if its last activity is within the working threshold (30
  minutes), and is "quiet" after that until the stuck threshold.
- **Stuck:** an agent's turn and nothing has moved for the stuck
  threshold (2 hours), or something failed that nobody is fixing: checks
  red or pending for the CI threshold (1 hour), or a failed rollout.
- **Waiting:** neither the owner's nor an agent's turn: waiting on time,
  such as an Outcome window, or "not started": a planned ticket after Spec
  still in Linear's Backlog, Todo or Triage, which an agent hasn't begun.
- A ticket with open sub-tickets takes its state from them: Stuck if one
  is, Working if one is, otherwise Waiting.
