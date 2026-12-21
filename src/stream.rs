// Shared connection abstractions: every exit is a Dialer that returns a
// bidirectional byte stream (SOCKS-style, for both TCP and connected UDP).
use async_trait::async_trait;
use std::io;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};

pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

pub type BoxStream = Box<dyn Stream>;

#[async_trait]
pub trait Dialer: Send + Sync {
    fn last_handshake(&self)->Option<i64>{None}
    fn peer_endpoint(&self)->Option<std::net::SocketAddr>{None}
    fn tunnel_responded_since(&self,_since:i64)->bool{false}
    fn uses_tunnel_dns(&self) -> bool { false }
    async fn tunnel_dns(&self, _host:&str) -> io::Result<std::net::IpAddr> {
        Err(io::ErrorKind::Unsupported.into())
    }
    async fn dial(&self, network: &str, addr: &str) -> io::Result<BoxStream>;
    fn close(&self);

    fn stopped(&self) -> bool {
        false
    }

    /// Slow exits can wait for their first tunnel before being tested.
    async fn wait_ready(&self, _timeout: Duration) -> bool {
        true
    }
}

/// Wraps a UDP socket so it looks like a stream of datagrams (one read =
/// one packet, one write = one packet), which is what SOCKS5 UDP needs.
pub struct ConnectedUdp {
    sock: tokio::net::UdpSocket,
}


impl ConnectedUdp {
    pub fn new(sock: tokio::net::UdpSocket) -> Self {
        ConnectedUdp { sock }
    }
}

impl AsyncRead for ConnectedUdp {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        self.sock.poll_recv(cx, buf)
    }
}

impl AsyncWrite for ConnectedUdp {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<io::Result<usize>> {
        match self.sock.poll_send(cx, buf) {
            std::task::Poll::Ready(Ok(n)) => std::task::Poll::Ready(Ok(n)),
            std::task::Poll::Ready(Err(e)) => std::task::Poll::Ready(Err(e)),
            std::task::Poll::Pending => std::task::Poll::Pending,
        }
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
}

/// Installs the ring crypto provider once for rustls.
pub fn init_crypto() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

pub fn provider() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    init_crypto();
    rustls::crypto::CryptoProvider::get_default().expect("TLS provider installed").clone()
}

pub fn tls_config() -> rustls::ClientConfig {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    rustls::ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions().expect("TLS versions supported")
        .with_root_certificates(roots)
        .with_no_client_auth()
}
