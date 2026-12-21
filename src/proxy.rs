use crate::{config::Config, engine::Engine, policy::Query};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    time::timeout,
};

#[derive(Clone)]
struct Port {
    id: String,
    limit:Option<Arc<tokio::sync::Semaphore>>,
    user: String,
    pass: String,
}
#[derive(Default)]
pub struct Group {
    tasks: Vec<tokio::task::JoinHandle<()>>,
    pub count: Arc<AtomicUsize>,
}
pub(crate) struct BoundPorts(Vec<(TcpListener, Port)>);
struct Session(Arc<AtomicUsize>);
impl Drop for Session {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}
impl Group {
    pub(crate) async fn bind_local(l:&crate::policy::Listener)->io::Result<BoundPorts>{
        if l.listen!="127.0.0.1" || !l.user.is_empty() || !l.pass.is_empty() || l.profile.lane.is_empty(){
            return Err(bad());
        }
        let socket=TcpListener::bind(("127.0.0.1",l.port as u16)).await?;
        Ok(BoundPorts(vec![(socket,Port{id:l.id.clone(),user:String::new(),pass:String::new(),limit:None})]))
    }
    pub async fn restart(&mut self, c: &Config, e: Arc<Engine>) -> io::Result<()> {
        let ports = self.bind(c).await?;
        e.ledger.lanes(&c.network);
        self.serve(ports, e);
        Ok(())
    }

    pub(crate) async fn bind(&mut self, c: &Config) -> io::Result<BoundPorts> {
        for task in self.tasks.drain(..) {
            task.abort();
            let _ = task.await;
        }
        let p = &c.proxy;
        let mut bound = vec![];
        for (id, host, port, user, pass) in
            std::iter::once(("", &p.listen, p.port, &p.user, &p.pass)).chain(
                c.network
                    .extra
                    .iter()
                    .map(|x| (x.id.as_str(), &x.listen, x.port, &x.user, &x.pass)),
            )
        {
            let l = TcpListener::bind((host.as_str(), port as u16)).await?;
            bound.push((
                l,
                Port {
                    id: id.into(),
                    limit:c.network.extra.iter().find(|l|l.id==id && !l.profile.lane.is_empty() && l.profile.max_connections>0)
                        .map(|l|Arc::new(tokio::sync::Semaphore::new(l.profile.max_connections as usize))),
                    user: user.clone(),
                    pass: pass.clone(),
                },
            ));
        }
        Ok(BoundPorts(bound))
    }

