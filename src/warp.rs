use crate::config;
use crate::stream::{BoxStream, Dialer};
use async_trait::async_trait;
use base64::Engine as _;
use boringtun::noise::{Tunn, TunnResult};
use rand::RngCore;
use serde::Deserialize;
use smoltcp::iface::{Config as IfaceConfig, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{self, DeviceCapabilities, Medium};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant as SmolInstant;
use smoltcp::wire::{HardwareAddress, IpAddress, IpCidr, IpEndpoint, Ipv4Address, Ipv6Address};
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, Notify};
use tokio_util::sync::PollSender;

const API_BASE: &str = "https://api.cloudflareclient.com/v0a2158";
const CLIENT_VERSION: &str = "a-6.11-2223";
const USER_AGENT: &str = "okhttp/3.12.1";
const FALLBACK_ENDPOINT: &str = "162.159.192.1:2408";


fn b64(data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(data)
}
fn b64dec(s: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD
        .decode(s)
        .map_err(|_| "bad WireGuard key".to_string())
}
fn other(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::Other, msg.into())
}
fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "i/o timeout")
}
fn short(s: &str) -> String {
    s.trim().chars().take(200).collect()
}

#[derive(Deserialize)]
struct RegResponse {
    id: String,
    token: String,
    #[serde(default)]
    account: RegAccount,
    config: RegConfig,
}
#[derive(Deserialize, Default)]
struct RegAccount {
    #[serde(default)]
    warp_plus: bool,
}
#[derive(Deserialize)]
struct RegConfig {
    peers: Vec<RegPeer>,
    interface: RegInterface,
}
#[derive(Deserialize)]
struct RegPeer {
    public_key: String,
    endpoint: RegEndpoint,
}
#[derive(Deserialize)]
struct RegEndpoint {
    #[serde(default)]
    host: String,
    #[serde(default)]
    v4: String,
}
#[derive(Deserialize)]
struct RegInterface {
    addresses: RegAddresses,
}
#[derive(Deserialize)]
struct RegAddresses {
    v4: String,
    v6: String,
}
#[derive(Deserialize)]
struct AccResp {
    #[serde(default)]
    warp_plus: bool,
}

fn api_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(USER_AGENT)
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .max_tls_version(reqwest::tls::Version::TLS_1_2)
        .http1_only()
        .build()
        .expect("reqwest client")
}

async fn call<T: for<'de> Deserialize<'de>>(
    c: &reqwest::Client,
    method: reqwest::Method,
    url: &str,
    token: &str,
    body: Option<serde_json::Value>,
) -> Result<T, String> {
    let mut req = c
        .request(method, url)
        .header("CF-Client-Version", CLIENT_VERSION)
        .header("Content-Type", "application/json; charset=UTF-8");
    if !token.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", token));
    }
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "WARP API {}: {}",
            status,
            short(&String::from_utf8_lossy(&bytes))
        ));
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

pub async fn register(license: &str) -> Result<config::WarpAccount, String> {
    let mut priv_bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut priv_bytes);
    priv_bytes[0] &= 248;
    priv_bytes[31] = (priv_bytes[31] & 127) | 64;
    let secret = boringtun::x25519::StaticSecret::from(priv_bytes);
    let public = boringtun::x25519::PublicKey::from(&secret);
    let c = api_client();
    let body = serde_json::json!({
        "key": b64(public.as_bytes()),
        "install_id": "",
        "fcm_token": "",
        "tos": chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
        "model": "PC",
        "type": "Android",
        "locale": "en_US",
        "serial_number": "",
        "warp_enabled": true,
    });
    let reg: RegResponse = call(
        &c,
        reqwest::Method::POST,
        &format!("{}/reg", API_BASE),
        "",
        Some(body),
    )
    .await?;
    if reg.id.is_empty() || reg.config.peers.is_empty() {
        return Err("WARP API: registration answer has no peer".into());
    }
    let peer = &reg.config.peers[0];
    let mut a = config::WarpAccount {
        id: reg.id.clone(),
        token: reg.token.clone(),
        private_key: b64(&priv_bytes),
        peer_key: peer.public_key.clone(),
        endpoint: if !peer.endpoint.host.is_empty() {
            peer.endpoint.host.clone()
        } else {
            peer.endpoint.v4.clone()
        },
        v4: reg.config.interface.addresses.v4.clone(),
        v6: reg.config.interface.addresses.v6.clone(),
        plus: reg.account.warp_plus,
    };
    if !license.trim().is_empty() {
        let url = format!("{}/reg/{}/account", API_BASE, reg.id);
        match call::<AccResp>(
            &c,
            reqwest::Method::PUT,
            &url,
            &reg.token,
            Some(serde_json::json!({"license": license.trim()})),
        )
        .await
        {
            Ok(acc) => {
                a.plus = acc.warp_plus;
            }
            Err(_) => {
                eprintln!("کلید WARP+ پذیرفته نشد؛ حساب رایگان حفظ شد");
            }
        }
    }
    Ok(a)
}

