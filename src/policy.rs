// Routing policy: rules, categories, geosite/geoip decoding and DNS split.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::net::UdpSocket;

pub(crate) fn nullable<'de, T: Deserialize<'de> + Default, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(default, rename_all = "PascalCase")]
pub struct Rule {
    pub name: String,
    pub domains: String,
    #[serde(rename = "IPs")]
    pub ips: String,
    pub ports: String,
    pub network: String,
    pub target: String,
    pub torrent: bool,
    pub disabled: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Profile {
    pub lane:String,
    pub primary:String,
    pub alternate:String,
    pub world:String,
    pub allow_domains:String,
    pub deny_domains:String,
    #[serde(rename="AllowIPs")]
    pub allow_ips:String,
    #[serde(rename="LaneDNS")]
    pub lane_dns:String,
    pub paused:bool,
    pub smart_game:bool,
    pub no_udp:bool,
    pub no_quic:bool,
    pub daily:u64,
    pub monthly:u64,
    pub max_connections:u32,
    pub bytes_per_second:u32,
    #[serde(deserialize_with = "nullable")]
    pub rules: Vec<Rule>,
    #[serde(deserialize_with = "nullable")]
    pub categories: HashMap<String, String>,
    #[serde(rename = "Default")]
    pub default: String,
    #[serde(rename = "Fixed")]
    pub fixed: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Listener {
    #[serde(rename = "ID")]
    pub id: String,
    pub name: String,
    pub listen: String,
    pub user: String,
    pub pass: String,
    pub port: i64,
    pub profile: Profile,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Config {
    pub main: Profile,
    #[serde(deserialize_with = "nullable")]
    pub extra: Vec<Listener>,
    #[serde(rename = "DNS")]
    pub dns: String,
    #[serde(rename = "IranDNS")]
    pub iran_dns: String,
    pub exceptions: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(default, rename_all = "PascalCase")]
pub struct Query {
    pub host: String,
    pub network: String,
    pub listener: String,
    #[serde(skip)]
    pub hint: String,
    pub port: i64,
    pub torrent: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Decision {
    #[serde(skip)]
    pub failover_service: Option<String>,
    pub target: String,
    pub reason: String,
    /// Stable decision stage for the route preview, independent of rule names.
    pub stage: String,
    pub address: String,
    #[serde(rename = "DNS")]
    pub dns: String,
    pub index: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Category {
    #[serde(rename = "ID")]
    pub id: &'static str,
    #[serde(rename = "Name")]
    pub name: &'static str,
    #[serde(rename = "Domains")]
    pub domains: &'static str,
    #[serde(rename = "IPs")]
    pub ips: &'static str,
}

pub fn categories() -> &'static [Category] {
    static CATS: OnceLock<Vec<Category>> = OnceLock::new();
    CATS.get_or_init(|| {
        vec![
            Category { id: "ads", name: "تبلیغات", domains: "geosite:category-ads-all", ips: "" },
            Category { id: "iran", name: "ایران", domains: "ir geosite:category-ir", ips: "geoip:ir" },
            Category { id: "restricted", name: "سرویس‌های محدودشده", domains: "docker.io docker.com npmjs.com oracle.com adobe.com spotify.com cloud.google.com", ips: "" },
            Category { id: "games", name: "بازی", domains: "geosite:category-games", ips: "" },
            Category { id: "video", name: "پخش ویدیو", domains: "netflix.com nflxvideo.net youtube.com googlevideo.com twitch.tv disneyplus.com hulu.com", ips: "" },
            Category { id: "chat", name: "پیام‌رسان‌ها", domains: "telegram.org t.me whatsapp.com whatsapp.net discord.com signal.org", ips: "" },
            Category { id: "dev", name: "برنامه‌نویسی", domains: "geosite:category-dev", ips: "" },
            Category { id: "adult", name: "بزرگسالان", domains: "geosite:category-porn", ips: "" },
        ]
    })
}

pub fn split(text: &str) -> Vec<&str> {
    text.split(|c| c == ',' || c == ' ' || c == '\n' || c == '\t' || c == '\r')
        .filter(|s| !s.is_empty())
        .collect()
}

fn domains(text: &str) -> Vec<&str> {
    let mut items = Vec::new();
    for line in text.split('\n') {
        let line = line.trim();
        if line.starts_with("regexp:") {
            items.push(line);
        } else {
            items.extend(split(line));
        }
    }
    items
}

pub fn domain_match(host: &str, text: &str) -> bool {
    for item in domains(text) {
        let (mode, value) = match item.split_once(':') {
            Some((m, v)) => (m, v.to_string()),
            None => ("domain", item.to_string()),
        };
        let value = if mode != "regexp" {
            value.to_lowercase()
        } else {
            value
        };
        match mode {
            "full" => {
                if host == value {
                    return true;
                }
            }
            "keyword" => {
                if host.contains(&value) {
                    return true;
                }
            }
            "regexp" => {
                if let Ok(r) = regex::Regex::new(&value) {
                    if r.is_match(host) {
                        return true;
                    }
                }
            }
            "domain" => {
                if host == value || host.ends_with(&format!(".{}", value)) {
                    return true;
                }
            }
            "geosite" | "ext" => {
                if let Ok(c) = lookup(item, false) {
                    if c.has(host, None) {
                        return true;
                    }
                }
            }
            _ => {}
        }
    }
    false
}

pub fn ip_match(ip: Option<IpAddr>, text: &str) -> bool {
    let Some(ip) = ip else { return false };
    let ip = canonical(ip);
    for item in split(text) {
        if item.starts_with("geoip:") || item.starts_with("ext:") {
            if let Ok(c) = lookup(item, true) {
                if c.has("", Some(ip)) {
                    return true;
                }
            }
            continue;
        }
        if let Ok(net) = item.parse::<ipnet::IpNet>() {
            if net.contains(&ip) {
                return true;
            }
        }
        if let Ok(a) = item.parse::<IpAddr>() {
            if canonical(a) == ip {
                return true;
            }
        }
    }
    false
}

pub fn canonical(ip: IpAddr) -> IpAddr {
    ip.to_canonical()
}

pub fn valid_net(v: &str) -> bool {
    v.parse::<IpAddr>().is_ok() || v.parse::<ipnet::IpNet>().is_ok()
}

pub fn port_range(item: &str) -> Result<(i64, i64), String> {
    let (a, b) = match item.split_once('-') {
        Some((a, b)) => (a, b),
        None => (item, item),
    };
    let lo = a.parse::<i64>().ok();
    let hi = b.parse::<i64>().ok();
    match (lo, hi) {
        (Some(lo), Some(hi))
            if (1..=65535).contains(&lo) && (1..=65535).contains(&hi) && lo <= hi =>
        {
            Ok((lo, hi))
        }
        _ => Err(format!("پورت نامعتبر: {}", item)),
    }
}

impl Rule {
    pub fn matches(&self, q: &Query, ip: Option<IpAddr>) -> bool {
        if self.disabled
            || (self.torrent && !q.torrent)
            || (!self.network.is_empty() && self.network != q.network)
        {
            return false;
        }
        if (!self.domains.is_empty() && !domain_match(&q.host, &self.domains))
            || (!self.ips.is_empty() && !ip_match(ip, &self.ips))
        {
            return false;
        }
        if self.ports.is_empty() {
            return true;
        }
        for item in split(&self.ports) {
            if let Ok((lo, hi)) = port_range(item) {
                if q.port >= lo && q.port <= hi {
                    return true;
                }
            }
        }
        false
    }
}

pub enum ServiceRoute {
    Priority(String, String),
    Pinned(String),
    Automatic(String, String),
}

pub fn valid_domain(s:&str)->bool {
    s.len()<=253 && s.contains('.') && s.parse::<IpAddr>().is_err()
        && s.split('.').all(|l| !l.is_empty() && l.len()<=63 && !l.starts_with('-') && !l.ends_with('-')
            && l.bytes().all(|c|c.is_ascii_alphanumeric() || c==b'-'))
}

impl Profile {
    fn lane_decision(&self,q:&Query,ip:Option<IpAddr>)->Decision {
        let result=|target:&str,reason:&str| Decision{target:target.into(),reason:reason.into(),stage:"lane".into(),..Default::default()};
        let deny=|reason:&str|result("block",reason);
        if self.paused || (q.network=="udp" && self.no_udp) || domain_match(&q.host,&self.deny_domains) {
            return deny("محدودیت دالان");
        }
        let iran=domain_match(&q.host,"ir geosite:category-ir") || ip_match(ip,"geoip:ir") || ip.is_some_and(crate::iran::contains);
        if self.lane=="gaming" && (iran || q.torrent || domain_match(&q.host,
            "instagram.com cdninstagram.com facebook.com telegram.org t.me whatsapp.com whatsapp.net youtube.com youtu.be googlevideo.com tiktok.com x.com twitter.com")) {
            return deny("مقصد غیرمجاز بازی");
        }
        for (i,r) in self.rules.iter().enumerate(){
            if r.matches(q,ip) && (r.target=="block" || self.lane=="custom"){
                let mut d=result(&r.target,&r.name);
                d.index=i as i64+1;
                return d;
            }
        }
        if self.lane.starts_with("iran-"){
            if iran || domain_match(&q.host,&self.allow_domains) || ip_match(ip,&self.allow_ips) {
                return Decision{stage:"lane-iran".into(),..result(&self.primary,"مسیر ایران")};
            }
            if self.lane=="iran-split"{return result(&self.world,"مسیر جهانی")}
        }else if domain_match(&q.host,&self.allow_domains) ||
            ((self.lane!="gaming" || q.host.parse::<IpAddr>().is_ok()) && ip_match(ip,&self.allow_ips)){
            return result(&self.primary,"فهرست مجاز");
        }
        Decision{stage:"lane-default".into(),..deny("خارج از فهرست مجاز")}
    }
    pub fn decide(
        &self,
        mut q: Query,
        service: Option<&dyn Fn(&str) -> Option<ServiceRoute>>,
    ) -> Decision {
        q.host = q.host.to_lowercase();
        q.host = q.host.trim_end_matches('.').to_string();
        let ip = q.host.parse::<IpAddr>().ok().map(canonical);
        self.choose(q, ip, service)
    }

    pub fn choose(
        &self,
        q: Query,
        ip: Option<IpAddr>,
        service: Option<&dyn Fn(&str) -> Option<ServiceRoute>>,
    ) -> Decision {
        if !self.lane.is_empty(){return self.lane_decision(&q,ip)}
        let route = service.and_then(|lookup| lookup(&q.host));
        if !self.fixed.is_empty() {
            if let Some(ServiceRoute::Priority(_, target)) = &route {
                if *target != self.fixed {
                    return Decision {
                        target: "block".into(),
                        reason: "مسیر ثابت پورت با اولویت سرویس سازگار نیست".into(),
                        stage: "fixed".into(),
                        ..Default::default()
                    };
                }
            }
            return Decision {
                target: self.fixed.clone(),
                reason: "مسیر ثابت".into(),
                stage: "fixed".into(),
                ..Default::default()
            };
        }
        let manual = self
            .rules
            .iter()
            .enumerate()
            .find(|(_, r)| r.matches(&q, ip));
        if let Some((i, r)) = manual {
            if r.target == "block" || matches!(route, None | Some(ServiceRoute::Automatic(..))) {
                return Decision {
                    target: r.target.clone(),
                    reason: r.name.clone(),
                    stage: if r.target == "block" { "deny" } else { "manual" }.into(),
                    index: (i + 1) as i64,
                    ..Default::default()
                };
            }
        }
        if let Some(route) = route {
            let (target, stage, reason) = match route {
                ServiceRoute::Priority(id, target) => {
                    return Decision {
                        reason: if target == "block" {
                            "هیچ خروجی مجازی در دسترس نیست"
                        } else {
                            "اولویت جدول دسترسی"
                        }
                        .into(),
                        target,
                        failover_service: Some(id),
                        stage: "selection".into(),
                        ..Default::default()
                    };
                }
                ServiceRoute::Pinned(id) => (id, "selection", "مسیر ثابت جدول دسترسی"),
                ServiceRoute::Automatic(id, target) => return Decision {
                    target,
                    failover_service: Some(id),
                    stage: "automatic".into(),
                    reason: "مسیر هوشمند سرویس".into(),
                    ..Default::default()
                },
            };
            return Decision {
                target,
                stage: stage.into(),
                reason: reason.into(),
                ..Default::default()
            };
        }
        for cat in categories() {
            if let Some(t) = self.categories.get(cat.id) {
                if !t.is_empty() && (domain_match(&q.host, cat.domains) || ip_match(ip, cat.ips)) {
                    return Decision {
                        target: t.clone(),
                        reason: cat.name.into(),
                        stage: "category".into(),
                        ..Default::default()
                    };
                }
            }
        }
        let t = if self.default.is_empty() {
            "direct".to_string()
        } else {
            self.default.clone()
        };
        Decision {
            target: t,
            reason: "مسیر پیش‌فرض".into(),
            stage: "fallback".into(),
            ..Default::default()
        }
    }
}

pub fn allowed(ip: IpAddr, exceptions: &str) -> bool {
    let ip = canonical(ip);
    if ip_match(Some(ip), exceptions) {
        return true;
    }
    if !is_global_unicast(ip) {
        return false;
    }
    if is_private(ip) {
        return false;
    }
    if ip_match(
        Some(ip),
        "100.64.0.0/10 198.18.0.0/15 0.0.0.0/8 240.0.0.0/4 64:ff9b::/96",
    ) {
        return false;
    }
    true
}

fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private(),
        IpAddr::V6(a) => (a.segments()[0] & 0xfe00) == 0xfc00,
    }
}

fn is_global_unicast(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            if o[0] == 0 && o[1] == 0 && o[2] == 0 && o[3] == 0 {
                return false;
            }
            !(a.is_loopback() || a.is_multicast() || a.is_link_local() || a.is_broadcast())
        }
        IpAddr::V6(a) => {
            if a.is_unspecified() || a.is_loopback() || a.is_multicast() {
                return false;
            }
            if (a.segments()[0] & 0xffc0) == 0xfe80 {
                return false;
            }
            true
        }
    }
}