    pub(crate) fn serve(&mut self, ports: BoundPorts, e: Arc<Engine>) {
        for (l, p) in ports.0 {
            let (e, n) = (e.clone(), self.count.clone());
            self.tasks.push(tokio::spawn(async move {
                loop {
                    let Ok((s, _)) = l.accept().await else {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    };
                    let permit=if let Some(limit)=&p.limit{
                        let Ok(permit)=limit.clone().try_acquire_owned() else{e.monitor.blocked(&p.id);continue};
                        Some(permit)
                    }else{None};
                    let (e, p, g) = (e.clone(), p.clone(), Session(n.clone()));
                    n.fetch_add(1, Ordering::Relaxed);
                    tokio::spawn(async move {
                        let _guard = g;
                        let _permit=permit;
                        let _ = handle(s, p, e).await;
                    });
                }
            }));
        }
    }
}
fn bad() -> io::Error {
    io::Error::other("bad proxy request")
}
async fn field(r: &mut (impl AsyncRead + Unpin)) -> io::Result<Vec<u8>> {
    let mut v = vec![0; r.read_u8().await? as usize];
    r.read_exact(&mut v).await?;
    Ok(v)
}
async fn address(r: &mut (impl AsyncRead + Unpin)) -> io::Result<(String, i64)> {
    let h = match r.read_u8().await? {
        1 => std::net::Ipv4Addr::from(r.read_u32().await?).to_string(),
        4 => std::net::Ipv6Addr::from(r.read_u128().await?).to_string(),
        3 => String::from_utf8(field(r).await?).map_err(|_| bad())?,
        _ => return Err(bad()),
    };
    Ok((h, r.read_u16().await?.into()))
}
enum Request {
    Udp,
    Tunnel(Query, bool),
    Forward(Query, Vec<u8>),
}
async fn handshake(s: &mut TcpStream, p: Port) -> io::Result<Request> {
    let mut q = Query {
        listener: p.id,
        network: "tcp".into(),
        ..Default::default()
    };
    let first = s.read_u8().await?;
    if first == 5 {
        let method = if p.user.is_empty() { 0 } else { 2 };
        if !field(s).await?.contains(&method) {
            s.write_all(&[5, 255]).await?;
            return Err(bad());
        }
        s.write_all(&[5, method]).await?;
        if method == 2 {
            if s.read_u8().await? != 1 {
                return Err(bad());
            }
            let (u, v) = (field(s).await?, field(s).await?);
            if u != p.user.as_bytes() || v != p.pass.as_bytes() {
                s.write_all(&[1, 1]).await?;
                return Err(bad());
            }
            s.write_all(&[1, 0]).await?;
        }
        if s.read_u8().await? != 5 {
            return Err(bad());
        }
        let cmd = s.read_u8().await?;
        if s.read_u8().await? != 0 {
            return Err(bad());
        }
        (q.host, q.port) = address(s).await?;
        return match cmd {
            1 => Ok(Request::Tunnel(q, true)),
            3 => Ok(Request::Udp),
            _ => Err(bad()),
        };
    }
    let mut bytes = vec![first];
    while !bytes.ends_with(b"\r\n\r\n") {
        if bytes.len() >= 32768 {
            return Err(bad());
        }
        bytes.push(s.read_u8().await?);
    }
    let mut lines = std::str::from_utf8(&bytes).map_err(|_| bad())?.lines();
    let mut words = lines.next().ok_or_else(bad)?.split_whitespace();
    let method = words.next().ok_or_else(bad)?;
    let uri = words.next().ok_or_else(bad)?;
    let mut auth = p.user.is_empty();
    let mut headers = String::new();
    for line in lines.filter(|l| !l.is_empty()) {
        let (k, v) = line.split_once(':').ok_or_else(bad)?;
        match k.trim().to_ascii_lowercase().as_str() {
            "proxy-authorization" => {
                auth |= v.trim()
                    == format!(
                        "Basic {}",
                        STANDARD.encode(format!("{}:{}", p.user, p.pass))
                    )
            }
            "connection" | "proxy-connection" | "host" => (),
            _ => headers.push_str(&format!("{line}\r\n")),
        }
    }
    if !auth {
        s.write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"DARVAZEH\"\r\nContent-Length: 0\r\n\r\n").await?;
        return Err(bad());
    }
    if method == "CONNECT" {
        let a = uri
            .parse::<axum::http::uri::Authority>()
            .map_err(|_| bad())?;
        q.host = a.host().trim_matches(['[', ']']).into();
        q.port = a.port_u16().unwrap_or(443).into();
        return Ok(Request::Tunnel(q, false));
    }
    let u = uri.parse::<axum::http::Uri>().map_err(|_| bad())?;
    let a = u.authority().ok_or_else(bad)?;
    if u.scheme_str() != Some("http") || a.as_str().contains('@') {
        return Err(bad());
    }
    q.host = a.host().trim_matches(['[', ']']).into();
    q.port = a.port_u16().unwrap_or(80).into();
    let path = u.path_and_query().map_or("/", |v| v.as_str());
    Ok(Request::Forward(
        q,
        format!("{method} {path} HTTP/1.1\r\nHost: {a}\r\n{headers}Connection: close\r\n\r\n")
            .into_bytes(),
    ))
}
fn hint(mut b: &[u8]) -> Option<String> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (v, rest) = b.split_at_checked(n)?;
        *b = rest;
        Some(v)
    }
    fn block<'a>(b: &mut &'a [u8]) -> Option<&'a [u8]> {
        let len = take(b, 2)?;
        take(b, u16::from_be_bytes([len[0], len[1]]) as usize)
    }
    if b.first() != Some(&22) {
        return std::str::from_utf8(b)
            .ok()?
            .lines()
            .take_while(|l| !l.is_empty())
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case("host")
                    .then(|| v.trim().split(':').next().unwrap_or("").to_owned())
            });
    }
    if take(&mut b, 43)?[5] != 1 {
        return None;
    }
    let n = take(&mut b, 1)?[0];
    take(&mut b, n.into())?;
    block(&mut b)?;
    let n = take(&mut b, 1)?[0];
    take(&mut b, n.into())?;
    let mut ext = block(&mut b)?;
    while !ext.is_empty() {
        let kind = take(&mut ext, 2)?;
        let mut data = block(&mut ext)?;
        if kind == [0, 0] && take(&mut data, 3)?[2] == 0 {
            return Some(std::str::from_utf8(block(&mut data)?).ok()?.into());
        }
    }
    None
}
async fn handle(mut s: TcpStream, p: Port, e: Arc<Engine>) -> io::Result<()> {
    let req = timeout(Duration::from_secs(15), handshake(&mut s, p.clone())).await??;
    let (mut q, mut prefix) = match req {
        Request::Udp => return associate(s, p.id, e).await,
        Request::Forward(q, b) => (q, b),
        Request::Tunnel(q, socks) => {
            let success: &[u8] = if socks {
                &[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]
            } else {
                b"HTTP/1.1 200 Connection Established\r\n\r\n"
            };
            if q.host.parse::<IpAddr>().is_err() && !e.sniff_torrent(&p.id) {
                let changed = e.route_change(&q);
                match timeout(Duration::from_secs(25), e.connect(&q)).await {
                    Ok(Ok(mut out)) => {
                        s.write_all(success).await?;
                        tokio::select! {
                            biased;
                            _ = changed => (),
                            result = relay(&mut s, &mut out) => { result?; }
                        }
                    }
                    _ => {
                        s.write_all(if socks {
                            &[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]
                        } else {
                            b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n"
                        })
                        .await?
                    }
                }
                return Ok(());
            }
            s.write_all(success).await?;
            (q, vec![])
        }
    };
    if prefix.is_empty() {
        let _ = timeout(Duration::from_millis(750), async {
            let mut buf = [0; 4096];
            while prefix.len() < 16384 {
                let n = s.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                prefix.extend_from_slice(&buf[..n]);
                let complete = match prefix[0] {
                    22 => prefix.len() >= 5 && prefix.len() >= 5 + u16::from_be_bytes([prefix[3], prefix[4]]) as usize,
                    19 => prefix.len() >= 20,
                    b'A'..=b'Z' => prefix.windows(4).any(|b| b == b"\r\n\r\n"),
                    _ => true,
                };
                if complete {
                    break;
                }
            }
            Ok::<(), io::Error>(())
        })
        .await;
        q.torrent = prefix.starts_with(b"\x13BitTorrent protocol");
        if q.host.parse::<IpAddr>().is_ok() {
            q.hint = hint(&prefix).unwrap_or_default()
        }
    }
    tokio::select! {
        biased;
        _ = e.route_change(&q) => Ok(()),
        result = async {
            let mut out = timeout(Duration::from_secs(25), e.connect(&q)).await??;
            out.write_all(&prefix).await?;
            relay(&mut s, &mut out).await?;
            Ok(())
        } => result,
    }
}

