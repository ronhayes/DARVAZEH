// Turns each configured exit into something that dials: the server's own
// IPv4 or IPv6, a WARP account, or an upstream proxy.
use crate::config::{self, Exit};
use crate::stream::{BoxStream, Dialer};
use crate::{opera, psiphon, warp};
use async_trait::async_trait;
use base64::Engine as _;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;

fn b64(data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(data)
}

fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "i/o timeout")
}

fn other(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::Other, msg.into())
}

/// Slow kinds need the network (or a download) to start; the engine builds
/// them in the background.
pub fn slow(kind: &str) -> bool {
    kind == config::OPERA || kind == config::PSIPHON || kind == config::SSH || kind == config::HOLA
}

pub type HostKeyFn = Arc<dyn Fn(String) + Send + Sync>;

/// Options are what some kinds need besides their settings.
#[derive(Clone, Default)]
pub struct Options {
    pub data_dir: String,               // where Psiphon keeps its program and data
    pub on_host_key: Option<HostKeyFn>, // an SSH exit learned its server's key
}

/// Builds the dialer for `e`. A WARP exit without an account must have one
/// registered first (the engine does that).
pub async fn new(e: &Exit, o: &Options) -> Result<Arc<dyn Dialer>, String> {
    match e.kind.as_str() {
        config::HOLA => start_hola(&o.data_dir, &e.region).await,
        config::OPERA => opera::start(&e.region).await,
        config::PSIPHON => psiphon::start(&o.data_dir, &e.id, &e.region).await,
        config::SSH => {
            let s = SshExit::new(
                &e.address,
                &e.user,
                &e.pass,
                &e.key,
                &e.host_key,
                o.on_host_key.clone(),
            );
            match tokio::time::timeout(Duration::from_secs(20), s.connect()).await {
                Ok(Ok(_)) => Ok(s),
                Ok(Err(err)) => Err(format!("SSH: {}", err)),
                Err(_) => Err("SSH: i/o timeout".into()),
            }
        }
        config::DIRECT4 => Ok(Arc::new(Direct { family: 4 })),
        config::DIRECT6 => Ok(Arc::new(Direct { family: 6 })),
        _ if e.tunnel() => warp::start_conf(&e.key).await,
        config::WARP => match &e.account {
            None => Err("no WARP account yet".into()),
            Some(a) => warp::start(a).await,
        },
        config::XPROTON | config::HIDEROUTE if !e.address.parse::<std::net::SocketAddrV4>()
            .is_ok_and(|a| *a.ip()==std::net::Ipv4Addr::LOCALHOST && a.port()!=0) =>
            Err("Local provider requires 127.0.0.1:port".into()),
        config::SOCKS5 | config::XPROTON | config::HIDEROUTE => Ok(Arc::new(Socks5 {
            addr: e.address.clone(),
            user: e.user.clone(),
            pass: e.pass.clone(),
        })),
        config::HTTP => Ok(Arc::new(HttpProxy {
            addr: e.address.clone(),
            user: e.user.clone(),
            pass: e.pass.clone(),
        })),
        k => Err(format!("unknown exit kind {:?}", k)),
    }
}

/// A stream with some bytes already read from the socket pushed back in front.
pub struct Prefixed<S> {
    prefix: Vec<u8>,
    pos: usize,
    inner: S,
}

