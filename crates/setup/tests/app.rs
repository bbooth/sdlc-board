//! `board-setup app` against a stub GitHub, with the test acting as the
//! owner's browser, a fake `gh` and the fake kubectl.

use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path as FsPath, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod common;

const KEY: &str = include_str!("../../server/tests/fixtures/app_test_key_pkcs1.pem");
const TOKEN: &str = "gho_test_owner_token";
const CERTS: &str = include_str!("../../server/tests/fixtures/access_test_certs.json");
/// What the stub hands out for the installation: it must stay out of every output.
const INSTALLATION_TOKEN: &str = "ghs_test_installation_token";
const VALUES: &str = "hostnames:\n  - board.trulinc.com\nrepos:\n  - name: bbooth/booking\n    linearTeam: TRU\n  - name: bbooth/sdlc-board\n    linearTeam: TRU\ntokensSecret: x\n";

#[derive(Default)]
struct Rec {
    manifest: Option<Value>,
    conversions: usize,
    /// Installation 77's repos, as (id, full name).
    installed: Vec<(u64, String)>,
    bad_auth: usize,
    /// Calls to /user/installations, which GitHub refuses to a gh sign-in.
    user_installations: usize,
    /// How many reads of the installation's repos answer 502 first.
    fail_reads: usize,
    /// How many looks at the installation answer 502 first.
    fail_checks: usize,
    /// How many token requests answer 500 first.
    fail_tokens: usize,
    /// The permissions each installation token was asked for.
    token_permissions: Vec<Value>,
    /// What the install page reports: (installation id, its App, its selection).
    installation: (u64, u64, &'static str),
    /// Who GitHub says owns the App it creates.
    app_owner: String,
    /// The install page's first redirect names another App's installation (5).
    forge_first: bool,
}

type Shared = Arc<Mutex<Rec>>;

fn authed(rec: &Shared, headers: &HeaderMap) -> bool {
    let ok = headers.get("authorization").and_then(|v| v.to_str().ok()) == Some(&format!("Bearer {TOKEN}"));
    if !ok {
        rec.lock().unwrap().bad_auth += 1;
    }
    ok
}

fn bearer(headers: &HeaderMap) -> String {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or_default();
    auth.strip_prefix("Bearer ").unwrap_or_default().to_string()
}

/// A JWT signed by the new App's key (4242).
fn app_jwt_ok(rec: &Shared, headers: &HeaderMap) -> bool {
    let set: jsonwebtoken::jwk::JwkSet = serde_json::from_str(CERTS).unwrap();
    let key = jsonwebtoken::DecodingKey::from_jwk(&set.keys[0]).unwrap();
    let mut v = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
    v.set_issuer(&["4242"]);
    v.set_required_spec_claims(&["exp", "iat", "iss"]);
    // Backdated for clock skew, and inside GitHub's ten-minute limit.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let ok = jsonwebtoken::decode::<Value>(&bearer(headers), &key, &v).is_ok_and(|t| {
        let (iat, exp) = (t.claims["iat"].as_i64().unwrap_or(0), t.claims["exp"].as_i64().unwrap_or(0));
        iat <= now - 30 && exp - iat <= 600
    });
    if !ok {
        rec.lock().unwrap().bad_auth += 1;
    }
    ok
}

