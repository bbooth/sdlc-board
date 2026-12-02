//! Creates the board's GitHub App through GitHub's manifest flow, so the
//! owner confirms one page instead of filling in a form, then installs it on
//! exactly the board's repos. The App's key arrives in GitHub's answer and
//! stays in memory until `install_key` pipes it to kubectl.

use anyhow::{bail, Context};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::time::{Duration, Instant};

/// How long the owner has to get through GitHub's two pages, and then to
/// fix the installation's repos.
const BROWSER_WAIT: Duration = Duration::from_secs(15 * 60);
/// How often the installation's repos are read again while they're wrong.
const POLL: Duration = Duration::from_secs(5);
const MIN_POLL: Duration = Duration::from_millis(100);
/// A redirect late in the wait still leaves this long to fix the repos.
const MIN_FIX: Duration = Duration::from_secs(120);
/// Tries at checking the redirected installation before the browser is told
/// to reload: GitHub redirects once, so a blip mustn't lose it.
const CHECK_TRIES: u32 = 3;
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Where GitHub and the owner's tools are; the environment overrides each,
/// so tests run against a stub.
pub struct Env {
    pub web: String,
    pub api: String,
    pub gh: String,
    pub open: String,
    pub values: String,
    pub wait: Duration,
    pub poll: Duration,
}

impl Env {
    pub fn from_env() -> Self {
        let var = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.into());
        Self {
            web: var("GITHUB_WEB", "https://github.com").trim_end_matches('/').into(),
            api: var("GITHUB_API", "https://api.github.com").trim_end_matches('/').into(),
            gh: var("GH", "gh"),
            open: var("BOARD_SETUP_OPEN", "xdg-open"),
            values: var("BOARD_VALUES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../deploy/values.yaml")),
            wait: var("BOARD_SETUP_WAIT_SECS", "").parse().map(Duration::from_secs).unwrap_or(BROWSER_WAIT),
            // A floor, so a typo can't hammer GitHub.
            poll: var("BOARD_SETUP_POLL_MS", "").parse().map(Duration::from_millis).unwrap_or(POLL).max(MIN_POLL),
        }
    }
}

/// The App GitHub creates: read-only on what the board reads, no webhook,
/// installable only on the owner's account.
pub fn manifest(name: &str, redirect: &str, setup: &str) -> Value {
    json!({
        "name": name,
        "url": "https://board.trulinc.com",
        "description": "Read-only: the sdlc-board reads PRs, checks and gate records.",
        "public": false,
        "hook_attributes": { "url": "https://board.trulinc.com", "active": false },
        "redirect_url": redirect,
        "setup_url": setup,
        "setup_on_update": false,
        "default_permissions": {
            "checks": "read", "contents": "read", "metadata": "read", "pull_requests": "read",
        },
        "default_events": [],
    })
}

/// The repos in `values.yaml`'s top-level `repos` list, by `name`.
pub fn board_repos(values: &str) -> Vec<String> {
    let mut repos = vec![];
    let mut inside = false;
    for line in values.lines() {
        if !line.starts_with(' ') && !line.starts_with('#') && !line.trim().is_empty() {
            inside = line.trim_end() == "repos:";
            continue;
        }
        if let Some(name) = inside.then(|| line.trim().strip_prefix("- name:")).flatten() {
            repos.push(name.trim().trim_matches('"').to_string());
        }
    }
    repos
}

pub struct CreatedApp {
    pub id: u64,
    pub slug: String,
    pub pem: String,
}