impl<S> Prefixed<S> {
    pub fn new(prefix: Vec<u8>, inner: S) -> Self {
        Prefixed {
            prefix,
            pos: 0,
            inner,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Prefixed<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.pos < self.prefix.len() {
            let n = (self.prefix.len() - self.pos).min(buf.remaining());
            let start = self.pos;
            buf.put_slice(&self.prefix[start..start + n]);
            self.pos += n;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Prefixed<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Index just past the first "\r\n\r\n" in `buf`, searching from `from`.
pub fn headers_end(buf: &[u8], from: usize) -> Option<usize> {
    let start = from.saturating_sub(3);
    if buf.len() < 4 || start + 4 > buf.len() {
        return None;
    }
    for i in start..=buf.len() - 4 {
        if &buf[i..i + 4] == b"\r\n\r\n" {
            return Some(i + 4);
        }
    }
    None
}

// ---------------------------------------------------------------- direct

struct Direct {
    family: u8,
}

#[async_trait]
impl Dialer for Direct {
    async fn dial(&self, network: &str, addr: &str) -> io::Result<BoxStream> {
        let family = self.family;
        let addr = addr.to_string();
        let fut = async move {
            let (host, port) = config::split_host_port(&addr)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
            let port: u16 = port
                .parse()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid port"))?;
            let want_v4 = family == 4;
            let (h, p) = (host.clone(), port);
            let addrs: Vec<std::net::SocketAddr> =
                tokio::net::lookup_host((h.as_str(), p)).await?.collect();
            let list: Vec<_> = addrs
                .into_iter()
                .filter(|a| a.is_ipv4() == want_v4)
                .collect();
            if list.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrNotAvailable,
                    format!(
                        "dial tcp{}: lookup {}: no suitable address found",
                        family, host
                    ),
                ));
            }
            let mut last = None;
            for a in list {
                if network == "udp" {
                    let sock =
                        tokio::net::UdpSocket::bind(if want_v4 { "0.0.0.0:0" } else { "[::]:0" })
                            .await?;
                    sock.connect(a).await?;
                    return Ok(Box::new(crate::stream::ConnectedUdp::new(sock)) as BoxStream);
                }
                match TcpStream::connect(a).await {
                    Ok(s) => return Ok(Box::new(s) as BoxStream),
                    Err(e) => last = Some(e),
                }
            }
            Err(last.unwrap_or_else(|| other("connect failed")))
        };
        tokio::time::timeout(Duration::from_secs(10), fut)
            .await
            .map_err(|_| timed_out())?
    }

    fn close(&self) {}
}

// ---------------------------------------------------------------- socks5

struct Socks5 {
    addr: String,
    user: String,
    pass: String,
}

#[async_trait]
impl Dialer for Socks5 {
    async fn dial(&self, network: &str, addr: &str) -> io::Result<BoxStream> {
        if network == "udp" {
            return Err(io::Error::new(io::ErrorKind::Unsupported,"SOCKS5 exit supports TCP only"));
        }
        let fut = async {
            let res = if self.user.is_empty() {
                tokio_socks::tcp::Socks5Stream::connect(self.addr.as_str(), addr).await
            } else {
                tokio_socks::tcp::Socks5Stream::connect_with_password(
                    self.addr.as_str(),
                    addr,
                    &self.user,
                    &self.pass,
                )
                .await
            };
            match res {
                Ok(s) => Ok(Box::new(s) as BoxStream),
                Err(e) => Err(other(e.to_string())),
            }
        };
        tokio::time::timeout(Duration::from_secs(10), fut)
            .await
            .map_err(|_| timed_out())?
    }

    fn close(&self) {}
}


// ---------------------------------------------------------------- http proxy

pub struct HttpProxy {
    pub addr: String,
    pub user: String,
    pub pass: String,
}

#[async_trait]
impl Dialer for HttpProxy {
    async fn dial(&self, _network: &str, addr: &str) -> io::Result<BoxStream> {
        let fut = async {
            let mut c = TcpStream::connect(&self.addr).await?;
            let mut req = format!("CONNECT {} HTTP/1.1\r\nHost: {}\r\n", addr, addr);
            if !self.user.is_empty() {
                req.push_str(&format!(
                    "Proxy-Authorization: Basic {}\r\n",
                    b64(format!("{}:{}", self.user, self.pass).as_bytes())
                ));
            }
            req.push_str("\r\n");
            c.write_all(req.as_bytes()).await?;
            c.flush().await?;
            let mut buf: Vec<u8> = Vec::with_capacity(512);
            let mut tmp = [0u8; 1024];
            let end = loop {
                let n = c.read(&mut tmp).await?;
                if n == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "unexpected EOF",
                    ));
                }
                let old = buf.len();
                buf.extend_from_slice(&tmp[..n]);
                if let Some(p) = headers_end(&buf, old) {
                    break p;
                }
                if buf.len() > 64 * 1024 {
                    return Err(other("proxy response too large"));
                }
            };
            let head = String::from_utf8_lossy(&buf[..end - 4]);
            let first = head.split("\r\n").next().unwrap_or("");
            let mut parts = first.splitn(3, ' ');
            let _ver = parts.next().unwrap_or("");
            let code = parts.next().unwrap_or("");
            let text = parts.next().unwrap_or("");
            if code != "200" {
                let status = if text.is_empty() {
                    code.to_string()
                } else {
                    format!("{} {}", code, text)
                };
                return Err(other(format!("proxy refused: {}", status)));
            }
            let rest = buf[end..].to_vec();
            if rest.is_empty() {
                Ok(Box::new(c) as BoxStream)
            } else {
                Ok(Box::new(Prefixed::new(rest, c)) as BoxStream)
            }
        };
        tokio::time::timeout(Duration::from_secs(15), fut)
            .await
            .map_err(|_| timed_out())?
    }

    fn close(&self) {}
}

