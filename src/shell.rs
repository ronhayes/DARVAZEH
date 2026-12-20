use anyhow::{ensure, Result};
use serde_json::Value;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::{
    io::{self, IsTerminal, Write},
    path::Path,
    process::Command,
};

// Only the HTTPS listener accepts remote IPv4 connections. A UDP connect
// asks the kernel for its source address without sending a packet.
pub fn panel_host(plain: bool) -> Ipv4Addr {
    if plain {
        return Ipv4Addr::LOCALHOST;
    }
    let usable = |ip: &Ipv4Addr| {
        !ip.is_loopback() && !ip.is_link_local() && (1..224).contains(&ip.octets()[0])
    };
    std::env::var("DARVAZEH_PANEL_IP").ok()
        .and_then(|s| s.parse().ok()).filter(usable)
        .or_else(|| {
            let ssh = std::env::var("SSH_CONNECTION").ok()?;
            ssh.split_whitespace().nth(2)?.parse().ok().filter(usable)
        })
        .or_else(|| {
            let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
            socket.connect(SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 1), 443)).ok()?;
            match socket.local_addr().ok()? {
                std::net::SocketAddr::V4(addr) if usable(addr.ip()) => Some(*addr.ip()),
                _ => None,
            }
        })
        .unwrap_or(Ipv4Addr::LOCALHOST)
}

#[cfg(unix)]
pub async fn status(socket: &str) -> Result<String> {
    request(socket,"GET","status","").await
}

#[cfg(unix)]
async fn request(socket: &str, method: &str, path: &str, body: &str) -> Result<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    tokio::time::timeout(std::time::Duration::from_secs(7), async {
        let mut stream = tokio::net::UnixStream::connect(socket).await?;
        let req = format!("{method} /v1/{path} HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len());
        stream.write_all(req.as_bytes()).await?;
        let mut response = String::new();
        stream.read_to_string(&mut response).await?;
        let (head, body) = response.split_once("\r\n\r\n").ok_or_else(|| anyhow::anyhow!("bad response"))?;
        if head.split_whitespace().nth(1) != Some("200") {
            let data = serde_json::from_str::<Value>(body).unwrap_or_default();
            anyhow::bail!("{}",data["error"].as_str().unwrap_or("Panel command failed"));
        }
        Ok(body.to_string())
    }).await?
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect()
}

fn prompt(label: &str) -> io::Result<String> {
    Ok(read_input(label)?.to_ascii_lowercase())
}

fn read_input(label: &str) -> io::Result<String> {
    print!("  {label} ");
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        return Ok("q".into());
    }
    Ok(line.trim().to_owned())
}

struct Console {
    color: bool,
    unit: Option<String>,
    main: bool,
}

impl Console {
    fn paint(&self, code: &str, text: &str) -> String {
        if self.color { format!("\x1b[{code}m{text}\x1b[0m") } else { text.into() }
    }
    fn gold(&self, text: &str) -> String { self.paint("1;38;5;222", text) }
    fn jade(&self, text: &str) -> String { self.paint("1;38;5;79", text) }
    fn line(&self) { println!("  {}", self.paint("38;5;66", "──────────────────────────────────")); }
    fn key(&self, n: &str, label: &str) {
        println!("   {}  {label}", self.gold(&format!("[{n}]")));
    }
    fn home(&self, state: Option<&Value>, exits: &[Value], active: bool) {
        if self.color { print!("\x1b[2J\x1b[H"); }
        let version = state.and_then(|v| v["version"].as_str()).unwrap_or(crate::VERSION);
        println!("\n  {}    {}", self.gold("  ╭───╮  "), self.jade("DARVAZEH"));
        println!("  {}    {}", self.gold(" ╭┤ │ ├╮ "), clean(version));
        println!("  {}    {}", self.gold(" ╰┴─┴─┴╯ "), if self.main { "Gateway" } else { "Preview" });
        self.line();
        let health = if state.is_some() { self.jade("● Online") }
            else if active { self.gold("● Starting / busy") }
            else { self.paint("1;31", "○ Unavailable") };
        println!("   {health}");
        if let Some(data) = state {
            let up = exits.iter().filter(|x| x["up"] == true).count();
            let services = data["services"].as_array().map(Vec::as_slice).unwrap_or_default();
            let ok = services.iter().filter(|s| s["state"]=="ok").count();
            println!("   Exits {up}/{}    Services {ok}/{}", exits.len(), services.len());
        }
        self.line();
        self.key("1", "Panel access");
        self.key("2", "Exit status");
        if self.unit.is_some() {
            self.key("3", "Restart");
            self.key("4", "Recent logs");
        }
        if self.main {
            self.key("5", if active { "Stop service" } else { "Start service" });
        }
        if cfg!(unix) && state.is_some() {
            self.key("6", "Reset password");
            self.key("7", "Change panel port");
            self.key("8", "Change panel path");
            self.key("9", "Change username");
        }
        self.line();
        println!("   {}  Refresh     {}  Exit\n", self.jade("[R]"), self.jade("[0]"));
    }