/// Runs the flow, then `install_key`.
pub fn run(env: &Env, out: &mut impl Write) -> anyhow::Result<()> {
    if crate::is_set_up(&crate::Kubectl::from_env(""), out)? {
        return Ok(());
    }
    let values = std::fs::read_to_string(&env.values).with_context(|| format!("can't read {}", env.values))?;
    let repos = board_repos(&values);
    if repos.is_empty() {
        bail!("{} lists no repos", env.values);
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(CALL_TIMEOUT))
        .http_status_as_error(false)
        .user_agent("board-setup")
        .build()
        .into();
    // Before any App exists, so the new App's owner can be checked against
    // it. It's used for nothing else: GitHub refuses it on /user/installations.
    let token = gh_token(env)?;
    let login = github(env, &agent, &token, "GET", "/user")?["login"]
        .as_str()
        .context("GET /user: no login in GitHub's answer")?
        .to_string();
    // One wait covers GitHub's pages and fixing the repos after them.
    let deadline = Instant::now() + env.wait;
    let (app, installation) = create_and_install(env, &agent, &login, &repos, deadline, out)?;
    writeln!(out, "Created the GitHub App {} (ID {}), installed as {installation}.", app.slug, app.id)?;
    // The key goes to the cluster first: it exists only in memory, so an
    // interrupted wait for the repos mustn't lose it. The board works for
    // the repos it's on meanwhile; the run only counts as done with both.
    crate::install_key(&crate::Kubectl::from_env(&app.pem), &app.id.to_string(), &app.pem, out).with_context(|| {
        format!(
            "the App {} exists on GitHub but its key is gone with this run: delete it at {}/settings/apps/{} before running again",
            app.slug, env.web, app.slug
        )
    })?;
    if let Err(e) = check_repos(env, &agent, &app, installation, &repos, deadline, out) {
        // The key is on the cluster, so a rerun stops at "already set up":
        // a gone installation is fixed by installing the App again.
        if let Some(gone) = e.downcast_ref::<Gone>() {
            writeln!(
                out,
                "{}. Install the App again at {}/apps/{}/installations/new, choosing \"Only select repositories\" and exactly {}.",
                gone.0,
                env.web,
                app.slug,
                repos.join(", ")
            )?;
            bail!("not finished: the App needs installing again, as above");
        }
        writeln!(
            out,
            "The App's repos aren't right yet ({e:#}). Choose \"Only select repositories\" and exactly {} at {}/settings/installations/{installation}.",
            repos.join(", "),
            env.web
        )?;
        bail!("not finished: the App's repos still need setting, as above");
    }
    writeln!(out, "The App is installed on exactly: {}.", repos.join(", "))?;
    Ok(())
}

/// Serves the manifest page on a local port, turns GitHub's code into the
/// App, sends the browser on to the install page and waits for its redirect.
fn create_and_install(
    env: &Env,
    agent: &ureq::Agent,
    login: &str,
    repos: &[String],
    deadline: Instant,
    out: &mut impl Write,
) -> anyhow::Result<(CreatedApp, u64)> {
    let listener = TcpListener::bind("127.0.0.1:0").context("can't listen on 127.0.0.1")?;
    let host = listener.local_addr()?.to_string();
    let base = format!("http://{host}");
    let state = random_hex()?;
    let name = format!("sdlc-board-{}", &state[..6]);
    let manifest = manifest(&name, &format!("{base}/created"), &format!("{base}/installed"));
    writeln!(out, "Opening {base}/ in your browser: confirm creating the App, then install it.")?;
    // The URL holds nothing secret; a missing opener only means a manual click.
    let _ = Command::new(&env.open).arg(format!("{base}/")).spawn();
    listener.set_nonblocking(true)?;
    let mut app: Option<CreatedApp> = None;
    loop {
        if Instant::now() > deadline {
            let left = match &app {
                Some(a) => format!(
                    "; the App {} was created but not installed: delete it at {}/settings/apps/{} before running again",
                    a.slug, env.web, a.slug
                ),
                None => String::new(),
            };
            bail!("step: GitHub's pages (nothing came back in {} seconds){left}", env.wait.as_secs());
        }
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        stream.set_nonblocking(false)?;
        // Short, so an idle socket a browser opens early can't hold up the real request.
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let (path, query, req_host) = match read_request(&mut stream) {
            Ok(r) => r,
            Err(_) => continue,
        };
        // A page that rebinds its own name to 127.0.0.1 still sends its name
        // as the Host, so only requests addressed to this port get answers.
        if req_host != host {
            respond(&mut stream, 403, "Not addressed to the setup.");
            continue;
        }
        match (path.as_str(), &app) {
            ("/", None) => {
                let action = format!("{}/settings/apps/new?state={state}", env.web);
                respond(&mut stream, 200, &form_page(&action, &manifest.to_string()));
            }
            ("/created", None) => {
                if param(&query, "state").as_deref() != Some(state.as_str()) {
                    respond(&mut stream, 400, "This doesn't match the setup that's running.");
                    continue;
                }
                let code = param(&query, "code").context("GitHub's redirect has no code")?;
                let created = match convert(env, agent, &code, login) {
                    Ok(c) => c,
                    Err(e) => {
                        respond(&mut stream, 502, "GitHub didn't create the App: see the terminal.");
                        return Err(e.context("step: create the App from GitHub's code"));
                    }
                };
                // GitHub's install page can't be told which repos to tick.
                writeln!(
                    out,
                    "On GitHub's install page ({}/apps/{}/installations/new), choose \"Only select repositories\" and pick exactly: {}.",
                    env.web,
                    created.slug,
                    repos.join(", ")
                )?;
                redirect(&mut stream, &format!("{}/apps/{}/installations/new", env.web, created.slug));
                app = Some(created);
            }
            ("/installed", Some(created)) => {
                let Some(id) = param(&query, "installation_id").and_then(|i| i.parse().ok()) else {
                    respond(&mut stream, 400, "GitHub's redirect has no installation_id.");
                    continue;
                };
                // The redirect carries no state: a stray request naming another
                // installation mustn't end the wait for the real one.
                writeln!(out, "Checking installation {id} with GitHub...")?;
                let mut checked = own_installation(env, agent, created, id);
                for _ in 1..CHECK_TRIES {
                    if !matches!(checked, Installation::Unknown(_)) {
                        break;
                    }
                    std::thread::sleep(env.poll);
                    checked = own_installation(env, agent, created, id);
                }
                match checked {
                    Installation::Ours(_) => {}
                    Installation::NotOurs(why) => {
                        respond(&mut stream, 400, "That isn't this App's installation.");
                        writeln!(out, "Ignored a redirect naming installation {id}: {why}")?;
                        continue;
                    }
                    Installation::Unknown(e) => {
                        respond(&mut stream, 503, "GitHub didn't answer the check: reload this page to try again.");
                        writeln!(out, "Couldn't check installation {id} with GitHub ({e:#}): reload the browser tab.")?;
                        continue;
                    }
                }
                respond(&mut stream, 200, "Installed. You can close this tab and go back to the terminal.");
                return Ok((app.take().expect("matched Some"), id));
            }
            _ => respond(&mut stream, 404, "Not part of the setup."),
        }
    }
}