// ---------------------------------------------------------------- hola

struct HolaClient {
    proxy: HttpProxy,
    child: Arc<Mutex<Option<tokio::process::Child>>>,
}

fn kill_child(child: &Arc<Mutex<Option<tokio::process::Child>>>) {
    let Some(mut c) = child.lock().unwrap().take() else {
        return;
    };
    match tokio::runtime::Handle::try_current() {
        Ok(h) => {
            h.spawn(async move {
                let _ = c.kill().await;
            });
        }
        Err(_) => {
            let _ = c.start_kill();
        }
    }
}

impl Drop for HolaClient {
    fn drop(&mut self) {
        kill_child(&self.child);
    }
}

#[async_trait]
impl Dialer for HolaClient {
    async fn dial(&self, network: &str, addr: &str) -> io::Result<BoxStream> {
        if self.stopped() {
            return Err(other("برنامهٔ Hola متوقف شد"));
        }
        self.proxy.dial(network, addr).await
    }

    fn stopped(&self) -> bool {
        self.child.lock().unwrap().is_none()
    }

    fn close(&self) {
        kill_child(&self.child);
    }
}

pub const HOLA_LIMIT: &str =
    "Hola دسترسی را موقتاً محدود کرده است؛ ۳۰ دقیقه تا تلاش خودکار بعدی صبر می‌کنیم.";

// Keep draining stderr after startup. Never store or forward helper logs:
// they may contain credential URLs. Only count the known restriction marker.
async fn hola_diagnostics(mut input: impl AsyncRead + Unpin, tx: tokio::sync::watch::Sender<u8>) {
    const MARKER: &[u8] = b"temporary ban detected";
    let mut buffer = [0u8; 4096];
    let mut tail = 0;
    let mut count = 0u8;
    while let Ok(n) = input.read(&mut buffer[tail..]).await {
        if n == 0 {
            break;
        }
        let end = tail + n;
        for part in buffer[..end].windows(MARKER.len()) {
            if part.eq_ignore_ascii_case(MARKER) {
                count = count.saturating_add(1);
                let _ = tx.send(count);
            }
        }
        tail = end.min(MARKER.len() - 1);
        buffer.copy_within(end - tail..end, 0);
    }
}

async fn start_hola(data_dir: &str, region: &str) -> Result<Arc<dyn Dialer>, String> {
    let binary = crate::addons::helper(std::path::Path::new(data_dir), config::HOLA)
        .ok_or_else(|| "در بخش افزودن خروجی، افزونهٔ Hola را نصب کنید".to_string())?;
    let l = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let addr = l.local_addr().map_err(|e| e.to_string())?.to_string();
    drop(l);
    let mut cmd = tokio::process::Command::new(&binary);
    cmd.arg("-country")
        .arg(region.to_lowercase())
        .arg("-proxy-type")
        .arg("direct")
        .arg("-bind-address")
        .arg(&addr)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|_| "اجرای hola-proxy ممکن نشد؛ مجوز اجرای برنامه را بررسی کنید".to_string())?;
    let (tx, restrictions) = tokio::sync::watch::channel(0);
    let diagnostics = tokio::spawn(hola_diagnostics(child.stderr.take().unwrap(), tx));
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    loop {
        if child.try_wait().ok().flatten().is_some() {
            let _ = tokio::time::timeout(Duration::from_secs(1), diagnostics).await;
            return Err(if *restrictions.borrow() > 0 {
                HOLA_LIMIT.into()
            } else {
                "برنامهٔ Hola متوقف شد".into()
            });
        }
        // Allow one fallback attempt before stopping repeated bootstrap requests.
        let expired = tokio::time::Instant::now() >= deadline;
        let bans = *restrictions.borrow();
        if bans >= 2 || expired {
            let _ = child.kill().await;
            return Err(if bans > 0 {
                HOLA_LIMIT.into()
            } else {
                "زمان راه‌اندازی Hola تمام شد؛ دسترسی به سرویس و کشور انتخابی را بررسی کنید".into()
            });
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        if matches!(
            tokio::time::timeout(Duration::from_millis(200), TcpStream::connect(&addr)).await,
            Ok(Ok(_))
        ) {
            break;
        }
    }
    let child = Arc::new(Mutex::new(Some(child)));
    {
        let child = child.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                let mut g = child.lock().unwrap();
                let Some(c) = g.as_mut() else { break };
                if !matches!(c.try_wait(), Ok(None)) {
                    g.take();
                    break;
                }
            }
        });
    }
    Ok(Arc::new(HolaClient {
        proxy: HttpProxy {
            addr,
            user: String::new(),
            pass: String::new(),
        },
        child,
    }))
}