async fn parse_endpoint(ep: &str) -> SocketAddr {
    if let Ok(a) = ep.parse() {
        return a;
    }
    if let Ok(Ok(mut ips)) =
        tokio::time::timeout(Duration::from_secs(4), tokio::net::lookup_host(ep)).await
    {
        if let Some(a) = ips.find(SocketAddr::is_ipv4) {
            return a;
        }
    }
    FALLBACK_ENDPOINT.parse().unwrap()
}

fn parse_ip_prefix(s: &str) -> Option<IpAddr> {
    if s.is_empty() {
        return None;
    }
    if let Ok(p) = s.parse::<ipnet::IpNet>() {
        return Some(p.addr());
    }
    if let Ok(a) = s.parse::<IpAddr>() {
        return Some(a);
    }
    if let Some((ip, _)) = s.split_once('/') {
        return ip.parse().ok();
    }
    None
}

fn key32(b64s: &str) -> Result<[u8; 32], String> {
    let b = b64dec(b64s)?;
    if b.len() != 32 {
        return Err("bad WireGuard key".into());
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&b);
    Ok(out)
}

// ---------------- virtual smoltcp device ----------------

struct VDev {
    rx: VecDeque<Vec<u8>>,
    tx: VecDeque<Vec<u8>>,
}

impl VDev {
    fn new() -> Self {
        Self {
            rx: VecDeque::new(),
            tx: VecDeque::new(),
        }
    }
}

struct RxTok {
    buf: Vec<u8>,
}
impl phy::RxToken for RxTok {
    fn consume<R, F>(mut self, f: F) -> R
    where
        F: FnOnce(&[u8]) -> R,
    {
        f(&mut self.buf)
    }
}
struct TxTok<'a> {
    q: &'a mut VecDeque<Vec<u8>>,
}
impl<'a> phy::TxToken for TxTok<'a> {
    fn consume<R, F>(self, len: usize, f: F) -> R
    where
        F: FnOnce(&mut [u8]) -> R,
    {
        let mut buf = vec![0u8; len];
        let r = f(&mut buf);
        self.q.push_back(buf);
        r
    }
}

impl phy::Device for VDev {
    type RxToken<'a>
        = RxTok
    where
        Self: 'a;
    type TxToken<'a>
        = TxTok<'a>
    where
        Self: 'a;
    fn receive(
        &mut self,
        _timestamp: SmolInstant,
    ) -> Option<(Self::RxToken<'_>, Self::TxToken<'_>)> {
        let pkt = self.rx.pop_front()?;
        Some((RxTok { buf: pkt }, TxTok { q: &mut self.tx }))
    }
    fn transmit(&mut self, _timestamp: SmolInstant) -> Option<Self::TxToken<'_>> {
        Some(TxTok { q: &mut self.tx })
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ip;
        caps.max_transmission_unit = 1280;
        caps
    }
}

// ---------------- stack ----------------

struct TcpPipe {
    rx: mpsc::Receiver<Vec<u8>>,
    tx: PollSender<Vec<u8>>,
    tail: bytes::Bytes,
    notify: Arc<Notify>,
    datagram: bool,
    closed: Arc<AtomicBool>,
}

impl AsyncRead for TcpPipe {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        if buf.remaining() == 0 {
            return std::task::Poll::Ready(Ok(()));
        }
        if self.tail.is_empty() {
            let Some(data) = std::task::ready!(self.rx.poll_recv(cx)) else {
                return std::task::Poll::Ready(Ok(()));
            };
            self.tail = data.into();
            self.notify.notify_one();
        }
        let n = self.tail.len().min(buf.remaining());
        buf.put_slice(&self.tail.split_to(n));
        if self.datagram {
            self.tail.clear()
        }
        std::task::Poll::Ready(Ok(()))
    }
}
impl AsyncWrite for TcpPipe {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<io::Result<usize>> {
        if buf.is_empty() {
            return std::task::Poll::Ready(Ok(0));
        }
        if self.datagram && buf.len() > 1232 {
            return std::task::Poll::Ready(Err(other("UDP packet exceeds tunnel MTU")));
        }
        let closed = |_| io::Error::new(io::ErrorKind::BrokenPipe, "closed");
        std::task::ready!(self.tx.poll_reserve(cx)).map_err(closed)?;
        let n = buf.len().min(16384);
        self.tx.send_item(buf[..n].to_vec()).map_err(closed)?;
        self.notify.notify_one();
        std::task::Poll::Ready(Ok(n))
    }
    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        self.tx.close();
        self.closed.store(true, Ordering::SeqCst);
        self.notify.notify_one();
        std::task::Poll::Ready(Ok(()))
    }
}

