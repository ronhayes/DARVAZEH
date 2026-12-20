use crate::stream::{BoxStream, Dialer};
use async_trait::async_trait;
use base64::Engine as _;
use rand::RngCore;
use serde::Deserialize;
use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

pub const REGIONS: &[&str] = &["EU", "AS", "AM"];
const API_LOGIN: &str = "se0316";
const API_PASSWORD: &str = "SILrMEPBmJuhomxWkfm3JalqHX2Eheg1YhlEZiMh8II";
const REFRESH_EVERY: Duration = Duration::from_secs(3 * 3600);

#[derive(Clone)]
struct Endpoints {
    register_subscriber: String,
    subscriber_login: String,
    register_device: String,
    device_generate_password: String,
    discover: String,
}
impl Default for Endpoints {
    fn default() -> Self {
        Self {
            register_subscriber: "https://api2.sec-tunnel.com/v4/register_subscriber".into(),
            subscriber_login: "https://api2.sec-tunnel.com/v4/subscriber_login".into(),
            register_device: "https://api2.sec-tunnel.com/v4/register_device".into(),
            device_generate_password: "https://api2.sec-tunnel.com/v4/device_generate_password"
                .into(),
            discover: "https://api2.sec-tunnel.com/v4/discover".into(),
        }
    }
}

#[derive(Clone)]
struct Settings {
    client_version: String,
    client_type: String,
    device_name: String,
    operating_system: String,
    user_agent: String,
    endpoints: Endpoints,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            client_version: "Stable 114.0.5282.21".into(),
            client_type: "se0316".into(),
            device_name: "Opera-Browser-Client".into(),
            operating_system: "Windows".into(),
            user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36 OPR/114.0.0.0".into(),
            endpoints: Endpoints::default(),
        }
    }
}