/// GitHub's side: the new-App form, the code conversion, the install page
/// and the installation's repositories.
fn stub(rec: Shared) -> String {
    let app = Router::new()
        .route(
            "/settings/apps/new",
            post(
                |State(rec): State<Shared>,
                 Query(q): Query<HashMap<String, String>>,
                 Form(f): Form<HashMap<String, String>>| async move {
                    let m: Value = serde_json::from_str(&f["manifest"]).unwrap();
                    let to = format!("{}?code=abc123&state={}", m["redirect_url"].as_str().unwrap(), q["state"]);
                    rec.lock().unwrap().manifest = Some(m);
                    Redirect::to(&to)
                },
            ),
        )
        .route(
            "/app-manifests/{code}/conversions",
            post(|State(rec): State<Shared>, Path(code): Path<String>| async move {
                assert_eq!(code, "abc123");
                rec.lock().unwrap().conversions += 1;
                let owner = rec.lock().unwrap().app_owner.clone();
                Json(json!({ "id": 4242, "slug": "sdlc-board-test", "pem": KEY, "owner": { "login": owner } }))
            }),
        )
        .route(
            "/apps/{slug}/installations/new",
            get(|State(rec): State<Shared>| async move {
                let setup = rec.lock().unwrap().manifest.as_ref().unwrap()["setup_url"].as_str().unwrap().to_string();

                let mut r = rec.lock().unwrap();
                let id = if std::mem::take(&mut r.forge_first) { 5 } else { r.installation.0 };
                Redirect::to(&format!("{setup}?installation_id={id}&setup_action=install"))
            }),
        )
        .route(
            "/user",
            get(|State(rec): State<Shared>, headers: HeaderMap| async move {
                if !authed(&rec, &headers) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                Json(json!({ "login": "bbooth" })).into_response()
            }),
        )
        .route(
            "/user/installations",
            get(|State(rec): State<Shared>| async move {
                // What GitHub answers a gh OAuth token here.
                rec.lock().unwrap().user_installations += 1;
                StatusCode::FORBIDDEN
            }),
        )
        .route(
            "/app/installations/{id}",
            get(|State(rec): State<Shared>, headers: HeaderMap, Path(id): Path<u64>| async move {
                if !app_jwt_ok(&rec, &headers) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                {
                    let mut r = rec.lock().unwrap();
                    if r.fail_checks > 0 {
                        r.fail_checks -= 1;
                        return (StatusCode::BAD_GATEWAY, Json(json!({ "message": "Server Error" }))).into_response();
                    }
                }
                let (mine, app_id, selection) = rec.lock().unwrap().installation;
                // GitHub shows an App only its own installations.
                if id != mine {
                    return StatusCode::NOT_FOUND.into_response();
                }
                Json(json!({ "id": id, "app_id": app_id, "repository_selection": selection })).into_response()
            }),
        )
        .route(
            "/app/installations/{id}/access_tokens",
            post(|State(rec): State<Shared>, headers: HeaderMap, Path(id): Path<u64>, body: String| async move {
                if !app_jwt_ok(&rec, &headers) || id != rec.lock().unwrap().installation.0 {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                {
                    let mut r = rec.lock().unwrap();
                    if r.fail_tokens > 0 {
                        r.fail_tokens -= 1;
                        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "message": "Server Error" })))
                            .into_response();
                    }
                }
                let asked: Value = serde_json::from_str(&body).unwrap_or_default();
                rec.lock().unwrap().token_permissions.push(asked["permissions"].clone());
                (StatusCode::CREATED, Json(json!({ "token": INSTALLATION_TOKEN }))).into_response()
            }),
        )
        .route(
            "/installation/repositories",
            get(|State(rec): State<Shared>, headers: HeaderMap| async move {
                if bearer(&headers) != INSTALLATION_TOKEN {
                    rec.lock().unwrap().bad_auth += 1;
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                {
                    let mut r = rec.lock().unwrap();
                    if r.fail_reads > 0 {
                        r.fail_reads -= 1;
                        return StatusCode::BAD_GATEWAY.into_response();
                    }
                }
                let repos: Vec<Value> =
                    rec.lock().unwrap().installed.iter().map(|(id, n)| json!({ "id": id, "full_name": n })).collect();
                Json(json!({ "total_count": repos.len(), "repositories": repos })).into_response()
            }),
        )
        .with_state(rec);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        tokio::runtime::Runtime::new().unwrap().block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(format!("http://{}", listener.local_addr().unwrap())).unwrap();
            axum::serve(listener, app).await.unwrap();
        })
    });
    rx.recv().unwrap()
}

fn script(dir: &FsPath, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, body).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

struct Run {
    code: i32,
    out: String,
    rec: Shared,
    dir: tempfile::TempDir,
    /// Every argument the setup gave kubectl, gh and the opener.
    args: String,
}

/// Runs `board-setup app`; `browse` plays the owner's browser from the URL
/// the setup opened.
fn run(installed: &[(u64, &str)], keys: &str, browse: impl FnOnce(&str, &str, &Shared)) -> Run {
    run_with(installed, keys, false, (77, 4242, "selected"), browse)
}

const BOTH: &[(u64, &str)] = &[(1, "bbooth/booking"), (2, "bbooth/sdlc-board")];
/// Long enough for any test that should finish; short ones pass their own.
const WAIT: &str = "30";