struct TcpEntry {
    ready: Option<oneshot::Sender<()>>,
    udp: Option<IpEndpoint>,
    to_app: mpsc::Sender<Vec<u8>>,
    from_app: mpsc::Receiver<Vec<u8>>,
    closed: Arc<AtomicBool>,
    pending: VecDeque<u8>,
}

enum Cmd {
    RefreshPeer,
    Tcp {
        addr: SocketAddr,
        datagram: bool,
        ready: oneshot::Sender<()>,
        resp: oneshot::Sender<io::Result<TcpPipe>>,
    },
}

pub struct PeerConfig {
    secret: [u8;32],
    public: [u8;32],
    psk: Option<[u8;32]>,
    endpoint: String,
    v4: Option<IpAddr>,
    v6: Option<IpAddr>,
    dns: IpAddr,
    allowed: Vec<ipnet::IpNet>,
    keepalive: Option<u16>,
}

impl PeerConfig {
    fn permits(&self, ip: IpAddr) -> bool {
        (if ip.is_ipv4() { self.v4 } else { self.v6 }).is_some()
            && self.allowed.iter().any(|net| net.contains(&ip))
    }
}

// Import data only. Never pass the file to wg-quick or a shell.
pub fn parse_conf(raw: &str) -> Result<PeerConfig,String> {
    const BAD: &str = "Invalid WireGuard configuration";
    if raw.len() > 65536 { return Err(BAD.into()); }
    let mut fields = HashMap::new();
    let mut section = 0;
    for line in raw.trim_start_matches('\u{feff}').lines() {
        let line = line.split('#').next().unwrap().trim();
        match line {
            "" => continue,
            "[Interface]" if section == 0 => { section = 1; continue; }
            "[Peer]" if section == 1 => { section = 2; continue; }
            _ => {}
        }
        let (key,value) = line.split_once('=').ok_or(BAD)?;
        let (key,value) = (key.trim(),value.trim());
        if !matches!((section,key),
            (1,"PrivateKey"|"Address"|"DNS"|"MTU") |
            (2,"PublicKey"|"PresharedKey"|"AllowedIPs"|"Endpoint"|"PersistentKeepalive"))
            || value.is_empty() || fields.insert(key,value).is_some() {
            return Err("Unsupported or duplicate WireGuard field".into());
        }
    }
    let get = |key: &str| fields.get(key).copied().ok_or(BAD);
    let key = |s: &str| key32(s).ok().filter(|v| *v != [0;32]).ok_or(BAD);
    let endpoint = get("Endpoint")?;
    let (host,port) = config::split_host_port(endpoint).map_err(|_| BAD)?;
    if port.parse::<u16>().unwrap_or(0)==0 || host.is_empty() ||
        (host.parse::<IpAddr>().is_err() && !host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))) {
        return Err(BAD.into());
    }
    if fields.get("MTU").is_some_and(|s| s.parse::<u16>().unwrap_or(0)<1280) {
        return Err("WireGuard MTU must support 1280 bytes".into());
    }
    let (mut v4,mut v6) = (None,None);
    for addr in get("Address")?.split(',').map(str::trim) {
        let ip = addr.parse::<ipnet::IpNet>().map(|a|a.addr()).or_else(|_|addr.parse::<IpAddr>()).map_err(|_|BAD)?;
        let slot = if ip.is_ipv4(){&mut v4}else{&mut v6};
        if ip.is_unspecified() || ip.is_multicast() || slot.replace(ip).is_some() { return Err(BAD.into()); }
    }
    let allowed = get("AllowedIPs")?.split(',').map(|s|s.trim().parse())
        .collect::<Result<Vec<ipnet::IpNet>,_>>().map_err(|_|BAD)?;
    let dns = fields.get("DNS").copied().unwrap_or(if v4.is_some() {"1.1.1.1"} else {"2606:4700:4700::1111"})
        .split(',').map(|s|s.trim().parse::<IpAddr>()).collect::<Result<Vec<_>,_>>().map_err(|_|BAD)?
        .into_iter().find(|ip| ip.is_ipv4() == v4.is_some() && allowed.iter().any(|net|net.contains(ip)))
        .ok_or("DNS must be reachable inside WireGuard")?;
    Ok(PeerConfig {
        secret:key(get("PrivateKey")?)?, public:key(get("PublicKey")?)?,
        psk:fields.get("PresharedKey").map(|s|key(s)).transpose()?,
        endpoint:endpoint.into(), v4,v6,dns,allowed,
        keepalive:fields.get("PersistentKeepalive").map(|s|s.parse::<u16>()).transpose().map_err(|_|BAD)?.filter(|v| *v>0),
    })
}