// ---------------------------------------------------------------- ssh

type SshHandle = russh::client::Handle<SshHandler>;

struct SshHandler {
    host_key: Arc<Mutex<String>>,
    mismatch: Arc<AtomicBool>,
    on_host_key: Option<HostKeyFn>,
}

impl russh::client::Handler for SshHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let got = match server_public_key.public_key().to_bytes() {
            Ok(b) => b64(&b),
            Err(_) => return Ok(false),
        };
        let mut hk = self.host_key.lock().unwrap();
        if hk.is_empty() {
            *hk = got.clone();
            drop(hk);
            if let Some(cb) = self.on_host_key.clone() {
                tokio::task::spawn_blocking(move || cb(got));
            }
            Ok(true)
        } else if *hk != got {
            self.mismatch.store(true, Ordering::SeqCst);
            Ok(false)
        } else {
            Ok(true)
        }
    }
}

struct SshState {
    client: Option<Arc<SshHandle>>,
}

struct SshExit {
    addr: String,
    user: String,
    pass: String,
    key: String,
    host_key: Arc<Mutex<String>>,
    on_host_key: Option<HostKeyFn>,
    state: Arc<Mutex<SshState>>,
}

impl SshExit {
    fn new(
        addr: &str,
        user: &str,
        pass: &str,
        key: &str,
        host_key: &str,
        on_host_key: Option<HostKeyFn>,
    ) -> Arc<Self> {
        Arc::new(SshExit {
            addr: addr.to_string(),
            user: user.to_string(),
            pass: pass.to_string(),
            key: key.to_string(),
            host_key: Arc::new(Mutex::new(host_key.to_string())),
            on_host_key,
            state: Arc::new(Mutex::new(SshState { client: None })),
        })
    }

    fn clear_if(&self, c: &Arc<SshHandle>) {
        let mut st = self.state.lock().unwrap();
        if st
            .client
            .as_ref()
            .map(|x| Arc::ptr_eq(x, c))
            .unwrap_or(false)
        {
            st.client = None;
        }
    }