fn run_with(
    installed: &[(u64, &str)],
    keys: &str,
    gh_fails: bool,
    installation: (u64, u64, &'static str),
    browse: impl FnOnce(&str, &str, &Shared),
) -> Run {
    run_full(installed, keys, gh_fails, installation, "bbooth", WAIT, browse)
}

fn run_full(
    installed: &[(u64, &str)],
    keys: &str,
    gh_fails: bool,
    installation: (u64, u64, &'static str),
    app_owner: &str,
    wait: &str,
    browse: impl FnOnce(&str, &str, &Shared),
) -> Run {
    let rec: Shared = Arc::default();
    {
        let mut r = rec.lock().unwrap();
        r.installation = installation;
        r.app_owner = app_owner.into();
    }
    rec.lock().unwrap().installed = installed.iter().map(|(i, n)| (*i, n.to_string())).collect();
    let web = stub(rec.clone());
    let dir = tempfile::tempdir().unwrap();
    let (rec_dir, work) = (dir.path().join("rec"), dir.path().join("work"));
    fs::create_dir_all(&rec_dir).unwrap();
    fs::create_dir_all(&work).unwrap();
    fs::write(dir.path().join("values.yaml"), VALUES).unwrap();
    let opened = dir.path().join("opened");
    let kubectl = script(dir.path(), "kubectl", common::FAKE);
    let gh = script(
        dir.path(),
        "gh",
        &format!(
            "#!/bin/bash\necho \"$@\" >> {0}/gh.args\n{1}echo {TOKEN}\n",
            rec_dir.display(),
            if gh_fails {
                {
                    "exit 1\n"
                }
            } else {
                {
                    ""
                }
            }
        ),
    );
    let open = script(dir.path(), "open", &format!("#!/bin/bash\necho \"$1\" > {}\n", opened.display()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_board-setup"))
        .arg("app")
        .current_dir(&work)
        .env("TMPDIR", &work)
        .env("GITHUB_WEB", &web)
        .env("GITHUB_API", &web)
        .env("GH", &gh)
        .env("BOARD_SETUP_OPEN", &open)
        .env("BOARD_VALUES", dir.path().join("values.yaml"))
        .env("BOARD_SETUP_WAIT_SECS", wait)
        .env("BOARD_SETUP_POLL_MS", "200")
        .env("KUBECTL", &kubectl)
        .env("REC", &rec_dir)
        .env("FAKE_KEYS", keys)
        .env("FAKE_LOGS", r#"{"fields":{"message":"reading GitHub as the GitHub App"}}"#)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    // Until the setup opens the browser, or ends without doing so.
    while !opened.exists() && start.elapsed() < Duration::from_secs(20) {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if opened.exists() {
        // The opener may not have finished writing.
        std::thread::sleep(Duration::from_millis(50));
        browse(fs::read_to_string(&opened).unwrap().trim(), &web, &rec);
    }
    let output = child.wait_with_output().unwrap();
    let out = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let mut args = String::new();
    for e in fs::read_dir(&rec_dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "args") {
            args.push_str(&fs::read_to_string(p).unwrap());
        }
    }
    Run { code: output.status.code().unwrap_or(-1), out, rec, dir, args }
}

fn browser() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into()
}

/// What a browser does with the setup's page: posts the form GitHub gets.
fn confirm_on_github(url: &str) {
    let b = browser();
    let page = b.get(url).call().unwrap().body_mut().read_to_string().unwrap();
    let attr = |name: &str| {
        let at = page.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
        let v = &page[at..at + page[at..].find('"').unwrap()];
        v.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    };
    let (action, manifest) = (attr("action"), attr("value"));
    // GitHub redirects to the setup, which sends the browser to the install
    // page, which redirects back to the setup once installed.
    let mut resp = b.post(&action).send_form([("manifest", manifest.as_str())]).unwrap();
    assert_eq!(resp.status(), 200, "{}", resp.body_mut().read_to_string().unwrap());
}

fn key_lines() -> Vec<&'static str> {
    KEY.lines().filter(|l| !l.starts_with("-----") && l.len() > 16).collect()
}

/// AC-5: the key is in no output, no argument and no file the run leaves.
fn assert_no_leak(r: &Run) {
    fn files(dir: &FsPath) -> Vec<PathBuf> {
        fs::read_dir(dir)
            .unwrap()
            .flat_map(|e| {
                let p = e.unwrap().path();
                if p.is_dir() {
                    files(&p)
                } else {
                    vec![p]
                }
            })
            .collect()
    }
    for line in key_lines() {
        assert!(!r.out.contains(line), "the key is in the output:\n{}", r.out);
        assert!(!r.args.contains(line), "the key is in an argument");
        for f in files(&r.dir.path().join("work")) {
            assert!(!fs::read_to_string(&f).unwrap_or_default().contains(line), "the key is in {}", f.display());
        }
    }
    assert!(!r.out.contains(TOKEN) && !r.args.contains(TOKEN), "the gh token leaked:\n{}", r.out);
    assert!(!r.out.contains(INSTALLATION_TOKEN), "the installation token leaked:\n{}", r.out);
    // Every JWT starts with the encoded '{"' of its header.
    assert!(!r.out.contains("eyJ"), "a JWT leaked:\n{}", r.out);
}

#[test]
fn creates_a_read_only_private_app_and_hands_its_key_to_the_cluster() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, _, _| confirm_on_github(url));
    assert_eq!(r.code, 0, "{}", r.out);
    let rec = r.rec.lock().unwrap();
    let m = rec.manifest.as_ref().expect("the manifest reached GitHub");
    assert_eq!(m["public"], false);
    assert_eq!(m["hook_attributes"]["active"], false);
    assert_eq!(m["default_events"], json!([]));
    assert_eq!(
        m["default_permissions"],
        json!({ "checks": "read", "contents": "read", "metadata": "read", "pull_requests": "read" })
    );
    assert_eq!(rec.conversions, 1);
    // AC-1: checked with the App's key, never the refused /user/installations.
    assert_eq!(rec.user_installations, 0, "called /user/installations");
    assert_eq!(rec.bad_auth, 0, "a call went out without the right credential");
    assert!(r.out.contains("The App is installed on exactly: bbooth/booking, bbooth/sdlc-board."), "{}", r.out);
    // Listing repos needs nothing more than metadata.
    assert!(!rec.token_permissions.is_empty());
    assert!(rec.token_permissions.iter().all(|p| *p == json!({ "metadata": "read" })), "{:?}", rec.token_permissions);
    // The cluster got the stub's App, with its key on stdin.
    assert!(r.out.contains("Done: the board reads GitHub as App 4242"), "{}", r.out);
    let stdin: String = fs::read_dir(r.dir.path().join("rec"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "stdin"))
        .map(|p| fs::read_to_string(p).unwrap())
        .collect();
    let patch: Value = serde_json::from_str(stdin.lines().find(|l| l.contains("stringData")).unwrap()).unwrap();
    assert_eq!(patch["stringData"]["GITHUB_APP_ID"], "4242");
    assert_eq!(patch["stringData"]["GITHUB_APP_PRIVATE_KEY"].as_str().unwrap().trim(), KEY.trim());
    drop(rec);
    assert_no_leak(&r);
}

#[test]
fn the_repos_to_pick_are_named_before_the_install_page() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, _, _| confirm_on_github(url));
    assert_eq!(r.code, 0, "{}", r.out);
    let pick = r
        .out
        .find("choose \"Only select repositories\" and pick exactly: bbooth/booking, bbooth/sdlc-board.")
        .unwrap_or_else(|| panic!("{}", r.out));
    assert!(pick < r.out.find("installed as 77").unwrap(), "named after the install:\n{}", r.out);
}

