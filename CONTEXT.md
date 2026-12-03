# Glossary

The board's words for what it shows. The pipeline's own words (stage,
gate, spec, Outcome) are in bbooth/agentic-sdlc.

- **Card:** one ticket on the board, in its stage's column, with its
  sub-tickets under it.
- **Needs you:** what waits on the owner: a spec to approve, a green PR to
  merge, a blocked ticket, or an **ask**.
- **Ask:** something an agent asked the owner for outside a sign-off (try
  an APK, run a setup command). The agent sets the Linear label
  `Waiting on owner` and starts a comment with "Waiting on owner:" saying
  what; the board shows it until the label comes off.
- **Last activity:** the newest of a Linear update or comment on the
  ticket, an update to its PR, and a gate recorded for it.
- **Working:** an agent's turn, and its last activity is recent.
- **Stuck:** an agent's turn and nothing has moved for too long, or
  something failed that nobody is fixing (red CI with no push, a failed
  rollout).
- **Waiting:** neither the owner's nor an agent's turn: waiting on time,
  such as an Outcome window.