const SAVED_KEY: &str = "********";

fn conf_field(line: &str) -> Option<(&str, &str)> {
    let (name, value) = line.split('#').next()?.split_once('=')?;
    Some((name.trim(), value.trim()))
}

pub fn editable_conf(raw: &str) -> String {
    raw.trim_start_matches('\u{feff}').lines().filter_map(|line| {
        let line = line.split('#').next()?.trim();
        match line {
            "[Interface]" | "[Peer]" => Some(line.to_owned()),
            _ => {
                let (name, value) = conf_field(line)?;
                match name {
                    "PrivateKey" | "PresharedKey" => Some(format!("{name} = {SAVED_KEY}")),
                    "Address" | "DNS" | "MTU" | "PublicKey" | "AllowedIPs" | "Endpoint"
                    | "PersistentKeepalive" => Some(format!("{name} = {value}")),
                    _ => None,
                }
            }
        }
    }).collect::<Vec<_>>().join("\n")
}

pub fn merge_conf(raw: &str, saved: &str) -> Result<String, String> {
    if raw.len() > 65536 { return Err("Invalid WireGuard configuration".into()); }
    let mut lines = Vec::new();
    for line in raw.lines() {
        if let Some((name @ ("PrivateKey" | "PresharedKey"), SAVED_KEY)) = conf_field(line) {
            let (_, secret) = saved.lines().filter_map(conf_field)
                .find(|(key, _)| *key == name).ok_or("Missing WireGuard key")?;
            lines.push(format!("{name} = {secret}"));
        } else {
            lines.push(line.to_owned());
        }
    }
    let result = lines.join("\n");
    parse_conf(&result)?;
    Ok(result)
}

pub async fn start_conf(raw:&str) -> Result<Arc<dyn Dialer>,String> {
    start_conf_attempt(raw,0,None).await
}
pub async fn start_conf_attempt(raw:&str,attempt:u32,failed:Option<SocketAddr>) -> Result<Arc<dyn Dialer>,String> {
    let peer = parse_conf(raw)?;
    let mut endpoints = tokio::time::timeout(Duration::from_secs(4),tokio::net::lookup_host(peer.endpoint.as_str()))
        .await.ok().and_then(Result::ok).ok_or("WireGuard endpoint unavailable")?.collect::<Vec<_>>();
    endpoints.dedup();
    if endpoints.is_empty(){return Err("WireGuard endpoint unavailable".into())}
    // DNS answer order can change on every lookup. Prefer a different
    // address, but still allow a fresh local port for a single-address peer.
    if endpoints.iter().any(|a|Some(*a)!=failed) {
        endpoints.retain(|a|Some(*a)!=failed);
    }
    let endpoint=endpoints[attempt as usize%endpoints.len()];
    let tunnel = Tunn::new(peer.secret.into(),peer.public.into(),peer.psk,peer.keepalive,rand::rngs::OsRng.next_u32(),None);
    launch(tunnel,endpoint,peer.v4.or(peer.v6).unwrap(),peer.v6,Some(peer))
}

pub struct WarpDialer {
    endpoint: SocketAddr,
    peer: Option<PeerConfig>,
    established: Arc<AtomicI64>,
    last_payload: Arc<AtomicI64>,
    tx: mpsc::Sender<Cmd>,
    notify: Arc<Notify>,
    dead: Arc<AtomicBool>,
}

