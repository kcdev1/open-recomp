//! Talks to the forge hosting a repo. Repos are written `owner/name` (GitHub)
//! or `host/owner/name` (Forgejo or Gitea, e.g. `codeberg.org/beuz/open-recomp`).
//!
//! - GitHub goes through the `gh` CLI, so orc never handles GitHub tokens:
//!   people use `gh auth login`, Actions use `GH_TOKEN`.
//! - Forgejo/Gitea goes through its REST API with a token from `orc login
//!   <host>` or the `FORGEJO_TOKEN` (or, for codeberg.org, `CODEBERG_TOKEN`)
//!   environment variable. Reads work anonymously on public repos.
//!
//! Callers use GitHub-style REST paths (`repos/{repo}/issues/...`); the
//! Forgejo side translates what differs: label names to ids, `per_page` to
//! `limit`, pull request creation, and the lack of sub-issues.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

pub const GITHUB: &str = "github.com";

// ---------- repo specs ----------

/// (`host`, `owner/name`).
pub fn split(repo: &str) -> (&str, &str) {
    let r = repo.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/');
    let mut it = r.splitn(2, '/');
    let first = it.next().unwrap_or_default();
    match it.next() {
        Some(rest) if (first.contains('.') || first.contains(':')) && rest.contains('/') => (first, rest),
        _ => (GITHUB, r),
    }
}

pub fn is_github(repo: &str) -> bool {
    split(repo).0 == GITHUB
}

fn scheme(host: &str) -> &'static str {
    if host.starts_with("localhost") || host.starts_with("127.0.0.1") {
        "http"
    } else {
        "https"
    }
}

pub fn web_url(repo: &str) -> String {
    let (host, name) = split(repo);
    format!("{}://{host}/{name}", scheme(host))
}

pub fn git_url(repo: &str) -> String {
    format!("{}.git", web_url(repo))
}

/// Link to a file on the default branch.
pub fn file_url(repo: &str, path: &str) -> String {
    if is_github(repo) {
        format!("{}/blob/HEAD/{path}", web_url(repo))
    } else {
        format!("{}/src/branch/main/{path}", web_url(repo))
    }
}

/// Same host as `repo`, different `owner/name` (e.g. a fork).
pub fn sibling(repo: &str, name: &str) -> String {
    match split(repo).0 {
        GITHUB => name.to_string(),
        host => format!("{host}/{name}"),
    }
}

/// The repo spec must be safe to put in URLs and paths.
pub fn check_repo(repo: &str) -> Result<()> {
    let (host, name) = split(repo);
    let seg_ok = |p: &str| {
        !p.is_empty() && p.len() <= 100 && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    let host_ok =
        !host.is_empty() && host.len() <= 100 && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b));
    let ok = host_ok && name.split('/').count() == 2 && name.split('/').all(seg_ok) && !name.contains("..");
    if !ok {
        bail!("{repo:?} is not a repo (owner/name, or host/owner/name for Forgejo/Codeberg)");
    }
    Ok(())
}

/// Split `repos/<spec>/rest` into (host, `repos/owner/name/rest`).
fn route(path: &str) -> (&str, String) {
    let Some(rest) = path.strip_prefix("repos/") else { return (GITHUB, path.to_string()) };
    let segs: Vec<&str> = rest.splitn(4, '/').collect();
    if segs.len() >= 3 && (segs[0].contains('.') || segs[0].contains(':')) {
        let tail = segs.get(3).map(|t| format!("/{t}")).unwrap_or_default();
        // A query string can sit on the name segment: repos/host/o/n?x=1.
        return (segs[0], format!("repos/{}/{}{tail}", segs[1], segs[2]));
    }
    (GITHUB, path.to_string())
}

// ---------- public API ----------

// ---------- which GitHub account ----------

static ACCOUNT: OnceLock<String> = OnceLock::new();
static ACCOUNT_TOKEN: OnceLock<std::result::Result<String, String>> = OnceLock::new();