#[test]
fn wrong_repos_are_named_and_fixing_them_during_the_wait_finishes_the_run() {
    let r = run(&[(1, "bbooth/booking"), (9, "bbooth/private-notes")], "LINEAR_API_KEY\n", |url, _, rec| {
        confirm_on_github(url);
        // The owner fixes the repos on GitHub while the setup waits.
        let rec = rec.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            rec.lock().unwrap().installed = BOTH.iter().map(|(i, n)| (*i, n.to_string())).collect();
        });
    });
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("/settings/installations/77"), "{}", r.out);
    assert!(r.out.contains("add bbooth/sdlc-board; remove bbooth/private-notes"), "{}", r.out);
    assert_eq!(r.out.matches("need changing").count(), 1, "said the same thing on every check:\n{}", r.out);
    // The key reached the cluster before the wait, so stopping it loses nothing.
    let (done, wait) = (r.out.find("Done: the board reads GitHub").unwrap(), r.out.find("need changing").unwrap());
    assert!(done < wait, "the key waited on the repos:\n{}", r.out);
    assert!(r.out.contains("stopping now loses nothing"), "{}", r.out);
    assert!(r.out.contains("The App is installed on exactly"), "{}", r.out);
    assert_no_leak(&r);
}

#[test]
fn repos_left_wrong_still_reach_the_cluster_and_exit_non_zero() {
    let r = run_full(
        &[(1, "bbooth/booking")],
        "LINEAR_API_KEY\n",
        false,
        (77, 4242, "selected"),
        "bbooth",
        "2",
        |url, _, _| confirm_on_github(url),
    );
    // Not done until the repos are set, though the cluster step ran.
    assert_ne!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("not finished"), "{}", r.out);
    assert!(r.out.contains("/settings/installations/77") && r.out.contains("add bbooth/sdlc-board"), "{}", r.out);
    assert!(r.out.contains("Done: the board reads GitHub as App 4242"), "{}", r.out);
    assert_eq!(r.rec.lock().unwrap().user_installations, 0);
    assert_no_leak(&r);
}

