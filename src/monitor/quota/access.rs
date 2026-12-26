//! Use existing local sign-ins. Never persist secrets, refresh tokens or raw responses.
use super::{Agent, providers};
use crate::http;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use std::env;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;

fn text(v: &Value) -> Option<String> {
    Some(v.as_str()?.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn var(key: &str) -> Option<String> {
    env::var(key).ok().filter(|s| !s.trim().is_empty())
}

fn dir(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn home(key: &str, default: &str) -> Option<PathBuf> {
    dir(key).or_else(|| Some(dir("USERPROFILE")?.join(default)))
}

fn read(path: impl AsRef<Path>) -> Option<Value> {
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > 2 * 1024 * 1024 {
        return None;
    }
    serde_json::from_reader(std::io::BufReader::new(file.take(2 * 1024 * 1024))).ok()
}

fn opencode(provider: &str, field: &str) -> Option<String> {
    if let Some(raw) = var("OPENCODE_AUTH_CONTENT") {
        let v: Value = serde_json::from_str(&raw).ok()?;
        return text(&v[provider][field]);
    }
    let roots = [
        dir("XDG_DATA_HOME"),
        dir("APPDATA"),
        dir("USERPROFILE").map(|p| p.join(".local/share")),
    ];
    for root in roots.into_iter().flatten() {
        let root = root.join("opencode");
        if provider == "opencode-go" {
            let sql = c"SELECT value FROM credential WHERE integration_id='opencode-go' ORDER BY active DESC,time_created DESC,id DESC LIMIT 1";
            if let Some(key) = sqlite_value(&root.join("opencode.db"), sql)
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                .filter(|v| v["type"] == "key")
                .and_then(|v| text(&v["key"]))
            {
                return Some(key);
            }
        }
        if let Some(key) = read(root.join("auth.json")).and_then(|v| text(&v[provider][field])) {
            return Some(key);
        }
    }
    None
}

fn bearer(url: &str, token: &str, body: Option<&str>) -> Option<Value> {
    let data = http::request(
        url,
        "TrafficBar",
        &[
            ("Authorization", &format!("Bearer {token}")),
            ("Accept", "application/json"),
        ],
        body,
    )?;
    serde_json::from_str(&data).ok()
}

pub(super) fn fetch(agent: Agent) -> Option<Value> {
    match agent {
        Agent::Codex => {
            let auth = read(home("CODEX_HOME", ".codex")?.join("auth.json"))?;
            let token = text(&auth["tokens"]["access_token"])?;
            let header = format!("Bearer {token}");
            let mut headers = vec![("Authorization", header.as_str())];
            if let Some(id) = auth["tokens"]["account_id"]
                .as_str()
                .filter(|s| !s.is_empty())
            {
                headers.push(("ChatGPT-Account-Id", id));
            }
            let data = http::request(
                "https://chatgpt.com/backend-api/wham/usage",
                "TrafficBar",
                &headers,
                None,
            )?;
            serde_json::from_str(&data).ok()
        }
        Agent::Claude => {
            let token =
                var("CLAUDE_CODE_OAUTH_TOKEN")
                    .or_else(|| {
                        text(
                            &read(home("CLAUDE_CONFIG_DIR", ".claude")?.join(".credentials.json"))?
                                ["claudeAiOauth"]["accessToken"],
                        )
                    })
                    .or_else(|| opencode("anthropic", "access"))?;
            let data = http::request(
                "https://api.anthropic.com/api/oauth/usage",
                "claude-code/2.1.0",
                &[
                    ("Authorization", &format!("Bearer {token}")),
                    ("anthropic-beta", "oauth-2025-04-20"),
                ],
                None,
            )?;
            serde_json::from_str(&data).ok()
        }
        Agent::Gemini => {
            let token = read(dir("USERPROFILE")?.join(".gemini/oauth_creds.json"))
                .and_then(|v| text(&v["access_token"]))
                .or_else(|| opencode("google", "access"))?;
            let project = if let Some(id) = var("GOOGLE_CLOUD_PROJECT") {
                id
            } else {
                let data = bearer(
                    "https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist",
                    &token,
                    Some(r#"{"metadata":{"ideType":"GEMINI_CLI","pluginType":"GEMINI"}}"#),
                )?;
                text(&data["cloudaicompanionProject"])?
            };
            bearer(
                "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota",
                &token,
                Some(&json!({"project":project}).to_string()),
            )
        }
        Agent::OpenCodeGo => {
            let token = opencode("opencode-go", "key").or_else(|| var("OPENCODE_API_KEY"))?;
            bearer("https://opencode.ai/zen/go/v1/usage", &token, None)
        }
        Agent::MiniMax => {
            let (host, key) = if let Some(k) =
                var("MINIMAX_CN_API_KEY").or_else(|| opencode("minimax-cn", "key"))
            {
                ("www.minimaxi.com", k)
            } else {
                (
                    "platform.minimax.io",
                    var("MINIMAX_API_KEY").or_else(|| opencode("minimax", "key"))?,
                )
            };
            bearer(
                &format!("https://{host}/v1/api/openplatform/coding_plan/remains"),
                &key,
                None,
            )
        }
        Agent::Grok => usage_cli("grok"),
        Agent::Muse => usage_cli("muse"),
        Agent::Antigravity => {
            // Older agy versions can treat /usage as a billable prompt. Only use the subcommand.
            let help = cli("agy", &["--help"])?;
            if !has_usage(&help) {
                return None;
            }
            let output = cli("agy", &["usage", "--output-format", "json"])?;
            serde_json::from_str(&output).ok().or_else(|| {
                output
                    .lines()
                    .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                    .find(|v| v["command"]["name"] == "usage")
            })
        }
        Agent::Cursor => cursor(),
        Agent::Copilot => copilot(),
        Agent::Kimi => {
            let auth = read(home("KIMI_SHARE_DIR", ".kimi")?.join("credentials/kimi-code.json"))?;
            bearer(
                "https://api.kimi.com/coding/v1/usages",
                &text(&auth["access_token"])?,
                None,
            )
        }
        Agent::ZCode => {
            let (host, key) = zcode()?;
            let data = http::request(
                &format!("https://{host}/api/monitor/usage/quota/limit"),
                "TrafficBar",
                &[("Authorization", &key), ("Accept-Language", "en-US,en")],
                None,
            )?;
            serde_json::from_str(&data).ok()
        }
        Agent::DeepSeek => {
            let key = var("DEEPSEEK_API_KEY").or_else(|| opencode("deepseek", "key"))?;
            bearer("https://api.deepseek.com/user/balance", &key, None)
        }
    }
}

fn zcode() -> Option<(&'static str, String)> {
    if let Some(key) = var("ZAI_API_KEY").or_else(|| opencode("zai-coding-plan", "key")) {
        return Some(("api.z.ai", key));
    }
    if let Some(key) = var("ZHIPUAI_API_KEY").or_else(|| var("ZHIPU_API_KEY")) {
        return Some(("open.bigmodel.cn", key));
    }
    let cfg = read(dir("USERPROFILE")?.join(".zcode/cli/config.json"))?;
    let model = cfg["model"]
        .as_str()
        .or_else(|| cfg["model"]["main"].as_str())?;
    let provider = model.split_once('/')?.0;
    let opts = &cfg["provider"][provider]["options"];
    let url = url::Url::parse(opts["baseURL"].as_str()?).ok()?;
    if url.scheme() != "https" || url.port().is_some() {
        return None;
    }
    let host = ["api.z.ai", "open.bigmodel.cn", "dev.bigmodel.cn"]
        .into_iter()
        .find(|h| Some(*h) == url.host_str())?;
    Some((host, text(&opts["apiKey"])?))
}

fn copilot() -> Option<Value> {
    let home = home("COPILOT_HOME", ".copilot")?;
    let cfg = read(home.join("config.json")).unwrap_or_default();
    let user = cfg
        .get("lastLoggedInUser")
        .or_else(|| cfg["loggedInUsers"].get(0))
        .or_else(|| cfg["logged_in_users"].get(0));
    let login = user.and_then(|u| u["login"].as_str());
    let host = user
        .and_then(|u| u["host"].as_str())
        .unwrap_or("github.com")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
    {
        return None;
    }
    if let Some(v) = cli("gh", &["api", "/copilot_internal/user", "--hostname", host])
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(|v| {
            v["quota_snapshots"].is_object()
                && login.is_none_or(|l| {
                    v["login"]
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case(l))
                })
        })
    {
        return Some(v);
    }
    let cache = read(home.join("copilot-user-cache.json"))
        .or_else(|| read(dir("LOCALAPPDATA")?.join("copilot/copilot-user-cache.json")))?;
    let now = chrono::Utc::now().timestamp();
    let mut latest = None;
    let mut account = login;
    for entry in cache["copilotUserCache"].as_object()?.values() {
        let Some(at) = providers::time(&entry["retrievedAt"]) else {
            continue;
        };
        if !(now - 604800..=now + 60).contains(&at) {
            continue;
        }
        let v = &entry["response"];
        let Some(id) = v["login"].as_str() else {
            continue;
        };
        if account.is_some_and(|a| !id.eq_ignore_ascii_case(a)) {
            if login.is_none() {
                return None;
            }
            continue;
        }
        account = Some(id);
        if latest.is_none_or(|(t, _)| at > t) {
            latest = Some((at, v));
        }
    }
    latest.map(|(_, v)| v.clone())
}

fn has_usage(help: &str) -> bool {
    help.lines()
        .any(|line| line.split_whitespace().next() == Some("usage"))
}

fn usage_cli(name: &str) -> Option<Value> {
    if !has_usage(&cli(name, &["--help"])?) {
        return None;
    }
    let output = cli(name, &["usage", "--json"])?;
    serde_json::from_str(output.get(output.find('{')?..=output.rfind('}')?)?).ok()
}

// Resolve only installed CLIs, never a program from the current working directory.
// Bound both wall time and output, and keep the taskbar free of console flashes.
fn cli(name: &str, args: &[&str]) -> Option<String> {
    let path = env::var_os("PATH")?;
    let exe = env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .chain([dir("USERPROFILE")?.join(".local/bin")])
        .flat_map(|p| ["exe", "cmd"].map(|ext| p.join(format!("{name}.{ext}"))))
        .find(|p| p.is_file())?;
    let mut child = Command::new(exe)
        .args(args)
        .current_dir(env::temp_dir())
        .creation_flags(0x08000000)
        .env("GH_PROMPT_DISABLED", "1")
        .env("MUSE_LOGIN", "0")
        .env("MUSE_NO_AUTO_UPDATE", "1")
        .env("MUSE_LAUNCHER_INSTALL", "0")
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut output = String::new();
        if stdout.take(524289).read_to_string(&mut output).is_ok() && output.len() <= 524288 {
            let _ = tx.send(output);
        }
    });
    match child.wait_timeout(Duration::from_secs(15)) {
        Ok(Some(status)) if status.success() => rx.recv_timeout(Duration::from_secs(1)).ok(),
        Ok(Some(_)) => None,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
    }
}

fn cursor_cli(root: &Path) -> Option<String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    let auth = read(root.join("auth.json"))?;
    if auth["storedIn"] != "os-secret-store" {
        return text(&auth["accessToken"]);
    }
    // Cursor CLI uses the signed-in Windows user's DPAPI store.
    let blob = read(root.join("auth.dpapi"))?;
    if blob["version"] != 1 {
        return None;
    }
    let mut bytes = base64::engine::general_purpose::STANDARD
        .decode(blob["dpapi"].as_str()?)
        .ok()?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let data = unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .ok()?;
        if output.pbData.is_null() {
            return None;
        }
        let buf = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let data = serde_json::from_slice::<Value>(buf).ok();
        buf.fill(0);
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        data?
    };
    text(&data["accessToken"])
}

