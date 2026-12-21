// A small HTTP/1.1 client over any Dialer (plain or TLS), enough for the
// probes, the Cloudflare trace, Opera and the WARP API.
use crate::stream::{BoxStream, Dialer};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::TlsConnector;

#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub final_url: String,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> &str {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    }

    pub fn status(&self) -> String {
        if self.status_text.is_empty() {
            self.status.to_string()
        } else {
            format!("{} {}", self.status, self.status_text)
        }
    }

    pub fn location(&self) -> String {
        format!("{} {}", self.header("location"), self.final_url)
    }
}

#[derive(Clone, Debug)]
pub struct Url {
    pub tls: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}

pub fn parse_url(url: &str) -> Result<Url, String> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(format!("unsupported URL: {}", url));
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = if let Some(r) = authority.strip_prefix('[') {
        let end = r.find(']').ok_or("bad IPv6 host")?;
        let host = r[..end].to_string();
        let after = &r[end + 1..];
        let port = match after.strip_prefix(':') {
            Some(p) => p.parse::<u16>().map_err(|_| "bad port".to_string())?,
            None => {
                if tls {
                    443
                } else {
                    80
                }
            }
        };
        (host, port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        let p = p.parse::<u16>().map_err(|_| "bad port".to_string())?;
        (h.to_string(), p)
    } else {
        (authority.to_string(), if tls { 443 } else { 80 })
    };
    Ok(Url {
        tls,
        host,
        port,
        path,
    })
}

fn host_header(u: &Url) -> String {
    let h = if u.host.contains(':') {
        format!("[{}]", u.host)
    } else {
        u.host.clone()
    };
    let default = if u.tls { 443 } else { 80 };
    if u.port == default {
        h
    } else {
        format!("{}:{}", h, u.port)
    }
}

async fn connect(
    url: &Url,
    dial: &dyn Dialer,
    tls: &Arc<rustls::ClientConfig>,
) -> std::io::Result<BoxStream> {
    let addr = crate::config::join_host_port(&url.host, &url.port.to_string());
    let raw = dial.dial("tcp", &addr).await?;
    if !url.tls {
        return Ok(raw);
    }
    let name = rustls::pki_types::ServerName::try_from(url.host.clone())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad server name"))?;
    let connector = TlsConnector::from(tls.clone());
    let s = connector.connect(name, raw).await?;
    Ok(Box::new(s))
}

fn find_header_end(b: &[u8]) -> Option<usize> {
    b.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}


fn decode_chunked(mut data: &[u8],limit:usize) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let end = data
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "bad chunk"))?;
        let line = String::from_utf8_lossy(&data[..end]);
        let size_s = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_s, 16)
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad chunk size"))?;
        data = &data[end + 2..];
        if size == 0 {
            break;
        }
        let remaining=limit-out.len();
        if remaining<=size && data.len()>=remaining {
            out.extend_from_slice(&data[..remaining]);
            break;
        }
        if data.len() < size {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "truncated chunk",
            ));
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    Ok(out)
}

async fn read_response(
    stream: &mut BoxStream,
    method: &str,
    max_body: usize,
    init: Vec<u8>,
) -> std::io::Result<(u16, String, Vec<(String, String)>, Vec<u8>)> {
    let mut buf = init;
    let mut tmp = [0u8; 8192];
    let head_end = loop {
        if let Some(i) = find_header_end(&buf) {
            break i;
        }
        if buf.len() > 256 * 1024 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "headers too large",
            ));
        }
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "connection closed",
            ));
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end - 4]).to_string();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let mut sp = status_line.splitn(3, ' ');
    let _version = sp.next().unwrap_or("");
    let status: u16 = sp.next().unwrap_or("0").parse().unwrap_or(0);
    let status_text = sp.next().unwrap_or("").to_string();
    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let mut body = buf[head_end..].to_vec();
    let get = |name: &str| -> Option<String> {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let te = get("transfer-encoding").unwrap_or_default().to_lowercase();
    let no_body = method.eq_ignore_ascii_case("HEAD")
        || status == 204
        || status == 304
        || (100..200).contains(&status);
    if no_body {
        return Ok((status, status_text, headers, Vec::new()));
    }
    if te.split(',').any(|x| x.trim() == "chunked") {
        // Stop at the requested decoded prefix, including mid-chunk.
        let mut check_at=max_body;
        loop {
            if body.len()>=check_at || body.ends_with(b"0\r\n\r\n") {
                match decode_chunked(&body,max_body) {
                    Ok(bytes)=>return Ok((status,status_text,headers,bytes)),
                    Err(e) if e.kind()==std::io::ErrorKind::UnexpectedEof=>{
                        check_at=body.len().saturating_add(8192);
                    }
                    Err(e)=>return Err(e),
                }
            }
            let n = stream.read(&mut tmp).await?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
            if body[body.len().saturating_sub(n+4)..].windows(5).any(|w|w==b"0\r\n\r\n"){
                check_at=body.len();
            }
            if body.len() > max_body + 1024 * 1024 {
                break;
            }
        }
        let decoded = decode_chunked(&body,max_body)?;
        body = decoded;
    } else if let Some(len) = get("content-length").and_then(|v| v.parse::<usize>().ok()) {
        let want = len.min(max_body);
        while body.len() < want {
            let n = stream.read(&mut tmp).await?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body.truncate(want);
    } else {
        while body.len() < max_body {
            let n = stream.read(&mut tmp).await?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body.truncate(max_body);
    }
    if body.len() > max_body {
        body.truncate(max_body);
    }
    Ok((status, status_text, headers, body))
}

fn resolve_location(base: &Url, loc: &str) -> Option<String> {
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return Some(loc.to_string());
    }
    let scheme = if base.tls { "https" } else { "http" };
    let authority = host_header(base);
    if loc.starts_with("//") {
        return Some(format!("{}:{}", scheme, loc));
    }
    if loc.starts_with('/') {
        return Some(format!("{}://{}{}", scheme, authority, loc));
    }
    if loc.is_empty() {
        return None;
    }
    let path = base.path.split('?').next().unwrap_or("/");
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "/",
    };
    Some(format!("{}://{}{}{}", scheme, authority, dir, loc))
}

