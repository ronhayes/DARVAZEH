use crate::policy::Query;
use chrono::Utc;
use futures::task::AtomicWaker;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    task::Context,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Bytes {
    up: AtomicU64,
    down: AtomicU64,
}

struct Flow {
    host: String,
    port: i64,
    network: String,
    listener: String,
    exit: String,
    since: Instant,
    bytes: Bytes,
    closed: AtomicBool,
    wake: AtomicWaker,
}

pub struct Ticket {
    id: String,
    flow: Arc<Flow>,
    totals: Arc<Bytes>,
    monitor: Arc<Monitor>,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.monitor.flows.lock().unwrap().remove(&self.id);
    }
}

impl Ticket {
    pub fn check(&self, cx: &Context<'_>) -> io::Result<()> {
        self.flow.wake.register(cx.waker());
        if self.flow.closed.load(Ordering::Acquire) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        Ok(())
    }

    pub fn record(&self, upload: bool, n: usize) {
        if n == 0 { return; }
        for counter in [&self.flow.bytes, &*self.totals] {
            let dir = if upload { &counter.up } else { &counter.down };
            dir.fetch_add(n as u64, Ordering::Relaxed);
        }
    }
}

type Buckets = BTreeMap<i64, HashMap<String, [u64; 2]>>;

#[derive(Serialize, Deserialize, Default)]
struct History {
    hours: Buckets,
    months: Buckets,
    ips: Vec<IpChange>,
}

#[derive(Serialize, Deserialize)]
struct IpChange {
    exit: String,
    ip: String,
    country: String,
    at: i64,
}

#[derive(Default)]
struct Samples {
    transferred: [u64;2],
    history: History,
    last_cpu: Option<(u64, u64)>,
    cpu: Option<f64>,
    disk: Option<[u64; 2]>,
    memory: Option<[u64; 2]>,
    dirty: bool,
    failed: bool,
}

pub struct Monitor {
    learning:Mutex<Option<(String,Instant,std::collections::BTreeSet<String>)>>,
    blocked:Mutex<HashMap<String,u64>>,
    path: PathBuf,
    totals: Mutex<HashMap<String, Arc<Bytes>>>,
    flows: Mutex<BTreeMap<String, Arc<Flow>>>,
    samples: Mutex<Samples>,
    writer: Mutex<()>,
}

impl Monitor {
    pub fn new(dir: &str) -> Arc<Self> {
        let path = PathBuf::from(dir).join("usage.json");
        let history = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Arc::new(Self {
            learning:Mutex::default(),
            blocked:Mutex::default(),
            path,
            totals: Mutex::default(),
            flows: Mutex::default(),
            samples: Mutex::new(Samples { history, ..Default::default() }),
            writer: Mutex::default(),
        })
    }

    pub fn learn(&self,id:&str,action:&str)->Result<Value,String>{
        let mut guard=self.learning.lock().unwrap();
        if action=="start"{
            *guard=Some((id.to_string(),Instant::now(),Default::default()));
        }
        if guard.as_ref().is_some_and(|(_,t,_)|t.elapsed().as_secs()>=300){*guard=None}
        let Some((_,_,list))=guard.as_ref().filter(|(l,_,_)|l==id) else{return Ok(json!([]))};
        let result=json!(list);
        if action=="clear"{*guard=None;return Ok(json!([]))}
        Ok(result)
    }
    pub fn expire_learning(&self){
        let mut g=self.learning.lock().unwrap();
        if g.as_ref().is_some_and(|(_,t,_)|t.elapsed().as_secs()>=300){*g=None}
    }
    pub fn attempt(&self,q:&Query){
        let mut guard=self.learning.lock().unwrap();
        if let Some((id,t,list))=guard.as_mut(){
            if *id==q.listener && t.elapsed().as_secs()<300 && list.len()<100{
                list.insert(format!("{} {} {}",q.network,q.port,q.host.chars().take(253).collect::<String>()));
            }
        }
    }
    pub fn blocked(&self,id:&str){
        let mut b=self.blocked.lock().unwrap();
        if b.len()<1024 || b.contains_key(id){*b.entry(id.to_string()).or_default()+=1;}
    }
    pub fn lane_stats(&self,id:&str)->Value{
        let active=self.flows.lock().unwrap().values().filter(|f|f.listener==id).count();
        json!({"active":active,"blocked":self.blocked.lock().unwrap().get(id).copied().unwrap_or_default()})
    }
    pub fn open(self: &Arc<Self>, q: &Query, exit: &str) -> Ticket {
        let id = crate::config::random_string(20);
        let flow = Arc::new(Flow {
            host: if q.hint.is_empty() { &q.host } else { &q.hint }.chars().take(255).collect(),
            network: q.network.clone(),
            port: q.port,
            listener: q.listener.clone(),
            exit: exit.into(),
            since: Instant::now(),
            bytes: Bytes::default(),
            closed: AtomicBool::new(false),
            wake: AtomicWaker::new(),
        });
        let totals = self.totals.lock().unwrap().entry(exit.into()).or_default().clone();
        self.flows.lock().unwrap().insert(id.clone(), flow.clone());
        Ticket { id, flow, totals, monitor: self.clone() }
    }

