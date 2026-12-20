use crate::check::{self, CheckResult, Probe, Trace};
use crate::config::{self, Config, Exit, Service, Store};
use crate::exit::{self, Options};
use crate::policy;
use crate::stream::{BoxStream, Dialer};
use crate::warp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::Notify;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExitState {
    #[serde(default)]
    pub last_success: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    reliability: HashMap<String, f64>,
    #[serde(default)]
    pub speed: Option<Speed>,
    pub id: String,
    #[serde(default)]
    pub trace: Trace,
    pub up: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub err: String,
    #[serde(default, deserialize_with = "policy::nullable")]
    pub results: HashMap<String, CheckResult>,
    #[serde(default)]
    pub checked_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub checking: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hola_retry_at: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ServiceState {
    #[serde(default)]
    pub last_response: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub last_response_exit: String,
    #[serde(default)]
    pub last_failure: String,
    pub id: String,
    pub exit: String,
    pub state: String,
    #[serde(default)]
    pub since: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub at: chrono::DateTime<chrono::Utc>,
    pub kind: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub exits: Vec<ExitState>,
    pub services: Vec<ServiceState>,
    pub events: Vec<Event>,
    pub last_run: Option<chrono::DateTime<chrono::Utc>>,
    pub running: bool,
    pub next_run: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default, deserialize_with = "policy::nullable")]
    exits: HashMap<String, ExitState>,
    #[serde(default, deserialize_with = "policy::nullable")]
    services: HashMap<String, ServiceState>,
    #[serde(default, deserialize_with = "policy::nullable")]
    events: Vec<Event>,
    last_run: Option<chrono::DateTime<chrono::Utc>>,
}

pub struct Engine {
    pub monitor: Arc<crate::observe::Monitor>,
    store: Arc<Store>,
    dir: std::path::PathBuf,
    probes: HashMap<String, Vec<Probe>>,
    inner: Mutex<Inner>,
    notify: Notify,
    reload_lock: tokio::sync::Mutex<()>,
    rotation_lock: tokio::sync::Mutex<()>,
}

struct Inner {
    routes: HashMap<String, RouteWatch>,
    dialers: HashMap<String, Arc<dyn Dialer>>,
    built: HashMap<String, String>,
    building: HashMap<String, String>,
    exits: HashMap<String, ExitState>,
    services: HashMap<String, ServiceState>,
    events: Vec<Event>,
    rotations: Vec<Instant>,
    last_run: Option<chrono::DateTime<chrono::Utc>>,
    running: bool,
    counters: HashMap<(String, policy::Rule), Arc<MeterCounter>>,
}

struct RouteWatch {
    pin: String,
    priority: Vec<String>,
    selected: String,
    changed: tokio::sync::watch::Sender<()>,
}

fn matching_service<'a>(cfg: &'a Config, host: &str) -> Option<&'a Service> {
    cfg.services.iter().rev().filter(|s| s.enabled)
        .filter_map(|s| {
            let len = s.domains.iter()
                .filter(|d| host == d.as_str() || host.ends_with(&format!(".{d}")))
                .map(String::len).max()?;
            Some((s, len))
        })
        .max_by_key(|(s, len)| (!s.priority.is_empty(), !s.pin.is_empty(), *len))
        .map(|(s, _)| s)
}

#[derive(Default)]
struct MeterCounter {
    connections: AtomicI64,
    bytes: AtomicI64,
}





impl Engine {
    pub fn new(store: Arc<Store>, dir: &str) -> Arc<Self> {
        let probes = check::load_probes(&std::path::Path::new(dir).join("probes.json"));
        let e = Arc::new(Engine {
            monitor: crate::observe::Monitor::new(dir),
            store,
            dir: std::path::PathBuf::from(dir),
            probes,
            inner: Mutex::new(Inner {
                routes: HashMap::new(),
                dialers: HashMap::new(),
                built: HashMap::new(),
                building: HashMap::new(),
                exits: HashMap::new(),
                services: HashMap::new(),
                events: Vec::new(),
                rotations: Vec::new(),
                last_run: None,
                running: false,
                counters: HashMap::new(),
            }),
            notify: Notify::new(),
            reload_lock: tokio::sync::Mutex::new(()),
            rotation_lock: tokio::sync::Mutex::new(()),
        });
        e.load();
        e
    }

    pub async fn run(self: Arc<Self>) {
        self.reload().await;
        tokio::join!(self.periodic_checks(), self.retry_hola());
    }

    async fn retry_hola(self: &Arc<Self>) {
        loop {
            let next = self.inner.lock().unwrap().exits.values()
                .filter_map(|x| x.hola_retry_at).min();
            let delay = next.map(|at| at.saturating_sub(chrono::Utc::now().timestamp()))
                .unwrap_or(30).clamp(1, 30);
            tokio::time::sleep(Duration::from_secs(delay as u64)).await;
            if next.is_some_and(|at| at <= chrono::Utc::now().timestamp()) {
                self.reload().await;
            }
        }
    }