impl WarpDialer {
    async fn open(&self, addr: SocketAddr, datagram: bool) -> io::Result<TcpPipe> {
        if self.peer.as_ref().is_some_and(|p| !p.permits(addr.ip())) {
            return Err(other("Destination outside WireGuard AllowedIPs"));
        }
        if self.dead.load(Ordering::SeqCst) {
            return Err(other("WARP tunnel is not running"));
        }
        let (ready, established) = oneshot::channel();
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(Cmd::Tcp {
                addr,
                datagram,
                ready,
                resp: tx,
            })
            .await
            .map_err(|_| other("WARP tunnel is not running"))?;
        self.notify.notify_one();
        let pipe = tokio::time::timeout(Duration::from_secs(20), rx)
            .await
            .map_err(|_| timed_out())?
            .map_err(|_| other("WARP tunnel is not running"))??;
        tokio::time::timeout(Duration::from_secs(20), established)
            .await
            .map_err(|_| timed_out())?
            .map_err(|_| other("connection failed"))?;
        Ok(pipe)
    }
}
#[async_trait]
impl Dialer for WarpDialer {
    fn peer_endpoint(&self)->Option<SocketAddr>{Some(self.endpoint)}
    fn tunnel_responded_since(&self,since:i64)->bool{
        self.last_payload.load(Ordering::Relaxed)>=since
    }
    fn last_handshake(&self)->Option<i64>{
        let t=self.established.load(Ordering::Relaxed);
        (t>0).then_some(t)
    }
    fn stopped(&self)->bool {self.dead.load(Ordering::SeqCst)}
    fn uses_tunnel_dns(&self)->bool { self.peer.is_some() }
    async fn tunnel_dns(&self, host:&str) -> io::Result<IpAddr> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = self.peer.as_ref().map(|p|p.dns).unwrap_or(IpAddr::from([1,1,1,1]));
        let mut dns = self.open(SocketAddr::new(server,53),true).await?;
        let query = crate::policy::dns_query(host,if server.is_ipv4(){1}else{28});
        dns.write_all(&query).await?;
        let mut buf = [0;2048];
        // A restarted peer can forget an otherwise current session. Retry
        // only the DNS lookup, within the original five-second budget.
        let n = tokio::time::timeout(Duration::from_secs(5), async {
            if let Ok(result) = tokio::time::timeout(
                Duration::from_secs(2), dns.read(&mut buf)
            ).await {
                return result;
            }
            if self.tx.try_send(Cmd::RefreshPeer).is_ok() {
                self.notify.notify_one();
            }
            // The peer may still be completing its own scheduled handshake.
            for delay in [500, 1500] {
                if let Ok(result) = tokio::time::timeout(
                    Duration::from_millis(delay), dns.read(&mut buf)
                ).await {
                    return result;
                }
                // A stale UDP mapping can discard every response on this port.
                // Keep the same in-tunnel resolver and use a fresh source port.
                dns = self.open(SocketAddr::new(server,53),true).await?;
                dns.write_all(&query).await?;
            }
            // Keep the original deadline and resolver. Some peers drop UDP
            // responses but still serve DNS over TCP inside the tunnel.
            let tcp_lookup=async {
                let mut stream=self.open(SocketAddr::new(server,53),false).await?;
                let mut frame=(query.len() as u16).to_be_bytes().to_vec();
                frame.extend_from_slice(&query);
                stream.write_all(&frame).await?;
                let len=stream.read_u16().await? as usize;
                if !(query.len()..=2048).contains(&len){return Err(other("Invalid DNS length"))}
                let mut answer=vec![0;len];
                stream.read_exact(&mut answer).await?;
                Ok::<_,io::Error>(answer)
            };
            tokio::select!{
                result=dns.read(&mut buf)=>result,
                Ok(answer)=tcp_lookup=>{
                    buf[..answer.len()].copy_from_slice(&answer);
                    Ok(answer.len())
                }
            }
        }).await.map_err(|_| {
            if self.last_handshake().is_none() {
                other("پاسخی به برقراری تونل WireGuard نرسید")
            } else {
                other("DNS داخل تونل پاسخ نداد")
            }
        })??;
        if n < query.len() || buf[..2]!=query[..2] || buf[2]&0xfa!=0x80 || buf[3]&15!=0 ||
            buf[4..6]!=[0,1] || buf[12..query.len()]!=query[12..] {
            return Err(other("DNS بدون پاسخ"));
        }
        crate::policy::parse_dns_answers(&buf[..n]).into_iter()
            .find(|ip|ip.is_ipv4()==server.is_ipv4() && self.peer.as_ref().is_none_or(|p|p.permits(*ip)))
            .ok_or_else(||other("DNS بدون پاسخ"))
    }
    async fn dial(&self, network: &str, addr: &str) -> io::Result<BoxStream> {
        let dest = if let Ok(a) = addr.parse::<SocketAddr>() {
            a
        } else {
            let (host, port) = config::split_host_port(addr).map_err(other)?;
            let ip = self.tunnel_dns(&host).await?;
            SocketAddr::new(ip, port.parse().map_err(|_| other("invalid port"))?)
        };
        Ok(Box::new(self.open(dest, network == "udp").await?))
    }
    fn close(&self) {
        self.dead.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }
}