fn cursor() -> Option<Value> {
    let root = dir("CURSOR_CONFIG_DIR").or_else(|| Some(dir("APPDATA")?.join("Cursor")))?;
    let desktop = dir("APPDATA")?.join("Cursor/User/globalStorage/state.vscdb");
    let sql = c"SELECT value FROM ItemTable WHERE key = 'cursorAuth/accessToken' LIMIT 1";
    for token in cursor_cli(&root)
        .into_iter()
        .chain(std::iter::once_with(|| sqlite_value(&desktop, sql)).flatten())
    {
        let Some(cookie) = cursor_cookie(&token) else {
            continue;
        };
        let headers = [
            ("Cookie", cookie.as_str()),
            ("Origin", "https://cursor.com"),
            ("Referer", "https://cursor.com/dashboard"),
            ("Accept", "application/json"),
        ];
        for (url, body) in [
            ("https://cursor.com/api/usage-summary", None),
            (
                "https://cursor.com/api/dashboard/get-current-period-usage",
                Some("{}"),
            ),
        ] {
            if let Some(v) = http::request(url, "TrafficBar", &headers, body)
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                && providers::parse(Agent::Cursor, &v)
                    .percent("", false)
                    .is_some()
            {
                return Some(v);
            }
        }
    }
    None
}

