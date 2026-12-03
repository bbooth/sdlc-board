//! Each ticket's state in the snapshot, the thresholds that set it, and its
//! metrics (TRU-47).

use axum::{body::Body, http::Request};
use board_server::{board::Issue, config::Config, routes, sources};
use http_body_util::BodyExt;
use tower::ServiceExt;

// A Linear read of fixed tickets, quiet for the given minutes.
struct Tickets(Vec<(&'static str, &'static str, i64)>);

impl sources::Source for Tickets {
    fn name(&self) -> &'static str {
        "linear"
    }
    async fn read(&self) -> anyhow::Result<sources::Read> {
        let now = sources::now();
        let issue = |(id, stage, quiet): &(&str, &str, i64)| Issue {
            id: (*id).into(),
            stage: Some((*stage).into()),
            open: true,
            updated_at: Some(now - quiet * 60),
            ..Issue::default()
        };
        Ok(sources::Read { issues: self.0.iter().map(issue).collect(), ..sources::Read::default() })
    }
}

async fn metrics(state: std::sync::Arc<sources::State>) -> String {
    let resp = routes::metrics_router(state).oneshot(Request::get("/metrics").body(Body::empty()).unwrap());
    let body = resp.await.unwrap().into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(body.to_vec()).unwrap()
}

fn value(text: &str, series: &str) -> f64 {
    let line = text.lines().find(|l| l.starts_with(series)).unwrap_or_else(|| panic!("no {series} in\n{text}"));
    line[series.len()..].trim().parse().unwrap()
}

#[tokio::test]
async fn every_ticket_gets_a_state_and_the_states_are_counted() {
    let state = sources::State::new();
    let tickets = Tickets(vec![
        ("TRU-1", "Ready for approval", 600),
        ("TRU-2", "Build", 5),
        ("TRU-3", "Verify", 300),
        ("TRU-4", "Plan", 45),
        ("TRU-5", "Outcome", 6000),
    ]);
    sources::refresh(&state, &tickets).await;
    let snap = state.snapshot();
    let kinds: Vec<(String, String)> = snap
        .columns
        .iter()
        .flat_map(|c| &c.tickets)
        .map(|t| (t.id.clone(), t.state.as_ref().unwrap().kind.clone()))
        .collect();
    let mut kinds = kinds;
    kinds.sort();
    let want =
        [("TRU-1", "needs_you"), ("TRU-2", "working"), ("TRU-3", "stuck"), ("TRU-4", "working"), ("TRU-5", "waiting")];
    assert_eq!(kinds, want.map(|(a, b)| (a.to_string(), b.to_string())));

    let text = metrics(state.clone()).await;
    assert_eq!(value(&text, r#"board_tickets{state="needs_you"}"#), 1.0);
    assert_eq!(value(&text, r#"board_tickets{state="working"}"#), 2.0);
    assert_eq!(value(&text, r#"board_tickets{state="stuck"}"#), 1.0);
    assert_eq!(value(&text, r#"board_tickets{state="waiting"}"#), 1.0);
}

#[tokio::test]
async fn a_ticket_is_counted_once_as_it_turns_stuck() {
    let state = sources::State::new();
    let tickets = Tickets(vec![("TRU-3", "Verify", 300), ("TRU-6", "Build", 400)]);
    // Each refresh and each read of the board looks at the states again.
    sources::refresh(&state, &tickets).await;
    state.snapshot();
    sources::refresh(&state, &tickets).await;
    let text = metrics(state.clone()).await;
    assert_eq!(value(&text, r#"board_tickets_turned_stuck_total{reason="no_activity"}"#), 2.0);

    // Moved again, then quiet again: it turns Stuck a second time.
    sources::refresh(&state, &Tickets(vec![("TRU-3", "Verify", 1), ("TRU-6", "Build", 400)])).await;
    sources::refresh(&state, &tickets).await;
    let text = metrics(state).await;
    assert_eq!(value(&text, r#"board_tickets_turned_stuck_total{reason="no_activity"}"#), 3.0);
}

#[tokio::test]
async fn the_thresholds_in_the_settings_set_the_states() {
    let config = |extra: &str| -> anyhow::Result<Config> {
        let dir = std::env::temp_dir().join(format!("board-{}-{}", std::process::id(), extra.len()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("board.toml");
        let repos = "[[repos]]\nname = \"bbooth/booking\"\nlinear_team = \"TRU\"\nlinear_project = \"Booking\"\n";
        std::fs::write(&path, format!("{repos}{extra}")).unwrap();
        Config::load(path.to_str().unwrap())
    };
    let defaults = config("").unwrap().thresholds().unwrap();
    assert_eq!((defaults.working, defaults.stuck, defaults.ci), (1800, 7200, 3600));

    let custom = config("\n[thresholds]\nworking = \"5m\"\nstuck = \"20m\"\nci = \"90s\"\n").unwrap();
    let th = custom.thresholds().unwrap();
    assert_eq!((th.working, th.stuck, th.ci), (300, 1200, 90));
    let state = sources::State::with_thresholds(th);
    sources::refresh(&state, &Tickets(vec![("TRU-3", "Verify", 25)])).await;
    let snap = state.snapshot();
    let t = snap.columns.iter().flat_map(|c| &c.tickets).next().unwrap();
    assert_eq!(t.state.as_ref().unwrap().kind, "stuck", "stuck after 20 minutes, not 2 hours");

    let err = config("\n[thresholds]\nstuck = \"soon\"\n").unwrap_err().to_string();
    assert!(err.contains("thresholds.stuck"), "{err}");
    let err = config("\n[thresholds]\nworking = \"3h\"\n").unwrap_err().to_string();
    assert!(err.contains("thresholds.working"), "{err}");
    let err = config("\n[thresholds]\nstuk = \"3h\"\n").unwrap_err().to_string();
    assert!(err.contains("stuk"), "{err}");
}