    async fn periodic_checks(self: &Arc<Self>) {
        loop {
            self.check_all().await;
            let mins = self.store.get().check_minutes.max(1) as u64;
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(mins * 60)) => {}
                _ = self.notify.notified() => {}
            }
        }
    }

    pub fn check_now(&self) {
        self.notify.notify_one();
    }
    pub fn sniff_torrent(&self, id: &str) -> bool {
        self.store
            .get()
            .network
            .profile_for(id)
            .is_ok_and(|p| p.rules.iter().any(|r| r.torrent && !r.disabled))
    }

    pub fn close(&self) {
        let mut st = self.inner.lock().unwrap();
        for (_, d) in st.dialers.drain() {
            d.close();
        }
        st.building.clear();
    }

    pub fn dialer(&self, id: &str) -> Option<Arc<dyn Dialer>> {
        self.inner.lock().unwrap().dialers.get(id).cloned()
    }

    pub fn exit_state(&self, id: &str) -> Option<ExitState> {
        self.inner.lock().unwrap().exits.get(id).cloned()
    }

    pub fn snapshot(&self) -> Snapshot {
        let cfg = self.store.get();
        let st = self.inner.lock().unwrap();
        let exits: Vec<ExitState> = cfg
            .exits
            .iter()
            .filter_map(|x| st.exits.get(&x.id).cloned())
            .collect();
        let services: Vec<ServiceState> = cfg
            .services
            .iter()
            .map(|s| {
                st.services.get(&s.id).cloned().unwrap_or(ServiceState {
                    id: s.id.clone(),
                    state: "down".into(),
                    ..Default::default()
                })
            })
            .collect();
        let mut events = st.events.clone();
        events.reverse();
        if events.len() > 50 {
            events.truncate(50);
        }
        let next_run = st
            .last_run
            .map(|t| t + chrono::Duration::minutes(cfg.check_minutes.max(1)));
        Snapshot {
            exits,
            services,
            events,
            last_run: st.last_run,
            running: st.running,
            next_run,
        }
    }

    fn event(&self, kind: &str, text: String) {
        eprintln!("{}: {}", kind, text);
        let mut st = self.inner.lock().unwrap();
        st.events.push(Event {
            at: chrono::Utc::now(),
            kind: kind.into(),
            text,
        });
        if st.events.len() > 200 {
            let drain = st.events.len() - 200;
            st.events.drain(0..drain);
        }
    }

    pub fn data_dir(&self) -> &std::path::Path {
        &self.dir
    }

    fn sig(x: &Exit) -> String {
        let mut x = x.clone();
        x.recover_ip = false;
        x.host_key.clear();
        x.name.clear();
        serde_json::to_string(&x).unwrap_or_default()
    }

    fn options(self: &Arc<Self>, id: String) -> Options {
        let store = self.store.clone();
        Options {
            data_dir: self.dir.to_string_lossy().into_owned(),
            on_host_key: Some(Arc::new(move |key: String| {
                let _ = store.update(|c| {
                    if let Some(x) = c.exit_mut(&id) {
                        if x.host_key.is_empty() {
                            x.host_key = key.clone();
                        }
                    }
                    Ok(())
                });
            })),
        }
    }

    pub async fn reload(self: &Arc<Self>) {
        let _lock = self.reload_lock.lock().await;
        let cfg = self.store.get();
        let mut to_start: Vec<(Exit, String)> = Vec::new();
        let mut to_close: Vec<Arc<dyn Dialer>> = Vec::new();
        {
            let mut st = self.inner.lock().unwrap();
            let keep: std::collections::HashSet<String> =
                cfg.exits.iter().map(|x| x.id.clone()).collect();
            for x in &cfg.exits {
                if !st.exits.contains_key(&x.id) {
                    st.exits.insert(
                        x.id.clone(),
                        ExitState {
                            id: x.id.clone(),
                            results: HashMap::new(),
                            ..Default::default()
                        },
                    );
                }
                let sig = Self::sig(x);
                if x.enabled && x.kind == config::HOLA
                    && st.exits[&x.id].hola_retry_at.is_some_and(|at| chrono::Utc::now().timestamp() < at)
                {
                    continue;
                }
                if let Some(es) = st.exits.get_mut(&x.id) {
                    es.hola_retry_at = None;
                }
                let already = st.built.get(&x.id) == Some(&sig)
                    && (st.dialers.get(&x.id).is_some_and(|d| !d.stopped())
                        || st.building.get(&x.id) == Some(&sig));
                if already {
                    continue;
                }
                if let Some(d) = st.dialers.remove(&x.id) {
                    if matches!(x.kind.as_str(),config::PSIPHON|config::WG|config::PROTON) {
                        d.close()
                    } else {
                        to_close.push(d)
                    }
                }
                if let Some(es) = st.exits.get_mut(&x.id) {
                    es.checking = false;
                    if !x.enabled {
                        es.up = false;
                        es.results.clear();
                        es.err.clear()
                    }
                }
                st.built.remove(&x.id);
                st.building.remove(&x.id);
                if !x.enabled || (x.kind == config::WARP && x.account.is_none()) {
                    continue;
                }
                if exit::slow(&x.kind) {
                    st.built.insert(x.id.clone(), sig.clone());
                    st.building.insert(x.id.clone(), sig.clone());
                    if let Some(es) = st.exits.get_mut(&x.id) {
                        es.up = false;
                        es.err = "در حال راه‌اندازی…".into();
                        es.results.clear();
                    }
                    to_start.push((x.clone(), sig));
                    continue;
                }
                // fast kinds build inline later
                to_start.push((x.clone(), sig));
            }
            for id in st.dialers.keys().cloned().collect::<Vec<_>>() {
                if !keep.contains(&id) {
                    if let Some(d) = st.dialers.remove(&id) {
                        d.close();
                    }
                    st.built.remove(&id);
                }
            }
            st.exits.retain(|id, _| keep.contains(id));
            st.building.retain(|id, _| keep.contains(id));
        }
        for d in to_close {
            let dd = d.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(90)).await;
                dd.close();
            });
        }
        for (x, sig) in to_start {
            if exit::slow(&x.kind) {
                let eng = self.clone();
                tokio::spawn(async move {
                    eng.build_slow(x, sig).await;
                });
            } else {
                let opts = self.options(x.id.clone());
                match exit::new(&x, &opts).await {
                    Ok(d) => {
                        let mut st = self.inner.lock().unwrap();
                        st.dialers.insert(x.id.clone(), d);
                        st.built.insert(x.id.clone(), sig);
                    }
                    Err(err) => {
                        let mut st = self.inner.lock().unwrap();
                        if let Some(es) = st.exits.get_mut(&x.id) {
                            es.err = err;
                            es.up = false;
                        }
                    }
                }
            }
        }
        self.choose(&self.store.get(), true);
        self.save();
    }

    async fn build_slow(self: Arc<Self>, x: Exit, sig: String) {
        let opts = self.options(x.id.clone());
        let res = tokio::time::timeout(Duration::from_secs(6 * 60), exit::new(&x, &opts)).await;
        let (dial, failure) = match res {
            Ok(Ok(d)) => (Some(d), String::new()),
            Ok(Err(message)) if matches!(x.kind.as_str(), config::HOLA | config::PSIPHON) => {
                (None, message)
            }
            _ => (None, "وصل نشد".into()),
        };
        if let Some(ref d) = dial {
            let _ = d.wait_ready(Duration::from_secs(90)).await;
        }
        {
            let mut st = self.inner.lock().unwrap();
            if st.building.get(&x.id) != Some(&sig) {
                if let Some(d) = dial {
                    d.close();
                }
                return;
            }
            st.building.remove(&x.id);
            match dial {
                Some(d) => {
                    st.dialers.insert(x.id.clone(), d);
                    if let Some(es) = st.exits.get_mut(&x.id) {
                        es.err.clear();
                    }
                }
                None => {
                    st.built.remove(&x.id);
                    if let Some(es) = st.exits.get_mut(&x.id) {
                        es.hola_retry_at = (x.kind == config::HOLA && failure == exit::HOLA_LIMIT)
                            .then(|| chrono::Utc::now().timestamp() + 30 * 60);
                        es.err = failure;
                        es.up = false;
                        es.results.clear();
                    }
                }
            }
        }
        // test after build
        let cfg = self.store.get();
        if let Some(ex) = cfg.exit(&x.id).cloned() {
            self.check_exit(&cfg, &ex).await;
        }
        self.choose(&self.store.get(), false);
        self.save();
    }
}