// --- DNS ---------------------------------------------------------------

pub(crate) fn parse_dns_answers(packet: &[u8]) -> Vec<IpAddr> {
    let mut ttl = u32::MAX;
    answers_with_ttl(packet, &mut ttl)
}

fn answers_with_ttl(packet: &[u8], min_ttl: &mut u32) -> Vec<IpAddr> {
    let mut out = Vec::new();
    if packet.len() < 12 {
        return out;
    }
    let qd = u16::from_be_bytes([packet[4], packet[5]]) as usize;
    let an = u16::from_be_bytes([packet[6], packet[7]]) as usize;
    let mut pos = 12usize;
    let skip_name = |p: &mut usize| -> bool {
        let mut hops = 0;
        loop {
            if *p >= packet.len() {
                return false;
            }
            let len = packet[*p] as usize;
            if len == 0 {
                *p += 1;
                return true;
            }
            if len & 0xc0 == 0xc0 {
                if *p+1>=packet.len() || ((len&63)<<8 | packet[*p+1] as usize)>=*p {return false;}
                *p += 2;
                return true;
            }
            if len>63 {return false}
            *p += 1 + len;
            if *p > packet.len() || hops > 64 {
                return false;
            }
            hops += 1;
        }
    };
    for _ in 0..qd {
        if !skip_name(&mut pos) || pos + 4 > packet.len() {
            return out;
        }
        pos += 4;
    }
    for _ in 0..an {
        if !skip_name(&mut pos) || pos + 10 > packet.len() {
            *min_ttl=0;
            return vec![];
        }
        let typ = u16::from_be_bytes([packet[pos], packet[pos + 1]]);
        let class = u16::from_be_bytes([packet[pos + 2], packet[pos + 3]]);
        let ttl = u32::from_be_bytes([
            packet[pos + 4],
            packet[pos + 5],
            packet[pos + 6],
            packet[pos + 7],
        ]);
        let rdlen = u16::from_be_bytes([packet[pos + 8], packet[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlen > packet.len() {
            *min_ttl=0;
            return vec![];
        }
        *min_ttl = (*min_ttl).min(ttl);
        if class == 1 {
            if typ == 1 && rdlen == 4 {
                out.push(IpAddr::V4(Ipv4Addr::new(
                    packet[pos],
                    packet[pos + 1],
                    packet[pos + 2],
                    packet[pos + 3],
                )));
            } else if typ == 28 && rdlen == 16 {
                let mut b = [0u8; 16];
                b.copy_from_slice(&packet[pos..pos + 16]);
                out.push(IpAddr::V6(Ipv6Addr::from(b)));
            }
        }
        pos += rdlen;
    }
    out
}

pub(crate) fn dns_query(host: &str, qtype: u16) -> Vec<u8> {
    let mut b = Vec::with_capacity(64 + host.len());
    let id: u16 = rand::random();
    b.extend_from_slice(&id.to_be_bytes());
    b.extend_from_slice(&[0x01, 0x00]); // recursion desired
    b.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
    for label in host.trim_end_matches('.').split('.') {
        let bytes = label.as_bytes();
        let len = bytes.len().min(63);
        b.push(len as u8);
        b.extend_from_slice(&bytes[..len]);
    }
    b.push(0);
    b.extend_from_slice(&qtype.to_be_bytes());
    b.extend_from_slice(&[0, 1]);
    b
}

type DnsCache = HashMap<(String, String), (std::time::Instant, Vec<IpAddr>)>;
static DNS_CACHE: OnceLock<Mutex<DnsCache>> = OnceLock::new();

async fn query_server(server: &str, host: &str) -> Result<Vec<IpAddr>, String> {
    let host = host.trim_end_matches('.');
    if host.len() > 253 || host.split('.').any(|s| s.is_empty() || s.len() > 63) {
        return Err("invalid DNS name".into());
    }
    let key = (server.to_owned(), host.to_ascii_lowercase());
    let cache = DNS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let now = std::time::Instant::now();
    if let Some((_, ips)) = cache.lock().unwrap().get(&key).filter(|(expiry, _)| *expiry > now) {
        return Ok(ips.clone());
    }
    let mut ttl = 60;
    let sock = UdpSocket::bind(if server.contains(':') {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    })
    .await
    .map_err(|e| e.to_string())?;
    sock.connect((server, 53))
        .await
        .map_err(|e| e.to_string())?;
    let mut ids = HashMap::new();
    let mut out = Vec::new();
    for qtype in [1u16, 28u16] {
        let mut q = dns_query(host, qtype);
        while ids.contains_key(&[q[0], q[1]]) { q = dns_query(host, qtype); }
        ids.insert([q[0], q[1]], q[12..].to_vec());
        sock.send(&q).await.map_err(|e| e.to_string())?;
    }
    let deadline = tokio::time::Instant::now() + Duration::from_millis(3500);
    let mut got = 0;
    let mut failures=Vec::new();
    let mut buf = [0u8; 2048];
    while got < 2 {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            break;
        }
        match tokio::time::timeout(deadline - now, sock.recv(&mut buf)).await {
            Ok(Ok(n)) => {
                let id = [buf[0], buf[1]];
                if n < 12 || buf[2] & 0xf8 != 0x80 || buf[4..6] != [0,1]
                    || !ids.get(&id).is_some_and(|q| buf[12..n].starts_with(q)) {
                    continue;
                }
                ids.remove(&id);
                got += 1;
                if buf[2]&2!=0 || buf[3]&15!=0 {
                    ttl=0;
                    failures.push(if buf[2]&2!=0 {"truncated".into()} else {match buf[3]&15 {
                        2=>"SERVFAIL".into(),3=>"NXDOMAIN".into(),5=>"REFUSED".into(),
                        code=>format!("RCODE {code}"),
                    }});
                    continue;
                }
                let answers=answers_with_ttl(&buf[..n], &mut ttl);
                if answers.is_empty(){failures.push("NODATA".into());}
                for ip in answers {
                    if !out.contains(&ip) {
                        out.push(ip);
                    }
                }
            }
            Ok(Err(e))=>{failures.push(e.to_string());break}
            Err(_)=>break,
        }
    }
    if out.is_empty() {
        if got<2 { failures.push("timeout".into()); }
        failures.sort();
        failures.dedup();
        Err(format!("DNS: {}",failures.join(", ")))
    } else {
        if ttl > 0 && got == 2 {
            let mut entries = cache.lock().unwrap();
            if entries.len() >= 512 {
                entries.retain(|_, (expiry, _)| *expiry > now);
                if entries.len() >= 512 {
                    if let Some(oldest) = entries.iter().min_by_key(|(_, (expiry, _))| *expiry).map(|(k, _)| k.clone()) {
                        entries.remove(&oldest);
                    }
                }
            }
            entries.insert(key, (now + Duration::from_secs(ttl.into()), out.clone()));
        }
        Ok(out)
    }
}


impl Config {
    pub async fn lookup(&self, host: &str) -> (Vec<IpAddr>, String, Option<String>) {
        if let Ok(a) = host.parse::<IpAddr>() {
            return (vec![canonical(a)], "IP".into(), None);
        }
        let mut servers = split(&self.dns);
        let mut label = "سیستم".to_string();
        if !self.iran_dns.is_empty() && domain_match(host, "ir geosite:category-ir") {
            servers = split(&self.iran_dns);
            label = "ایران".into();
        } else if !servers.is_empty() {
            label = "عمومی".into();
        }
        if servers.is_empty() {
            return match tokio::net::lookup_host((host, 0)).await {
                Ok(a) => (a.map(|x| canonical(x.ip())).collect(), label, None),
                Err(e) => (vec![], label, Some(e.to_string())),
            };
        }
        let mut failures = Vec::new();
        for server in servers {
            match query_server(server, host).await {
                Ok(a) if !a.is_empty() => {
                    return (a, format!("{} · {}", label, server), None);
                }
                Ok(_) => {}
                Err(e) => failures.push(e),
            }
        }
        (vec![], label, Some(failures.join("; ")))
    }

    pub fn profile_for(&self, id: &str) -> Result<Profile, String> {
        if id.is_empty() {
            return Ok(self.main.clone());
        }
        for x in &self.extra {
            if x.id == id {
                let mut p = x.profile.clone();
                // A proxy that routes inherits the main categories unless it
                // was given its own; a fixed one ignores routing altogether.
                if p.fixed.is_empty() && p.lane.is_empty() {
                    if p.default.is_empty() {
                        p.default = self.main.default.clone();
                    }
                    if p.categories.is_empty() {
                        p.categories = self.main.categories.clone();
                    }
                }
                return Ok(p);
            }
        }
        Err("پروکسی پیدا نشد".into())
    }

    pub fn validate(
        &self,
        exits: &HashMap<String, bool>,
        ports: &mut HashSet<i64>,
    ) -> Result<(), String> {
        for ip in split(&format!("{} {}", self.dns, self.iran_dns)) {
            if ip.parse::<IpAddr>().is_err() {
                return Err(format!("DNS نامعتبر: {}", ip));
            }
        }
        for v in split(&self.exceptions) {
            if !valid_net(v) {
                return Err(format!("استثنای نامعتبر: {}", v));
            }
        }
        if !self.main.lane.is_empty(){return Err("دالان نیاز به پورت جدا دارد".into())}
        let mut profiles = vec![self.main.clone()];
        let mut seen = HashSet::new();
        for l in &self.extra {
            if l.id.is_empty()
                || seen.contains(&l.id)
                || l.name.trim().is_empty()
                || l.port < 1
                || l.port > 65535
                || ports.contains(&l.port)
            {
                return Err("نام، شناسه یا پورت تکراری یا نامعتبر است".into());
            }
            if (l.listen != "127.0.0.1" && l.listen != "0.0.0.0")
                || (l.listen != "127.0.0.1" && (l.user.is_empty() || l.pass.chars().count() < 8))
                || (l.user.is_empty() != l.pass.is_empty())
                || l.user.chars().count() > 255
                || l.pass.chars().count() > 255
            {
                return Err("نشانی یا اطلاعات ورود پروکسی معتبر نیست".into());
            }
            ports.insert(l.port);
            seen.insert(l.id.clone());
            profiles.push(l.profile.clone());
        }
        let valid =
            |t: &str| t.is_empty() || t == "direct" || t == "block" || exits.contains_key(t);
        for p in &profiles {
            if !p.lane.is_empty(){
                let iran=p.lane.starts_with("iran-");
                let ok=|id:&str| exits.contains_key(id) || (!iran && id=="direct");
                if !matches!(p.lane.as_str(),"gaming"|"custom"|"iran-only"|"iran-split")
                    || !p.fixed.is_empty() || !ok(&p.primary)
                    || (!p.alternate.is_empty() && (!ok(&p.alternate) || p.primary==p.alternate))
                    || (p.lane=="iran-split" && (!valid(&p.world) || p.world.is_empty() || p.world==p.primary || p.world==p.alternate))
                    || split(&p.lane_dns).iter().any(|v|v.parse::<IpAddr>().is_err())
                    || split(&p.allow_ips).iter().any(|v|!valid_net(v))
                    || [&p.allow_domains,&p.deny_domains].iter().any(|s|split(s).iter().any(|v|!valid_domain(v))){
                    return Err("دامنه، IP، DNS یا گذرگاه دالان نامعتبر است".into());
                }
            }
            if !valid(&p.default) || !valid(&p.fixed) {
                return Err("خروجی انتخابی در روتینگ وجود ندارد".into());
            }
            for target in p.categories.values() {
                if !valid(target) {
                    return Err("خروجی دسته وجود ندارد".into());
                }
            }
            for (i, r) in p.rules.iter().enumerate() {
                if r.name.trim().is_empty()
                    || r.target.is_empty()
                    || !valid(&r.target)
                    || (!r.network.is_empty() && r.network != "tcp" && r.network != "udp")
                {
                    return Err(format!("قانون {}: نام، شبکه یا خروجی معتبر نیست", i + 1));
                }
                for v in split(&r.ports) {
                    port_range(v)?;
                }
                for v in split(&r.ips) {
                    if v.starts_with("geoip:") || v.starts_with("ext:") {
                        lookup(v, true)?;
                    } else if !valid_net(v) {
                        return Err(format!("IP نامعتبر: {}", v));
                    }
                }
                for v in domains(&r.domains) {
                    let Some((prefix, pattern)) = v.split_once(':') else {
                        continue;
                    };
                    if pattern.is_empty() {
                        return Err("الگوی خالی".into());
                    }
                    match prefix {
                        "regexp" => {
                            regex::Regex::new(pattern).map_err(|e| e.to_string())?;
                        }
                        "geosite" | "ext" => {
                            lookup(v, false)?;
                        }
                        "keyword" | "domain" | "full" => {}
                        _ => return Err(format!("الگو پشتیبانی نمی‌شود: {}", v)),
                    }
                }
            }
        }
        Ok(())
    }

    pub async fn resolve(
        &self,
        mut q: Query,
        service: Option<&(dyn Fn(&str) -> Option<ServiceRoute> + Sync)>,
        family: &(dyn Fn(&str) -> String + Sync),
    ) -> Result<Decision, String> {
        let p = self.profile_for(&q.listener)?;
        q.host = q.host.trim().to_lowercase();
        q.host = q.host.trim_end_matches('.').to_string();
        if q.host.is_empty()
            || q.host.contains(|c| {
                c == '/' || c == '\\' || c == '%' || c == ' ' || c == '\r' || c == '\n' || c == '\t'
            })
            || q.port < 1
            || q.port > 65535
            || (q.network != "tcp" && q.network != "udp")
        {
            return Err("مقصد، پورت یا شبکه معتبر نیست".into());
        }
        let (addresses, label, err) = self.lookup(&q.host).await;
        let service = service.map(|f| f as &dyn Fn(&str) -> Option<ServiceRoute>);
        if !q.hint.is_empty() {
            q.host = q.hint.trim_end_matches('.').to_lowercase();
        }
        if err.is_some() || addresses.is_empty() {
            let d = p.decide(q.clone(), service);
            if d.target == "block" {
                return Ok(d);
            }
            return Err(format!(
                "DNS: {}",
                err.unwrap_or_else(|| "no such host".into())
            ));
        }
        for addr in &addresses {
            let ip = canonical(*addr);
            if !allowed(ip, &self.exceptions) {
                return Ok(Decision {
                    target: "block".into(),
                    reason: "حفاظت شبکه داخلی".into(),
                    stage: "protection".into(),
                    failover_service: None,
                    address: ip.to_string(),
                    dns: label,
                    index: 0,
                });
            }
        }
        for addr in &addresses {
            let ip = canonical(*addr);
            let mut d = p.choose(q.clone(), Some(ip), service);
            d.address = ip.to_string();
            d.dns = label.clone();
            let kind = family(&d.target);
            if (kind == "direct4" && !ip.is_ipv4()) || (kind == "direct6" && !ip.is_ipv6()) {
                continue;
            }
            // Opera, Psiphon and Hola can reject IPv6 literals. Prefer a validated A
            // record only when it matches the very same routing decision.
            if matches!(kind.as_str(), "opera" | "psiphon" | "hola")
                && ip.is_ipv6() && q.network == "tcp" {
                for candidate in addresses
                    .iter()
                    .copied()
                    .map(canonical)
                    .filter(IpAddr::is_ipv4)
                {
                    let other = p.choose(q.clone(), Some(candidate), service);
                    if other.target == d.target
                        && other.index == d.index
                        && other.reason == d.reason
                    {
                        d.address = candidate.to_string();
                        break;
                    }
                }
            }
            if q.network == "udp"
                && d.target != "direct"
                && d.target != "block"
                && kind != "direct4"
                && kind != "direct6"
                && kind != "warp"
                && kind != "wireguard"
                && kind != "proton"
            {
                d.target = "block".into();
                d.reason += " · این خروجی UDP ندارد";
                d.stage = "udp".into();
            }
            return Ok(d);
        }
        Err("نوع IP با گذرگاه سازگار نیست".into())
    }
}

// --- Geodata -----------------------------------------------------------

type GeoIndex = &'static [(&'static str, usize, usize)];
static GEOSITE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/geosite.gz"));
static GEOIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/geoip.gz"));
static SITE_INDEX: GeoIndex = include!(concat!(env!("OUT_DIR"), "/geosite.rs"));
static IP_INDEX: GeoIndex = include!(concat!(env!("OUT_DIR"), "/geoip.rs"));