/// Performs a request. `dial` carries the traffic; redirects are followed
/// when `follow` is set (up to 10).
#[allow(clippy::too_many_arguments)]
pub async fn request(
    dial: &dyn Dialer,
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<Vec<u8>>,
    follow: bool,
    timeout: Duration,
    max_body: usize,
    tls: Arc<rustls::ClientConfig>,
) -> std::io::Result<HttpResponse> {
    let fut = async {
        let mut method = method.to_string();
        let mut url_s = url.to_string();
        let mut body = body;
        let mut origin_url = url.to_string();
        for _ in 0..11 {
            let parsed = parse_url(&url_s)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
            let mut stream = connect(&parsed, dial, &tls).await?;
            let mut req = format!(
                "{} {} HTTP/1.1\r\nHost: {}\r\n",
                method,
                parsed.path,
                host_header(&parsed)
            );
            let mut has_conn = false;
            let mut has_accept = false;
            for (k, v) in headers {
                if k.eq_ignore_ascii_case("connection") {
                    has_conn = true;
                }
                if k.eq_ignore_ascii_case("accept") {
                    has_accept = true;
                }
                req.push_str(&format!("{}: {}\r\n", k, v));
            }
            let _ = has_accept;
            if !has_conn {
                req.push_str("Connection: close\r\n");
            }
            let mut send_body = None;
            if let Some(b) = body.as_ref() {
                if !b.is_empty() || method == "POST" || method == "PUT" {
                    req.push_str(&format!("Content-Length: {}\r\n", b.len()));
                    send_body = Some(b.clone());
                }
            }
            req.push_str("\r\n");
            stream.write_all(req.as_bytes()).await?;
            if let Some(b) = send_body {
                stream.write_all(&b).await?;
            }
            stream.flush().await?;
            let (status, status_text, resp_headers, resp_body) =
                read_response(&mut stream, &method, max_body, Vec::new()).await?;
            let resp = HttpResponse {
                status,
                status_text,
                headers: resp_headers,
                body: resp_body,
                final_url: url_s.clone(),
            };
            if follow && matches!(status, 301 | 302 | 303 | 307 | 308) {
                let loc = resp.header("location").to_string();
                if !loc.is_empty() {
                    if let Some(next) = resolve_location(&parsed, &loc) {
                        if status == 303 || ((status == 301 || status == 302) && method == "POST") {
                            method = "GET".to_string();
                            body = None;
                        }
                        url_s = next;
                        origin_url = url_s.clone();
                        continue;
                    }
                }
            }
            let _ = origin_url;
            return Ok(resp);
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            "too many redirects",
        ))
    };
    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out"))?
}

/// Shortens common dial errors the way the panel shows them.
pub fn short_err(err: &std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::TimedOut {
        return "timed out".into();
    }
    let mut s = err.to_string();
    // Strip anyhow/reqwest style context prefixes down to the last ": ".
    if s.len() > 120 {
        if let Some(i) = s.rfind(": ") {
            s = s[i + 2..].to_string();
        }
    }
    s
}