fn cursor_cookie(token: &str) -> Option<String> {
    if !token
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
    {
        return None;
    }
    let payload = URL_SAFE_NO_PAD.decode(token.split('.').nth(1)?).ok()?;
    let claims: Value = serde_json::from_slice(&payload).ok()?;
    if claims["exp"]
        .as_i64()
        .is_some_and(|exp| exp <= chrono::Utc::now().timestamp())
    {
        return None;
    }
    let sub = text(&claims["sub"])?;
    let subject: String = url::form_urlencoded::byte_serialize(sub.as_bytes()).collect();
    Some(format!("WorkosCursorSessionToken={subject}%3A%3A{token}"))
}

// Windows ships SQLite. Open the database read-only, copy one column, then
// release both handles before contacting the service.
fn sqlite_value(path: &Path, sql: &'static std::ffi::CStr) -> Option<String> {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::ptr::{null, null_mut};
    #[link(name = "winsqlite3")]
    unsafe extern "C" {
        fn sqlite3_open_v2(
            path: *const c_char,
            db: *mut *mut c_void,
            flags: i32,
            vfs: *const c_char,
        ) -> i32;
        fn sqlite3_prepare_v2(
            db: *mut c_void,
            sql: *const c_char,
            len: i32,
            stmt: *mut *mut c_void,
            tail: *mut *const c_char,
        ) -> i32;
        fn sqlite3_step(stmt: *mut c_void) -> i32;
        fn sqlite3_column_text(stmt: *mut c_void, col: i32) -> *const c_char;
        fn sqlite3_finalize(stmt: *mut c_void) -> i32;
        fn sqlite3_close(db: *mut c_void) -> i32;
    }
    let path = CString::new(path.to_str()?).ok()?;
    let mut db = null_mut();
    let mut stmt = null_mut();
    let mut result = None;
    unsafe {
        if sqlite3_open_v2(path.as_ptr(), &mut db, 1, null()) == 0
            && sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, null_mut()) == 0
            && sqlite3_step(stmt) == 100
        {
            let p = sqlite3_column_text(stmt, 0);
            if !p.is_null() {
                result = CStr::from_ptr(p).to_str().ok().map(str::to_owned);
            }
        }
        sqlite3_finalize(stmt);
        sqlite3_close(db);
    }
    result
}