/// Returns only a named public data asset, never a user-supplied path.
fn packed(name: &str) -> Option<(&'static [u8], GeoIndex)> {
    match name {
        "geosite.dat" => Some((GEOSITE, SITE_INDEX)),
        "geoip.dat" => Some((GEOIP, IP_INDEX)),
        _ => None,
    }
}

pub fn file(name: &str) -> Option<flate2::read::MultiGzDecoder<&'static [u8]>> {
    packed(name).map(|(bytes, _)| flate2::read::MultiGzDecoder::new(bytes))
}

#[derive(Default)]
struct Collection {
    exact: HashSet<String>,
    suffix: HashSet<String>,
    words: Vec<String>,
    regex: Vec<regex::Regex>,
    prefixes: HashSet<ipnet::IpNet>,
}

impl Collection {
    fn has(&self, host: &str, ip: Option<IpAddr>) -> bool {
        if let Some(ip) = ip {
            let ip = canonical(ip);
            let bits = if ip.is_ipv4() { 32 } else { 128 };
            for i in (0..=bits).rev() {
                if let Ok(net) = ipnet::IpNet::new(ip, i as u8) {
                    if self.prefixes.contains(&net.trunc()) {
                        return true;
                    }
                }
            }
            return false;
        }
        if self.exact.contains(host) {
            return true;
        }
        let mut part = host;
        while !part.is_empty() {
            if self.suffix.contains(part) {
                return true;
            }
            part = match part.split_once('.') {
                Some((_, rest)) => rest,
                None => "",
            };
        }
        for w in &self.words {
            if host.contains(w.as_str()) {
                return true;
            }
        }
        for r in &self.regex {
            if r.is_match(host) {
                return true;
            }
        }
        false
    }
}