/// `POST /app-manifests/{code}/conversions`: the App's ID, slug and key.
fn convert(env: &Env, agent: &ureq::Agent, code: &str, login: &str) -> anyhow::Result<CreatedApp> {
    if !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        bail!("GitHub's code isn't alphanumeric");
    }
    let mut resp = agent
        .post(format!("{}/app-manifests/{code}/conversions", env.api))
        .header("Accept", "application/vnd.github+json")
        .send_empty()?;
    if !resp.status().is_success() {
        bail!("GitHub answered {}", resp.status());
    }
    let body: Value = serde_json::from_slice(&resp.body_mut().read_to_vec()?)?;
    let id = body["id"].as_u64().context("no App id in GitHub's answer")?;
    let slug = body["slug"].as_str().context("no App slug in GitHub's answer")?.to_string();
    // Someone else's code would hand the board an App they control.
    let owner = body["owner"]["login"].as_str().unwrap_or_default();
    if !owner.eq_ignore_ascii_case(login) {
        bail!("the App {slug} belongs to {owner:?}, not to you ({login}): not using it");
    }
    let pem = body["pem"].as_str().context("no key in GitHub's answer")?.to_string();
    Ok(CreatedApp { id, slug, pem })
}

/// Reads the installation's repos until they're exactly the board's, naming
/// what to add and remove whenever that changes. Only the owner can change
/// them, on GitHub's page; the App can only look.
fn check_repos(
    env: &Env,
    agent: &ureq::Agent,
    app: &CreatedApp,
    installation: u64,
    want: &[String],
    deadline: Instant,
    out: &mut impl Write,
) -> anyhow::Result<()> {
    let deadline = deadline.max(Instant::now() + env.wait.min(MIN_FIX));
    let (mut said, mut failed) = (String::new(), String::new());
    // An installation token lasts an hour, longer than the wait.
    let mut token: Option<String> = None;
    loop {
        // A failed read is tried again on the next tick: the owner may still
        // be on GitHub's page. An installation that's gone stays gone.
        let found = match own_installation(env, agent, app, installation) {
            Installation::Ours(found) => Ok(found),
            Installation::NotOurs(why) => return Err(Gone(format!("{why}: it may have been uninstalled")).into()),
            Installation::Unknown(e) => Err(e),
        };
        let read = (|| -> anyhow::Result<(bool, Vec<String>)> {
            let found = found?;
            if token.is_none() {
                token = Some(installation_token(env, agent, app, installation)?);
            }
            let have = installed_repos(env, agent, token.as_deref().unwrap_or_default());
            if have.is_err() {
                token = None;
            }
            Ok((found["repository_selection"] == "all", have?))
        })();
        let (all, have) = match read {
            Ok(r) => {
                failed.clear();
                r
            }
            Err(e) if Instant::now() + env.poll <= deadline => {
                let now = format!("{e:#}");
                if now != failed {
                    writeln!(out, "Couldn't read the App's repos ({now}); trying again.")?;
                    failed = now;
                }
                std::thread::sleep(env.poll);
                continue;
            }
            Err(e) => return Err(e),
        };
        let add: Vec<&str> =
            want.iter().filter(|w| !have.iter().any(|h| h.eq_ignore_ascii_case(w))).map(|w| w.as_str()).collect();
        let remove: Vec<&str> =
            have.iter().filter(|h| !want.iter().any(|w| w.eq_ignore_ascii_case(h))).map(|h| h.as_str()).collect();
        if !all && add.is_empty() && remove.is_empty() {
            return Ok(());
        }
        let mut wrong = vec![];
        if all {
            // Its repo list is every repo the owner has; name what to keep.
            wrong.push(format!("it's installed on all repositories, keep only {}", want.join(", ")));
        }
        if !add.is_empty() {
            wrong.push(format!("add {}", add.join(", ")));
        }
        if !remove.is_empty() && !all {
            wrong.push(format!("remove {}", remove.join(", ")));
        }
        let now = format!(
            "The App's repos need changing at {}/settings/installations/{installation}: {}. Choose \"Only select repositories\"; this checks again every {} seconds for up to {} more seconds. The key is already on the cluster, so stopping now loses nothing.",
            env.web,
            wrong.join("; "),
            env.poll.as_secs_f32(),
            deadline.saturating_duration_since(Instant::now()).as_secs()
        );
        // Said again only when what's wrong changes, not as the time runs down.
        if wrong.join("; ") != said {
            writeln!(out, "{now}")?;
            said = wrong.join("; ");
        }
        if Instant::now() + env.poll > deadline {
            bail!(if all { "the App was installed on all repositories" } else { "the App's repos still differ" });
        }
        std::thread::sleep(env.poll);
    }
}

