# Status

## Shipped

- Pipeline onboarding: `.sdlc/config.json`, the `sdlc` plugin and the PR
  review gate.
- TRU-9: the server reads Linear every minute and serves `/v1/snapshot`,
  `/metrics` and `/healthz`; the native app shows a column per stage with
  sub-tickets nested. `LINEAR_API_KEY=... cargo run -p board-server`, then
  `cargo run -p board-app` (`BOARD_URL`, default `http://localhost:8080`).

- TRU-10: the server also reads each repo's open and recently merged PRs
  from its own branches on GitHub (checks, and gate records at the PR's
  head or merge) and gate output posted on Linear tickets. Cards show the
  gate recorded last (so a ticket sent back shows its new gate, not the old
  failure) and the PR; above the columns are failed sources and a "Needs
  you" list: specs to approve, green PRs to merge, blocked tickets. Set
  `GITHUB_TOKEN` (read-only): without one, a read sends at most 45
  requests and reads are spaced to keep to 45 of GitHub's 60 an hour
  (`GITHUB_ENDPOINT` to override). Gate records are read once per commit,
  one file per stage, so after a start or a push a tokenless server can
  take a few reads to show every card's gate.
  A failed checks read keeps the last value for the same commit, or shows
  "checks unknown", and the source's age is that of the oldest data kept.

- TRU-11: `board.toml` lists booking and sdlc-board; adding a repo is a
  new `[[repos]]` entry (GitHub name, Linear team and project) and a
  restart. A ticket's PR comes from its own repo, and every repo's PR list
  is read before any PR's details. The app reads the snapshot every 30
  seconds and shows how old each source's data is; a failing source keeps
  its last data and is marked stale with its last good read and error. A
  failed app read keeps the board it had, and one the server never answers
  is given up on after 20 seconds. A PR's checks show within 2 minutes only with
  `GITHUB_TOKEN` set (GitHub is then read every minute): without one,
  GitHub reads are spaced by cost, often 20 minutes or more.

- TRU-12: the server checks Cloudflare Access's signed token
  (`Cf-Access-Jwt-Assertion`) on every route but `/healthz`, against
  `[access]` in `board.toml` (`issuer`, `aud`); `/metrics` moved to its own
  port, 9091. It serves the web build of the app at `/` from
  `BOARD_WEB_DIR` (`crates/app/web/build.sh` builds it). A local run
  without Access takes `BOARD_NO_ACCESS=1`. The native app sends a service
  token from `BOARD_ACCESS_CLIENT_ID` and `BOARD_ACCESS_CLIENT_SECRET`.
  `Dockerfile`, the chart in `deploy/`, `argocd/application.yaml` (one-time
  setup in `argocd/README.md`), and CI pushes `ghcr.io/bbooth/sdlc-board`
  from `main`.