#[test]
fn an_install_on_all_repositories_is_called_out() {
    let r =
        run_full(BOTH, "LINEAR_API_KEY\n", false, (77, 4242, "all"), "bbooth", "2", |url, _, _| confirm_on_github(url));
    assert_ne!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("installed on all repositories"), "{}", r.out);
    assert!(r.out.contains("/settings/installations/77"), "{}", r.out);
    assert!(r.out.contains("keep only bbooth/booking, bbooth/sdlc-board"), "{}", r.out);
    assert!(r.out.contains("Only select repositories"), "{}", r.out);
    assert_no_leak(&r);
}

#[test]
fn an_all_repositories_install_narrowed_during_the_wait_finishes_the_run() {
    let r = run_with(BOTH, "LINEAR_API_KEY\n", false, (77, 4242, "all"), |url, _, rec| {
        confirm_on_github(url);
        let rec = rec.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            rec.lock().unwrap().installation.2 = "selected";
        });
    });
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("installed on all repositories"), "{}", r.out);
    assert!(r.out.contains("The App is installed on exactly"), "{}", r.out);
    assert_no_leak(&r);
}

#[test]
fn a_failed_read_while_rechecking_is_tried_again() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, _, rec| {
        rec.lock().unwrap().fail_reads = 3;
        confirm_on_github(url);
    });
    assert_eq!(r.code, 0, "{}", r.out);
    assert_eq!(r.out.matches("trying again").count(), 1, "the same failure was said on every check:\n{}", r.out);
    assert_no_leak(&r);
}

#[test]
fn a_redirect_with_the_wrong_state_is_refused() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, _, rec| {
        let base = url.trim_end_matches('/');
        let resp = browser().get(format!("{base}/created?code=abc123&state=not-the-setups")).call().unwrap();
        assert_eq!(resp.status(), 400);
        assert_eq!(rec.lock().unwrap().conversions, 0, "a forged redirect made the setup convert a code");
        confirm_on_github(url);
    });
    assert_eq!(r.code, 0, "{}", r.out);
    assert_eq!(r.rec.lock().unwrap().conversions, 1);
    assert_no_leak(&r);
}

#[test]
fn an_app_already_on_the_cluster_means_no_new_app() {
    let r = run(&[], "GITHUB_APP_ID\nGITHUB_APP_PRIVATE_KEY\n", |_, _, _| panic!("the browser was opened"));
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("already set up"), "{}", r.out);
    assert!(r.rec.lock().unwrap().manifest.is_none());
}

#[test]
fn reads_the_boards_repos_from_the_charts_values() {
    let repos = board_setup::app::board_repos(include_str!("../../../deploy/values.yaml"));
    assert_eq!(repos, ["bbooth/booking", "bbooth/sdlc-board"]);
}