/// A short-lived token for reading the installation's repos, narrowed to
/// metadata: listing repos needs nothing more.
fn installation_token(env: &Env, agent: &ureq::Agent, app: &CreatedApp, installation: u64) -> anyhow::Result<String> {
    let path = format!("/app/installations/{installation}/access_tokens");
    let want = json!({ "permissions": { "metadata": "read" } });
    let body = call(env, agent, &app_jwt(app)?, "POST", &path, Some(&want))?;
    Ok(body["token"].as_str().context("no installation token in GitHub's answer")?.to_string())
}

/// The installation's repos, read with its own token.
fn installed_repos(env: &Env, agent: &ureq::Agent, token: &str) -> anyhow::Result<Vec<String>> {
    let mut names = vec![];
    for page in 1.. {
        let body = github(env, agent, token, "GET", &format!("/installation/repositories?per_page=100&page={page}"))?;
        let repos = body["repositories"].as_array().cloned().unwrap_or_default();
        names.extend(repos.iter().filter_map(|r| r["full_name"].as_str().map(String::from)));
        if repos.len() < 100 {
            break;
        }
    }
    Ok(names)
}

enum Installation {
    Ours(Value),
    NotOurs(String),
    /// GitHub didn't say either way: a 5xx, a timeout, a JWT it refused.
    Unknown(anyhow::Error),
}

/// Whether installation `id` is this App's: GitHub shows an App only its own,
/// so only a 404 or another App's ID says no.
fn own_installation(env: &Env, agent: &ureq::Agent, app: &CreatedApp, id: u64) -> Installation {
    let jwt = match app_jwt(app) {
        Ok(j) => j,
        Err(e) => return Installation::Unknown(e),
    };
    match github(env, agent, &jwt, "GET", &format!("/app/installations/{id}")) {
        Ok(found) if found["app_id"].as_u64() == Some(app.id) => Installation::Ours(found),
        Ok(_) => Installation::NotOurs(format!("installation {id} belongs to another App, not {}", app.slug)),
        Err(e) if e.downcast_ref::<Status>().is_some_and(|s| s.0 == 404) => {
            Installation::NotOurs(format!("GitHub doesn't show installation {id} to {}", app.slug))
        }
        Err(e) => Installation::Unknown(e),
    }
}

