use crate::stream::{BoxStream, Dialer};
use async_trait::async_trait;
use serde::Deserialize;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Notify;

pub const COUNTRIES: &[&str] = &[
    "", "AT", "AU", "BE", "BG", "CA", "CH", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GB", "HR",
    "HU", "IE", "IN", "IT", "JP", "LV", "NL", "NO", "PL", "PT", "RO", "RS", "SE", "SG", "SK", "US",
];

const SIGNATURE_KEY: &str = "MIICIDANBgkqhkiG9w0BAQEFAAOCAg0AMIICCAKCAgEAt7Ls+/39r+T6zNW7GiVpJfzq/xvL9SBH5rIFnk0RXYEYavax3WS6HOD35eTAqn8AniOwiH+DOkvgSKF2caqk/y1dfq47Pdymtwzp9ikpB1C5OfAysXzBiwVJlCdajBKvBZDerV1cMvRzCKvKwRmvDmHgphQQ7WfXIGbRbmmk6opMBh3roE42KcotLFtqp0RRwLtcBRNtCdsrVsjiI1Lqz/lH+T61sGjSjQ3CHMuZYSQJZo/KrvzgQXpkaCTdbObxHqb6/+i1qaVOfEsvjoiyzTxJADvSytVtcTjijhPEV6XskJVHE1Zgl+7rATr/pDQkw6DPCNBS1+Y6fy7GstZALQXwEDN/qhQI9kWkHijT8ns+i1vGg00Mk/6J75arLhqcodWsdeG/M/moWgqQAnlZAGVtJI1OgeF5fsPpXu4kctOfuZlGjVZXQNW34aOzm8r8S0eVZitPlbhcPiR4gT/aSMz/wd8lZlzZYsje/Jr8u/YtlwjjreZrGRmG8KMOzukV3lLmMppXFMvl4bxv6YFEmIuTsOhbLTwFgh7KYNjodLj/LsqRVfwz31PgWQFTEPICV7GCvgVlPRxnofqKSjgTWI4mxDhBpVcATvaoBl1L/6WLbFvBsoAUBItWwctO2xalKxF5szhGm8lccoc5MZr8kfE0uxMgsxz4er68iCID+rsCAQM=";
const SERVER_LIST_URL: &str =
    "https://s3.amazonaws.com//psiphon/web/mjr4-p23r-puwl/server_list_compressed";

struct Inner {
    ready: bool,
    port: u16,
    last_err: String,
    stopped: bool,
}