#[test]
fn without_a_gh_sign_in_it_stops_before_making_an_app() {
    let r = run_with(&[(1, "bbooth/booking")], "LINEAR_API_KEY\n", true, (77, 4242, "selected"), |_, _, _| {
        panic!("the browser was opened")
    });
    assert_ne!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("gh auth login"), "{}", r.out);
    assert!(r.rec.lock().unwrap().manifest.is_none());
}

#[test]
fn an_app_owned_by_someone_else_is_not_used() {
    // A code from someone else's App, slipped in through the setup's redirect.
    let r = run_full(
        &[(1, "bbooth/booking")],
        "LINEAR_API_KEY\n",
        false,
        (77, 4242, "selected"),
        "mallory",
        WAIT,
        |url, _, _| {
            let page = browser().get(url).call().unwrap().body_mut().read_to_string().unwrap();
            assert!(page.contains("manifest"));
            let base = url.trim_end_matches('/');
            let state = page.split("state=").nth(1).unwrap().split('"').next().unwrap().to_string();
            let _ = browser().get(format!("{base}/created?code=abc123&state={state}")).call();
        },
    );
    assert_ne!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("belongs to \"mallory\""), "{}", r.out);
    assert!(!r.args.contains("patch"), "the cluster was changed");
    assert_no_leak(&r);
}

#[test]
fn a_request_not_addressed_to_the_setup_gets_nothing() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, _, _| {
        // What a page that rebinds evil.example to 127.0.0.1 would send.
        let resp = browser().get(url).header("Host", "evil.example").call().unwrap();
        assert_eq!(resp.status(), 403);
        confirm_on_github(url);
    });
    assert_eq!(r.code, 0, "{}", r.out);
}

#[test]
fn a_redirect_naming_another_apps_installation_does_not_end_the_wait() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, web, rec| {
        rec.lock().unwrap().forge_first = true;
        let b = browser();
        let page = b.get(url).call().unwrap().body_mut().read_to_string().unwrap();
        let at = page.find("value=\"").unwrap() + 7;
        let manifest = page[at..at + page[at..].find('"').unwrap()].replace("&quot;", "\"").replace("&amp;", "&");
        let action = format!(
            "{web}/settings/apps/new?state={}",
            page.split("state=").nth(1).unwrap().split('"').next().unwrap()
        );
        let mut resp = b.post(&action).send_form([("manifest", manifest.as_str())]).unwrap();
        assert_eq!(resp.status(), 400, "installation 5 was taken as this App's");
        assert!(resp.body_mut().read_to_string().unwrap().contains("That isn't this App's installation."));
        // The real redirect still gets through.
        let resp = b.get(format!("{web}/apps/sdlc-board-test/installations/new")).call().unwrap();
        assert_eq!(resp.status(), 200);
    });
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("Ignored a redirect naming installation 5"), "{}", r.out);
    assert_no_leak(&r);
}

#[test]
fn an_installation_of_another_app_keeps_the_wait_until_it_ends() {
    // GitHub shows the new App installation 77, but as App 1's.
    let r = run_full(BOTH, "LINEAR_API_KEY\n", false, (77, 1, "selected"), "bbooth", "3", |url, _, _| {
        let b = browser();
        let page = b.get(url).call().unwrap().body_mut().read_to_string().unwrap();
        let at = page.find("value=\"").unwrap() + 7;
        let manifest = page[at..at + page[at..].find('"').unwrap()].replace("&quot;", "\"").replace("&amp;", "&");
        let action = page.split("action=\"").nth(1).unwrap().split('"').next().unwrap().replace("&amp;", "&");
        let mut resp = b.post(&action).send_form([("manifest", manifest.as_str())]).unwrap();
        assert_eq!(resp.status(), 400, "another App's installation was taken");
        assert!(resp.body_mut().read_to_string().unwrap().contains("That isn't this App's installation."));
    });
    assert_ne!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("Ignored a redirect naming installation 77"), "{}", r.out);
    assert!(r.out.contains("delete it at"), "the left-over App isn't named:\n{}", r.out);
    assert!(!r.args.contains("patch"), "the cluster was changed");
    assert_no_leak(&r);
}

#[test]
fn a_blip_while_checking_the_redirect_is_tried_again() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, _, rec| {
        rec.lock().unwrap().fail_checks = 2;
        confirm_on_github(url);
    });
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(!r.out.contains("Ignored a redirect"), "a blip was taken for another App's installation:\n{}", r.out);
    assert_no_leak(&r);
}

