use serde::Deserialize;

/// `board.toml`: the repos the board covers.
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    /// Where to listen; 0.0.0.0:8080 if unset.
    pub listen: Option<String>,
    /// Where `/metrics` listens; 0.0.0.0:9091 if unset.
    pub metrics_listen: Option<String>,
    /// The Cloudflare Access application the server checks tokens against.
    pub access: Option<crate::access::Settings>,
    pub repos: Vec<Repo>,
    /// When a quiet ticket counts as Working or Stuck, as written in the
    /// file ("30m", "2h"); `thresholds()` checks and reads them.
    #[serde(default)]
    pub thresholds: ThresholdSettings,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThresholdSettings {
    // Any TOML value, so `stuck = 7200` is refused by name rather than by type.
    pub working: Option<toml::Value>,
    pub stuck: Option<toml::Value>,
    pub ci: Option<toml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Repo {
    /// GitHub `owner/name`.
    pub name: String,
    /// The Linear team key (the ticket prefix) and project its tickets live in.
    pub linear_team: String,
    pub linear_project: String,
    /// The namespace its Argo Rollouts run in, if it deploys any.
    #[serde(default)]
    pub rollout_namespace: Option<String>,
}

impl Config {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("reading board settings {path}: {e}"))?;
        let config: Self = toml::from_str(&text).map_err(|e| anyhow::anyhow!("parsing board settings {path}: {e}"))?;
        config.thresholds().map_err(|e| anyhow::anyhow!("board settings {path}: {e}"))?;
        Ok(config)
    }

    /// The thresholds, each defaulting when unset; a value that doesn't
    /// read is an error naming its setting.
    pub fn thresholds(&self) -> anyhow::Result<board_core::Thresholds> {
        let d = board_core::Thresholds::default();
        let t = &self.thresholds;
        let read = |name: &str, v: &Option<toml::Value>, default: i64| match v {
            None => Ok(default),
            Some(v) => v.as_str().and_then(seconds).ok_or_else(|| {
                anyhow::anyhow!("thresholds.{name} = {v} isn't a duration like \"30m\", \"2h\" or \"90s\"")
            }),
        };
        let th = board_core::Thresholds {
            working: read("working", &t.working, d.working)?,
            stuck: read("stuck", &t.stuck, d.stuck)?,
            ci: read("ci", &t.ci, d.ci)?,
        };
        anyhow::ensure!(th.working <= th.stuck, "thresholds.working is longer than thresholds.stuck");
        Ok(th)
    }
}

/// "90s", "30m", "2h" or "1d" as seconds; more than zero.
fn seconds(v: &str) -> Option<i64> {
    let v = v.trim();
    let unit = match v.chars().last()? {
        's' => 1,
        'm' => 60,
        'h' => 3600,
        'd' => 86400,
        _ => return None,
    };
    let n: i64 = v[..v.len() - 1].trim().parse().ok()?;
    (n > 0).then(|| n.checked_mul(unit)).flatten()
}