    pub fn disconnect(&self, id: &str) -> Result<(), String> {
        let flow = self.flows.lock().unwrap().get(id).cloned().ok_or("اتصال پایان یافته است")?;
        flow.closed.store(true, Ordering::Release);
        flow.wake.wake();
        Ok(())
    }

    pub fn close_listener(&self,id:&str){
        let flows:Vec<_>=self.flows.lock().unwrap().values().filter(|f|f.listener==id).cloned().collect();
        for flow in flows{
            flow.closed.store(true,Ordering::Release);
            flow.wake.wake();
        }
    }
    pub fn close_failed(&self, exit:&str, affected:impl Fn(&str)->bool) {
        let flows:Vec<_>=self.flows.lock().unwrap().values()
            .filter(|f|f.exit==exit).cloned().collect();
        for flow in flows {
            if affected(&flow.host) {
                flow.closed.store(true,Ordering::Release);
                flow.wake.wake();
            }
        }
    }

    pub fn record_ip(&self, id: &str, trace: &crate::check::Trace) {
        if trace.ip.parse::<std::net::IpAddr>().is_err() { return; }
        let mut s = self.samples.lock().unwrap();
        let ips = &mut s.history.ips;
        if ips.iter().rev().find(|r| r.exit == id).is_some_and(|r| r.ip == trace.ip) { return; }
        ips.push(IpChange { exit:id.into(), ip:trace.ip.clone(), country:trace.country.clone(), at:Utc::now().timestamp() });
        if ips.len() > 500 { ips.remove(0); }
        s.dirty = true;
    }

    fn collect(&self, s: &mut Samples) {
        let now = Utc::now();
        let hour = now.timestamp() / 3600;
        let month = now.format("%Y%m").to_string().parse::<i64>().unwrap();
        self.totals.lock().unwrap().retain(|exit, counter| {
            let active = Arc::strong_count(counter)>1;
            let up = counter.up.swap(0, Ordering::Relaxed);
            let down = counter.down.swap(0, Ordering::Relaxed);
            if up != 0 || down != 0 {
                s.transferred[0]+=up;
                s.transferred[1]+=down;
                for (map, key) in [(&mut s.history.hours,hour),(&mut s.history.months,month)] {
                    let pair = map.entry(key).or_default().entry(exit.clone()).or_default();
                    pair[0] += up;
                    pair[1] += down;
                }
                s.dirty = true;
            }
            active
        });
        s.history.hours.retain(|&h,_| h>hour-32*24);
        while s.history.months.len()>12 { s.history.months.pop_first(); }
    }