#[test]
fn when_github_keeps_failing_the_check_the_browser_is_told_to_reload() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, _, rec| {
        rec.lock().unwrap().fail_checks = 3;
        let b = browser();
        let page = b.get(url).call().unwrap().body_mut().read_to_string().unwrap();
        let at = page.find("value=\"").unwrap() + 7;
        let manifest = page[at..at + page[at..].find('"').unwrap()].replace("&quot;", "\"").replace("&amp;", "&");
        let action = page.split("action=\"").nth(1).unwrap().split('"').next().unwrap().replace("&amp;", "&");
        let mut resp = b.post(&action).send_form([("manifest", manifest.as_str())]).unwrap();
        assert_eq!(resp.status(), 503);
        assert!(resp.body_mut().read_to_string().unwrap().contains("reload this page"));
        // Reloading the tab repeats GitHub's redirect.
        let base = url.trim_end_matches('/');
        let resp = b.get(format!("{base}/installed?installation_id=77&setup_action=install")).call().unwrap();
        assert_eq!(resp.status(), 200);
    });
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("Couldn't check installation 77") && !r.out.contains("Ignored a redirect"), "{}", r.out);
    // GitHub's own message comes through, so a lasting failure can be told apart.
    assert!(r.out.contains("Server Error"), "{}", r.out);
    assert_no_leak(&r);
}

#[test]
fn an_installation_removed_during_the_recheck_ends_it() {
    let r = run(&[(1, "bbooth/booking")], "LINEAR_API_KEY\n", |url, _, rec| {
        confirm_on_github(url);
        // The owner uninstalls the App instead of fixing its repos.
        let rec = rec.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            rec.lock().unwrap().installation.0 = 78;
        });
    });
    assert_ne!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("may have been uninstalled"), "{}", r.out);
    // A rerun would stop at "already set up", so the way out is installing again.
    assert!(r.out.contains("/apps/sdlc-board-test/installations/new"), "{}", r.out);
    let after = &r.out[r.out.find("may have been uninstalled").unwrap()..];
    assert!(!after.contains("/settings/installations/77"), "linked the gone installation:\n{}", r.out);
    assert!(r.out.contains("Done: the board reads GitHub as App 4242"), "{}", r.out);
    assert_no_leak(&r);
}

#[test]
fn a_failed_token_request_is_tried_again_without_showing_the_jwt() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, _, rec| {
        rec.lock().unwrap().fail_tokens = 2;
        confirm_on_github(url);
    });
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("access_tokens") && r.out.contains("trying again"), "{}", r.out);
    assert_no_leak(&r);
}

#[test]
fn a_browser_that_hangs_up_on_a_refused_redirect_does_not_end_the_run() {
    let r = run(BOTH, "LINEAR_API_KEY\n", |url, web, _| {
        let b = browser();
        let step: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        let page = b.get(url).call().unwrap().body_mut().read_to_string().unwrap();
        let at = page.find("value=\"").unwrap() + 7;
        let manifest = page[at..at + page[at..].find('"').unwrap()].replace("&quot;", "\"").replace("&amp;", "&");
        let action = page.split("action=\"").nth(1).unwrap().split('"').next().unwrap().replace("&amp;", "&");
        // GitHub's redirect back, followed by hand so the App exists but isn't installed yet.
        let created = step.post(&action).send_form([("manifest", manifest.as_str())]).unwrap();
        let created = created.headers()["location"].to_str().unwrap().to_string();
        assert_eq!(step.get(&created).call().unwrap().status(), 302);
        // A request naming another installation whose client hangs up at once.
        let host = url.trim_start_matches("http://").trim_end_matches('/').to_string();
        {
            use std::io::Write;
            let mut s = std::net::TcpStream::connect(&host).unwrap();
            write!(s, "GET /installed?installation_id=5 HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
            s.shutdown(std::net::Shutdown::Both).unwrap();
        }
        std::thread::sleep(Duration::from_millis(500));
        // The real redirect still gets through.
        let resp = b.get(format!("{web}/apps/sdlc-board-test/installations/new")).call().unwrap();
        assert_eq!(resp.status(), 200);
    });
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("Ignored a redirect naming installation 5"), "{}", r.out);
    assert_no_leak(&r);
}