pub struct Client {
    country: String,
    dir: PathBuf,
    inner: Arc<Mutex<Inner>>,
    stop: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

pub async fn start(data_dir: &str, id: &str, country: &str) -> Result<Arc<dyn Dialer>, String> {
    let bin = crate::addons::helper(Path::new(data_dir), crate::config::PSIPHON)
        .ok_or_else(|| "در بخش افزودن خروجی، افزونهٔ سایفون را نصب کنید".to_string())?
        .to_string_lossy()
        .into_owned();
    let dir = std::fs::canonicalize(data_dir)
        .unwrap_or_else(|_| PathBuf::from(data_dir))
        .join("psiphon")
        .join(id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let port = free_port().map_err(|e| e.to_string())?;
    let c = Arc::new(Client {
        country: country.to_string(),
        dir,
        inner: Arc::new(Mutex::new(Inner {
            ready: false,
            port,
            last_err: String::new(),
            stopped: false,
        })),
        stop: Arc::new(AtomicBool::new(false)),
        notify: Arc::new(Notify::new()),
    });
    let cc = c.clone();
    tokio::spawn(async move {
        cc.supervise(bin).await;
    });
    Ok(c)
}

fn free_port() -> io::Result<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(l.local_addr()?.port())
}

impl Client {
    async fn write_config(&self) -> Result<PathBuf, String> {
        let port = self.inner.lock().unwrap().port;
        let cfg = serde_json::json!({
            "PropagationChannelId": "FFFFFFFFFFFFFFFF",
            "SponsorId": "FFFFFFFFFFFFFFFF",
            "RemoteServerListUrl": SERVER_LIST_URL,
            "RemoteServerListSignaturePublicKey": SIGNATURE_KEY,
            "RemoteServerListDownloadFilename": "remote_server_list",
            "ClientPlatform": "Linux_DARVAZEH",
            "NetworkID": "darvazeh",
            "EgressRegion": self.country,
            "LocalSocksProxyPort": port,
            "DisableLocalHTTPProxy": true,
            "DataRootDirectory": self.dir.to_string_lossy(),
            "EmitDiagnosticNotices": false,
        });
        let p = self.dir.join("config.json");
        std::fs::write(
            &p,
            serde_json::to_vec_pretty(&cfg).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Ok(p)
    }

    async fn supervise(self: Arc<Self>, bin: String) {
        let mut backoff = Duration::from_secs(3);
        loop {
            if self.stop.load(Ordering::SeqCst) {
                return;
            }
            let started = Instant::now();
            let err = self.run_once(&bin).await.err();
            {
                let mut st = self.inner.lock().unwrap();
                st.ready = false;
                if let Some(e) = err {
                    st.last_err = e;
                }
                if st.stopped {
                    return;
                }
            }
            if self.stop.load(Ordering::SeqCst) {
                return;
            }
            if started.elapsed() > Duration::from_secs(60) {
                backoff = Duration::from_secs(3);
            } else {
                backoff = (backoff * 2).min(Duration::from_secs(120));
            }
            tokio::select! {
                _ = tokio::time::sleep(backoff) => {}
                _ = self.notify.notified() => { if self.stop.load(Ordering::SeqCst) { return; } }
            }
        }
    }

    async fn run_once(&self, bin: &str) -> Result<(), String> {
        let cfg = self.write_config().await?;
        let mut cmd = Command::new(bin);
        cmd.arg("-config")
            .arg(&cfg)
            .current_dir(&self.dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let stderr = child.stderr.take();
        if let Some(stderr) = stderr {
            let mut lines = BufReader::new(stderr).lines();
            loop {
                let line = tokio::select! {
                    _=self.notify.notified()=>{let _=child.kill().await;return Ok(())},
                    r=lines.next_line()=>match r{Ok(Some(v))=>v,_=>break}
                };
                if self.stop.load(Ordering::SeqCst) {
                    let _ = child.kill().await;
                    return Ok(());
                }
                if let Ok(n) = serde_json::from_str::<Notice>(&line) {
                    match n.notice_type.as_str() {
                        "Tunnels" => {
                            let count = n.data.get("count").and_then(|v| v.as_f64()).unwrap_or(0.0);
                            let mut st = self.inner.lock().unwrap();
                            st.ready = count > 0.0;
                            if st.ready {
                                st.last_err.clear();
                            }
                        }
                        "ListeningSocksProxyPort" => {
                            if let Some(p) = n.data.get("port").and_then(|v| v.as_u64()) {
                                self.inner.lock().unwrap().port = p as u16;
                            }
                        }
                        "Alert" | "Error" => {
                            if let Some(msg) = n.data.get("message").and_then(|v| v.as_str()) {
                                self.inner.lock().unwrap().last_err = msg.to_string();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        let status = tokio::select! {r=child.wait()=>r.map_err(|e|e.to_string())?,_=self.notify.notified()=>{let _=child.kill().await;return Ok(())}};
        if status.success() {
            Ok(())
        } else {
            Err(format!("psiphon exited: {}", status))
        }
    }
}

#[derive(Deserialize)]
struct Notice {
    #[serde(rename = "noticeType")]
    notice_type: String,
    #[serde(default)]
    data: HashMap<String, serde_json::Value>,
}

#[async_trait]
impl Dialer for Client {
    async fn dial(&self, _network: &str, addr: &str) -> io::Result<BoxStream> {
        let (ready, port, last) = {
            let st = self.inner.lock().unwrap();
            (st.ready, st.port, st.last_err.clone())
        };
        if !ready {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                if last.is_empty() {
                    "Psiphon is connecting".to_string()
                } else {
                    format!("Psiphon is connecting ({})", last)
                },
            ));
        }
        let target = tokio::time::timeout(
            Duration::from_secs(15),
            tokio_socks::tcp::Socks5Stream::connect(("127.0.0.1", port), addr),
        )
        .await?
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
        Ok(Box::new(target))
    }

    async fn wait_ready(&self, timeout: Duration) -> bool {
        let start = Instant::now();
        loop {
            if self.inner.lock().unwrap().ready {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    fn close(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.notify.notify_one();
        let mut st = self.inner.lock().unwrap();
        st.stopped = true;
        st.ready = false;
    }
}