    pub fn flush(&self) {
        // Serialize periodic and shutdown writes without blocking snapshots on I/O.
        let _writer = self.writer.lock().unwrap();
        let mut s = self.samples.lock().unwrap();
        self.collect(&mut s);
        if !s.dirty { return; }
        let data = match serde_json::to_vec(&s.history) {
            Ok(data) => data,
            Err(_) => { s.failed = true; return; }
        };
        s.dirty = false;
        drop(s);
        let save = || -> io::Result<()> {
            use std::io::Write;
            let tmp = self.path.with_extension("tmp");
            let mut opts = fs::OpenOptions::new();
            opts.create(true).truncate(true).write(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
            let mut file = opts.open(&tmp)?;
            file.write_all(&data)?;
            file.sync_all()?;
            fs::rename(tmp,&self.path)
        };
        let failed = save().is_err();
        let mut s = self.samples.lock().unwrap();
        s.failed = failed;
        s.dirty |= failed;
    }

    pub async fn run(self: Arc<Self>) {
        let mut tick = tokio::time::interval(Duration::from_secs(3));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut n = 0;
        loop {
            tick.tick().await;
            self.expire_learning();
            let mem = memory();
            self.samples.lock().unwrap().memory = mem;
            if let Some((total,idle)) = cpu() {
                let mut s = self.samples.lock().unwrap();
                if let Some((prev,old_idle)) = s.last_cpu.replace((total,idle)) {
                    let elapsed = total.saturating_sub(prev);
                    if elapsed>0 {
                        s.cpu = Some(100. * elapsed.saturating_sub(idle.saturating_sub(old_idle)) as f64 / elapsed as f64);
                    }
                }
            }
            if n==0 {
                let disk = disk_usage().await;
                self.samples.lock().unwrap().disk = disk;
                let monitor = self.clone();
                let _ = tokio::task::spawn_blocking(move || monitor.flush()).await;
            }
            n = (n+1)%10;
        }
    }

    pub fn resources(&self) -> Value {
        let count=self.flows.lock().unwrap().len();
        let s = self.samples.lock().unwrap();
        let now=Utc::now().timestamp();
        let today:u64=s.history.hours.range(now/86400*24..=now/3600)
            .flat_map(|(_,bucket)|bucket.values()).map(|v|v[0]+v[1]).sum();
        json!({"cpu":s.cpu,"disk":s.disk,"memory":s.memory.or_else(memory),"now":now,
            "count":count,"today":today,"transferred":s.transferred,"save_error":s.failed})
    }

    pub fn snapshot(&self) -> Value {
        let (active,count) = {
            let list = self.flows.lock().unwrap();
            (list.iter().take(500).map(|(id,f)| (id.clone(), f.clone())).collect::<Vec<_>>(), list.len())
        };
        let flows: Vec<_> = active.into_iter().map(|(id,f)| json!({
                "id":id,"host":f.host,"port":f.port,"network":f.network,"listener":f.listener,
                "exit":f.exit,"age":f.since.elapsed().as_secs(),
                "up":f.bytes.up.load(Ordering::Relaxed),"down":f.bytes.down.load(Ordering::Relaxed)
            })).collect();
        let mut s = self.samples.lock().unwrap();
        self.collect(&mut s);
        json!({"cpu":s.cpu,"disk":s.disk,"memory":s.memory.or_else(memory),"flows":flows,"count":count,
            "ips":s.history.ips,"hours":s.history.hours,"months":s.history.months,"transferred":s.transferred,
            "now":Utc::now().timestamp(),"save_error":s.failed})
    }
}

fn cpu() -> Option<(u64,u64)> {
    let text = fs::read_to_string("/proc/stat").ok()?;
    let nums = text.lines().next()?.split_whitespace().skip(1).take(8)
        .map(str::parse::<u64>).collect::<Result<Vec<_>,_>>().ok()?;
    Some((nums.iter().sum(), nums.get(3)? + nums.get(4)?))
}

fn memory() -> Option<[u64;2]> {
    let data = fs::read_to_string("/proc/meminfo").ok()?;
    let read = |key:&str| data.lines().find_map(|s| s.strip_prefix(key))?.split_whitespace().next()?.parse::<u64>().ok();
    let total = read("MemTotal:")?;
    Some([total.saturating_sub(read("MemAvailable:")?)*1024,total*1024])
}

async fn disk_usage() -> Option<[u64;2]> {
    let out = tokio::process::Command::new("/bin/df").args(["-Pk","/"]).env("LC_ALL","C").output().await.ok()?;
    if !out.status.success() { return None; }
    let text = std::str::from_utf8(&out.stdout).ok()?;
    let mut fields = text.lines().last()?.split_whitespace().rev();
    let used = fields.nth(3)?.parse::<u64>().ok()?;
    Some([used*1024,fields.next()?.parse::<u64>().ok()?*1024])
}
