// Tests one exit: where it leaves from (IP, country) and whether each AI
// service lets that address in.
use crate::httpc::{self, HttpResponse};
use crate::stream::{self, Dialer};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const OK: &str = "ok";
pub const GEO: &str = "geo";
pub const CHALLENGE: &str = "challenge";
pub const ERROR: &str = "error";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Probe {
    pub expected: Vec<u16>,
    pub url: String,
    pub follow: bool,
    pub geo: Vec<Rule>,
    pub challenge: Vec<Rule>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    #[serde(skip_serializing_if = "is_zero")]
    pub status: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub body: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub location: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub header: String,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

fn rule(status: i64, body: &str, location: &str, header: &str) -> Rule {
    Rule {
        status,
        body: body.into(),
        location: location.into(),
        header: header.into(),
    }
}

fn cf_challenge() -> Vec<Rule> {
    vec![
        rule(0, "you have been blocked", "", ""),
        rule(0, "error code: 1020", "", ""),
        rule(0, "access denied | ", "", ""),
    ]
}

fn builtin() -> HashMap<String, Vec<Probe>> {
    let mut m = HashMap::new();
    m.insert(
        "chatgpt".to_string(),
        vec![
            Probe {
                expected:vec![],
                url: "https://api.openai.com/v1/models".into(),
                follow: false,
                geo: vec![rule(0, "unsupported_country", "", "")],
                challenge: cf_challenge(),
            },
            Probe {
                expected:vec![],
                url: "https://chatgpt.com/cdn-cgi/trace".into(),
                follow: false,
                geo: vec![],
                challenge: cf_challenge(),
            },
        ],
    );
    m.insert(
        "claude".to_string(),
        vec![
            Probe {
                expected:vec![],
                url: "https://claude.ai/login".into(),
                follow: false,
                geo: vec![rule(0, "", "app-unavailable-in-region", "")],
                challenge: cf_challenge(),
            },
            Probe {
                expected:vec![],
                url: "https://api.anthropic.com/v1/models".into(),
                follow: false,
                geo: vec![
                    rule(403, "request not allowed", "", ""),
                    rule(403, "unsupported_country", "", ""),
                ],
                challenge: vec![],
            },
        ],
    );
    m.insert(
        "gemini".to_string(),
        vec![
            Probe {
                expected:vec![],
                url: "https://aistudio.google.com/".into(),
                follow: true,
                geo: vec![
                    rule(0, "", "available-regions", ""),
                    rule(0, "is not available in your country", "", ""),
                    rule(0, "not supported in your country", "", ""),
                ],
                challenge: vec![rule(0, "", "google.com/sorry", ""), rule(429, "", "", "")],
            },
            Probe {
                expected:vec![],
                url: "https://gemini.google.com/app".into(),
                follow: true,
                geo: vec![
                    rule(0, "not supported in your country", "", ""),
                    rule(0, "isn't supported in your country", "", ""),
                    rule(0, "", "available-regions", ""),
                ],
                challenge: vec![rule(0, "", "google.com/sorry", ""), rule(429, "", "", "")],
            },
        ],
    );
    m.insert(
        "copilot".to_string(),
        vec![Probe {
            expected:vec![],
            url: "https://copilot.microsoft.com/".into(),
            follow: true,
            geo: vec![
                rule(0, "not available in your region", "", ""),
                rule(0, "isn't available in your region", "", ""),
            ],
            challenge: cf_challenge(),
        }],
    );
    m.insert(
        "perplexity".to_string(),
        vec![Probe {
            expected:vec![],
            url: "https://www.perplexity.ai/".into(),
            follow: true,
            geo: vec![rule(0, "not available in your region", "", "")],
            challenge: cf_challenge(),
        }],
    );
    m.insert(
        "grok".to_string(),
        vec![Probe {
            expected:vec![],
            url: "https://grok.com/".into(),
            follow: true,
            geo: vec![
                rule(0, "not available in your region", "", ""),
                rule(0, "not available in your country", "", ""),
            ],
            challenge: cf_challenge(),
        }],
    );
    m.insert(
        "youtube".to_string(),
        vec![Probe {
            expected:vec![],
            url: "https://www.youtube.com/premium".into(),
            follow: true,
            geo: vec![
                rule(0, "premium is not available in your country", "", ""),
                rule(0, "not available in your country", "", ""),
                rule(0, "", "google.cn", ""),
            ],
            challenge: vec![rule(0, "", "google.com/sorry", ""), rule(429, "", "", "")],
        }],
    );
    m.insert(
        "instagram".to_string(),
        vec![Probe {
            expected:vec![],
            url: "https://www.instagram.com/".into(),
            follow: true,
            geo: vec![rule(0, "not available in your country", "", "")],
            challenge: vec![rule(429, "", "", ""), rule(0, "", "/challenge/", "")],
        }],
    );
    m
}

/// The test for a service added in the panel: its first domain must open,
/// and must not say it's unavailable in this country.
pub fn generic(domains: &[String]) -> Vec<Probe> {
    let Some(first) = domains.first() else {
        return Vec::new();
    };
    let mut challenge = vec![rule(0, "", "google.com/sorry", ""), rule(429, "", "", "")];
    challenge.extend(cf_challenge());
    vec![Probe {
        expected:vec![],
        url: format!("https://{}/", first),
        follow: true,
        geo: vec![
            rule(0, "not available in your country", "", ""),
            rule(0, "not available in your region", "", ""),
            rule(0, "isn't available in your country", "", ""),
            rule(0, "isn't available in your region", "", ""),
            rule(451, "", "", ""),
        ],
        challenge,
    }]
}

/// Built-in probes, replaced per service by any in the given file.
pub fn load_probes(path: &std::path::Path) -> HashMap<String, Vec<Probe>> {
    let mut out = builtin();
    if let Ok(b) = std::fs::read(path) {
        if let Ok(over) = serde_json::from_slice::<HashMap<String, Vec<Probe>>>(&b) {
            for (k, v) in over {
                out.insert(k, v);
            }
        }
    }
    out
}

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";

fn tls() -> Arc<rustls::ClientConfig> {
    static TLS: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    TLS.get_or_init(|| Arc::new(stream::tls_config())).clone()
}

async fn get(
    dial: &dyn Dialer,
    url: &str,
    follow: bool,
    timeout: Duration,
    max_body:usize,
) -> std::io::Result<HttpResponse> {
    let headers = vec![
        ("User-Agent".to_string(), BROWSER_UA.to_string()),
        ("Accept-Language".to_string(), "en-US,en;q=0.9".to_string()),
        (
            "Accept".to_string(),
            "text/html,application/json;q=0.9,*/*;q=0.8".to_string(),
        ),
    ];
    httpc::request(
        dial,
        "GET",
        url,
        &headers,
        None,
        follow,
        timeout,
        max_body,
        tls(),
    )
    .await
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Trace {
    pub ip: String,
    pub country: String,
    pub colo: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub warp: String,
    pub ms: i64,
}

pub async fn trace_exit(dial: &dyn Dialer, timeout: Duration) -> Result<Trace, String> {
    let start = Instant::now();
    let resp = match get(
        dial,
        "https://www.cloudflare.com/cdn-cgi/trace",
        false,
        timeout,
        4 << 20,
    )
    .await
    {
        Ok(r) => r,
        Err(e) => return Err(httpc::short_err(&e)),
    };
    if resp.status != 200 {
        return Err(format!("trace: {}", resp.status()));
    }
    let mut t = Trace {
        ms: start.elapsed().as_millis() as i64,
        ..Default::default()
    };
    let body = String::from_utf8_lossy(&resp.body);
    for line in body.split('\n') {
        let (k, v) = match line.trim().split_once('=') {
            Some(x) => x,
            None => continue,
        };
        match k {
            "ip" => t.ip = v.to_string(),
            "loc" => t.country = v.to_string(),
            "colo" => t.colo = v.to_string(),
            "warp" => t.warp = v.to_string(),
            _ => {}
        }
    }
    Ok(t)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Result_ {
    #[serde(skip)]
    pub ip_blocked: bool,
    pub state: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    pub ms: i64,
    pub at: DateTime<Utc>,
}

pub type CheckResult = Result_;

/// Runs a service's probes through dial. The worst answer wins: a geo
/// block on any probe means the service won't work from here.
pub async fn service(dial: &dyn Dialer, probes: &[Probe]) -> CheckResult {
    service_with_limit(dial,probes,4<<20).await
}

pub async fn service_with_limit(dial:&dyn Dialer,probes:&[Probe],max_body:usize)->CheckResult {
    let start = Instant::now();
    let mut r = CheckResult {
        ip_blocked: false,
        state: OK.into(),
        detail: String::new(),
        ms: 0,
        at: Utc::now(),
    };
    if probes.is_empty() {
        r.state = ERROR.into();
        r.detail = "no test for this service".into();
        return r;
    }
    for p in probes {
        let a = inspect_with_limit(dial, p,max_body).await;
        match a.state.as_str() {
            GEO => {
                r.state = GEO.into();
                r.detail = a.detail;
            }
            CHALLENGE => {
                r.ip_blocked |= explicit_ip_block(a.code, &a.text);
                if r.state != GEO {
                    r.state = CHALLENGE.into();
                    r.detail = a.detail;
                }
            }
            ERROR if r.state == OK => {
                r.state = ERROR.into();
                r.detail = a.detail;
            }
            _ => {}
        }
    }
    r.ms = start.elapsed().as_millis() as i64;
    r
}

fn explicit_ip_block(code: i64, text: &str) -> bool {
    if code != 403 { return false; }
    static BLOCK: OnceLock<regex::Regex> = OnceLock::new();
    BLOCK.get_or_init(|| regex::Regex::new(
        r#"(?i)\b(?:your|this|the client) ip(?: address)? (?:is|has been) (?:temporarily )?(?:blocked|banned|blacklisted)\b|(?:^\s*|"(?:code|type|error)"\s*:\s*")ip_(?:address_)?(?:blocked|banned|blacklisted)(?:"|\s*$)"#
    ).unwrap()).is_match(text)
}


fn region_warning() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(r"(?i)(not|n['’]t)\s+(currently\s+)?(available|supported)\s+in\s+(your|this)\s+(country|region)|در کشور شما در دسترس نیست|no está disponible en tu país|nicht in deinem land verfügbar|недоступен в вашей стране|غير متاح في بلدك").unwrap()
    })
}