#[derive(Default, Deserialize)]
struct StatusPair(#[serde(default)] HashMap<String, String>);
impl StatusPair {
    fn code_msg(&self) -> (i64, String) {
        for (k, v) in &self.0 {
            if let Ok(c) = k.parse::<i64>() {
                return (c, v.clone());
            }
        }
        (0, String::new())
    }
    fn ok(&self) -> Result<(), String> {
        let (code, msg) = self.code_msg();
        if code == 0 {
            Ok(())
        } else {
            Err(format!(
                "API responded with error message: code={}, msg=\"{}\"",
                code, msg
            ))
        }
    }
}

#[derive(Deserialize)]
struct RegisterDeviceResponse {
    #[serde(default)]
    data: RegisterDeviceData,
    #[serde(default)]
    return_code: StatusPair,
}
#[derive(Default, Deserialize)]
struct RegisterDeviceData {
    #[serde(default)]
    device_id: String,
    #[serde(default)]
    device_password: String,
}
#[derive(Deserialize)]
struct DeviceGeneratePasswordResponse {
    #[serde(default)]
    data: DeviceGeneratePasswordData,
    #[serde(default)]
    return_code: StatusPair,
}
#[derive(Default, Deserialize)]
struct DeviceGeneratePasswordData {
    #[serde(default)]
    device_password: String,
}
#[derive(Deserialize)]
struct DiscoverResponse {
    #[serde(default)]
    data: DiscoverData,
    #[serde(default)]
    return_code: StatusPair,
}
#[derive(Default, Deserialize)]
struct DiscoverData {
    #[serde(default)]
    ips: Vec<IpEntry>,
}
#[derive(Default, Deserialize, Clone)]
struct GeoEntry {
    #[serde(default)]
    country_code: String,
}
#[derive(Default, Deserialize, Clone)]
struct IpEntry {
    #[serde(default)]
    ip: String,
    #[serde(default)]
    ports: Vec<u16>,
    #[serde(default)]
    geo: GeoEntry,
}
impl IpEntry {
    fn net_addr(&self) -> String {
        let port = self.ports.first().copied().unwrap_or(443);
        crate::config::join_host_port(&self.ip, &port.to_string())
    }
}
#[derive(Deserialize)]
struct SimpleResponse {
    #[serde(default)]
    return_code: StatusPair,
}

fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    rand::rngs::OsRng.fill_bytes(&mut b);
    hex::encode_upper(b)
}
fn sha1_hex_upper(s: &str) -> String {
    use sha1::Digest;
    let mut h = sha1::Sha1::new();
    h.update(s.as_bytes());
    hex::encode_upper(h.finalize())
}
fn random_email_local_part() -> String {
    let mut b = vec![0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    base64::engine::general_purpose::STANDARD.encode(b)
}

struct SeState {
    subscriber_email: String,
    subscriber_password: String,
    device_id: String,
    assigned_device_id: String,
    assigned_device_id_hash: String,
    device_password: String,
}

struct SeClient {
    http: reqwest::Client,
    settings: Settings,
    cookies: Mutex<HashMap<String, String>>,
    state: Mutex<SeState>,
}

impl SeClient {
    fn new() -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?;
        let mut b = [0u8; 20];
        rand::rngs::OsRng.fill_bytes(&mut b);
        Ok(Self {
            http,
            settings: Settings::default(),
            cookies: Mutex::new(HashMap::new()),
            state: Mutex::new(SeState {
                subscriber_email: String::new(),
                subscriber_password: String::new(),
                device_id: hex::encode_upper(b),
                assigned_device_id: String::new(),
                assigned_device_id_hash: String::new(),
                device_password: String::new(),
            }),
        })
    }

    fn reset_cookies(&self) {
        self.cookies.lock().unwrap().clear();
    }

    fn cookie_header(&self, url: &str) -> Option<String> {
        let jar = self.cookies.lock().unwrap();
        let mut v = Vec::new();
        for (k, val) in jar.iter() {
            let _ = url;
            v.push(format!("{}={}", k, val));
        }
        if v.is_empty() {
            None
        } else {
            Some(v.join("; "))
        }
    }

    fn store_cookies(&self, resp: &reqwest::Response) {
        let mut jar = self.cookies.lock().unwrap();
        for val in resp.headers().get_all(reqwest::header::SET_COOKIE).iter() {
            if let Ok(s) = val.to_str() {
                let first = s.split(';').next().unwrap_or("");
                if let Some((k, v)) = first.split_once('=') {
                    let k = k.trim().to_string();
                    let v = v.trim().to_string();
                    if v.is_empty() {
                        jar.remove(&k);
                    } else {
                        jar.insert(k, v);
                    }
                }
            }
        }
    }

    async fn rpc_call<T: for<'de> Deserialize<'de>>(
        &self,
        endpoint: &str,
        params: &[(&str, String)],
    ) -> Result<T, String> {
        let body = form_encode(params);
        let resp1 = self.send_rpc(endpoint, &body, None).await?;
        if resp1.status() == reqwest::StatusCode::UNAUTHORIZED {
            let www = resp1
                .headers()
                .get("www-authenticate")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            self.store_cookies(&resp1);
            let _ = resp1.bytes().await;
            if let Some(auth) = digest_auth("POST", endpoint, &www, API_LOGIN, API_PASSWORD) {
                let resp2 = self.send_rpc(endpoint, &body, Some(auth)).await?;
                let status = resp2.status();
                self.store_cookies(&resp2);
                let bytes = resp2.bytes().await.map_err(|e| e.to_string())?;
                if status != reqwest::StatusCode::OK {
                    return Err(format!("bad http status: {}, headers: {{}}", status));
                }
                return serde_json::from_slice(&bytes).map_err(|e| e.to_string());
            }
            return Err("bad http status: 401 Unauthorized, headers: {}".to_string());
        }
        let status = resp1.status();
        self.store_cookies(&resp1);
        let bytes = resp1.bytes().await.map_err(|e| e.to_string())?;
        if status != reqwest::StatusCode::OK {
            return Err(format!("bad http status: {}, headers: {{}}", status));
        }
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }

    async fn send_rpc(
        &self,
        endpoint: &str,
        body: &str,
        auth: Option<String>,
    ) -> Result<reqwest::Response, String> {
        let mut req = self
            .http
            .post(endpoint)
            .header("SE-Client-Version", &self.settings.client_version)
            .header("SE-Operating-System", &self.settings.operating_system)
            .header("User-Agent", &self.settings.user_agent)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Accept", "application/json")
            .body(body.to_string());
        if let Some(c) = self.cookie_header(endpoint) {
            req = req.header("Cookie", c);
        }
        if let Some(a) = auth {
            req = req.header("Authorization", a);
        }
        req.send().await.map_err(|e| e.to_string())
    }

    async fn anon_register(&self) -> Result<(), String> {
        self.reset_cookies();
        let (email, pass) = {
            let local = random_email_local_part();
            let email = format!("{}@{}.best.vpn", local, self.settings.client_type);
            let pass = sha1_hex_upper(&email);
            let mut st = self.state.lock().unwrap();
            st.subscriber_email = email.clone();
            st.subscriber_password = pass.clone();
            (email, pass)
        };
        let r: SimpleResponse = self
            .rpc_call(
                &self.settings.endpoints.register_subscriber,
                &[("email", email), ("password", pass)],
            )
            .await?;
        r.return_code.ok()
    }

    async fn register_device(&self) -> Result<(), String> {
        let (device_hash, device_name, client_type) = {
            let st = self.state.lock().unwrap();
            (
                st.device_id.clone(),
                self.settings.device_name.clone(),
                self.settings.client_type.clone(),
            )
        };
        let r: RegisterDeviceResponse = self
            .rpc_call(
                &self.settings.endpoints.register_device,
                &[
                    ("client_type", client_type),
                    ("device_hash", device_hash),
                    ("device_name", device_name),
                ],
            )
            .await?;
        r.return_code.ok()?;
        let mut st = self.state.lock().unwrap();
        st.assigned_device_id = r.data.device_id.clone();
        st.device_password = r.data.device_password;
        st.assigned_device_id_hash = sha1_hex_upper(&r.data.device_id);
        Ok(())
    }

    async fn login(&self) -> Result<(), String> {
        self.reset_cookies();
        let (login, password, client_type) = {
            let st = self.state.lock().unwrap();
            (
                st.subscriber_email.clone(),
                st.subscriber_password.clone(),
                self.settings.client_type.clone(),
            )
        };
        let r: SimpleResponse = self
            .rpc_call(
                &self.settings.endpoints.subscriber_login,
                &[
                    ("login", login),
                    ("password", password),
                    ("client_type", client_type),
                ],
            )
            .await?;
        r.return_code.ok()
    }

    async fn device_generate_password(&self) -> Result<(), String> {
        let device_id = self.state.lock().unwrap().assigned_device_id.clone();
        let r: DeviceGeneratePasswordResponse = self
            .rpc_call(
                &self.settings.endpoints.device_generate_password,
                &[("device_id", device_id)],
            )
            .await?;
        r.return_code.ok()?;
        self.state.lock().unwrap().device_password = r.data.device_password;
        Ok(())
    }

    async fn discover(&self, requested_geo: &str) -> Result<Vec<IpEntry>, String> {
        let serial = self.state.lock().unwrap().assigned_device_id_hash.clone();
        let r: DiscoverResponse = self
            .rpc_call(
                &self.settings.endpoints.discover,
                &[
                    ("serial_no", serial),
                    ("requested_geo", requested_geo.to_string()),
                ],
            )
            .await?;
        r.return_code.ok()?;
        Ok(r.data.ips)
    }

    fn proxy_credentials(&self) -> (String, String) {
        let st = self.state.lock().unwrap();
        (
            st.assigned_device_id_hash.clone(),
            st.device_password.clone(),
        )
    }
}