    async fn connect(&self) -> io::Result<Arc<SshHandle>> {
        {
            let st = self.state.lock().unwrap();
            if let Some(c) = st.client.as_ref() {
                if !c.is_closed() {
                    return Ok(c.clone());
                }
            }
        }
        let mut auth_key = None;
        if !self.key.is_empty() {
            match russh::keys::decode_secret_key(&self.key, None) {
                Ok(k) => auth_key = Some(k),
                Err(e) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("SSH key: {}", e),
                    ))
                }
            }
        }
        let mismatch = Arc::new(AtomicBool::new(false));
        let handler = SshHandler {
            host_key: self.host_key.clone(),
            mismatch: mismatch.clone(),
            on_host_key: self.on_host_key.clone(),
        };
        let stream = TcpStream::connect(&self.addr).await?;
        let _ = stream.set_nodelay(true);
        let config = Arc::new(russh::client::Config::default());
        let mut handle = match russh::client::connect_stream(config, stream, handler).await {
            Ok(h) => h,
            Err(e) => {
                if mismatch.load(Ordering::SeqCst) {
                    return Err(other("the server's SSH key changed; remove and add this exit again if that's expected"));
                }
                return Err(other(e.to_string()));
            }
        };
        let mut ok = false;
        if let Some(key) = auth_key {
            let hash = if key.algorithm().is_rsa() {
                match handle.best_supported_rsa_hash().await {
                    Ok(Some(h)) => h,
                    _ => None,
                }
            } else {
                None
            };
            let key = russh::keys::PrivateKeyWithHashAlg::new(Arc::new(key), hash);
            match handle.authenticate_publickey(self.user.clone(), key).await {
                Ok(r) if r.success() => ok = true,
                Ok(_) => {}
                Err(e) => return Err(other(e.to_string())),
            }
        }
        if !ok && !self.pass.is_empty() {
            match handle
                .authenticate_password(self.user.clone(), self.pass.clone())
                .await
            {
                Ok(r) if r.success() => ok = true,
                Ok(_) => {}
                Err(e) => return Err(other(e.to_string())),
            }
        }
        if !ok {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "ssh: unable to authenticate, attempted methods [none publickey password], no supported methods remain",
            ));
        }
        let handle = Arc::new(handle);
        {
            let mut st = self.state.lock().unwrap();
            let _ = st.client.replace(handle.clone());
        }
        // Clear the cached client once the connection dies.
        {
            let weak = Arc::downgrade(&handle);
            let state = self.state.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    let Some(h) = weak.upgrade() else { break };
                    let same = {
                        let st = state.lock().unwrap();
                        st.client
                            .as_ref()
                            .map(|c| Arc::ptr_eq(c, &h))
                            .unwrap_or(false)
                    };
                    if !same {
                        break;
                    }
                    if h.is_closed() {
                        let mut st = state.lock().unwrap();
                        if st
                            .client
                            .as_ref()
                            .map(|c| Arc::ptr_eq(c, &h))
                            .unwrap_or(false)
                        {
                            st.client = None;
                        }
                        break;
                    }
                }
            });
        }
        // Keep the connection alive through NATs and idle timeouts.
        {
            let weak = Arc::downgrade(&handle);
            let state = self.state.clone();
            tokio::spawn(async move {
                let mut t = tokio::time::interval(Duration::from_secs(30));
                t.tick().await;
                loop {
                    t.tick().await;
                    let Some(h) = weak.upgrade() else { break };
                    let same = {
                        let st = state.lock().unwrap();
                        st.client
                            .as_ref()
                            .map(|c| Arc::ptr_eq(c, &h))
                            .unwrap_or(false)
                    };
                    if !same {
                        break;
                    }
                    if h.send_keepalive(true).await.is_err() {
                        let _ = h
                            .disconnect(russh::Disconnect::ByApplication, "", "en")
                            .await;
                        let mut st = state.lock().unwrap();
                        if st
                            .client
                            .as_ref()
                            .map(|c| Arc::ptr_eq(c, &h))
                            .unwrap_or(false)
                        {
                            st.client = None;
                        }
                        break;
                    }
                }
            });
        }
        Ok(handle)
    }
}

#[async_trait]
impl Dialer for SshExit {
    async fn dial(&self, _network: &str, addr: &str) -> io::Result<BoxStream> {
        let (host, port) = config::split_host_port(addr)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let port: u32 = port
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid port"))?;
        for _try in 0..2 {
            let c = match tokio::time::timeout(Duration::from_secs(20), self.connect()).await {
                Ok(Ok(c)) => c,
                Ok(Err(e)) => return Err(e),
                Err(_) => return Err(timed_out()),
            };
            match c
                .channel_open_direct_tcpip(host.clone(), port, "127.0.0.1", 0)
                .await
            {
                Ok(ch) => return Ok(Box::new(ch.into_stream())),
                Err(e) => {
                    if matches!(e, russh::Error::ChannelOpenFailure(_)) {
                        return Err(other(e.to_string()));
                    }
                    // A dead connection: drop it and try once more on a fresh one.
                    self.clear_if(&c);
                }
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "SSH connection lost",
        ))
    }

    fn close(&self) {
        let c = {
            let mut st = self.state.lock().unwrap();
            st.client.take()
        };
        if let Some(c) = c {
            if let Ok(h) = tokio::runtime::Handle::try_current() {
                h.spawn(async move {
                    let _ = c
                        .disconnect(russh::Disconnect::ByApplication, "", "en")
                        .await;
                });
            }
        }
    }
}