async fn relay(s: &mut TcpStream, out: &mut crate::stream::BoxStream) -> io::Result<(u64,u64)> {
    // Bound per-connection memory under load while amortizing large reads.
    tokio::io::copy_bidirectional_with_sizes(s, out, 16 * 1024, 64 * 1024).await
}
fn quic_initial(data:&[u8])->bool{
    if data.len()<1200 || data[0]&0xc0!=0xc0 {return false}
    let version=u32::from_be_bytes(data[1..5].try_into().unwrap());
    let cid=data[5] as usize;
    matches!((version,data[0]&0x30),(1,0)|(0x6b3343cf,0x10))
        && (8..=20).contains(&cid) && data[6+cid]<=20
}

async fn associate(mut s: TcpStream, id: String, e: Arc<Engine>) -> io::Result<()> {
    let peer = s.peer_addr()?.ip();
    let sock = Arc::new(UdpSocket::bind(SocketAddr::new(s.local_addr()?.ip(), 0)).await?);
    let a = sock.local_addr()?;
    let mut reply = vec![5, 0, 0];
    match a.ip() {
        IpAddr::V4(v) => {
            reply.push(1);
            reply.extend(v.octets())
        }
        IpAddr::V6(v) => {
            reply.push(4);
            reply.extend(v.octets())
        }
    }
    reply.extend(a.port().to_be_bytes());
    s.write_all(&reply).await?;
    let mut buf = vec![0; 65535];
    let mut client = None;
    let mut jobs = tokio::task::JoinSet::new();
    let mut flows = std::collections::HashMap::<Query, tokio::sync::mpsc::Sender<Vec<u8>>>::new();
    loop {
        let (n, src) = tokio::select! {_=s.read_u8()=>return Ok(()),r=sock.recv_from(&mut buf)=>r?,Some(_)=jobs.join_next()=>continue};
        if src.ip() != peer || client.is_some_and(|v| v != src) || !buf[..n].starts_with(&[0, 0, 0])
        {
            continue;
        }
        let mut data = &buf[3..n];
        let Ok((host, port)) = address(&mut data).await else {
            continue;
        };
        client = Some(src);
        let q = Query {
            host,
            port,
            listener: id.clone(),
            network: "udp".into(),
            ..Default::default()
        };
        let initial=quic_initial(data);
        if initial && !e.udp_allowed(&q,true){continue}
        if let Some(tx) = flows.get(&q) {
            if !tx.is_closed() {
                let _ = tx.try_send(data.to_vec());
                continue;
            }
        }
        if !initial && !e.udp_allowed(&q,false){continue}
        flows.retain(|_, tx| !tx.is_closed());
        if flows.len() >= 64 {
            continue;
        }
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let _ = tx.try_send(data.to_vec());
        flows.insert(q.clone(), tx);
        let start = n - data.len();
        let (e, sock, mut pkt) = (e.clone(), sock.clone(), buf[..start].to_vec());
        jobs.spawn(async move {
            let changed = e.route_change(&q);
            tokio::pin!(changed);
            let Ok(Ok(mut conn))=timeout(Duration::from_secs(20),e.connect(&q)).await else{return};
            pkt.resize(65535,0);
            loop{
                tokio::select!{
                    biased;
                    _=&mut changed=>break,
                    _=tokio::time::sleep(Duration::from_secs(60))=>break,
                    b=rx.recv()=>{
                        let Some(b)=b else{break};
                        if !matches!(timeout(Duration::from_secs(10),conn.write_all(&b)).await,Ok(Ok(()))){break}
                    }
                    r=conn.read(&mut pkt[start..])=>{
                        let Ok(n)=r else{break};
                        if n==0||sock.send_to(&pkt[..start+n],src).await.is_err(){break}
                    }
                }
            }
        });
    }
}