impl Drop for WarpDialer {
    fn drop(&mut self) {
        self.close()
    }
}
pub async fn start(account: &config::WarpAccount) -> Result<Arc<dyn Dialer>, String> {
    let priv_bytes = key32(&account.private_key)?;
    let peer_bytes = key32(&account.peer_key)?;
    let endpoint_addr = parse_endpoint(&account.endpoint).await;

    let v4 =
        parse_ip_prefix(&account.v4).ok_or_else(|| "WARP account has no address".to_string())?;
    let v6 = parse_ip_prefix(&account.v6);

    let secret = boringtun::x25519::StaticSecret::from(priv_bytes);
    let peer = boringtun::x25519::PublicKey::from(peer_bytes);
    let tunn = Tunn::new(
        secret,
        peer,
        None,
        Some(25),
        rand::rngs::OsRng.next_u32(),
        None,
    );

    launch(tunn,endpoint_addr,v4,v6,None)
}

fn launch(tunn:Tunn, endpoint_addr:SocketAddr, v4:IpAddr, v6:Option<IpAddr>, peer:Option<PeerConfig>) -> Result<Arc<dyn Dialer>,String> {
    let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>(64);
    let notify = Arc::new(Notify::new());
    let dead = Arc::new(AtomicBool::new(false));
    let notify2 = notify.clone();
    let dead2 = dead.clone();
    let established = Arc::new(AtomicI64::new(0));
    let handshake = established.clone();
    let last_payload=Arc::new(AtomicI64::new(0));
    let received=last_payload.clone();

    std::thread::Builder::new()
        .name("warp-stack".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("rt");
            rt.block_on(async move {
                if let Err(e) = run_stack(
                    tunn,
                    endpoint_addr,
                    v4,
                    v6,
                    cmd_rx,
                    notify2.clone(),
                    dead2.clone(),
                    handshake,
                    received,
                )
                .await
                {
                    eprintln!("warp stack: {}", e);
                    dead2.store(true, Ordering::SeqCst);
                    notify2.notify_waiters();
                }
            });
        })
        .map_err(|e| e.to_string())?;

    Ok(Arc::new(WarpDialer {
        endpoint: endpoint_addr,
        peer,
        established,
        last_payload,
        tx: cmd_tx,
        notify,
        dead,
    }))
}