    fn details(&self, exits: &[Value], dir: &str) {
        let config = crate::config::Store::open(&Path::new(dir).join("config.json")).ok().map(|s| s.get());
        if exits.is_empty() { println!("  No exit data available."); }
        for x in exits {
            let disabled = config.as_ref().and_then(|c| c.exit(x["id"].as_str()?)).is_some_and(|x| !x.enabled);
            let online = !disabled && x["up"] == true;
            let mark = if disabled { self.paint("2","○ OFF") } else if online { self.jade("● UP") } else { self.gold("○ DOWN") };
            println!("  {mark}  {}", clean(x["name"].as_str().unwrap_or("-")));
            if online {
                println!("    {}  {} ms", clean(x["ip"].as_str().unwrap_or("-")), x["ms"].as_i64().unwrap_or_default());
            }
        }
    }

    async fn action(&self, key: &str, active: bool, dir: &str, plain: bool, exits: &[Value], socket: &str) -> Result<()> {
        match key {
            "1" => {
                let c = crate::config::Store::open(&Path::new(dir).join("config.json"))
                    .map_err(anyhow::Error::msg)?.get();
                let host = panel_host(plain);
                let scheme = if plain { "http" } else { "https" };
                println!("  {scheme}://{host}:{}/{}/", c.panel.port, clean(&c.panel.path));
                println!("  User   {}", clean(&c.panel.user));
                println!("  Proxy  {}:{}", clean(&c.proxy.listen), c.proxy.port);
            }
            "2" => self.details(exits, dir),
            "4" if self.unit.is_some() => {
                let result = Command::new("journalctl").args(["--no-pager","-n","25","-u"])
                    .arg(self.unit.as_ref().unwrap()).status()?;
                ensure!(result.success(), "Cannot read logs");
            }
            #[cfg(unix)]
            "6" => {
                if prompt("Reset panel password and sign out all sessions? [y/N]")? == "y" {
                    let data: Value = serde_json::from_str(&request(socket,"POST","admin/reset-password","").await?)?;
                    let pass = data["password"].as_str().ok_or_else(|| anyhow::anyhow!("Missing password"))?;
                    println!("  New password: {}", clean(pass));
                    println!("  Save it now. It will not be shown again.");
                }
            }
            #[cfg(unix)]
            "7" => {
                let cfg = crate::config::Store::open(&Path::new(dir).join("config.json"))
                    .map_err(anyhow::Error::msg)?.get();
                println!("  Current panel port: {}", cfg.panel.port);
                let input = prompt("New TCP port (1-65535, Enter to cancel):")?;
                if input.is_empty() || input=="q" { return Ok(()); }
                let port = input.parse::<u16>().ok().filter(|p| *p!=0)
                    .ok_or_else(|| anyhow::anyhow!("Invalid port"))?;
                ensure!(i64::from(port)!=cfg.panel.port,"Already using this port");
                println!("  Allow TCP {port} in your firewall first.");
                if prompt(&format!("Move to port {port} and sign out all sessions? [y/N]"))?=="y" {
                    request(socket,"POST","admin/port",&port.to_string()).await?;
                    println!("  Panel port changed to {port}. Use [1] for the new URL.");
                }
            }
            #[cfg(unix)]
            "9" => {
                let raw = read_input("New panel username (Enter to cancel):")?;
                if raw.is_empty() { return Ok(()); }
                let user = crate::config::Panel::username(&raw).map_err(anyhow::Error::msg)?;
                if prompt(&format!("Change username to {user} and sign out all sessions? [y/N]"))? == "y" {
                    request(socket,"POST","admin/username",&serde_json::to_string(user)?).await?;
                    println!("  Username changed. Password unchanged.");
                }
            }
            #[cfg(unix)]
            "8" => {
                let cfg = crate::config::Store::open(&Path::new(dir).join("config.json"))
                    .map_err(anyhow::Error::msg)?.get();
                println!("  Current path: /{}/",clean(&cfg.panel.path));
                let raw = read_input("New path (4-64: A-Z a-z 0-9 _ -, Enter to cancel):")?;
                if raw.is_empty() || raw=="q" { return Ok(()); }
                let path = crate::config::Panel::normalize_path(&raw).map_err(anyhow::Error::msg)?;
                ensure!(path != cfg.panel.path,"Already using this path");
                if prompt(&format!("Move to /{path}/ and sign out all sessions? [y/N]"))?=="y" {
                    request(socket,"POST","admin/path",&serde_json::to_string(&path)?).await?;
                    println!("  Panel path changed to /{path}/. Use [1] for the new URL.");
                }
            }
            "3" | "5" if self.unit.is_some() && (key=="3" || self.main) => {
                let verb = if key=="3" { "restart" } else if active { "stop" } else { "start" };
                if verb == "start" || prompt(&format!("Confirm {verb}? [y/N]"))? == "y" {
                    let result = Command::new("systemctl").arg(verb).arg(self.unit.as_ref().unwrap()).status()?;
                    ensure!(result.success(), "Service command failed");
                    println!("  {}", self.jade("Done"));
                }
            }
            _ => println!("  Choose a listed option."),
        }
        Ok(())
    }
}