/// The installation went away during the recheck.
#[derive(Debug)]
struct Gone(String);

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Gone {}

/// A status GitHub answered with, kept so callers can tell a 404 from a blip.
#[derive(Debug)]
struct Status(u16, String);

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: GitHub answered {}", self.1, self.0)
    }
}

impl std::error::Error for Status {}

/// The App's own JWT, signed with the key GitHub just handed over.
fn app_jwt(app: &CreatedApp) -> anyhow::Result<String> {
    let settings = board_server::github_app::Settings::from_values(Some(&app.id.to_string()), Some(&app.pem))?
        .context("the App has no key")?;
    settings.jwt().map_err(|_| anyhow::anyhow!("the App's key can't sign a JWT"))
}

/// One call to GitHub's API with a bearer token; `Null` for an empty answer.
/// Errors name the call and the status, never the token.
fn github(env: &Env, agent: &ureq::Agent, token: &str, method: &str, path: &str) -> anyhow::Result<Value> {
    call(env, agent, token, method, path, None)
}

fn call(
    env: &Env,
    agent: &ureq::Agent,
    token: &str,
    method: &str,
    path: &str,
    json: Option<&Value>,
) -> anyhow::Result<Value> {
    let req = ureq::http::Request::builder()
        .method(method)
        .uri(format!("{}{path}", env.api))
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", format!("Bearer {token}"));
    let mut resp = match json {
        Some(body) => agent.run(req.header("Content-Type", "application/json").body(serde_json::to_vec(body)?)?)?,
        None => agent.run(req.body(())?)?,
    };
    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        // GitHub's own words, e.g. why a JWT was refused; they never echo the token.
        let said: Value =
            resp.body_mut().read_to_vec().ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let why: String = said["message"].as_str().unwrap_or_default().chars().take(200).collect();
        let call = if why.is_empty() { format!("{method} {path}") } else { format!("{method} {path} ({why})") };
        return Err(Status(code, call).into());
    }
    let body = resp.body_mut().read_to_vec()?;
    Ok(if body.is_empty() { Value::Null } else { serde_json::from_slice(&body)? })
}

fn gh_token(env: &Env) -> anyhow::Result<String> {
    let out =
        Command::new(&env.gh).args(["auth", "token"]).output().with_context(|| format!("can't run {}", env.gh))?;
    let token = String::from_utf8(out.stdout)?.trim().to_string();
    if !out.status.success() || token.is_empty() {
        bail!("`gh auth token` gave no token: sign in with `gh auth login`");
    }
    Ok(token)
}

fn random_hex() -> anyhow::Result<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The request line's path and query, and the Host header.
fn read_request(stream: &mut TcpStream) -> anyhow::Result<(String, String, String)> {
    let mut buf = vec![0u8; 8192];
    let mut len = 0;
    while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") && len < buf.len() {
        let n = stream.read(&mut buf[len..])?;
        if n == 0 {
            break;
        }
        len += n;
    }
    let head = String::from_utf8_lossy(&buf[..len]);
    let target = head.split_whitespace().nth(1).context("no request line")?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let host = head
        .lines()
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("host")).map(|(_, v)| v.trim()))
        .unwrap_or_default();
    Ok((path.to_string(), query.to_string(), host.to_string()))
}

fn param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| v.to_string()))
}

/// Best effort: a browser that hangs up early mustn't end the run, which may
/// hold a key nothing else has.
fn respond(stream: &mut TcpStream, status: u16, body: &str) {
    let page = format!("<!doctype html><meta charset=utf-8><title>board-setup</title><body>{body}</body>");
    let _ = write!(
        stream,
        "HTTP/1.1 {status} OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
}

fn redirect(stream: &mut TcpStream, to: &str) {
    let _ = write!(stream, "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
}

/// A form that posts the manifest to GitHub as soon as it loads.
fn form_page(action: &str, manifest: &str) -> String {
    format!(
        r#"<form id="f" method="post" action="{}"><input type="hidden" name="manifest" value="{}">
<p>Sending the App's settings to GitHub... <button>Continue</button></p></form>
<script>document.getElementById("f").submit()</script>"#,
        escape(action),
        escape(manifest)
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}