fn classify(resp: &HttpResponse, body: &str, p: &Probe) -> (String, String) {
    let loc = resp.location();
    let low = body.to_lowercase();
    if resp.status == 451
        || loc.split_whitespace().any(|url| {
            url.split(['?', '#']).next().unwrap_or("").split('/')
                .any(|part| part.eq_ignore_ascii_case("unavailable"))
        })
        || region_warning().is_match(&low)
    {
        return (
            GEO.into(),
            format!("محدودیت منطقه‌ای: {}", describe(&p.url, resp)),
        );
    }
    if low.contains("just a moment...")
        || low.contains("checking your browser")
        || resp.header("cf-mitigated") == "challenge"
    {
        return (
            CHALLENGE.into(),
            "بررسی مرورگر؛ محتوای سرویس دیده نشد".into(),
        );
    }
    for r in &p.geo {
        if r.matches(resp, &low, &loc) {
            return (GEO.into(), describe(&p.url, resp));
        }
    }
    for r in &p.challenge {
        if r.matches(resp, &low, &loc) {
            return (CHALLENGE.into(), describe(&p.url, resp));
        }
    }
    if matches!(resp.status, 403 | 429) {
        return (CHALLENGE.into(), describe(&p.url, resp));
    }
    if !p.expected.is_empty(){
        let verdict=if p.expected.contains(&(resp.status as u16)){OK}else{ERROR};
        return (verdict.into(),describe(&p.url,resp));
    }
    // Unauthenticated model-list requests normally require an API key.
    let expected_auth = resp.status == 401 && matches!(p.url.as_str(),
        "https://api.openai.com/v1/models" | "https://api.anthropic.com/v1/models");
    if resp.status >= 400 && !expected_auth {
        return (ERROR.into(), describe(&p.url, resp));
    }
    let expected_page = match p.url.as_str() {
        "https://gemini.google.com/app" => resp.status == 200 && low.contains("gemini"),
        "https://aistudio.google.com/" => resp.status == 200 && low.contains("ai studio"),
        _ => true,
    };
    if !expected_page {
        return (ERROR.into(), "صفحهٔ برنامه شناسایی نشد".into());
    }
    (OK.into(), String::new())
}