async fn run_stack(
    mut tunn: Tunn,
    endpoint: SocketAddr,
    v4: IpAddr,
    v6: Option<IpAddr>,
    mut cmd_rx: mpsc::Receiver<Cmd>,
    notify: Arc<Notify>,
    dead: Arc<AtomicBool>,
    established: Arc<AtomicI64>,
    last_payload:Arc<AtomicI64>,
) -> Result<(), String> {
    let udp = UdpSocket::bind(if endpoint.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    })
    .await
    .map_err(|e| e.to_string())?;
    udp.connect(endpoint).await.map_err(|e| e.to_string())?;

    let mut dev = VDev::new();
    let mut cfg = IfaceConfig::new(HardwareAddress::Ip);
    cfg.random_seed = rand::random();
    let mut iface = Interface::new(cfg, &mut dev, SmolInstant::now());
    iface.update_ip_addrs(|addrs| {
        if let IpAddr::V4(v4) = v4 {
            let _ = addrs.push(IpCidr::new(
                IpAddress::Ipv4(Ipv4Address::from_octets(v4.octets())),
                32,
            ));
        }
        if let Some(IpAddr::V6(v6)) = v6 {
            let _ = addrs.push(IpCidr::new(
                IpAddress::Ipv6(Ipv6Address::from_octets(v6.octets())),
                128,
            ));
        }
    });
    if let IpAddr::V4(v4) = v4 {
        let _ = iface
            .routes_mut()
            .add_default_ipv4_route(Ipv4Address::from_octets(v4.octets()));
    }

    if let Some(IpAddr::V6(v)) = v6 {
        let _ = iface
            .routes_mut()
            .add_default_ipv6_route(Ipv6Address::from_octets(v.octets()));
    }
    let mut sockets = SocketSet::new(vec![]);
    let mut tcp_entries: HashMap<SocketHandle, TcpEntry> = HashMap::new();
    let mut next_port: u16 = 40000;
    let mut udp_buf = [0u8; 65535];
    let mut out_buf = [0u8; 65535];
    let mut scratch = [0u8; 65535];

    handshake_tick(&mut tunn, &udp, &mut out_buf, false).await;
    // Allow the first DNS retry after a lost startup handshake. Subsequent
    // refreshes share the same five-second budget across all streams.
    let mut last_refresh = None::<std::time::Instant>;

    loop {
        if dead.load(Ordering::SeqCst) {
            break;
        }
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                Cmd::RefreshPeer => {
                    if last_refresh.is_none_or(|t|t.elapsed() >= Duration::from_secs(5)) {
                        // A previous initiation may have been lost while the
                        // peer was down. Keep retries coalesced across flows.
                        handshake_tick(&mut tunn, &udp, &mut out_buf, true).await;
                        last_refresh = Some(std::time::Instant::now());
                    }
                }
                Cmd::Tcp {
                    addr,
                    datagram,
                    ready,
                    resp,
                } => {
                    let _ = resp.send(handle_tcp_connect(
                        &mut iface,
                        &mut sockets,
                        &mut tcp_entries,
                        &mut next_port,
                        addr,
                        datagram,
                        ready,
                        notify.clone(),
                    ));
                }
            }
        }

        loop {
            match udp.try_recv(&mut udp_buf) {
                Ok(n) => {
                    let queued=dev.rx.len();
                    handle_wg_in(&mut tunn, &udp, &udp_buf[..n], &mut dev, &mut out_buf).await;
                    if dev.rx.len()>queued {
                        last_payload.store(chrono::Utc::now().timestamp_millis(),Ordering::Relaxed);
                    }
                    if let Some(age)=tunn.time_since_last_handshake() {
                        let at=chrono::Utc::now().timestamp()-age.as_secs() as i64;
                        if at>established.load(Ordering::Relaxed)+1 {established.store(at,Ordering::Relaxed);}
                    }
                }
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }

        let now = SmolInstant::now();
        iface.poll(now, &mut dev, &mut sockets);
        drain_wg_out(&mut tunn, &udp, &mut dev, &mut out_buf).await;
        match tunn.update_timers(&mut scratch) {
            TunnResult::WriteToNetwork(b) => {
                let _ = udp.send(b).await;
            }
            _ => {}
        }

        let mut dead_handles = Vec::new();
        for (h, entry) in tcp_entries.iter_mut() {
            if let Some(peer) = entry.udp {
                if entry.to_app.is_closed() {
                    dead_handles.push(*h);
                    continue;
                }
                let s = sockets.get_mut::<udp::Socket>(*h);
                while s.can_send() && s.payload_send_capacity() - s.send_queue() >= 1232 {
                    let Ok(data) = entry.from_app.try_recv() else {
                        break;
                    };
                    if s.send_slice(&data, peer).is_err() {
                        dead_handles.push(*h);
                        break;
                    }
                }
                while s.can_recv() && entry.to_app.capacity() > 0 {
                    let Ok((data, meta)) = s.recv() else { break };
                    if meta.endpoint == peer {
                        let _ = entry.to_app.try_send(data.to_vec());
                    }
                }
                continue;
            }
            let socket = sockets.get_mut::<tcp::Socket>(*h);
            if entry.to_app.is_closed() {
                socket.abort();
                dead_handles.push(*h);
                continue;
            }
            if socket.state() == tcp::State::Established {
                if let Some(tx) = entry.ready.take() {
                    let _ = tx.send(());
                }
            }
            while socket.can_send() {
                if entry.pending.is_empty() {
                    let Ok(data) = entry.from_app.try_recv() else {
                        break;
                    };
                    entry.pending = data.into();
                }
                let Ok(n) = socket.send_slice(entry.pending.make_contiguous()) else {
                    break;
                };
                if n == 0 {
                    break;
                }
                entry.pending.drain(..n);
            }
            while socket.can_recv() && entry.to_app.capacity() > 0 {
                let mut buf = vec![0u8; 8192];
                match socket.recv_slice(&mut buf) {
                    Ok(n) if n > 0 => {
                        buf.truncate(n);
                        let _ = entry.to_app.try_send(buf);
                    }
                    _ => break,
                }
            }
            if entry.closed.load(Ordering::SeqCst)
                && entry.pending.is_empty()
                && entry.from_app.is_empty()
            {
                socket.close();
            }
            if !socket.can_recv()
                && matches!(
                    socket.state(),
                    tcp::State::Closed | tcp::State::CloseWait | tcp::State::TimeWait
                )
            {
                socket.close();
                dead_handles.push(*h);
            }
        }
        for h in dead_handles {
            let _ = tcp_entries.remove(&h);
            sockets.remove(h);
        }

        let delay = iface
            .poll_delay(now, &sockets)
            .map(|d| Duration::from_millis(d.total_millis().max(1) as u64))
            .unwrap_or(Duration::from_millis(50));
        let delay = delay.min(Duration::from_millis(100));
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = udp.readable() => {}
            _ = notify.notified() => {}
        }
    }
    Ok(())
}