static GEO_CACHE: OnceLock<Mutex<HashMap<String, Arc<Collection>>>> = OnceLock::new();
static GEO_DIR: OnceLock<Mutex<String>> = OnceLock::new();

pub fn set_dir(dir: &str) {
    let p = std::path::Path::new(dir).join("geo");
    *GEO_DIR
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .unwrap() = p.to_string_lossy().to_string();
}

fn valid_file(name: &str) -> bool {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"^[a-zA-Z0-9_-]+\.dat$").unwrap());
    re.is_match(name)
}

/// Protobuf wire walker: visits (field number, bytes value, varint value).
fn fields<'a>(
    mut b: &'a [u8],
    mut visit: impl FnMut(u64, Option<&'a [u8]>, u64) -> bool,
) -> Result<(), String> {
    while !b.is_empty() {
        let (tag, mut rest) = read_varint(b)?;
        let n = tag >> 3;
        let t = tag & 7;
        b = rest;
        let mut raw: Option<&[u8]> = None;
        let mut v: u64 = 0;
        match t {
            2 => {
                let (len, r) = read_varint(b)?;
                let len = len as usize;
                if len > r.len() {
                    return Err("protobuf: truncated".into());
                }
                raw = Some(&r[..len]);
                b = &r[len..];
                let _ = &mut rest;
            }
            0 => {
                let (val, r) = read_varint(b)?;
                v = val;
                b = r;
            }
            1 => {
                if b.len() < 8 {
                    return Err("protobuf: truncated".into());
                }
                b = &b[8..];
            }
            5 => {
                if b.len() < 4 {
                    return Err("protobuf: truncated".into());
                }
                b = &b[4..];
            }
            _ => return Err("protobuf: unsupported wire type".into()),
        }
        if !visit(n, raw, v) {
            break;
        }
    }
    Ok(())
}