impl Rule {
    pub fn matches(&self, resp: &HttpResponse, low_body: &str, loc: &str) -> bool {
        if self.status == 0
            && self.body.is_empty()
            && self.location.is_empty()
            && self.header.is_empty()
        {
            return false;
        }
        if self.status != 0 && resp.status as i64 != self.status {
            return false;
        }
        if !self.body.is_empty() && !low_body.contains(&self.body.to_lowercase()) {
            return false;
        }
        if !self.location.is_empty() && !loc.contains(&self.location) {
            return false;
        }
        if !self.header.is_empty() {
            let (name, val) = self
                .header
                .split_once(':')
                .unwrap_or((self.header.as_str(), ""));
            if !resp
                .header(name.trim())
                .to_lowercase()
                .contains(&val.trim().to_lowercase())
            {
                return false;
            }
        }
        true
    }
}

fn describe(url: &str, resp: &HttpResponse) -> String {
    let host = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = host.split('/').next().unwrap_or(host);
    format!("{} → {}", host, resp.status())
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Answer {
    #[serde(rename = "URL")]
    pub url: String,
    pub title: String,
    pub text: String,
    pub source: String,
    pub state: String,
    pub detail: String,
    pub code: i64,
}

impl Default for Result_ {
    fn default() -> Self {
        Result_ {
            ip_blocked: false,
            state: String::new(),
            detail: String::new(),
            ms: 0,
            at: Utc::now(),
        }
    }
}

pub async fn inspect(dial: &dyn Dialer, p: &Probe) -> Answer {
    inspect_with_limit(dial,p,4<<20).await
}
async fn inspect_with_limit(dial:&dyn Dialer,p:&Probe,max_body:usize)->Answer {
    let mut a = Answer {
        url: p.url.clone(),
        ..Default::default()
    };
    let resp = match get(dial, &p.url, p.follow, Duration::from_secs(25),max_body).await {
        Ok(r) => r,
        Err(e) => {
            a.state = ERROR.into();
            a.detail = httpc::short_err(&e);
            return a;
        }
    };
    a.source = shorten_bytes(&resp.body, 200 << 10);
    a.code = resp.status as i64;
    let (title, text) = visible(&String::from_utf8_lossy(&resp.body));
    a.title = title;
    a.text = text;
    let (state, detail) = classify(&resp, &a.text, p);
    a.state = state;
    a.detail = if detail.is_empty() {
        describe(&p.url, &resp)
    } else {
        detail
    };
    a.text = shorten(&a.text, 20 << 10);
    a
}

pub fn shorten_bytes(bytes: &[u8], limit: usize) -> String {
    if bytes.len() <= limit {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    format!("{}…", String::from_utf8_lossy(&bytes[..limit]))
}

pub fn shorten(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut cut = limit;
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}…", &text[..cut])
}

/// Extracts title and visible text from HTML: skips script/style/template/
/// noscript contents, collapses whitespace.
pub fn visible(body: &str) -> (String, String) {
    if !body.contains('<') {
        return (String::new(), body.to_string());
    }
    let b = body.as_bytes();
    let mut i = 0usize;
    let mut title = String::new();
    let mut text = String::new();
    let mut skip = String::new();
    let mut in_title = false;
    while i < b.len() {
        // Raw text can contain comparison operators, quotes and apparent HTML.
        if matches!(skip.as_str(), "script" | "style") {
            let end = format!("</{skip}");
            let Some(offset) = b[i..].windows(end.len()).position(|s| s.eq_ignore_ascii_case(end.as_bytes())) else {
                break;
            };
            i += offset;
            if !b.get(i + end.len()).is_some_and(|c| c.is_ascii_whitespace() || *c == b'>' || *c == b'/') {
                i += end.len();
                continue;
            }
        }
        if b[i] == b'<' {
            // Comment / declaration / processing instruction.
            if b[i..].starts_with(b"<!--") {
                match body[i + 4..].find("-->") {
                    Some(j) => {
                        i = i + 4 + j + 3;
                        continue;
                    }
                    None => break,
                }
            }
            if i + 1 < b.len() && (b[i + 1] == b'!' || b[i + 1] == b'?') {
                match body[i..].find('>') {
                    Some(j) => {
                        i += j + 1;
                        continue;
                    }
                    None => break,
                }
            }
            let closing = i + 1 < b.len() && b[i + 1] == b'/';
            let mut j = i + if closing { 2 } else { 1 };
            let name_start = j;
            while j < b.len() && !matches!(b[j], b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>') {
                j += 1;
            }
            let name = body[name_start..j].to_ascii_lowercase();
            // Find the tag's closing '>' respecting quoted attributes.
            let mut quote: Option<u8> = None;
            while j < b.len() {
                let c = b[j];
                if let Some(q) = quote {
                    if c == q {
                        quote = None;
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = Some(c);
                } else if c == b'>' {
                    break;
                }
                j += 1;
            }
            i = (j + 1).min(b.len());
            if name.is_empty() {
                continue;
            }
            if closing {
                if !skip.is_empty() && name == skip {
                    skip.clear();
                }
                if name == "title" {
                    in_title = false;
                }
            } else if skip.is_empty() {
                match name.as_str() {
                    "title" => in_title = true,
                    "script" | "style" | "template" | "noscript" => skip = name,
                    _ => {}
                }
            }
            continue;
        }
        let start = i;
        while i < b.len() && b[i] != b'<' {
            i += 1;
        }
        if !skip.is_empty() {
            continue;
        }
        let raw = &body[start..i];
        if in_title {
            title.push_str(raw);
        }
        text.push_str(raw);
        text.push(' ');
    }
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (title.trim().to_string(), collapsed)
}