async fn handshake_tick(tunn: &mut Tunn, udp: &UdpSocket, out: &mut [u8], retry:bool) {
    match tunn.format_handshake_initiation(out, retry) {
        TunnResult::WriteToNetwork(b) => {
            let _ = udp.send(b).await;
        }
        _ => {}
    }
}

async fn handle_wg_in(
    tunn: &mut Tunn,
    udp: &UdpSocket,
    data: &[u8],
    dev: &mut VDev,
    out: &mut [u8],
) {
    let mut result = tunn.decapsulate(None, data, out);
    loop {
        match result {
            TunnResult::Done => break,
            TunnResult::Err(_) => break,
            TunnResult::WriteToNetwork(b) => {
                let _ = udp.send(b).await;
                result = tunn.decapsulate(None, &[], out);
            }
            TunnResult::WriteToTunnelV4(b, _) => {
                dev.rx.push_back(b.to_vec());
                result = tunn.decapsulate(None, &[], out);
            }
            TunnResult::WriteToTunnelV6(b, _) => {
                dev.rx.push_back(b.to_vec());
                result = tunn.decapsulate(None, &[], out);
            }
        }
    }
}

async fn drain_wg_out(tunn: &mut Tunn, udp: &UdpSocket, dev: &mut VDev, out: &mut [u8]) {
    while let Some(pkt) = dev.tx.pop_front() {
        let result = tunn.encapsulate(&pkt, out);
        loop {
            match result {
                TunnResult::Done => break,
                TunnResult::Err(_) => break,
                TunnResult::WriteToNetwork(b) => {
                    let _ = udp.send(b).await;
                    break;
                }
                TunnResult::WriteToTunnelV4(_, _) | TunnResult::WriteToTunnelV6(_, _) => break,
            }
        }
    }
}

fn handle_tcp_connect(
    iface: &mut Interface,
    sockets: &mut SocketSet<'_>,
    entries: &mut HashMap<SocketHandle, TcpEntry>,
    next_port: &mut u16,
    addr: SocketAddr,
    datagram: bool,
    ready: oneshot::Sender<()>,
    notify: Arc<Notify>,
) -> io::Result<TcpPipe> {
    let (dest_ip, port) = (addr.ip(), addr.port());
    let endpoint = match dest_ip {
        IpAddr::V4(v4) => {
            IpEndpoint::new(IpAddress::Ipv4(Ipv4Address::from_octets(v4.octets())), port)
        }
        IpAddr::V6(v6) => {
            IpEndpoint::new(IpAddress::Ipv6(Ipv6Address::from_octets(v6.octets())), port)
        }
    };
    let local_port = *next_port;
    *next_port = if *next_port >= 60000 {
        40000
    } else {
        *next_port + 1
    };
    let (handle, ready) = if datagram {
        let buffer =
            || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 16], vec![0; 32768]);
        let mut s = udp::Socket::new(buffer(), buffer());
        s.bind(local_port).map_err(|_| other("UDP bind failed"))?;
        let _ = ready.send(());
        (sockets.add(s), None)
    } else {
        let rx_buf = tcp::SocketBuffer::new(vec![0u8; 65535]);
        let tx_buf = tcp::SocketBuffer::new(vec![0u8; 65535]);
        let mut socket = tcp::Socket::new(rx_buf, tx_buf);
        socket.set_nagle_enabled(false);
        socket
            .connect(iface.context(), endpoint, local_port)
            .map_err(|e| other(format!("connect: {:?}", e)))?;
        (sockets.add(socket), Some(ready))
    };
    let (to_app_tx, to_app_rx) = mpsc::channel::<Vec<u8>>(64);
    let (from_app_tx, from_app_rx) = mpsc::channel::<Vec<u8>>(64);
    let closed = Arc::new(AtomicBool::new(false));
    entries.insert(
        handle,
        TcpEntry {
            ready,
            udp: datagram.then_some(endpoint),
            to_app: to_app_tx,
            from_app: from_app_rx,
            closed: closed.clone(),
            pending: VecDeque::new(),
        },
    );
    Ok(TcpPipe {
        rx: to_app_rx,
        tx: PollSender::new(from_app_tx),
        closed,
        notify,
        datagram,
        tail: bytes::Bytes::new(),
    })
}