fn read_varint(b: &[u8]) -> Result<(u64, &[u8]), String> {
    let mut x: u64 = 0;
    let mut s = 0;
    for (i, &byte) in b.iter().enumerate() {
        if i >= 10 {
            return Err("protobuf: overflow".into());
        }
        x |= ((byte & 0x7f) as u64) << s;
        if byte & 0x80 == 0 {
            return Ok((x, &b[i + 1..]));
        }
        s += 7;
    }
    Err("protobuf: truncated varint".into())
}

fn ascii_eq_ignore_case(a: &[u8], b: &str) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.bytes())
            .all(|(x, y)| x.to_ascii_lowercase() == y.to_ascii_lowercase())
}

fn lookup(expr: &str, is_ip: bool) -> Result<Arc<Collection>, String> {
    let parts: Vec<&str> = expr.split(':').collect();
    let mut name = if is_ip { "geoip.dat" } else { "geosite.dat" };
    if parts.len() == 3 && parts[0] == "ext" {
        name = parts[1];
    } else if parts.len() != 2
        || (is_ip && parts[0] != "geoip")
        || (!is_ip && parts[0] != "geosite")
    {
        return Err(format!("فهرست نامعتبر: {}", expr));
    }
    let tag = parts[parts.len() - 1].to_uppercase();
    if tag.is_empty() || !valid_file(name) {
        return Err("نام فهرست نامعتبر است".into());
    }
    let key = format!("{}:{}:{}", is_ip, name, tag);
    let cache = GEO_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(c) = cache.lock().unwrap().get(&key) {
        return Ok(c.clone());
    }
    let mut data = None;
    if let Some((bytes, index)) = packed(name) {
        use std::io::Read;
        let &(_, start, end) = index.iter().find(|(key, _, _)| key.eq_ignore_ascii_case(&tag))
            .ok_or_else(|| format!("فهرست {} در {} پیدا نشد", tag, name))?;
        let mut group = Vec::new();
        flate2::read::GzDecoder::new(&bytes[start..end])
            .read_to_end(&mut group).map_err(|e| e.to_string())?;
        data = Some(group);
    }
    if data.is_none() {
        let geo_dir = GEO_DIR
            .get_or_init(|| Mutex::new(String::new()))
            .lock()
            .unwrap()
            .clone();
        for base in [geo_dir, "/usr/local/x-ui/bin".to_string()] {
            if base.is_empty() {
                continue;
            }
            let path = std::path::Path::new(&base).join(name);
            if let Ok(st) = std::fs::symlink_metadata(&path) {
                if st.file_type().is_file() && st.len() <= 64 << 20 {
                    if let Ok(b) = std::fs::read(&path) {
                        data = Some(b);
                        break;
                    }
                }
            }
        }
    }
    let data = data.ok_or_else(|| format!("فهرست {} در {} پیدا نشد", tag, name))?;
    let mut group: Option<&[u8]> = None;
    let _ = fields(&data, |n, b, _| {
        if n == 1 {
            let b = b.unwrap_or(&[]);
            let _ = fields(b, |i, value, _| {
                if i == 1 {
                    if let Some(value) = value {
                        if ascii_eq_ignore_case(value, &tag) {
                            group = Some(b);
                            return false;
                        }
                    }
                }
                true
            });
        }
        group.is_none()
    });
    let group = group.ok_or_else(|| format!("فهرست {} در {} پیدا نشد", tag, name))?;
    let mut c = Collection::default();
    let mut bad = false;
    let res = fields(group, |n, b, _| {
        if n != 2 {
            return true;
        }
        let b = b.unwrap_or(&[]);
        let mut typ: u64 = 0;
        let mut value: Option<&[u8]> = None;
        if fields(b, |i, raw, num| {
            if is_ip {
                if i == 1 {
                    value = raw;
                }
                if i == 2 {
                    typ = num;
                }
            } else {
                if i == 1 {
                    typ = num;
                }
                if i == 2 {
                    value = raw;
                }
            }
            true
        })
        .is_err()
            || value.map_or(true, |v| v.is_empty())
        {
            bad = true;
            return false;
        }
        let value = value.unwrap();
        if is_ip {
            let addr: IpAddr = match value.len() {
                4 => IpAddr::V4(Ipv4Addr::new(value[0], value[1], value[2], value[3])),
                16 => {
                    let mut x = [0u8; 16];
                    x.copy_from_slice(value);
                    IpAddr::V6(Ipv6Addr::from(x))
                }
                _ => {
                    bad = true;
                    return false;
                }
            };
            let bits: u64 = if addr.is_ipv4() { 32 } else { 128 };
            if typ > bits {
                bad = true;
                return false;
            }
            if let Ok(net) = ipnet::IpNet::new(addr, typ as u8) {
                c.prefixes.insert(net.trunc());
            } else {
                bad = true;
                return false;
            }
        } else {
            let text = String::from_utf8_lossy(value).to_string();
            match typ {
                0 => c.words.push(text),
                1 => {
                    if let Ok(r) = regex::Regex::new(&text) {
                        c.regex.push(r);
                    }
                }
                2 => {
                    c.suffix.insert(text);
                }
                3 => {
                    c.exact.insert(text);
                }
                _ => {}
            }
        }
        true
    });
    if bad || res.is_err() {
        return Err(format!("ساختار دادهٔ {} معتبر نیست", name));
    }
    let c = Arc::new(c);
    cache.lock().unwrap().insert(key, c.clone());
    Ok(c)
}