impl Engine {
    pub async fn check_all(self: &Arc<Self>) {
        {
            let mut st = self.inner.lock().unwrap();
            if st.running {
                return;
            }
            st.running = true;
        }
        let res = self.check_all_inner().await;
        {
            let mut st = self.inner.lock().unwrap();
            st.running = false;
            st.last_run = Some(chrono::Utc::now());
        }
        if let Err(e) = res {
            self.event("error", e);
        }
        self.save();
    }

    async fn check_all_inner(self: &Arc<Self>) -> Result<(), String> {
        self.ensure_warp().await;
        let cfg = self.store.get();
        // A failed helper launch leaves no dialer to probe. Retry on the next
        // scheduled or manual check without disturbing healthy connections.
        let restart_hola = {
            let st = self.inner.lock().unwrap();
            cfg.exits.iter().any(|x| {
                x.enabled
                    && x.kind == config::HOLA
                    && !st.exits.get(&x.id).and_then(|e| e.hola_retry_at)
                        .is_some_and(|at| at > chrono::Utc::now().timestamp())
                    && !st.building.contains_key(&x.id)
                    && st.dialers.get(&x.id).is_none_or(|d| d.stopped())
            })
        };
        if restart_hola {
            self.reload().await;
        }
        let exits = cfg.exits.clone();
        futures::future::join_all(
            exits
                .iter()
                .filter(|x| x.enabled)
                .map(|x| self.check_exit(&cfg, x)),
        )
        .await;
        let cfg = self.store.get();
        self.choose(&cfg, false);
        let mut attempted = std::collections::HashSet::new();
        for x in cfg.exits.iter().filter(|x| x.kind == config::WARP && x.enabled && x.recover_ip) {
            let Some(issue) = self.exit_state(&x.id).and_then(|s| s.warp_issue(&cfg, x)) else {
                continue;
            };
            attempted.insert(x.id.clone());
            // A transient failure must not cost a registration.
            tokio::time::sleep(Duration::from_secs(2)).await;
            if self.store.get().exit(&x.id) != Some(x) { continue; }
            self.check_exit(&cfg, x).await;
            let fresh = self.store.get();
            if fresh.exit(&x.id) != Some(x)
                || self.exit_state(&x.id).and_then(|s| s.warp_issue(&fresh, x)) != Some(issue.clone())
            {
                continue;
            }
            if let Err(err) = self.rotate(x, Rotation::Recovery(&issue)).await {
                self.event("error",format!("{}: بازیابی خودکار انجام نشد؛ {err}",x.name));
            }
        }
        let cfg = self.store.get();
        self.choose(&cfg, false);
        let stuck = self.stuck_locked(&cfg);
        if cfg.auto_rotate && !stuck.is_empty() {
            self.auto_rotate(&cfg, &attempted).await;
        }
        Ok(())
    }

    async fn ensure_warp(self: &Arc<Self>) {
        let cfg = self.store.get();
        let need: Vec<Exit> = cfg
            .exits
            .iter()
            .filter(|x| x.kind == config::WARP && x.enabled && x.account.is_none())
            .cloned()
            .collect();
        for x in &need {
            match warp::register(&x.license).await {
                Ok(acc) => {
                    if let Err(err) = self.store.update(|c| {
                        let ex = c
                            .exit_mut(&x.id)
                            .filter(|ex| **ex == *x)
                            .ok_or("تنظیمات تغییر کرده است")?;
                        ex.account = Some(acc);
                        Ok(())
                    }) {
                        self.event("error", err);
                        continue;
                    }
                    self.event("info", format!("{}: حساب WARP ساخته شد", x.name));
                }
                Err(err) => {
                    self.event("error", format!("{}: ساخت حساب WARP نشد: {}", x.name, err));
                    let mut st = self.inner.lock().unwrap();
                    if let Some(es) = st.exits.get_mut(&x.id) {
                        es.err = err;
                        es.up = false;
                    }
                }
            }
        }
        if !need.is_empty() {
            self.reload().await;
        }
    }

    async fn check_exit(&self, cfg: &Config, x: &Exit) {
        let mut dial = {
            let mut st = self.inner.lock().unwrap();
            let Some(dial) = st.dialers.get(&x.id).cloned() else { return };
            let Some(es) = st.exits.get_mut(&x.id) else { return };
            if es.checking { return; }
            es.checking = true;
            dial
        };
        let started = chrono::Utc::now();
        let mut probe = check::trace_exit(dial.as_ref(), Duration::from_secs(12)).await;
        // A connected UDP socket keeps the old address even when the peer's
        // hostname changes. Probe one fresh session before publishing a swap.
        if probe.is_err() && matches!(x.kind.as_str(), config::WG | config::PROTON)
            && self.dialer(&x.id).is_some_and(|current| Arc::ptr_eq(&current, &dial))
        {
            if let Ok(candidate) = warp::start_conf(&x.key).await {
                if let Ok(trace) = check::trace_exit(candidate.as_ref(), Duration::from_secs(12)).await {
                    let mut st = self.inner.lock().unwrap();
                    if !st.dialers.get(&x.id).is_some_and(|current| Arc::ptr_eq(current, &dial)) {
                        return;
                    }
                    st.dialers.insert(x.id.clone(), candidate.clone());
                    dial = candidate;
                    probe = Ok(trace);
                }
            }
        }
        let (trace, up, err) = match probe {
            Ok(t) => (t, true, String::new()),
            Err(e) => (Trace::default(), false, friendly(&x.kind, &e)),
        };
        let mut results = HashMap::new();
        if up {
            let protected = Protected(dial.clone());
            results = futures::future::join_all(
                cfg.services
                    .iter()
                    .filter(|s| s.enabled && (s.priority.is_empty() || s.priority.contains(&x.id)))
                    .map(|s| async {
                        (
                            s.id.clone(),
                            check::service(&protected, &self.probes_for(s)).await,
                        )
                    }),
            )
            .await
            .into_iter()
            .collect();
        }
        let mut st = self.inner.lock().unwrap();
        if !st.dialers.get(&x.id).is_some_and(|d| Arc::ptr_eq(d, &dial)) {
            return;
        }
        if let Some(es) = st.exits.get_mut(&x.id) {
            if up {
                es.last_success = Some(chrono::Utc::now());
                for (id,previous) in &es.results {
                    if previous.at>started && previous.state==check::ERROR {
                        results.insert(id.clone(),previous.clone());
                    }
                }
                self.monitor.record_ip(&x.id, &trace);
                es.trace = trace;
            }
            es.reliability.retain(|id,_| cfg.service(id).is_some());
            for service in cfg.services.iter().filter(|s| s.enabled && (s.priority.is_empty() || s.priority.contains(&x.id))) {
                let success = results.get(&service.id).is_some_and(|r| r.state == check::OK);
                let value = es.reliability.entry(service.id.clone()).or_insert(1.0);
                *value = 0.8 * *value + if success { 0.2 } else { 0.0 };
            }
            es.up = up;
            es.err = err;
            es.results = results;
            es.checked_at = Some(chrono::Utc::now());
            es.checking = false;
        }
    }