fn form_encode(params: &[(&str, String)]) -> String {
    let mut out = String::new();
    for (i, (k, v)) in params.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        out.push_str(&urlencode(k));
        out.push('=');
        out.push_str(&urlencode(v));
    }
    out
}
fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn digest_auth(method: &str, url: &str, www: &str, user: &str, pass: &str) -> Option<String> {
    let lower = www.to_lowercase();
    if !lower.starts_with("digest ") {
        return None;
    }
    let params = parse_digest_params(www);
    let realm = params.get("realm")?.clone();
    let nonce = params.get("nonce")?.clone();
    let qop = params.get("qop").cloned().unwrap_or_default();
    let opaque = params.get("opaque").cloned();
    let algorithm = params
        .get("algorithm")
        .cloned()
        .unwrap_or_else(|| "MD5".into());
    let uri = url::Url::parse(url).ok()?;
    let uri_path = {
        let mut p = uri.path().to_string();
        if let Some(q) = uri.query() {
            p.push('?');
            p.push_str(q);
        }
        p
    };
    let cnonce = random_hex(8);
    let nc = "00000001";
    let qop_token = if qop
        .split(',')
        .any(|x| x.trim().eq_ignore_ascii_case("auth"))
    {
        Some("auth")
    } else {
        None
    };
    let ha1 = hash_alg(
        &algorithm,
        &format!("{}:{}:{}", user, realm, pass),
        &nonce,
        &cnonce,
    )?;
    let ha2 = hash_alg_simple(
        &algorithm,
        &format!("{}:{}", method.to_uppercase(), uri_path),
    );
    let response = match qop_token {
        Some(q) => hash_alg_simple(
            &algorithm,
            &format!("{}:{}:{}:{}:{}:{}", ha1, nonce, nc, cnonce, q, ha2),
        ),
        None => hash_alg_simple(&algorithm, &format!("{}:{}:{}", ha1, nonce, ha2)),
    };
    let mut out = format!("Digest username=\"{}\", realm=\"{}\", nonce=\"{}\", uri=\"{}\", response=\"{}\", algorithm={}", user, realm, nonce, uri_path, response, algorithm);
    if let Some(q) = qop_token {
        out.push_str(&format!(", qop={}, nc={}, cnonce=\"{}\"", q, nc, cnonce));
    }
    if let Some(op) = opaque {
        out.push_str(&format!(", opaque=\"{}\"", op));
    }
    Some(out)
}