/// Act as this gh account instead of the active login (set once, from
/// `.orc/local.toml` or `ORC_GITHUB_ACCOUNT`). gh keeps several accounts;
/// `gh auth login` adds one.
pub fn use_account(login: &str) -> Result<()> {
    let login = login.trim().trim_start_matches('@');
    if login.is_empty() || !login.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        bail!("{login:?} is not a GitHub login");
    }
    if let Some(prev) = ACCOUNT.get() {
        if prev != login {
            bail!("already acting as @{prev}");
        }
        return Ok(());
    }
    let _ = ACCOUNT.set(login.to_string());
    Ok(())
}

pub fn account() -> Option<&'static str> {
    ACCOUNT.get().map(String::as_str)
}

/// Token of the chosen account, or None to use gh's active login. Never falls
/// back to the active login when an account is set: posting as the wrong
/// person is worse than failing.
fn account_token() -> Result<Option<&'static str>> {
    let Some(login) = account() else { return Ok(None) };
    let t = ACCOUNT_TOKEN.get_or_init(|| {
        let out = Command::new("gh")
            .args(["auth", "token", "--hostname", GITHUB, "--user", login])
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN")
            .stdin(Stdio::null())
            .output();
        match out {
            Ok(o) if o.status.success() && !o.stdout.trim_ascii().is_empty() => {
                Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
            }
            _ => Err(format!(
                "orc is set to act as @{login} on GitHub, but gh has no login for that account: \
                 run `gh auth login` and sign in as {login} (gh keeps several accounts)"
            )),
        }
    });
    t.as_deref().map(Some).map_err(|e| anyhow!("{e}"))
}

