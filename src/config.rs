// Settings file: the panel, the local proxy, the exits traffic can leave
// through and the AI services it watches.
use crate::policy;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const HOLA: &str = "hola";
pub const DIRECT4: &str = "direct4";
pub const DIRECT6: &str = "direct6";
pub const WARP: &str = "warp";
pub const SOCKS5: &str = "socks5";
pub const XPROTON: &str = "xproton";
pub const HIDEROUTE: &str = "hideroute";
pub const HTTP: &str = "http";
pub const OPERA: &str = "opera";
pub const PSIPHON: &str = "psiphon";
pub const SSH: &str = "ssh";
pub const WG: &str = "wireguard";
pub const PROTON: &str = "proton";

pub fn kinds() -> &'static [&'static str] {
    &[
        WARP, PSIPHON, OPERA, HOLA, SSH, SOCKS5, HTTP, DIRECT4, DIRECT6, WG, XPROTON, HIDEROUTE,
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub controls: Controls,
    pub network: policy::Config,
    pub panel: Panel,
    pub proxy: Proxy,
    pub exits: Vec<Exit>,
    pub services: Vec<Service>,
    pub check_minutes: i64,
    pub same_country: bool,
    pub smart: bool,
    pub auto_rotate: bool,
    pub rotate_hourly: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub other: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            controls: Controls::default(),
            network: policy::Config::default(),
            panel: Panel::default(),
            proxy: Proxy::default(),
            exits: Vec::new(),
            services: Vec::new(),
            check_minutes: 0,
            same_country: false,
            smart: false,
            auto_rotate: false,
            rotate_hourly: 0,
            other: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Controls {
    pub fast: bool,
    pub standby: bool,
    pub stable: bool,
    pub recovery: bool,
    pub rules: HashMap<String,ServiceOptions>,
    pub telegram:bool,
    pub bot_admin:bool,
    pub bot_language:String,
    pub iran_updates:bool,
    pub token:String,
    pub chat:String,
    pub limits:HashMap<String,crate::controls::Limit>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ServiceOptions {
    pub path:String,
    pub expected:Vec<u16>,
    pub udp:String,
    pub quic:String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Panel {
    pub port: i64,
    pub path: String,
    pub user: String,
    pub salt: String,
    pub hash: String,
    pub key: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Proxy {
    pub listen: String,
    pub port: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pass: String,
}

impl Default for Proxy {
    fn default() -> Self {
        Proxy {
            listen: String::new(),
            port: 0,
            user: String::new(),
            pass: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Exit {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub recover_ip: bool,
    pub id: String,
    pub kind: String,
    pub name: String,
    pub enabled: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub address: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pass: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<WarpAccount>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub license: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub region: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub host_key: String,
}

impl Exit {
    pub fn tunnel(&self) -> bool {
        matches!(self.kind.as_str(), WG | PROTON)
            || (matches!(self.kind.as_str(), XPROTON | HIDEROUTE) && !self.key.is_empty())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct WarpAccount {
    pub id: String,
    pub token: String,
    pub private_key: String,
    pub peer_key: String,
    pub endpoint: String,
    pub v4: String,
    pub v6: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plus: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Service {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pin: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub priority: Vec<String>,
    pub domains: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub custom: bool,
}

pub fn default_services() -> Vec<Service> {
    let mk = |id: &str, name: &str, enabled: bool, doms: &[&str]| Service {
        id: id.into(),
        name: name.into(),
        enabled,
        pin: String::new(),
        priority: Vec::new(),
        domains: doms.iter().map(|s| s.to_string()).collect(),
        custom: false,
    };
    vec![
        mk(
            "chatgpt",
            "ChatGPT",
            true,
            &[
                "openai.com",
                "chatgpt.com",
                "chat.com",
                "oaistatic.com",
                "oaiusercontent.com",
                "sora.com",
                "openai.org",
                "chatgpt.livekit.cloud",
                "host.livekit.cloud",
                "turn.livekit.cloud",
            ],
        ),
        mk(
            "claude",
            "Claude",
            true,
            &[
                "claude.ai",
                "anthropic.com",
                "claude.com",
                "claudeusercontent.com",
                "clau.de",
            ],
        ),
        mk(
            "gemini",
            "Gemini",
            true,
            &[
                "gemini.google.com",
                "aistudio.google.com",
                "generativelanguage.googleapis.com",
                "ai.google.dev",
                "makersuite.google.com",
                "alkalimakersuite-pa.clients6.google.com",
                "alkalicore-pa.clients6.google.com",
                "notebooklm.google.com",
                "notebooklm.google",
                "labs.google",
                "deepmind.google",
                "geminiapi.google.com",
                "proactivebackend-pa.googleapis.com",
                "robinfrontend-pa.googleapis.com",
            ],
        ),
        mk(
            "copilot",
            "Copilot",
            false,
            &[
                "copilot.microsoft.com",
                "sydney.bing.com",
                "edgeservices.bing.com",
                "githubcopilot.com",
            ],
        ),
        mk(
            "perplexity",
            "Perplexity",
            false,
            &["perplexity.ai", "pplx.ai"],
        ),
        mk("grok", "Grok", false, &["grok.com", "x.ai"]),
        mk(
            "youtube",
            "YouTube",
            false,
            &[
                "youtube.com",
                "youtu.be",
                "googlevideo.com",
                "ytimg.com",
                "ggpht.com",
                "youtubei.googleapis.com",
                "youtube-nocookie.com",
            ],
        ),
        mk(
            "instagram",
            "Instagram",
            false,
            &["instagram.com", "cdninstagram.com", "ig.me", "fbcdn.net"],
        ),
    ]
}

pub struct Store {
    mu: Mutex<Config>,
    path: PathBuf,
    exit_names:Mutex<std::collections::HashMap<String,u64>>,
}

tokio::task_local! { static EXIT_NAME_OWNER:u64; }
pub(crate) struct ExitNameReservation<'a>{store:&'a Store,key:String,owner:u64}
impl ExitNameReservation<'_>{
    pub async fn scope<F:std::future::Future>(&self,future:F)->F::Output{
        EXIT_NAME_OWNER.scope(self.owner,future).await
    }
}
impl Drop for ExitNameReservation<'_>{
    fn drop(&mut self){
        let mut reserved=self.store.exit_names.lock().unwrap();
        if reserved.get(&self.key)==Some(&self.owner){reserved.remove(&self.key);}
    }
}

pub const DUPLICATE_EXIT_NAME:&str="This name already exists. Choose a different name.";
pub const EMPTY_EXIT_NAME:&str="Exit name cannot be empty.";

fn exit_name_key(name:&str)->String{
    use unicode_casefold::UnicodeCaseFold;
    use unicode_normalization::UnicodeNormalization;
    name.trim().nfkc().case_fold().map(|c|match c{'ي'|'ى'=>'ی','ك'=>'ک',_=>c})
        .nfkc().collect()
}

pub(crate) fn check_exit_name(cfg:&Config,id:&str,name:&str)->Result<(),String>{
    let key=exit_name_key(name);
    if key.is_empty(){return Err(EMPTY_EXIT_NAME.into())}
    if cfg.exits.iter().any(|x|x.id!=id && exit_name_key(&x.name)==key){
        return Err(DUPLICATE_EXIT_NAME.into())
    }
    Ok(())
}

impl Store {
    pub fn open(path: &Path) -> Result<Store, String> {
        let b = std::fs::read(path).map_err(|e| e.to_string())?;
        let mut c: Config =
            serde_json::from_slice(&b).map_err(|e| format!("{}: {}", path.display(), e))?;
        c.fill();
        Ok(Store {
            mu: Mutex::new(c),
            path: path.to_path_buf(),
            exit_names:Mutex::default(),
        })
    }

    pub fn create(path: &Path) -> Result<(Store, String), String> {
        if path.exists() {
            return Err(format!("already set up: {}", path.display()));
        }
        let pass = random_string(14);
        let mut c = Config {
            panel: Panel {
                port: free_port(40000, 60000)?,
                path: random_string(10),
                user: "admin".into(),
                key: random_string(32),
                ..Default::default()
            },
            proxy: Proxy {
                listen: "127.0.0.1".into(),
                port: free_port(20000, 40000)?,
                ..Default::default()
            },
            exits: vec![
                Exit {
                    id: "warp".into(),
                    kind: WARP.into(),
                    name: "WARP".into(),
                    enabled: true,
                    ..Default::default()
                },
                Exit {
                    id: "ipv4".into(),
                    kind: DIRECT4.into(),
                    name: "IPv4 سرور".into(),
                    enabled: true,
                    ..Default::default()
                },
                Exit {
                    id: "ipv6".into(),
                    kind: DIRECT6.into(),
                    name: "IPv6 سرور".into(),
                    enabled: true,
                    ..Default::default()
                },
            ],
            services: default_services(),
            check_minutes: 10,
            same_country: true,
            auto_rotate: true,
            rotate_hourly: 4,
            ..Default::default()
        };
        c.panel.set_password(&pass);
        let s = Store {
            mu: Mutex::new(c),
            path: path.to_path_buf(),
            exit_names:Mutex::default(),
        };
        s.save()?;
        Ok((s, pass))
    }

    pub fn get(&self) -> Config {
        self.mu.lock().unwrap().clone()
    }

    pub(crate) fn reserve_exit_name(&self,id:&str,name:&str)->Result<ExitNameReservation<'_>,String>{
        let cfg=self.mu.lock().unwrap();
        let key=exit_name_key(name);
        if key.is_empty(){return Err(EMPTY_EXIT_NAME.into())}
        if !cfg.exit(id).is_some_and(|x|x.name==name){check_exit_name(&cfg,id,name)?}
        let mut reserved=self.exit_names.lock().unwrap();
        if reserved.contains_key(&key){return Err(DUPLICATE_EXIT_NAME.into())}
        let owner=rand::random::<u64>();
        reserved.insert(key.clone(),owner);
        Ok(ExitNameReservation{store:self,key,owner})
    }

    pub fn update<F: FnOnce(&mut Config) -> Result<(), String>>(&self, f: F) -> Result<(), String> {
        let mut guard = self.mu.lock().unwrap();
        let mut c = guard.clone();
        f(&mut c)?;
        let reserved=self.exit_names.lock().unwrap();
        let owner=EXIT_NAME_OWNER.try_with(|v|*v).ok();
        for x in &c.exits{
            if guard.exit(&x.id).is_some_and(|old|old.name==x.name){continue}
            if reserved.get(&exit_name_key(&x.name)).is_some_and(|id|Some(*id)!=owner){
                return Err(DUPLICATE_EXIT_NAME.into())
            }
            check_exit_name(&c,&x.id,&x.name)?;
        }
        drop(reserved);
        c.validate()?;
        let old = guard.clone();
        *guard = c;
        if let Err(e) = self.save_locked(&guard) {
            *guard = old;
            return Err(e);
        }
        Ok(())
    }

    fn save(&self) -> Result<(), String> {
        self.save_locked(&self.mu.lock().unwrap())
    }

    fn save_locked(&self, c: &Config) -> Result<(), String> {
        let b = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
        if let Some(dir) = self.path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
                }
            }
        }
        use std::io::Write;
        let tmp=self.path.with_file_name(format!(".config-{}",random_string(20)));
        let mut opts=std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file=opts.open(&tmp).map_err(|e|e.to_string())?;
        let result=file.write_all(&b).and_then(|_|file.sync_all())
            .and_then(|_|std::fs::rename(&tmp,&self.path));
        if result.is_err(){let _=std::fs::remove_file(&tmp);}
        result.map_err(|e| e.to_string())
    }
}

impl Config {
    pub fn fill(&mut self) {
        if self.check_minutes <= 0 {
            self.check_minutes = 10;
        }
        if self.rotate_hourly <= 0 {
            self.rotate_hourly = 4;
        }
        if self.proxy.listen.is_empty() {
            self.proxy.listen = "127.0.0.1".into();
        }
        let have: HashSet<String> = self.services.iter().map(|s| s.id.clone()).collect();
        for mut s in default_services() {
            if !have.contains(&s.id) {
                s.enabled = false;
                self.services.push(s);
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let ctl=&self.controls;
        if !matches!(ctl.bot_language.as_str(),""|"fa"|"en"){return Err("Invalid bot language".into())}
        if ctl.bot_admin && (!ctl.telegram || !ctl.chat.parse::<i64>().is_ok_and(|v|v>0 && v.to_string()==ctl.chat)){
            return Err("مدیریت ربات نیاز به اعلان فعال و شناسه عددی گفت‌وگوی خصوصی دارد".into())
        }
        if ctl.telegram && (ctl.chat.parse::<i64>().is_err() || !crate::controls::valid_token(&ctl.token)){
            return Err("Invalid Telegram credentials".into())
        }
        if ctl.rules.len()>1024 || ctl.limits.len()>512 || ctl.token.len()>128 || ctl.chat.len()>32{
            return Err("Invalid control settings".into())
        }
        for rule in self.controls.rules.values(){
            if !rule.path.is_empty() && (!rule.path.starts_with('/') || rule.path.starts_with("//")
                || rule.path.len()>512 || !rule.path.bytes().all(|b|b.is_ascii_graphic() && !b"\\?#".contains(&b)))
                || rule.expected.len()>16 || rule.expected.iter().any(|n|!matches!(n,200..=399|401|404|405))
                || [&rule.udp,&rule.quic].iter().any(|mode|!matches!(mode.as_str(),""|"allow"|"block")){
                return Err("Invalid service probe or UDP policy".into())
            }
        }
        let mut ids: HashMap<String, bool> = HashMap::new();
        for e in &self.exits {
            if e.id.is_empty() || e.id.starts_with("lane:") || ids.contains_key(&e.id) {
                return Err(format!("exit id {:?} is empty or used twice", e.id));
            }
            ids.insert(e.id.clone(), true);
            match e.kind.as_str() {
                HOLA => {
                    let ok = e.region.chars().count() == 2
                        && e.region.chars().all(|c| c.is_ascii_uppercase());
                    if !ok {
                        return Err("کد کشور Hola معتبر نیست".into());
                    }
                }
                DIRECT4 | DIRECT6 | WARP | PSIPHON => {}
                WG | PROTON => {
                    crate::warp::parse_conf(&e.key)?;
                    if !e.pass.is_empty() || !e.user.is_empty() || !e.address.is_empty() {
                        return Err("WireGuard requires only a .conf file".into());
                    }
                }
                OPERA => {
                    if e.region != "EU" && e.region != "AS" && e.region != "AM" {
                        return Err(format!("{}: Opera's region is EU, AS or AM", e.name));
                    }
                }
                XPROTON | HIDEROUTE => {
                    if e.tunnel() { crate::warp::parse_conf(&e.key)?; }
                    if !e.user.is_empty() || !e.pass.is_empty()
                        || (!e.region.is_empty() && (e.region.len()!=2 || !e.region.bytes().all(|b|b.is_ascii_uppercase()))) {
                        return Err("Invalid provider settings".into());
                    }
                }
                SOCKS5 | HTTP | SSH => {
                    if split_host_port(&e.address).is_err() {
                        return Err(format!("{}: address must be host:port", e.name));
                    }
                    if e.kind == SSH
                        && (e.user.is_empty() || (e.pass.is_empty() && e.key.is_empty()))
                    {
                        return Err(format!(
                            "{}: SSH needs a username and a password or key",
                            e.name
                        ));
                    }
                }
                _ => return Err(format!("unknown exit kind {:?}", e.kind)),
            }
        }
        for s in &self.services {
            let mut seen = HashSet::new();
            for id in &s.priority {
                if !s.pin.is_empty()
                    || !ids.contains_key(id)
                    || !seen.insert(id)
                    || matches!(id.as_str(), "block" | "direct")
                {
                    return Err(format!("فهرست اولویت خروجی‌های {} معتبر نیست", s.name));
                }
            }
            if !s.pin.is_empty() && !ids.contains_key(&s.pin) {
                return Err(format!(
                    "{} is pinned to an exit that no longer exists",
                    s.name
                ));
            }
        }
        if !self.other.is_empty() && !ids.contains_key(&self.other) {
            return Err("the exit for other traffic no longer exists".into());
        }
        if !(1..=65535).contains(&self.proxy.port) || !(1..=65535).contains(&self.panel.port) {
            return Err("ports must be 1-65535".into());
        }
        if self.proxy.port == self.panel.port {
            return Err("the proxy and the panel need different ports".into());
        }
        if self.proxy.listen != "127.0.0.1"
            && (self.proxy.user.is_empty() || self.proxy.pass.is_empty())
        {
            return Err("a proxy open to the internet needs a username and password".into());
        }
        let mut ports: HashSet<i64> = HashSet::new();
        ports.insert(self.panel.port);
        ports.insert(self.proxy.port);
        self.network.validate(&ids, &mut ports)?;
        for e in self.exits.iter().filter(|e| matches!(e.kind.as_str(), XPROTON | HIDEROUTE)) {
            let port=e.address.strip_prefix("127.0.0.1:").and_then(|s|s.parse::<u16>().ok())
                .filter(|p| *p!=0 && e.address==format!("127.0.0.1:{p}"))
                .ok_or("Expected 127.0.0.1:port")?;
            if !ports.insert(i64::from(port)) {
                return Err(format!("Local port {port} is already in use by DARVAZEH"));
            }
        }
        Ok(())
    }

    pub fn exit(&self, id: &str) -> Option<&Exit> {
        self.exits.iter().find(|x| x.id == id)
    }

    pub fn exit_mut(&mut self, id: &str) -> Option<&mut Exit> {
        self.exits.iter_mut().find(|x| x.id == id)
    }

    pub fn service(&self, id: &str) -> Option<&Service> {
        self.services.iter().find(|s| s.id == id)
    }

    pub fn service_mut(&mut self, id: &str) -> Option<&mut Service> {
        self.services.iter_mut().find(|s| s.id == id)
    }

    pub fn new_service_id(&self, name: &str) -> String {
        let mut base: String = name
            .to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            .collect();
        if base.is_empty() {
            base = "service".into();
        }
        if base.len() > 20 {
            base.truncate(20);
        }
        let mut id = base.clone();
        let mut n = 2;
        while self.service(&id).is_some() {
            id = format!("{}{}", base, n);
            n += 1;
        }
        id
    }

    pub fn new_exit_id(&self, base: &str) -> String {
        let mut id = base.to_string();
        let mut n = 2;
        while self.exit(&id).is_some() {
            id = format!("{}{}", base, n);
            n += 1;
        }
        id
    }
}

impl Panel {
    pub fn username(raw: &str) -> Result<&str, String> {
        let user = raw.trim();
        if !(1..=64).contains(&user.chars().count())
            || !user.chars().all(|c| c.is_alphanumeric() || "._-@+".contains(c))
        {
            return Err("نام کاربری باید ۱ تا ۶۴ نویسه و شامل حروف، عدد یا . _ - @ + باشد.".into());
        }
        Ok(user)
    }

    pub fn normalize_path(raw: &str) -> Result<String, String> {
        let value = raw.trim();
        let value = value.strip_prefix('/').unwrap_or(value);
        let value = value.strip_suffix('/').unwrap_or(value);
        if !(4..=64).contains(&value.len())
            || !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err("مسیر باید ۴ تا ۶۴ نویسه باشد؛ فقط حروف انگلیسی، عدد، خط تیره و زیرخط مجاز است.".into());
        }
        Ok(value.to_owned())
    }

    pub fn set_password(&mut self, pass: &str) {
        self.salt = random_string(32);
        self.hash = self.password_hash(pass);
    }

    fn password_hash(&self,pass:&str)->String {
        use ring::pbkdf2;
        let mut out=[0u8;32];
        pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256,std::num::NonZeroU32::new(600_000).unwrap(),
            self.salt.as_bytes(),pass.as_bytes(),&mut out);
        format!("pbkdf2-sha256$600000${}",hex::encode(out))
    }

    pub fn check_password(&self, user: &str, pass: &str) -> bool {
        // Preserve old installations without rewriting credentials during upgrade.
        let want = if self.hash.len()==64 {
            let mut h = Sha256::new();
            h.update(self.salt.as_bytes());
            h.update(pass.as_bytes());
            hex::encode(h.finalize())
        }else{self.password_hash(pass)};
        use subtle::ConstantTimeEq;
        let ok_user = user.as_bytes().ct_eq(self.user.as_bytes()).into();
        let ok_pass = want.as_bytes().ct_eq(self.hash.as_bytes()).into();
        ok_user && ok_pass
    }
}

pub fn normalize_domains(input: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for raw in input {
        for piece in raw.split(|c: char| c == ',' || c == '،' || c.is_whitespace()) {
            let mut d = piece.trim().to_lowercase();
            if let Some(x) = d.strip_prefix("domain:") {
                d = x.to_string();
            }
            if let Some(i) = d.find("://") {
                d = d[i + 3..].to_string();
            }
            if let Some((a, _)) = d.split_once('/') {
                d = a.to_string();
            }
            if let Ok((h, _)) = split_host_port(&d) {
                d = h;
            }
            let d = d
                .trim_start_matches(|c| c == '*' || c == '.')
                .trim_end_matches('.')
                .to_string();
            if d.is_empty() {
                continue;
            }
            if !d.contains('.') || d.contains(|c| "\"'<>@ ".contains(c)) {
                return Err(format!("دامنه‌ی «{}» درست نیست", d));
            }
            if seen.insert(d.clone()) {
                out.push(d);
            }
        }
    }
    if out.is_empty() {
        return Err("دست‌کم یک دامنه لازم است".into());
    }
    if out.len() > 300 {
        return Err("حداکثر ۳۰۰ دامنه".into());
    }
    Ok(out)
}

/// Splits host:port the way Go's net.SplitHostPort does for the common cases.
pub fn split_host_port(s: &str) -> Result<(String, String), String> {
    if s.is_empty() {
        return Err("missing port".into());
    }
    if let Some(rest) = s.strip_prefix('[') {
        let end = rest.find(']').ok_or("missing ']'")?;
        let host = &rest[..end];
        let after = &rest[end + 1..];
        let port = after.strip_prefix(':').ok_or("missing port")?;
        if port.is_empty() {
            return Err("missing port".into());
        }
        return Ok((host.to_string(), port.to_string()));
    }
    let i = s.rfind(':').ok_or("missing port")?;
    let host = &s[..i];
    let port = &s[i + 1..];
    if host.contains(':') || host.contains('[') || host.contains(']') {
        return Err("too many colons".into());
    }
    if port.is_empty() {
        return Err("missing port".into());
    }
    Ok((host.to_string(), port.to_string()))
}

pub fn join_host_port(host: &str, port: &str) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{}]:{}", host, port)
    } else {
        format!("{}:{}", host, port)
    }
}

const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";

pub fn random_string(n: usize) -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..n)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect()
}

/// Picks a random TCP port in [lo, hi) that nothing listens on.
fn free_port(lo: u16, hi: u16) -> Result<i64, String> {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    for _ in 0..50 {
        let p = rng.gen_range(lo..hi);
        if let Ok(l) = std::net::TcpListener::bind(("0.0.0.0", p)) {
            drop(l);
            return Ok(p as i64);
        }
    }
    Err("پورت آزاد برای راه‌اندازی پیدا نشد".into())
}
