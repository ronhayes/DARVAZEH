mod addons;
mod check;
mod config;
mod engine;
mod exit;
mod httpc;
mod opera;
mod policy;
mod proxy;
mod psiphon;
mod stream;
mod warp;

mod web;
use anyhow::{anyhow, Result};
use std::{path::Path, sync::Arc, time::Duration};
const VERSION: &str = match option_env!("DARVAZEH_VERSION") {
    Some(v) => v,
    None => concat!(env!("CARGO_PKG_VERSION"), "-rust"),
};

#[tokio::main]
async fn main() -> Result<()> {
    stream::init_crypto();
    let args: Vec<_> = std::env::args().collect();
    let flag = |key: &str| args.windows(2).find(|a| a[0] == key).map(|a| a[1].as_str());
    let dir = flag("-dir").unwrap_or(if cfg!(unix) { "/etc/darvazeh" } else { "data" });
    let socket = flag("-socket").unwrap_or("/run/darvazeh/api.sock");
    let plain = args.iter().any(|v| v == "-http");
    let path = Path::new(dir).join("config.json");
    let cmd = if let Some(cmd) = args.get(1) {
        cmd.as_str()
    } else {
        let menu = [
            "info", "status", "password", "start", "stop", "restart", "logs", "version",
        ];
        for (i, k) in menu.iter().enumerate() {
            println!("{} · {k}", i + 1)
        }
        let mut s = String::new();
        std::io::stdin().read_line(&mut s)?;
        menu.get(
            s.trim()
                .parse::<usize>()?
                .checked_sub(1)
                .ok_or(anyhow!("invalid option"))?,
        )
        .copied()
        .ok_or(anyhow!("invalid option"))?
    };
    match cmd {
        "version" | "--version" => {
            println!("{VERSION}");
            return Ok(());
        }
        "start" | "stop" | "restart" | "logs" => {
            let status = if cmd == "logs" {
                std::process::Command::new("journalctl")
                    .args(["-u", "darvazeh", "-f"])
                    .status()?
            } else {
                std::process::Command::new("systemctl")
                    .args([cmd, "darvazeh"])
                    .status()?
            };
            anyhow::ensure!(status.success(), "{status}");
            return Ok(());
        }
        #[cfg(unix)]
        "status" => {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut s = tokio::net::UnixStream::connect(socket).await?;
            s.write_all(b"GET /v1/status HTTP/1.0\r\nHost: localhost\r\n\r\n")
                .await?;
            let mut body = String::new();
            tokio::time::timeout(Duration::from_secs(7), s.read_to_string(&mut body)).await??;
            println!(
                "{}",
                body.split_once("\r\n\r\n")
                    .ok_or(anyhow!("bad response"))?
                    .1
            );
            return Ok(());
        }
        _ => (),
    }
    let (store, mut pass) = if cmd == "init" {
        config::Store::create(&path).map_err(anyhow::Error::msg)?
    } else {
        (
            config::Store::open(&path).map_err(anyhow::Error::msg)?,
            String::new(),
        )
    };
    if cmd == "password" {
        pass = config::random_string(14);
        store
            .update(|c| {
                c.panel.set_password(&pass);
                c.panel.key = config::random_string(32);
                Ok(())
            })
            .map_err(anyhow::Error::msg)?;
        if cfg!(target_os = "linux") && dir == "/etc/darvazeh" {
            anyhow::ensure!(
                std::process::Command::new("systemctl")
                    .args(["restart", "darvazeh.service"])
                    .status()?
                    .success(),
                "password saved, restart failed"
            );
        }
    }
    let c = store.get();
    #[cfg(not(unix))]
    if cmd == "status" {
        println!(
            "{}",
            std::fs::read_to_string(Path::new(dir).join("state.json"))?
        );
        return Ok(());
    }
    if matches!(cmd, "info" | "password" | "init") {
        println!(
            "{}://127.0.0.1:{}/{}/\nuser: {}\nproxy: {}:{}",
            if plain { "http" } else { "https" },
            c.panel.port,
            c.panel.path,
            c.panel.user,
            c.proxy.listen,
            c.proxy.port
        );
        if !pass.is_empty() {
            println!("password: {pass}")
        }
        return Ok(());
    }
    anyhow::ensure!(
        cmd == "run",
        "usage: darvazeh init|run|info|password|status|version [-dir PATH] [-http]"
    );
    policy::set_dir(dir);
    c.validate().map_err(anyhow::Error::msg)?;
    anyhow::ensure!(
        !c.panel.key.is_empty() && !c.panel.path.is_empty(),
        "invalid panel configuration"
    );
    let listener = tokio::net::TcpListener::bind((
        if plain { "127.0.0.1" } else { "0.0.0.0" },
        c.panel.port as u16,
    ))
    .await?;
    let tls = if plain {
        None
    } else {
        Some(certificate(Path::new(dir))?)
    };
    let store = Arc::new(store);
    let eng = engine::Engine::new(store.clone(), dir);
    let mut group = proxy::Group::default();
    group.restart(&c, eng.clone()).await?;
    let router = web::App::router(store, eng.clone(), group);
    #[cfg(unix)]
    local(socket, router.clone())?;
    #[cfg(not(unix))]
    let _ = socket;
    let worker = tokio::spawn(eng.clone().run());
    println!("DARVAZEH {VERSION} · {}", listener.local_addr()?);
    let shutdown = async {
        #[cfg(unix)]
        {
            let mut term =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
            tokio::select! {_=term.recv()=>{},_=tokio::signal::ctrl_c()=>{}}
        }
        #[cfg(not(unix))]
        let _ = tokio::signal::ctrl_c().await;
    };
    tokio::pin!(shutdown);
    loop {
        let (s, peer) = tokio::select! {_=&mut shutdown=>break,r=listener.accept()=>r?};
        let app = router
            .clone()
            .layer(axum::Extension(web::Peer(peer.ip(), tls.is_some(), false)));
        let tls = tls.clone();
        tokio::spawn(async move {
            if let Some(t) = tls {
                if let Ok(Ok(s)) = tokio::time::timeout(Duration::from_secs(10), t.accept(s)).await
                {
                    serve(s, app).await
                }
            } else {
                serve(s, app).await
            }
        });
    }
    worker.abort();
    eng.close();
    Ok(())
}
async fn serve(
    s: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Unpin + 'static,
    app: axum::Router,
) {
    use hyper_util::{
        rt::{TokioIo, TokioTimer},
        service::TowerToHyperService,
    };
    let _ = hyper::server::conn::http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(15))
        .serve_connection(TokioIo::new(s), TowerToHyperService::new(app))
        .await;
}
fn certificate(dir: &Path) -> Result<tokio_rustls::TlsAcceptor> {
    let (cp, kp) = (dir.join("panel.crt"), dir.join("panel.key"));
    if !cp.exists() && !kp.exists() {
        let cert =
            rcgen::generate_simple_self_signed(vec!["localhost".into(), "127.0.0.1".into()])?;
        let mut opts = std::fs::OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        use std::io::Write;
        opts.open(&kp)?
            .write_all(cert.key_pair.serialize_pem().as_bytes())?;
        opts.open(&cp)?.write_all(cert.cert.pem().as_bytes())?;
    }
    let certs = rustls_pemfile::certs(&mut std::fs::read(cp)?.as_slice())
        .collect::<std::io::Result<_>>()?;
    let key = rustls_pemfile::private_key(&mut std::fs::read(kp)?.as_slice())?
        .ok_or(anyhow!("invalid panel.key"))?;
    Ok(Arc::new(
        rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)?,
    )
    .into())
}
#[cfg(unix)]
fn local(socket: &str, app: axum::Router) -> Result<()> {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    let path = Path::new(socket);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?
    }
    if let Ok(meta) = path.symlink_metadata() {
        anyhow::ensure!(
            meta.file_type().is_socket() && std::os::unix::net::UnixStream::connect(path).is_err(),
            "socket path in use"
        );
        std::fs::remove_file(path)?;
    }
    let l = tokio::net::UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    let app = app.layer(axum::Extension(web::Peer(
        std::net::Ipv4Addr::LOCALHOST.into(),
        false,
        true,
    )));
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            tokio::spawn(serve(s, app.clone()));
        }
    });
    Ok(())
}