pub fn run(args: &[&str], input: Option<&str>) -> Result<String> {
    let mut cmd = Command::new("gh");
    if let Some(token) = account_token()? {
        cmd.env("GH_TOKEN", token).env_remove("GITHUB_TOKEN");
    }
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = cmd.spawn().context("could not run `gh` (install the GitHub CLI and run `gh auth login`)")?;
    if let Some(text) = input {
        child.stdin.take().expect("piped").write_all(text.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("gh {}: {}", args.first().copied().unwrap_or(""), err.trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// REST call. `path` is GitHub-style; `repos/host/owner/name/...` goes to that Forgejo host.
pub fn api(method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
    match route(path) {
        (GITHUB, p) => github_api(method, &p, body),
        (host, p) => forgejo::request(host, method, &p, body),
    }
}

/// GET every page of a list endpoint.
pub fn api_list(path: &str) -> Result<Vec<Value>> {
    match route(path) {
        (GITHUB, p) => {
            let out = run(&["api", "--paginate", &p, "--jq", ".[]"], None)?;
            out.lines().filter(|l| !l.trim().is_empty()).map(|l| Ok(serde_json::from_str(l)?)).collect()
        }
        (host, p) => forgejo::list(host, &p),
    }
}

/// Login of whoever is authenticated for `repo`'s forge.
pub fn viewer(repo: &str) -> Result<String> {
    match split(repo).0 {
        GITHUB => {
            let v = github_api("GET", "user", None)?;
            v["login"].as_str().map(String::from).context("gh is not logged in (run `gh auth login`)")
        }
        host => {
            let v = forgejo::request(host, "GET", "user", None)?;
            v["login"]
                .as_str()
                .map(String::from)
                .with_context(|| format!("not logged in to {host} (run `orc login {host}`)"))
        }
    }
}

/// Whether the forge supports sub-issues (GitHub does, Forgejo doesn't).
pub fn has_sub_issues(repo: &str) -> bool {
    is_github(repo)
}

/// Open a pull request from `head` (`branch`, or `user:branch` from a fork). Returns its URL.
pub fn create_pr(repo: &str, head: &str, title: &str, body: &str) -> Result<String> {
    let (host, name) = split(repo);
    if host == GITHUB {
        let url = run(&["pr", "create", "--repo", name, "--head", head, "--title", title, "--body", body], None)?;
        return Ok(url.trim().to_string());
    }
    let info = forgejo::request(host, "GET", &format!("repos/{name}"), None)?;
    let base = info["default_branch"].as_str().unwrap_or("main");
    let v = forgejo::request(
        host,
        "POST",
        &format!("repos/{name}/pulls"),
        Some(&json!({ "head": head, "base": base, "title": title, "body": body })),
    )?;
    v["html_url"].as_str().map(String::from).context("the forge returned no pull request URL")
}

/// Squash-merge a pull request.
pub fn merge_pr(repo: &str, n: u64) -> Result<()> {
    let (host, name) = split(repo);
    if host == GITHUB {
        run(&["pr", "merge", &n.to_string(), "--repo", name, "--squash"], None)?;
    } else {
        forgejo::request(host, "POST", &format!("repos/{name}/pulls/{n}/merge"), Some(&json!({ "Do": "squash" })))?;
    }
    Ok(())
}

/// Create a label, or update its color and description if it exists.
pub fn ensure_label(repo: &str, label: &str, color: &str, description: &str) -> Result<()> {
    let (host, name) = split(repo);
    if host == GITHUB {
        run(
            &["label", "create", label, "--repo", name, "--color", color, "--description", description, "--force"],
            None,
        )?;
        return Ok(());
    }
    let body = json!({ "name": label, "color": format!("#{color}"), "description": description });
    match forgejo::label_id(host, name, label)? {
        Some(id) => forgejo::request(host, "PATCH", &format!("repos/{name}/labels/{id}"), Some(&body))?,
        None => forgejo::request(host, "POST", &format!("repos/{name}/labels"), Some(&body))?,
    };
    forgejo::forget_labels(host, name);
    Ok(())
}

/// git options for pushing to `repo`: (extra `-c` args, extra environment).
/// GitHub uses gh as the credential helper; Forgejo gets the token through
/// GIT_CONFIG_* environment variables, so it never shows up in argv.
pub fn git_auth(repo: &str) -> (Vec<String>, Vec<(String, String)>) {
    let (host, _) = split(repo);
    if host == GITHUB {
        let args = ["-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential"];
        // gh's credential helper honors GH_TOKEN, so pushes go out as the chosen account too.
        let env = match account_token() {
            Ok(Some(t)) => vec![("GH_TOKEN".to_string(), t.to_string())],
            _ => vec![],
        };
        return (args.iter().map(|s| s.to_string()).collect(), env);
    }
    match forgejo::token(host) {
        Some(t) => {
            let key = format!("http.{}://{host}/.extraheader", scheme(host));
            let val = format!("Authorization: Basic {}", base64(format!("oauth2:{t}").as_bytes()));
            (
                vec![],
                vec![
                    ("GIT_CONFIG_COUNT".into(), "1".into()),
                    ("GIT_CONFIG_KEY_0".into(), key),
                    ("GIT_CONFIG_VALUE_0".into(), val),
                ],
            )
        }
        None => (vec![], vec![]),
    }
}

/// Save a Forgejo token for `host` (`orc login`), readable only by you.
pub fn save_token(host: &str, token: &str) -> Result<PathBuf> {
    let p = forgejo::tokens_path();
    let mut all = forgejo::load_tokens();
    all.insert(host.to_string(), token.trim().to_string());
    std::fs::create_dir_all(p.parent().expect("has parent"))?;
    let text = toml::to_string(&all)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&p)?;
        f.write_all(text.as_bytes())?;
    }
    #[cfg(not(unix))]
    std::fs::write(&p, text)?;
    Ok(p)
}

fn github_api(method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
    let input = body.map(|b| b.to_string());
    let mut args = vec!["api", "-X", method, path, "-H", "Accept: application/vnd.github+json"];
    if input.is_some() {
        args.extend(["--input", "-"]);
    }
    let out = run(&args, input.as_deref())?;
    if out.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&out).with_context(|| format!("unexpected response from {path}"))
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n =
            (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

mod forgejo {
    use super::*;

    pub fn tokens_path() -> PathBuf {
        crate::project::data_dir().join("tokens.toml")
    }

    pub fn load_tokens() -> HashMap<String, String> {
        std::fs::read_to_string(tokens_path()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn token(host: &str) -> Option<String> {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        env("ORC_FORGEJO_TOKEN")
            .or_else(|| env("FORGEJO_TOKEN"))
            .or_else(|| if host == "codeberg.org" { env("CODEBERG_TOKEN") } else { None })
            .or_else(|| load_tokens().remove(host))
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(30)).build()
    }

    /// GitHub-style query parameters to Forgejo's.
    fn translate_query(path: &str) -> String {
        match path.split_once('?') {
            None => path.to_string(),
            Some((p, q)) => {
                let q: Vec<String> = q
                    .split('&')
                    .filter(|kv| !kv.starts_with("sort=") && !kv.starts_with("direction="))
                    .map(|kv| kv.replacen("per_page=", "limit=", 1))
                    .collect();
                format!("{p}?{}", q.join("&"))
            }
        }
    }

    #[cfg(test)]
    pub fn translate_query_for_test(p: &str) -> String {
        translate_query(p)
    }

    static LABELS: Mutex<Option<HashMap<String, Vec<Value>>>> = Mutex::new(None);

    pub fn labels(host: &str, name: &str) -> Result<Vec<Value>> {
        let key = format!("{host}/{name}");
        if let Some(v) = LABELS.lock().expect("lock").as_ref().and_then(|m| m.get(&key).cloned()) {
            return Ok(v);
        }
        let v = list(host, &format!("repos/{name}/labels?limit=50"))?;
        LABELS.lock().expect("lock").get_or_insert_with(HashMap::new).insert(key, v.clone());
        Ok(v)
    }

    /// Drop the cached label list after labels change.
    pub fn forget_labels(host: &str, name: &str) {
        if let Some(m) = LABELS.lock().expect("lock").as_mut() {
            m.remove(&format!("{host}/{name}"));
        }
    }

    pub fn label_id(host: &str, name: &str, label: &str) -> Result<Option<u64>> {
        Ok(labels(host, name)?.iter().find(|l| l["name"] == label).and_then(|l| l["id"].as_u64()))
    }

    fn label_ids(host: &str, name: &str, names: &Value) -> Result<Value> {
        let mut ids = Vec::new();
        for n in names.as_array().into_iter().flatten() {
            let n = n.as_str().unwrap_or_default();
            let id = label_id(host, name, n)?
                .ok_or_else(|| anyhow!("label {n:?} doesn't exist on {host}/{name} (run `orc init`)"))?;
            ids.push(json!(id));
        }
        Ok(Value::Array(ids))
    }

    /// Rewrite the request where Forgejo differs from GitHub.
    fn adapt(host: &str, method: &str, path: &str, body: Option<&Value>) -> Result<(String, Option<Value>)> {
        let segs: Vec<&str> = path.split('?').next().unwrap_or_default().split('/').collect();
        // repos/<o>/<n>/issues[/<num>/labels[/<name>]]
        let name = if segs.len() >= 3 { format!("{}/{}", segs[1], segs[2]) } else { String::new() };
        let mut body = body.cloned();
        let is_issues = segs.get(3) == Some(&"issues");
        if is_issues && segs.len() == 4 && method == "POST" {
            if let Some(b) = body.as_mut().filter(|b| b.get("labels").is_some()) {
                b["labels"] = label_ids(host, &name, &b["labels"])?;
            }
        }
        if is_issues && segs.len() == 6 && segs[5] == "labels" && method == "POST" {
            if let Some(b) = body.as_mut() {
                b["labels"] = label_ids(host, &name, &b["labels"])?;
            }
        }
        if is_issues && segs.len() == 7 && segs[5] == "labels" && method == "DELETE" {
            let id = label_id(host, &name, segs[6])?.ok_or_else(|| anyhow!("no label {}", segs[6]))?;
            return Ok((format!("repos/{name}/issues/{}/labels/{id}", segs[4]), body));
        }
        if segs.get(5) == Some(&"sub_issues") {
            bail!("{host} doesn't support sub-issues");
        }
        if let Some(b) = body.as_mut().and_then(Value::as_object_mut) {
            b.remove("state_reason");
        }
        Ok((translate_query(path), body))
    }

    pub fn request(host: &str, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let (path, body) = adapt(host, method, path, body)?;
        let url = format!("{}://{host}/api/v1/{path}", scheme(host));
        let mut req = agent().request(method, &url).set("Accept", "application/json");
        if let Some(t) = token(host) {
            req = req.set("Authorization", &format!("token {t}"));
        }
        let resp = match body {
            Some(b) => req.set("Content-Type", "application/json").send_string(&b.to_string()),
            None => req.call(),
        };
        match resp {
            Ok(r) => {
                let text = r.into_string()?;
                if text.trim().is_empty() {
                    Ok(Value::Null)
                } else {
                    serde_json::from_str(&text).with_context(|| format!("unexpected response from {host} {path}"))
                }
            }
            Err(ureq::Error::Status(code, r)) => {
                let text = r.into_string().unwrap_or_default();
                let msg = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v["message"].as_str().map(String::from))
                    .unwrap_or(text);
                let hint = if code == 401 || code == 403 {
                    format!(" (run `orc login {host}` or set FORGEJO_TOKEN)")
                } else {
                    String::new()
                };
                bail!("{host} {method} {path}: HTTP {code}: {}{hint}", msg.trim())
            }
            Err(e) => bail!("{host} {method} {path}: {e}"),
        }
    }

    pub fn list(host: &str, path: &str) -> Result<Vec<Value>> {
        let base = translate_query(path);
        let sep = if base.contains('?') { '&' } else { '?' };
        let base = if base.contains("limit=") { base } else { format!("{base}{sep}limit=50") };
        let limit: usize =
            base.split("limit=").nth(1).and_then(|s| s.split('&').next()).and_then(|s| s.parse().ok()).unwrap_or(50);
        let mut out = Vec::new();
        for page in 1..=200 {
            let v = request(host, "GET", &format!("{base}&page={page}"), None)?;
            let items = v.as_array().cloned().unwrap_or_default();
            let n = items.len();
            out.extend(items);
            if n < limit {
                break;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_specs() {
        assert!(check_repo("openrecomp/open-recomp").is_ok());
        assert!(check_repo("codeberg.org/beuz/open-recomp").is_ok());
        assert!(check_repo("localhost:3000/me/kb").is_ok());
        assert!(check_repo("a/b/c").is_err());
        assert!(check_repo("a/b?x=1").is_err());
        assert!(check_repo("/b").is_err());
        assert!(check_repo("codeberg.org/../x").is_err());
        assert_eq!(split("codeberg.org/beuz/open-recomp"), ("codeberg.org", "beuz/open-recomp"));
        assert_eq!(split("openrecomp/open-recomp"), (GITHUB, "openrecomp/open-recomp"));
        assert_eq!(git_url("codeberg.org/beuz/kb"), "https://codeberg.org/beuz/kb.git");
        assert_eq!(git_url("localhost:3000/me/kb"), "http://localhost:3000/me/kb.git");
        assert_eq!(sibling("codeberg.org/beuz/kb", "me/kb"), "codeberg.org/me/kb");
    }

    #[test]
    fn routing() {
        assert_eq!(route("repos/o/r/issues?state=open"), (GITHUB, "repos/o/r/issues?state=open".into()));
        assert_eq!(
            route("repos/codeberg.org/o/r/issues/5/comments"),
            ("codeberg.org", "repos/o/r/issues/5/comments".into())
        );
        assert_eq!(route("repos/codeberg.org/o/r"), ("codeberg.org", "repos/o/r".into()));
        assert_eq!(route("user"), (GITHUB, "user".into()));
    }

    #[test]
    fn query_translation_and_base64() {
        assert_eq!(
            forgejo_translate("repos/o/r/issues?state=all&per_page=100&sort=created&direction=asc"),
            "repos/o/r/issues?state=all&limit=100"
        );
        assert_eq!(base64(b"oauth2:tok"), "b2F1dGgyOnRvaw==");
        assert_eq!(base64(b"ab"), "YWI=");
    }

    fn forgejo_translate(p: &str) -> String {
        forgejo::translate_query_for_test(p)
    }
}