fn hash_alg(algorithm: &str, a1: &str, nonce: &str, cnonce: &str) -> Option<String> {
    let base = hash_alg_simple(algorithm, a1);
    if algorithm.to_uppercase().ends_with("-SESS") {
        Some(hash_alg_simple(
            algorithm,
            &format!("{}:{}:{}", base, nonce, cnonce),
        ))
    } else {
        Some(base)
    }
}
fn hash_alg_simple(algorithm: &str, s: &str) -> String {
    let alg = algorithm.to_uppercase();
    if alg.starts_with("SHA-256") {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(s.as_bytes());
        hex::encode(h.finalize())
    } else {
        let d = md5::compute(s.as_bytes());
        format!("{:x}", d)
    }
}

fn parse_digest_params(www: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let s = www.trim();
    let s = s
        .strip_prefix("Digest ")
        .or_else(|| s.strip_prefix("digest "))
        .unwrap_or(s);
    // simple parse key="value" or key=value
    let mut i = 0usize;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b',' || bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key = s[start..i].trim().to_lowercase();
        i += 1;
        let val = if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let start = i;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            let v = s[start..i].to_string();
            if i < bytes.len() {
                i += 1;
            }
            v
        } else {
            let start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            s[start..i].trim().to_string()
        };
        if !key.is_empty() {
            out.insert(key, val);
        }
    }
    out
}

struct Inner {
    endpoints: Vec<String>,
    user: String,
    pass: String,
}

pub struct OperaDialer {
    region: String,
    inner: Arc<Mutex<Inner>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

pub async fn start(region: &str) -> Result<Arc<dyn Dialer>, String> {
    let region = if region.is_empty() { "EU" } else { region };
    if !REGIONS.iter().any(|r| r.eq_ignore_ascii_case(region)) {
        return Err(format!("unknown region {}", region));
    }
    let region = region.to_uppercase();
    let client = Arc::new(SeClient::new()?);
    client
        .anon_register()
        .await
        .map_err(|e| format!("Opera: register: {}", e))?;
    client
        .register_device()
        .await
        .map_err(|e| format!("Opera: device: {}", e))?;
    let ips = client
        .discover(&format!("\"{}\",,", region))
        .await
        .map_err(|e| format!("Opera: discover: {}", e))?;
    if ips.is_empty() {
        return Err(format!("Opera has no proxies in {} right now", region));
    }
    let endpoints = ips.iter().map(|ip| ip.net_addr()).collect::<Vec<_>>();
    let (user, pass) = client.proxy_credentials();
    let inner = Arc::new(Mutex::new(Inner {
        endpoints,
        user,
        pass,
    }));
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let d = Arc::new(OperaDialer {
        region: region.clone(),
        inner: inner.clone(),
        stop: stop.clone(),
    });
    let c2 = client.clone();
    let inner2 = inner.clone();
    let stop2 = stop.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(REFRESH_EVERY).await;
            if stop2.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let login_ok = c2.login().await.is_ok();
            let pass_ok = if login_ok {
                c2.device_generate_password().await.is_ok()
            } else {
                false
            };
            if login_ok && pass_ok {
                let (u, p) = c2.proxy_credentials();
                let mut st = inner2.lock().unwrap();
                st.user = u;
                st.pass = p;
            }
        }
    });
    Ok(d)
}