    fn probes_for(&self, s: &Service) -> Vec<Probe> {
        if let Some(p) = self.probes.get(&s.id) {
            return p.clone();
        }
        check::generic(&s.domains)
    }

    pub fn refresh_selection(&self) {
        self.choose(&self.store.get(), true);
        self.save();
    }

    fn choose(&self, cfg: &Config, quiet: bool) {
        let mut st = self.inner.lock().unwrap();
        for s in &cfg.services {
            let Inner {
                services,
                exits,
                events,
                dialers,
                ..
            } = &mut *st;
            let cur = services
                .entry(s.id.clone())
                .or_insert_with(|| ServiceState {
                    id: s.id.clone(),
                    state: "down".into(),
                    ..Default::default()
                });
            if !s.enabled {
                cur.exit.clear();
                cur.state.clear();
                cur.reason = "خاموش".into();
                continue;
            }
            if !s.pin.is_empty() {
                if cur.exit != s.pin {
                    cur.since = Some(chrono::Utc::now());
                }
                cur.exit = s.pin.clone();
                cur.reason = "ثابت روی این خروجی".into();
                cur.state = exits
                    .get(&s.pin)
                    .filter(|es| es.up)
                    .and_then(|es| es.results.get(&s.id))
                    .map(|r| r.state.clone())
                    .unwrap_or_else(|| "down".into());
                continue;
            }
            let prev_country = exits
                .get(&cur.exit)
                .map(|e| e.trace.country.clone())
                .unwrap_or_default();
            let works = |id: &str| -> bool {
                cfg.exit(id).is_some_and(|x| x.enabled)
                    && dialers.contains_key(id)
                    && exits
                        .get(id)
                        .map(|e| {
                            e.up && e
                                .results
                                .get(&s.id)
                                .map(|r| r.state == check::OK)
                                .unwrap_or(false)
                        })
                        .unwrap_or(false)
            };
            if !s.priority.is_empty() {
                let selected = s
                    .priority
                    .iter()
                    .enumerate()
                    .find(|(_, id)| dialers.contains_key(*id) && works(id));
                let next = selected.map(|(_, id)| id.as_str()).unwrap_or("");
                if cur.exit != next {
                    cur.since = Some(chrono::Utc::now());
                    if !quiet {
                        let name = cfg
                            .exit(next)
                            .map(|x| x.name.as_str())
                            .unwrap_or("همهٔ مسیرهای مجاز قطع‌اند");
                        events.push(Event {
                            at: chrono::Utc::now(),
                            kind: if next.is_empty() { "down" } else { "switch" }.into(),
                            text: format!("{}: {}", s.name, name),
                        });
                    }
                }
                cur.exit = next.into();
                cur.state = if selected.is_some() { "ok" } else { "down" }.into();
                cur.reason = selected
                    .map(|(i, _)| format!("اولویت {}", i + 1))
                    .unwrap_or_else(|| "هیچ خروجی مجازی در دسترس نیست".into());
                continue;
            }
            if !cfg.smart && !cur.exit.is_empty() && works(&cur.exit) {
                cur.state = "ok".into();
                if cur.reason == "ثابت روی این خروجی" || cur.reason.starts_with("اولویت ") || cur.reason.starts_with("انتخاب هوشمند")
                {
                    cur.reason = "انتخاب خودکار".into()
                }
                continue;
            }
            let mut pick = String::new();
            for x in &cfg.exits {
                if works(&x.id) {
                    if pick.is_empty() {
                        pick = x.id.clone()
                    }
                    if cfg.same_country
                        && !prev_country.is_empty()
                        && exits[&x.id].trace.country == prev_country
                    {
                        pick = x.id.clone();
                        break;
                    }
                }
            }
            if cfg.smart {
                let rank = |id: &str| {
                    let e = &exits[id];
                    let other_country = cfg.same_country && !prev_country.is_empty() && e.trace.country != prev_country;
                    (other_country, e.cost(&s.id))
                };
                pick = cfg.exits.iter().filter(|x| works(&x.id) && dialers.contains_key(&x.id))
                    .min_by_key(|x| rank(&x.id)).map(|x| x.id.clone()).unwrap_or_default();
                if !pick.is_empty() && works(&cur.exit) && dialers.contains_key(&cur.exit) {
                    let (country,cost) = rank(&cur.exit);
                    let (next_country,next_cost) = rank(&pick);
                    if country == next_country && next_cost as f64 >= cost as f64 * 0.8 {
                        pick.clone_from(&cur.exit);
                    }
                }
            }
            if pick.is_empty() {
                if !cur.exit.is_empty() {
                    if !quiet && cur.state != "down" {
                        events.push(Event {
                            at: chrono::Utc::now(),
                            kind: "down".into(),
                            text: format!("{}: هیچ خروجی‌ای جواب نمی‌دهد", s.name),
                        });
                    }
                }
                cur.exit.clear();
                cur.state = "down".into();
                cur.reason = "هیچ خروجی‌ای قبول نشد".into();
                continue;
            }
            let mut reason = "اولین خروجی سالم".to_string();
            if cfg.same_country
                && !prev_country.is_empty()
                && exits[&pick].trace.country == prev_country
            {
                reason = "سالم، در همان کشور قبلی".into();
            }
            if cfg.smart {
                reason = "انتخاب هوشمند با توجه به تأخیر، پایداری و سرعت".into();
            }
            if !quiet && !cur.exit.is_empty() && cur.exit != pick {
                let why = if cfg.smart && works(&cur.exit) { "مسیر بهتری پیدا شد" } else { describe_state(exits.get(&cur.exit), &s.id) };
                let from = cfg
                    .exit(&cur.exit)
                    .map(|x| x.name.clone())
                    .unwrap_or(cur.exit.clone());
                let to = cfg
                    .exit(&pick)
                    .map(|x| x.name.clone())
                    .unwrap_or(pick.clone());
                events.push(Event {
                    at: chrono::Utc::now(),
                    kind: "switch".into(),
                    text: format!("{} از {} به {} رفت، چون {}", s.name, from, to, why),
                });
            }
            if cur.exit != pick {
                cur.since = Some(chrono::Utc::now());
            }
            cur.exit = pick.clone();
            cur.state = "ok".into();
            cur.reason = reason;
        }
        // A TLS tunnel cannot change its source address in place. Wake only
        // relays for the edited service or a recovered higher-priority exit.
        // A failed dial must still be allowed to retry the next candidate.
        st.routes.retain(|id, _| cfg.service(id).is_some_and(|s| s.enabled));
        for s in cfg.services.iter().filter(|s| s.enabled) {
            let selected = st.services[&s.id].exit.clone();
            let route = st.routes.entry(s.id.clone()).or_insert_with(|| RouteWatch {
                pin: s.pin.clone(),
                priority: s.priority.clone(),
                selected: selected.clone(),
                changed: tokio::sync::watch::channel(()).0,
            });
            let rank = |id: &str| s.priority.iter().position(|x| x == id).unwrap_or(usize::MAX);
            if route.pin != s.pin || route.priority != s.priority
                || rank(&selected) < rank(&route.selected)
            {
                route.pin.clone_from(&s.pin);
                route.priority.clone_from(&s.priority);
                route.changed.send_replace(());
            }
            route.selected = selected;
        }
        if st.events.len() > 200 {
            let drain = st.events.len() - 200;
            st.events.drain(0..drain);
        }
    }