pub async fn menu(dir: &str, socket: &str, plain: bool, unit: Option<&str>) -> Result<()> {
    let main = cfg!(target_os="linux") && dir == "/etc/darvazeh"
        && socket == "/run/darvazeh/api.sock" && unit.is_none();
    if let Some(name) = unit {
        ensure!(name.starts_with("darvazeh-preview-") &&
            name.bytes().all(|c| c.is_ascii_alphanumeric() || c==b'-'), "Invalid preview unit");
    }
    let ui = Console {
        color: io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
            && std::env::var("TERM").as_deref()!=Ok("dumb"),
        unit: unit.or(main.then_some("darvazeh")).map(str::to_owned),
        main,
    };
    loop {
        #[cfg(unix)]
        let state: Option<Value> = status(socket).await.ok().and_then(|s| serde_json::from_str(&s).ok());
        #[cfg(not(unix))]
        let state: Option<Value> = None;
        let active = state.is_some() || (main && Command::new("systemctl")
            .args(["is-active","--quiet","darvazeh"]).status().is_ok_and(|s| s.success()));
        let exits = state.as_ref().and_then(|v| v["exits"].as_array()).map(Vec::as_slice).unwrap_or_default();
        ui.home(state.as_ref(), exits, active);
        let key = prompt("Select ›")?;
        match key.as_str() {
            "0" | "q" => break,
            "r" | "" => continue,
            _ => {}
        }
        if let Err(e) = ui.action(&key, active, dir, plain, exits, socket).await {
            println!("  {}", ui.paint("31", &clean(&e.to_string())));
        }
        if prompt("Enter to return · Q to quit")? == "q" { break; }
    }
    Ok(())
}