- TRU-14: the server also reads the Argo Rollouts in each repo's
  `rollout_namespace` (`board.toml`; `rolloutNamespace` in the chart's
  values, booking's is `booking`) every minute, through the pod's
  ServiceAccount, which may only get and list Rollouts there
  (`deploy/templates/rbac.yaml`). A canary whose new version isn't stable
  yet shows on the card of each of its repo's tickets being rolled out
  (Stage Rollout, or merged and still in PR review): its step, weight,
  phase and analysis. Images are tagged `latest`, so two tickets merged
  close together both show it. A local run reads `KUBE_ENDPOINT` (e.g.
  `kubectl proxy`) without a token; without it, or a cluster, rollouts
  aren't read.

- TRU-18 (part of TRU-17): the server can sign in to GitHub as a
  read-only GitHub App, so private repos' checks show. Set
  `GITHUB_APP_ID` and `GITHUB_APP_PRIVATE_KEY` (the App's PEM key); it
  then reads every minute with a read-only token scoped to each repo,
  replaced in its last five minutes (the old one serves until it expires
  if a new one can't be got). A reinstalled App or a revoked token
  recovers on the next read, without a restart. A repo the App isn't
  installed on fails alone ("the GitHub App isn't installed on ..."). One
  setting without the other, or a key that doesn't parse, stops the server
  at start. With the App set, `GITHUB_TOKEN` is ignored with a warning;
  without it, the token or tokenless reads work as before.
  `board_github_app_tokens_total{result}` counts the tokens got, and every
  failure to get one, a failed installation lookup included. TRU-19:
  the chart passes both settings from `sdlc-board-tokens` (optional), and
  `argocd/README.md` step 4 is the App's one-time setup.

- TRU-28 (TRU-13's first task): the board's logic is one crate,
  `crates/core` (`board-core`): when to read (`Reads`), the settings and
  their Access headers, the native read with a User-Agent naming the
  client and an error naming why a read failed, and how every line on a
  card is worded (`words`). The egui app only draws. The server counts
  requests by `client` (`android`, `native`, `web` or `other`, from the
  User-Agent) in `board_http_requests_total`.

- TRU-29: `crates/ffi` (`board-ffi`) exports the core to Kotlin with
  UniFFI (ADR 0002): settings trimmed and checked, a `Board` that reads
  when due and keeps the last board, and the board as already-worded
  lines. `android/` is the Gradle project: `core` holds the committed
  bindings and their JVM tests, `app` only shows the core's version so
  far. CI's `android` job checks the bindings are fresh, builds
  `board-ffi` for arm64 phones, runs the tests and attaches a signed APK
  (`sdlc-board-apk`). `android/README.md` says how to build it.

- TRU-33 (TRU-32's first task): `crates/setup` (`board-setup`, not in
  the image) puts a GitHub App on the cluster:
  `cargo run -p board-setup -- key --app-id ID < app.pem` checks the key,
  patches `sdlc-board-tokens`, restarts the board, waits for it to sign in
  as the App and then drops `GITHUB_TOKEN`; on a failure it takes the App
  back out. The key travels on kubectl's stdin only. A Secret that already
  has `GITHUB_APP_ID` is left alone. `KUBECTL` overrides the kubectl run.
  TRU-35: `cargo run -p board-setup` creates the App first, through
  GitHub's manifest flow (a local page on 127.0.0.1 posts the settings;
  GitHub's redirect brings back the ID and key, then the install page's
  redirect the installation), sets the installation to exactly
  `deploy/values.yaml`'s repos with the owner's `gh` token, and hands the
  key to the cluster step. `GITHUB_WEB`, `GITHUB_API`, `GH`,
  `BOARD_SETUP_OPEN` and `BOARD_VALUES` point it elsewhere for tests.
  TRU-34 (agentic-sdlc#11): `onboard-project` adds a new repo to the
  App's installation and opens the `deploy/values.yaml` PR here.
  Live on 2026-11-28 as App 5960870. TRU-39 fixed what that run found:
  GitHub refuses `/user/installations` to a `gh` token, so `board-setup`
  checks the installation with the App's JWT and reads its repos with an
  installation token, naming the repos to pick and rechecking until they
  match within the same wait (TRU-40; `BOARD_SETUP_WAIT_SECS` and
  `BOARD_SETUP_POLL_MS` for tests). TRU-41 (agentic-sdlc#12, in review)
  changes TRU-34's step the same way: the owner adds the repo on GitHub.

- TRU-30: the Android app asks for the board's address and Access
  service token on first start (each field takes a paste; Settings
  changes them later), saves them trimmed as `settings.json` in
  `noBackupFilesDir`, readable by the app only, and reads the board when
  the core says it's due, every second's check counting the time the phone
  slept. A failed read shows its cause above the last board. A token is
  only sent to an `https://` address, or to this device.

- TRU-31: the Android app draws the board as the desktop and web do:
  each source's age and stale marker, Needs you with links, and the stage
  columns side by side, scrolling sideways, with each card's repo, gate,
  PR and checks, rollouts and nested sub-tickets. It keeps clear of the
  status and navigation bars, and the settings form of the keyboard. Its
  tests draw the egui render tests' snapshots (`crates/app/tests/fixtures/`).

- TRU-45 (TRU-44's first task): the snapshot carries what each ticket's
  state is worked out from: its last activity (newest Linear update or
  comment, PR update, gate record), Type label, priority, assignee and
  sub-tickets done of total (done ones included), and each PR's update
  time and how long its checks have been in their state. A ticket with
  the Linear label `Waiting on owner` shows in Needs you as an ask, with
  the first line of the comment naming the label. `CONTEXT.md` holds the
  board's words.

- TRU-47: every ticket in the snapshot has a state (`state`: Needs you,
  Working, Stuck or Waiting, with a reason and since when), worked out by
  `board_core::state` with `[thresholds]` from `board.toml` (`working`,
  `stuck`, `ci`, e.g. "30m"; defaults 30m, 2h, 1h; a bad value stops the
  server). Last activity counts a PR's pushes (its head commit's date,
  read once per commit), not its update time. `/metrics` has
  `board_tickets{state}` and `board_tickets_turned_stuck_total{reason}`,
  and a ticket is logged once as it turns Stuck; neither counts until
  Linear and GitHub have both read once after a start, and a ticket with
  open sub-tickets is counted through them. A ticket's quiet is measured
  up to when its own data was read (`read_at`), so data a failing source
  kept doesn't turn it Stuck, and doesn't hold up the rest of the board. An ask on a ticket already in Needs you is carried in
  that entry's `detail`. The chart takes `thresholds` in its values.

- TRU-48: the desktop and web app draw the states. The top line counts
  tickets in each state in its color, the way `board_tickets` does; under
  Needs you a Stuck list says why each ticket is stuck. Cards have their
  state's stripe and tint (amber Needs you, blue Working, red Stuck, grey
  Waiting), a state line ("Working · moved 4 min ago", "Stuck · CI red for
  1 h, no push"), a Type chip, priority, assignee, gate and checks in
  green, red or yellow, and sub-tickets folded under "3/4 sub-tickets
  done", in at most five lines that cut short rather than wrap. Empty
  stages are narrow columns, and each stage header has its own color. Wording comes from `board_core::words` and colors from
  `board_core::palette` (a light and a dark color each), for Android to
  share. Until Linear and GitHub have each read (as the server waits for)
  once, the app says so instead of showing states; a server too old to
  send states gets no summary. Ages from two days on read in days.

- TRU-49: the Android app draws the states as the desktop does: the
  summary, a Stuck list, cards with their state's stripe and tint, a
  state line, Type chip, priority, assignee, gate and PR colored, and
  sub-tickets folded under their count; empty stages are narrow and
  stage headers colored. `board-ffi`'s view carries the core's words and
  each color as a light and a dark pair, and the app now follows the
  phone's light or dark theme.

- TRU-60: a planned ticket past Spec that nobody has started (Linear's
  Backlog, Todo or Triage) is Waiting · not started, not Stuck, so an
  epic's queued sub-tickets stay out of the Stuck list. A ticket with a
  PR counts as started; red or long pending checks and a failed rollout
  are still Stuck. The state's reason stays the stage, so an app from
  before reads "Waiting · in Build".

## Next

- TRU-44: its Outcome (to about 2026-12-17).

- TRU-13 (Android): its Outcome on the owner's phone.
- TRU-32 (GitHub App setup): the owner's first run of `board-setup`
  (its Outcome, and TRU-19's).