    fn stuck_locked(&self, cfg: &Config) -> Vec<String> {
        let st = self.inner.lock().unwrap();
        let mut out = Vec::new();
        for s in &cfg.services {
            if !s.enabled || !s.pin.is_empty() || !s.priority.is_empty() {
                continue;
            }
            if let Some(ss) = st.services.get(&s.id) {
                if ss.state == "down" {
                    out.push(s.id.clone());
                }
            } else {
                out.push(s.id.clone());
            }
        }
        out
    }

    async fn auto_rotate(self: &Arc<Self>, cfg: &Config, attempted: &std::collections::HashSet<String>) {
        for x in &cfg.exits {
            if x.kind != config::WARP || !x.enabled || attempted.contains(&x.id)
                || !self.exit_state(&x.id).is_some_and(|s| s.up && s.warp_issue(cfg,x).is_none()) {
                continue;
            }
            for _ in 0..2 {
                let current = self.store.get();
                let Some(exit) = current.exit(&x.id) else { break };
                if !current.auto_rotate { return; }
                if let Err(err) = self.rotate(exit, Rotation::NoRoute).await {
                    self.event("error",format!("{}: تعویض خودکار انجام نشد؛ {err}",x.name));
                    return;
                }
                let fresh = self.store.get();
                if self.stuck_locked(&fresh).is_empty() {
                    return;
                }
            }
        }
    }

    fn take_rotation(&self, hourly: i64) -> bool {
        let mut st = self.inner.lock().unwrap();
        let now = Instant::now();
        st.rotations
            .retain(|t| now.duration_since(*t) < Duration::from_secs(3600));
        if st.rotations.len() as i64 >= hourly {
            return false;
        }
        st.rotations.push(now);
        true
    }

    pub async fn rotate_manual(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let cfg = self.store.get();
        let x = cfg.exit(id).ok_or("گذرگاه پیدا نشد")?;
        self.rotate(x, Rotation::Manual).await?;
        self.save();
        Ok(())
    }

    async fn rotate(self: &Arc<Self>, x: &Exit, mode: Rotation<'_>) -> Result<(), String> {
        let _guard = self.rotation_lock.try_lock().map_err(|_| "تعویض IP در حال انجام است.")?;
        let id = &x.id;
        let cfg = self.store.get();
        if x.kind != config::WARP || !x.enabled || cfg.exit(id) != Some(x) {
            return Err("گذرگاه WARP فعال نیست یا تنظیمات تغییر کرده است.".into());
        }
        if !matches!(mode, Rotation::Manual) && !self.take_rotation(cfg.rotate_hourly) {
            return Err("سقف تعویض IP در ساعت پر شده است.".into());
        }
        let old = self.exit_state(id).map(|s| s.trace.ip).unwrap_or_default();
        let acc = warp::register(&x.license).await?;
        if x.account.as_ref().is_some_and(|a| a.plus) && !acc.plus {
            return Err("حساب تازه WARP+ نیست؛ حساب قبلی حفظ شد.".into());
        }
        let candidate = warp::start(&acc).await?;
        let trace = check::trace_exit(candidate.as_ref(), Duration::from_secs(12)).await
            .map_err(|_| "مسیر تازه پاسخ نداد؛ حساب قبلی حفظ شد.")?;
        if trace.ip.parse::<std::net::IpAddr>().is_err() || trace.ip == old {
            return Err("نشانی متفاوتی دریافت نشد؛ حساب قبلی حفظ شد.".into());
        }
        if let Rotation::Recovery(WarpIssue::Service(svc)) = mode {
            let service = cfg.service(svc).ok_or("سرویس حذف شده است.")?;
            let result = check::service(&Protected(candidate.clone()), &self.probes_for(service)).await;
            if result.state != check::OK {
                return Err("سرویس با IP تازه هم در دسترس نبود؛ حساب قبلی حفظ شد.".into());
            }
        }
        let lock = self.reload_lock.lock().await;
        let mut replacement = x.clone();
        replacement.account = Some(acc);
        self.store.update(|c| {
            if (matches!(mode, Rotation::Recovery(_)) && (!x.recover_ip || c.services != cfg.services))
                || (matches!(mode, Rotation::NoRoute) && !c.auto_rotate) {
                return Err("تنظیمات سرویس‌ها تغییر کرد.".into());
            }
            let ex = c
                .exit_mut(id)
                .filter(|ex| **ex == *x)
                .ok_or("تنظیمات تغییر کرده است")?;
            *ex = replacement.clone();
            Ok(())
        })?;
        // Keep the tested tunnel; a second connection can get a different address.
        let previous = {
            let mut st = self.inner.lock().unwrap();
            st.built.insert(id.clone(),Self::sig(&replacement));
            st.exits.insert(id.clone(),ExitState {
                id:id.clone(), up:true, trace:trace.clone(), ..Default::default()
            });
            st.dialers.insert(id.clone(),candidate)
        };
        drop(lock);
        if let Some(previous) = previous {
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(90)).await;
                previous.close();
            });
        }
        self.monitor.record_ip(id,&trace);
        let why = match mode {
            Rotation::Manual => "دستی",
            Rotation::NoRoute => "خودکار",
            Rotation::Recovery(_) => "بازیابی خودکار",
        };
        let mut text = format!("{}: IP تازه {} ({})", x.name, trace.ip, why);
        if !old.is_empty() {
            text.push_str("، IP قبلی ");
            text.push_str(&old);
        }
        self.event("rotate", text);
        self.check_exit(&self.store.get(), &replacement).await;
        self.choose(&self.store.get(),false);
        Ok(())
    }
}

enum Rotation<'a> {
    Manual,
    NoRoute,
    Recovery(&'a WarpIssue),
}

#[derive(Clone, PartialEq, Debug)]
enum WarpIssue {
    Offline,
    Service(String),
}