#[async_trait]
impl Dialer for OperaDialer {
    async fn dial(&self, _network: &str, addr: &str) -> io::Result<BoxStream> {
        let (mut endpoints, auth) = {
            let st = self.inner.lock().unwrap();
            let auth = "Basic ".to_string()
                + &base64::engine::general_purpose::STANDARD
                    .encode(format!("{}:{}", st.user, st.pass));
            (st.endpoints.clone(), auth)
        };
        use rand::seq::SliceRandom;
        endpoints.shuffle(&mut rand::thread_rng());
        let mut last: Option<io::Error> = None;
        for (i, ep) in endpoints.into_iter().enumerate() {
            if i == 3 {
                break;
            }
            match dial_one(&self.region, &ep, addr, &auth).await {
                Ok(s) => return Ok(s),
                Err(e) => {
                    last = Some(e);
                }
            }
        }
        Err(last.unwrap_or_else(|| io::Error::new(io::ErrorKind::Other, "Opera dial failed")))
    }
    fn close(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

async fn dial_one(region: &str, ep: &str, target: &str, auth: &str) -> io::Result<BoxStream> {
    let raw = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(ep))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "timed out"))??;
    let name = format!("{}0.sec-tunnel.com", region);
    let verifier = Arc::new(OperaVerifier { name: name.clone() });
    let mut cfg = rustls::ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    // no ALPN/SNI? we must send no SNI. rustls uses server name; use a dummy but we control verifier.
    // However with_custom_certificate_verifier ignores name validation in our impl, but SNI is still sent.
    // The Go code sets ServerName empty and InsecureSkipVerify true with custom VerifyConnection.
    // We can set enable_sni false.
    cfg.enable_sni = false;
    cfg.resumption = rustls::client::Resumption::disabled();
    let connector = TlsConnector::from(Arc::new(cfg));
    let server_name = rustls::pki_types::ServerName::try_from("example.com")
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad name"))?;
    let mut tls =
        tokio::time::timeout(Duration::from_secs(15), connector.connect(server_name, raw))
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "timed out"))??;
    let req = format!(
        "CONNECT {} HTTP/1.1\r\nHost: {}\r\nProxy-Authorization: {}\r\n\r\n",
        target, target, auth
    );
    tls.write_all(req.as_bytes()).await?;
    tls.flush().await?;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1];
    loop {
        let n = tls.read(&mut tmp).await?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof"));
        }
        buf.push(tmp[0]);
        if buf.len() >= 4 && &buf[buf.len() - 4..] == b"\r\n\r\n" {
            break;
        }
        if buf.len() > 8192 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "proxy response too large",
            ));
        }
    }
    let head = String::from_utf8_lossy(&buf);
    let line = head.lines().next().unwrap_or("");
    if !(buf.len() >= 12 && &buf[9..12] == b"200") {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            format!("Opera proxy refused: {}", line),
        ));
    }
    // tls is the stream after headers; no prefix bytes remain.
    Ok(Box::new(tls))
}

#[derive(Debug)]
struct OperaVerifier {
    name: String,
}
impl rustls::client::danger::ServerCertVerifier for OperaVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        // Verify chain against name using webpki, but ignore SNI mismatch by always checking our expected name.
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let name = rustls::pki_types::ServerName::try_from(self.name.clone())
            .map_err(|_| rustls::Error::General("bad name".into()))?;
        let cert = end_entity.clone();
        let mut chain: Vec<rustls::pki_types::CertificateDer<'static>> = Vec::new();
        for c in intermediates {
            chain.push(c.clone().into_owned());
        }
        // verify
        let v = rustls::client::WebPkiServerVerifier::builder(Arc::new(roots))
            .build()
            .map_err(|e| rustls::Error::General(e.to_string()))?;
        // WebPkiServerVerifier::verify_server_cert checks server_name; we pass our expected name (not SNI).
        let _ = v.verify_server_cert(
            &cert,
            &chain,
            &name,
            &[],
            rustls::pki_types::UnixTime::now(),
        )?;
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &rustls::crypto::ring::default_provider().signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &rustls::crypto::ring::default_provider().signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}