impl ExitState {
    fn warp_issue(&self, cfg: &Config, x: &Exit) -> Option<WarpIssue> {
        if !x.enabled || x.kind != config::WARP || x.account.is_none()
            || self.checking || self.checked_at.is_none() {
            return None;
        }
        if !self.up {
            return (self.err.contains("timeout") || self.err.starts_with("trace: 403")
                || self.err == "اتصال رد شد").then_some(WarpIssue::Offline);
        }
        cfg.services.iter().filter(|s| s.enabled && (s.pin.is_empty() || s.pin == x.id)
            && (s.priority.is_empty() || s.priority.contains(&x.id)))
            .find(|s| self.results.get(&s.id).is_some_and(|r| {
                r.state == check::CHALLENGE && r.detail.contains("→ 403")
            })).map(|s| WarpIssue::Service(s.id.clone()))
    }
}


fn describe_state(st: Option<&ExitState>, svc: &str) -> &'static str {
    let Some(st) = st else {
        return "آن خروجی حذف شد";
    };
    if !st.up {
        return "خود خروجی وصل نشد";
    }
    match st.results.get(svc).map(|r| r.state.as_str()) {
        Some(check::GEO) => "کشورش را قبول نکرد",
        Some(check::CHALLENGE) => "IP آن کپچا گرفت",
        Some(check::ERROR) => "تست به خطا خورد",
        _ => "خاموش شد",
    }
}

fn friendly(kind: &str, err: &str) -> String {
    let e = err.to_lowercase();
    if kind == config::DIRECT6
        && (e.contains("no suitable address")
            || e.contains("network is unreachable")
            || e.contains("no route"))
    {
        return "این سرور IPv6 ندارد".into();
    }
    if e.contains("timeout") || e.contains("deadline") || e.contains("timed out") {
        return "جواب نداد (timeout)".into();
    }
    if e.contains("refused") {
        return "اتصال رد شد".into();
    }
    err.to_string()
}

pub struct Meter {
    inner: BoxStream,
    counter: Option<Arc<MeterCounter>>,
    ticket: crate::observe::Ticket,
    watch: Option<FirstResponse>,
}

// Only watch the first response to actual client data. Never replay bytes
// after relay begins: the peer may already have processed the request.
struct FirstResponse {
    engine: std::sync::Weak<Engine>,
    service: String,
    exit: String,
    dialer: Arc<dyn Dialer>,
    deadline: Option<std::pin::Pin<Box<tokio::time::Sleep>>>,
}

impl FirstResponse {
    fn failed(self) {
        if let Some(engine) = self.engine.upgrade() {
            engine.failed_route(&self.service, &self.exit, &self.dialer, "پاسخ اولیه دریافت نشد");
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Speed {
    download: f64,
    upload: f64,
    at: i64,
}

impl ExitState {
    fn cost(&self, service: &str) -> u64 {
        let reliability = self.reliability.get(service).copied().unwrap_or(1.0);
        let speed = self.speed.as_ref().filter(|s| chrono::Utc::now().timestamp()-s.at < 86400);
        let throughput = speed.map(|s| (s.download * 0.8 + s.upload * 0.2).clamp(1.,100.)).unwrap_or(10.);
        let latency = self.results[service].ms.max(1) as f64 + self.trace.ms.max(0) as f64;
        (latency + 2500. * (1.-reliability) + 1000./throughput) as u64
    }
}
struct Protected(Arc<dyn Dialer>);
#[async_trait::async_trait]
impl Dialer for Protected {
    fn close(&self) {}
    async fn dial(&self, network: &str, addr: &str) -> io::Result<BoxStream> {
        let ips: Vec<_> = if let Ok(ip)=addr.parse::<SocketAddr>() {
            vec![ip]
        } else if self.0.uses_tunnel_dns() {
            let (host,port)=config::split_host_port(addr).map_err(io::Error::other)?;
            vec![SocketAddr::new(self.0.tunnel_dns(&host).await?,port.parse().map_err(io::Error::other)?)]
        } else {tokio::net::lookup_host(addr).await?.collect()};
        if ips
            .iter()
            .any(|a| !policy::allowed(policy::canonical(a.ip()), ""))
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "مقصد داخلی مجاز نیست",
            ));
        }
        let mut last = io::Error::other("DNS بدون پاسخ");
        for a in ips {
            match self.0.dial(network, &a.to_string()).await {
                Ok(c) => return Ok(c),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

impl AsyncRead for Meter {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        self.ticket.check(cx)?;
        let before = buf.filled().len();
        let capacity = buf.remaining();
        let p = std::pin::Pin::new(&mut self.inner).poll_read(cx, buf);
        if let Some(mut watch) = self.watch.take() {
            match &p {
                std::task::Poll::Pending => {
                    if let Some(timer) = &mut watch.deadline {
                        if std::future::Future::poll(timer.as_mut(), cx).is_ready() {
                            watch.failed();
                            return std::task::Poll::Ready(Err(io::ErrorKind::TimedOut.into()));
                        }
                    }
                    self.watch = Some(watch);
                }
                // A server greeting is not a response to client traffic.
                _ if capacity == 0 || watch.deadline.is_none() => self.watch = Some(watch),
                _ if before == buf.filled().len() && watch.deadline.is_some() => watch.failed(),
                _ if before < buf.filled().len() && watch.deadline.is_some() => {
                    if let Some(engine)=watch.engine.upgrade() {
                        let mut st=engine.inner.lock().unwrap();
                        if let Some(s)=st.services.get_mut(&watch.service) {
                            s.last_response=Some(chrono::Utc::now());
                            s.last_response_exit=watch.exit;
                        }
                    }
                }
                _ => {}
            }
        }
        if let std::task::Poll::Ready(Ok(())) = &p {
            let n = buf.filled().len().saturating_sub(before);
            self.ticket.record(false,n);
            if let Some(counter) = &self.counter {
                counter.bytes.fetch_add(n as i64, Ordering::Relaxed);
            }
        }
        p
    }
}
impl AsyncWrite for Meter {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<io::Result<usize>> {
        self.ticket.check(cx)?;
        let p = std::pin::Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Some(watch) = &mut self.watch {
            if matches!(&p, std::task::Poll::Ready(Ok(n)) if *n > 0) {
                let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
                if let Some(timer) = &mut watch.deadline {
                    timer.as_mut().reset(deadline);
                } else {
                    watch.deadline = Some(Box::pin(tokio::time::sleep_until(deadline)));
                    cx.waker().wake_by_ref();
                }
            } else if matches!(p, std::task::Poll::Ready(Err(_))) {
                self.watch.take().unwrap().failed();
            }
        }
        if let std::task::Poll::Ready(Ok(n)) = &p {
            self.ticket.record(true,*n);
            if let Some(counter) = &self.counter {
                counter.bytes.fetch_add(*n as i64, Ordering::Relaxed);
            }
        }
        p
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Traffic {
    pub connections: i64,
    pub bytes: i64,
}

impl Engine {
    pub fn traffic(&self, _id: &str, rules: &[policy::Rule]) -> Vec<Traffic> {
        let st = self.inner.lock().unwrap();
        let mut out = Vec::with_capacity(rules.len());
        for rule in rules {
            let key = (_id.to_owned(), rule.clone());
            if let Some(c) = st.counters.get(&key) {
                out.push(Traffic {
                    connections: c.connections.load(Ordering::Relaxed),
                    bytes: c.bytes.load(Ordering::Relaxed),
                });
            } else {
                out.push(Traffic::default());
            }
        }
        out
    }

    pub async fn speed(&self, id: &str) -> Result<Speed,String> {
        static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _guard = LOCK.try_lock().map_err(|_| "آزمون دیگری در حال اجراست")?;
        let dial = self.dialer(id).ok_or("گذرگاه متصل نیست")?;
        let protected = Protected(dial.clone());
        let mut rates = [0.;2];
        for (i,(method,url,size)) in [
            ("GET","https://speed.cloudflare.com/__down?bytes=1048576",1048576usize),
            ("POST","https://speed.cloudflare.com/__up",262144usize)
        ].into_iter().enumerate() {
            let payload = (i==1).then(||vec![0u8;size]);
            let start = Instant::now();
            let answer = crate::httpc::request(&protected,method,url,
                &[("Content-Type".into(),"application/octet-stream".into()),("Cache-Control".into(),"no-cache".into())],
                payload,false,Duration::from_secs(20),1048577,Arc::new(crate::stream::tls_config()))
                .await.map_err(|e| format!("آزمون سرعت: {}",crate::httpc::short_err(&e)))?;
            if !(200..300).contains(&answer.status) || (i==0 && answer.body.len()!=size) {
                return Err(format!("پاسخ نامعتبر آزمون سرعت · HTTP {}", answer.status));
            }
            rates[i] = size as f64 * 8. / start.elapsed().as_secs_f64().max(0.001) / 1e6;
        }
        let result = Speed {download:rates[0],upload:rates[1],at:chrono::Utc::now().timestamp()};
        {
            let mut st = self.inner.lock().unwrap();
            if !st.dialers.get(id).is_some_and(|d|Arc::ptr_eq(d,&dial)) {return Err("گذرگاه تغییر کرد".into());}
            st.exits.get_mut(id).ok_or("گذرگاه حذف شد")?.speed = Some(result.clone());
        }
        self.refresh_selection();
        Ok(result)
    }

    pub async fn inspect(&self, svc: &str, exit_id: &str) -> Result<Vec<check::Answer>, String> {
        let dial = self
            .dialer(exit_id)
            .ok_or_else(|| "exit not found".to_string())?;
        let probes = if let Some(p) = self.probes.get(svc) {
            p.clone()
        } else {
            let cfg = self.store.get();
            let Some(s) = cfg.service(svc) else {
                return Err("service not found".into());
            };
            check::generic(&s.domains)
        };
        let mut answers = Vec::new();
        let protected = Protected(dial);
        for p in probes {
            answers.push(check::inspect(&protected, &p).await);
        }
        Ok(answers)
    }

    pub fn route_change(&self, q: &policy::Query) -> impl std::future::Future<Output = ()> + 'static {
        let host = if q.hint.is_empty() { &q.host } else { &q.hint };
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let cfg = self.store.get();
        let rx = matching_service(&cfg, &host).and_then(|s| {
            self.inner.lock().unwrap().routes.get(&s.id).map(|r| r.changed.subscribe())
        });
        async move {
            if let Some(mut rx) = rx {
                let _ = rx.changed().await;
            } else {
                std::future::pending::<()>().await;
            }
        }
    }

    pub async fn decide(
        &self,
        q: &policy::Query,
    ) -> Result<(policy::Decision, Option<policy::Rule>), String> {
        self.decide_with_config(q, self.store.get(),false).await
    }

    pub async fn preview(
        &self,
        q: &policy::Query,
        profile: policy::Profile,
    ) -> Result<policy::Decision, String> {
        let mut cfg = self.store.get();
        if q.listener.is_empty() {
            cfg.network.main = profile;
        } else {
            let listener = cfg.network.extra.iter_mut()
                .find(|l| l.id == q.listener)
                .ok_or("پروکسی پیدا نشد")?;
            listener.profile = profile;
        }
        cfg.validate()?;
        Ok(self.decide_with_config(q, cfg,false).await?.0)
    }

    async fn decide_with_config(
        &self,
        q: &policy::Query,
        mut cfg: Config,
        connecting: bool,
    ) -> Result<(policy::Decision, Option<policy::Rule>), String> {
        if cfg.network.main.default.is_empty() {
            cfg.network.main.default = cfg.other.clone()
        }
        let service = |host: &str| {
            let s = matching_service(&cfg, host)?;
            if !s.priority.is_empty() {
                let st = self.inner.lock().unwrap();
                let target = s
                    .priority
                    .iter()
                    .find(|id| {
                        cfg.exit(id).is_some_and(|x| x.enabled)
                            && st.dialers.contains_key(*id)
                            && st.exits.get(*id).is_some_and(|e| {
                                e.up && e.results.get(&s.id).is_some_and(|r| r.state == check::OK)
                            })
                    })
                    .cloned()
                    .unwrap_or_else(|| "block".into());
                return Some(policy::ServiceRoute::Priority(s.id.clone(), target));
            }
            if !s.pin.is_empty() {
                return Some(policy::ServiceRoute::Pinned(s.pin.clone()));
            }
            let st = self.inner.lock().unwrap();
            let available = |id: &str| {
                cfg.exit(id).is_some_and(|x| x.enabled) && st.dialers.contains_key(id)
                    && st.exits.get(id).is_none_or(|e| {
                        (e.up || e.checked_at.is_none())
                            && e.results.get(&s.id).is_none_or(|r| r.state == check::OK)
                    })
            };
            Some(policy::ServiceRoute::Automatic(
                s.id.clone(),
                st.services
                    .get(&s.id)
                    .map(|v| v.exit.clone())
                    .filter(|id| available(id))
                    .or_else(|| {
                        cfg.exits
                            .iter()
                            .find(|x| available(&x.id))
                            .map(|x| x.id.clone())
                    })
                    .unwrap_or_else(|| "block".into()),
            ))
        };
        let mut query = q.clone();
        let mut tunnel = None;
        if q.host.parse::<std::net::IpAddr>().is_err() {
            let host = q.host.trim_end_matches('.');
            if host.len()>253 || host.split('.').any(|v|v.is_empty() || v.len()>63 || v.contains(['/', '\\','%',' ', '\r','\n','\t'])) {
                return Err("Invalid DNS name".into());
            }
            let mut probe = q.clone();
            if !q.hint.is_empty() { probe.host = q.hint.clone(); }
            let profile=cfg.network.profile_for(&q.listener)?;
            let mut attempted=std::collections::HashSet::new();
            loop {
                let initial=profile.decide(probe.clone(),Some(&service));
                if initial.target=="block" && initial.failover_service.is_some() {
                    return Ok((initial,None));
                }
                if !cfg.exit(&initial.target).is_some_and(|x|matches!(x.kind.as_str(),config::WG|config::PROTON)) { break; }
                if !attempted.insert(initial.target.clone()) {return Err("WireGuard DNS unavailable".into());}
                let dialer = self.dialer(&initial.target).ok_or("WireGuard unavailable")?;
                let Ok(Ok(ip)) = tokio::time::timeout(Duration::from_secs(6),dialer.tunnel_dns(host)).await else {
                    if let Some(id)=initial.failover_service.filter(|_|connecting) {
                        self.failed_route(&id,&initial.target,&dialer,"WireGuard DNS unavailable");
                        continue;
                    }
                    return Err("WireGuard DNS unavailable".into());
                };
                query.host = ip.to_string();
                if query.hint.is_empty() { query.hint = host.into(); }
                tunnel = Some(initial.target);
                break;
            }
        }
        let mut d = cfg
            .network
            .resolve(query, Some(&service), &|id| {
                cfg.exit(id).map(|x| x.kind.clone()).unwrap_or_default()
            })
            .await?;
        if let Some(id) = tunnel {
            if d.target != id && d.target != "block" { return Err("WireGuard route changed".into()); }
            d.dns = "WireGuard".into();
        }
        let rule = if d.index > 0 {
            cfg.network
                .profile_for(&q.listener)?
                .rules
                .get(d.index as usize - 1)
                .cloned()
        } else {
            None
        };
        Ok((d, rule))
    }

    fn failed_route(&self, service: &str, exit: &str, dialer: &Arc<dyn Dialer>, detail: &str) {
        {
            let mut st = self.inner.lock().unwrap();
            if !st.dialers.get(exit).is_some_and(|d| Arc::ptr_eq(d, dialer)) {
                return;
            }
            let state = st.exits.entry(exit.into()).or_default();
            let r = state.results.entry(service.into()).or_default();
            if r.state == check::ERROR { return; }
            r.state = check::ERROR.into();
            r.detail = detail.into();
            r.at = chrono::Utc::now();
            if let Some(s)=st.services.get_mut(service){s.last_failure=detail.into();}
        }
        self.choose(&self.store.get(), false);
    }

    pub async fn connect(self: &Arc<Self>, q: &policy::Query) -> io::Result<BoxStream> {
        let (mut decision, rule) = self.decide_with_config(q,self.store.get(),true).await.map_err(io::Error::other)?;
        // Retry only before relaying any client data. Re-resolve for the next
        // exit's address family and enforce the same service on each attempt.
        let mut attempted = std::collections::HashSet::new();
        while let Some(id) = decision.failover_service.clone().filter(|_| q.network == "tcp" || decision.stage != "automatic") {
            if decision.target == "block" || !attempted.insert(decision.target.clone()) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "مسیر مسدود است",
                ));
            }
            let addr = SocketAddr::new(
                decision
                    .address
                    .parse()
                    .map_err(|_| io::Error::other("DNS بدون پاسخ"))?,
                q.port as u16,
            );
            let dialer = self
                .dialer(&decision.target)
                .ok_or_else(|| io::Error::other("گذرگاه در دسترس نیست"))?;
            let result = tokio::time::timeout(
                Duration::from_secs(8),
                dialer.dial(&q.network, &addr.to_string()),
            )
            .await;
            if let Ok(Ok(stream)) = result {
                let watch = (q.network == "tcp").then(|| FirstResponse {
                    engine: Arc::downgrade(self),
                    exit: decision.target.clone(),
                    service: id,
                    dialer,
                    deadline: None,
                });
                return Ok(self.meter(q,&decision.target,stream,None,watch));
            }
            self.failed_route(&id, &decision.target, &dialer, "اتصال برقرار نشد");
            decision = self.decide_with_config(q,self.store.get(),true).await.map_err(io::Error::other)?.0;
            if decision.failover_service.as_ref() != Some(&id) {
                return Err(io::Error::other("مسیر سرویس تغییر کرد"));
            }
        }
        if decision.target == "block" {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "مسیر مسدود است",
            ));
        }
        let addr = SocketAddr::new(
            decision
                .address
                .parse()
                .map_err(|_| io::Error::other("DNS بدون پاسخ"))?,
            q.port as u16,
        );
        let conn: BoxStream = match decision.target.as_str() {
            "direct" if q.network == "udp" => {
                let s = tokio::net::UdpSocket::bind(if addr.is_ipv4() {
                    "0.0.0.0:0"
                } else {
                    "[::]:0"
                })
                .await?;
                s.connect(addr).await?;
                Box::new(crate::stream::ConnectedUdp::new(s))
            }
            "direct" => Box::new(tokio::net::TcpStream::connect(addr).await?),
            id => {
                self.dialer(id)
                    .ok_or_else(|| io::Error::other("گذرگاه در دسترس نیست"))?
                    .dial(&q.network, &addr.to_string())
                    .await?
            }
        };
        Ok(self.meter(q,&decision.target,conn,rule,None))
    }

    fn meter(&self,q:&policy::Query,target:&str,conn:BoxStream,rule:Option<policy::Rule>,watch:Option<FirstResponse>) -> BoxStream {
        let counter = rule.map(|rule| {
            let mut st = self.inner.lock().unwrap();
            let counter = st.counters
                .entry((q.listener.clone(), rule))
                .or_default();
            counter.connections.fetch_add(1, Ordering::Relaxed);
            counter.clone()
        });
        Box::new(Meter {
            watch,
            ticket: self.monitor.open(q,target),
            inner: conn,
            counter,
        })
    }

    fn save(&self) {
        let st = self.inner.lock().unwrap();
        let saved = Saved {
            exits: st.exits.clone(),
            services: st.services.clone(),
            events: st.events.clone(),
            last_run: st.last_run,
        };
        if let Ok(b) = serde_json::to_vec_pretty(&saved) {
            let path = self.dir.join("state.json");
            let tmp = self.dir.join("state.json.tmp");
            let _ = std::fs::write(&tmp, &b);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
            }
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    fn load(&self) {
        let path = self.dir.join("state.json");
        let Ok(b) = std::fs::read(&path) else {
            return;
        };
        let Ok(saved) = serde_json::from_slice::<Saved>(&b) else {
            return;
        };
        let mut st = self.inner.lock().unwrap();
        st.exits = saved.exits;
        for x in st.exits.values_mut() {
            x.checking = false;
        }
        st.services = saved.services;
        st.events = saved.events;
        st.last_run = saved.last_run;
    }
}
