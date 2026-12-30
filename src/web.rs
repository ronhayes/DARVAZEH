use crate::{
    config::{self, Config, Store},
    engine::Engine,
    policy,
    proxy::Group,
};
use axum::{
    body::Bytes,
    extract::{Extension, State},
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    Json, Router,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::Mutex;

include!(concat!(env!("OUT_DIR"), "/panel.rs"));
pub struct AddressChange {
    pub previous: config::Panel,
    pub port: u16,
    pub path: String,
    pub reply: tokio::sync::oneshot::Sender<Result<(), String>>,
}
pub struct App {
    certificates: Arc<crate::certificates::Manager>,
    ports: tokio::sync::mpsc::Sender<AddressChange>,
    store: Arc<Store>,
    eng: Arc<Engine>,
    group: Arc<Mutex<Group>>,
    count: Arc<AtomicUsize>,
    fails: Mutex<HashMap<IpAddr, Vec<i64>>>,
    sessions: Mutex<HashMap<String,(String,i64)>>,
}
#[derive(Clone, Copy)]
pub struct Peer(pub IpAddr, pub bool, pub bool);
impl App {
    pub fn router(store: Arc<Store>, eng: Arc<Engine>, group: Group,
                  ports: tokio::sync::mpsc::Sender<AddressChange>, certificates: Arc<crate::certificates::Manager>) -> Router {
        let count=group.count.clone();
        let group=Arc::new(Mutex::new(group));
        tokio::spawn(crate::telegram::run(store.clone(),eng.clone(),group.clone()));
        Router::new().fallback(handle).with_state(Arc::new(Self {
            certificates,
            ports,
            store,
            eng,
            count,
            group,
            fails: Mutex::default(),
            sessions: Mutex::default(),
        }))
    }
    fn rename(&self, previous: &config::Panel, raw: &str) -> Response {
        match self.store.update(|c| {
            let user = config::Panel::username(raw)?;
            if &c.panel != previous || user == previous.user {
                return Err("نام کاربری تازه‌ای وارد کنید یا صفحه را تازه کنید.".into());
            }
            c.panel.user = user.into();
            c.panel.key = config::random_string(32);
            Ok(())
        }) {
            Ok(()) => {self.eng.bot.reset();Json(json!({"ok":true})).into_response()},
            Err(message) => error(400, &message),
        }
    }

    async fn change_address(&self, panel: &config::Panel, port: u16, path: &str) -> Response {
        let path = match config::Panel::normalize_path(path) {
            Ok(path) => path,
            Err(message) => return error(400, &message),
        };
        if port == 0 || (i64::from(port) == panel.port && path == panel.path) {
            return error(400, "پورت یا مسیر جدید را وارد کنید.");
        }
        let _guard = self.group.lock().await;
        let (reply, rx) = tokio::sync::oneshot::channel();
        let change = AddressChange { previous:panel.clone(), port, path:path.clone(), reply };
        if self.ports.send(change).await.is_err() {
            return error(503, "Panel unavailable");
        }
        match rx.await {
            Ok(Ok(())) => ([("cache-control","no-store")],Json(json!({"port":port,"path":path}))).into_response(),
            Ok(Err(message)) => error(400, &message),
            Err(_) => error(503, "Panel unavailable"),
        }
    }

    fn state(&self, c: &Config) -> Value {
        let live=self.eng.snapshot();
        let locations=crate::telegram::names::locations(c,&live);
        let labels=|en|{
            let names=crate::telegram::names::Names::new(c,&locations,en);
            json!({"exits":names.exits,"events":live.events.iter().map(|v|names.panel_event(v)).collect::<Vec<_>>()})
        };
        let exits:Vec<_>=c.exits.iter().map(|x|json!({"id":x.id,"kind":x.kind,"name":x.name,"enabled":x.enabled,"recover_ip":x.recover_ip,"address":x.address,"user":x.user,"region":x.region,"has_pass":!x.pass.is_empty(),"has_key":!x.key.is_empty(),"license":!x.license.is_empty(),"plus":x.account.as_ref().is_some_and(|a|a.plus)})).collect();
        let mut server = json!({"address":"127.0.0.1","port":c.proxy.port});
        if !c.proxy.user.is_empty() {
            server["users"] = json!([{"user":c.proxy.user,"pass":c.proxy.pass}])
        }
        let domains: Vec<_> = c
            .services
            .iter()
            .filter(|s| s.enabled)
            .flat_map(|s| s.domains.iter().map(|d| format!("domain:{d}")))
            .collect();
        let exists = |s: &str| std::path::Path::new(s).exists();
        json!({"version":crate::VERSION,"update":update_status(),"exits":exits,"services":c.services,"proxy":c.proxy,"user":c.panel.user,
        "resources":self.eng.monitor.resources(),"certificate":self.certificates.status(),
        "panel_address":{"port":c.panel.port,"path":c.panel.path},
        "live":live,"display":{"fa":labels(false),"en":labels(true)},"conns":self.count.load(Ordering::Relaxed),
        "host":{"hostname":std::env::var("COMPUTERNAME").or_else(|_|std::fs::read_to_string("/etc/hostname")).unwrap_or_default().trim(),"xui":exists("/usr/local/x-ui")||exists("/etc/x-ui/x-ui.db"),"neotunnel":exists("/etc/neotunnel")||exists("/usr/local/bin/neotunnel")},
        "snippet":{"outbound":{"tag":"darvazeh","protocol":"socks","settings":{"servers":[server]}},"rule":{"type":"field","outboundTag":"darvazeh","domain":domains}},
        "provider_sessions":{
            "xproton":crate::addons::signed_in(self.eng.data_dir(),config::XPROTON,&c.panel.key),
            "hideroute":crate::addons::signed_in(self.eng.data_dir(),config::HIDEROUTE,&c.panel.key)
        },
        "addons":{
            "xproton":c.exits.iter().any(|x|x.kind==config::XPROTON && x.tunnel()),
            "hideroute":c.exits.iter().any(|x|x.kind==config::HIDEROUTE && x.tunnel()),
            "opera":crate::addons::ready(self.eng.data_dir(),c,config::OPERA),
            "psiphon":crate::addons::ready(self.eng.data_dir(),c,config::PSIPHON),
            "hola":crate::addons::ready(self.eng.data_dir(),c,config::HOLA)
        },
        "choices":{"opera":crate::opera::REGIONS,"psiphon":crate::psiphon::COUNTRIES,
            "xproton":crate::addons::locations(self.eng.data_dir(),config::XPROTON),
            "hideroute":crate::addons::locations(self.eng.data_dir(),config::HIDEROUTE)},
        "settings":{"smart":c.smart,"check_minutes":c.check_minutes,"same_country":c.same_country,"auto_rotate":c.auto_rotate,"rotate_hourly":c.rotate_hourly,"other":c.other}})
    }
    fn network(&self, c: &Config) -> Value {
        let mut t = json!({"":self.eng.traffic("",&c.network.main.rules)});
        let mut stats=json!({});
        for x in &c.network.extra {
            stats[&x.id]=self.eng.monitor.lane_stats(&x.id);
            t[&x.id] = json!(self.eng.traffic(&x.id, &x.profile.rules))
        }
        json!({"traffic":t,"config":c.network,"categories":policy::categories(),"usage":self.eng.ledger.report()["usage"],"lanes":stats})
    }
    fn status(&self, c: &Config) -> Value {
        let live = self.eng.snapshot();
        let exits:Vec<_>=live.exits.iter().filter_map(|v|c.exit(&v.id).map(|x|json!({"id":x.id,"kind":x.kind,"name":x.name,"up":v.up,"ip":v.trace.ip,"country":v.trace.country,"ms":v.trace.ms}))).collect();
        let services:Vec<_>=live.services.iter().filter_map(|v|c.service(&v.id).filter(|s|s.enabled).map(|s|json!({"id":s.id,"name":s.name,"state":v.state,"exit":c.exit(&v.exit).map(|x|x.name.as_str()).unwrap_or("")}))).collect();
        json!({"version":crate::VERSION,"panel":format!(":{}/{}/",c.panel.port,c.panel.path),"proxy":format!("{}:{}",c.proxy.listen,c.proxy.port),"last_run":live.last_run,"services":services,"exits":exits})
    }
}
fn error(n: u16, msg: &str) -> Response {
    (StatusCode::from_u16(n).unwrap(), Json(json!({"error":msg}))).into_response()
}
fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
async fn handle(
    State(a): State<Arc<App>>,
    Extension(Peer(ip, tls, local)): Extension<Peer>,
    method: Method,
    uri: Uri,
    h: HeaderMap,
    incoming: axum::body::Body,
) -> Response {
    let limit=if !local && uri.path().ends_with("/api/login"){8192}else{2*1024*1024};
    let body=match tokio::time::timeout(Duration::from_secs(20),axum::body::to_bytes(incoming,limit)).await{
        Ok(Ok(data))=>data,
        Ok(Err(_))=>return error(413,"Request too large"),
        Err(_)=>return error(408,"Request timed out"),
    };
    let c = a.store.get();
    let panel = &c.panel;
    let base = format!("/{}", panel.path);
    let path = uri.path();
    if !local && path == base {
        return axum::response::Redirect::temporary(&format!("{base}/")).into_response();
    }
    let Some(path) = (if local {
        path.strip_prefix("/v1/")
    } else {
        path.strip_prefix(&format!("{base}/"))
    }) else {
        return error(404, "");
    };
    let path = if local {
        path.strip_prefix("panel/").unwrap_or(path)
    } else {
        path
    };
    if local && path == "status" {
        return Json(a.status(&c)).into_response();
    }
    // Passwordless administration is restricted to the private Unix socket.
    if local && method == Method::POST && path == "admin/reset-password" {
        let password = config::random_string(18);
        if let Err(message) = a.store.update(|cfg| {
            cfg.panel.set_password(&password);
            cfg.panel.key = config::random_string(32);
            Ok(())
        }) {
            return error(400, &message);
        }
        a.eng.bot.reset();
        return ([("cache-control","no-store")], Json(json!({"password":password}))).into_response();
    }
    if local && method == Method::POST && path == "admin/port" {
        let Ok(port) = serde_json::from_slice::<u16>(&body) else {
            return error(400, "Invalid port");
        };
        return a.change_address(panel, port, &panel.path).await;
    }
    if local && method == Method::POST && path == "admin/username" {
        let Ok(user) = serde_json::from_slice::<String>(&body) else {
            return error(400, "Invalid username");
        };
        return a.rename(panel, &user);
    }
    if local && method == Method::POST && path == "admin/path" {
        let Ok(next) = serde_json::from_slice::<String>(&body) else {
            return error(400, "Invalid panel path");
        };
        return a.change_address(panel, panel.port as u16, &next).await;
    }
    if local && path == "check" && method == Method::POST {
        a.eng.check_now();
        return Json(json!({"ok":true})).into_response();
    }
    if local && path == "rotate" && method == Method::POST {
        let id = uri
            .query()
            .unwrap_or("")
            .strip_prefix("exit=")
            .unwrap_or("");
        return match a.eng.rotate_manual(id).await {
            Ok(()) => Json(json!({"ok":true})).into_response(),
            Err(e) => error(502, &e),
        };
    }
    let Some(api) = path.strip_prefix("api/") else {
        if method != Method::GET && method != Method::HEAD {
            return error(405, "");
        }
        let file = if path.is_empty() {
            "index.html"
        } else if local {
            path.strip_prefix("assets/").unwrap_or(path)
        } else {
            path
        };
        let Some((data, compressed)) = asset(file) else {
            return error(404, "");
        };
        let gzip = compressed && h.get_all("accept-encoding").iter()
            .filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(','))
            .any(|v| v.trim().eq_ignore_ascii_case("gzip"));
        let bytes = if compressed && !gzip {
            use std::io::Read;
            let mut buf = Vec::new();
            if flate2::read::GzDecoder::new(data).read_to_end(&mut buf).is_err() {
                return error(500, "asset decode failed");
            }
            Bytes::from(buf)
        } else { Bytes::from_static(data) };
        return (
            [
                (
                    "content-type",
                    mime_guess::from_path(file).first_or_octet_stream().as_ref(),
                ),
                ("x-frame-options", "DENY"),
                ("content-security-policy","default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' https: data: blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"),
                ("permissions-policy","camera=(), microphone=(), geolocation=()"),
                ("x-content-type-options", "nosniff"),
                ("cache-control", if file == "index.html" || file.ends_with(".js") || file.ends_with(".css") { "no-store" } else { "private" }),
                ("referrer-policy", "no-referrer"),
                ("vary", "Accept-Encoding"),
                ("content-encoding", if gzip { "gzip" } else { "identity" }),
            ],
            bytes,
        )
            .into_response();
    };
    let now = chrono::Utc::now().timestamp();
    let session_action = method == Method::POST && matches!(api, "login" | "logout");
    let token = h.get("cookie").and_then(|x| x.to_str().ok())
        .and_then(|s| s.split(';').find_map(|t| t.trim().strip_prefix("darvazeh=")))
        .unwrap_or("");
    if !local {
        if h.get("sec-fetch-site").is_some_and(|v|v!="same-origin" && v!="none")
            || h.get("origin").is_some_and(|v|{
                let scheme=if tls{"https"}else{"http"};
                let host=h.get("host").and_then(|v|v.to_str().ok()).unwrap_or("");
                v!=format!("{scheme}://{host}").as_str()
            }){
            return error(403,"bad request origin")
        }
        if !session_action && !a.sessions.lock().await.get(token)
            .is_some_and(|(key,until)|key==&panel.key && *until>now){
            return error(401,"وارد نشده‌اید")
        }
        if method!=Method::GET && (!session_action || h.contains_key("origin")) &&
            !h.get("x-darvazeh").is_some_and(|v|v=="1"){
            return error(403,"bad request origin")
        }
        if session_action && body.len()>8192{return error(413,"Request too large")}
    }
    let mut input: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(_) => return error(400, "درخواست نامعتبر"),
        }
    };
    let change_password=method==Method::PUT && api=="password";
    let reauth = change_password || (method == Method::POST && matches!(api, "backup" | "restore" | "panel-address" | "username" | "backup-schedule"));
    if session_action || reauth {
        let mut cookie = format!("darvazeh=; Max-Age=0; Path={base}; HttpOnly; SameSite=Strict");
        if api=="logout"{a.sessions.lock().await.remove(token);}
        if api == "login" || reauth {
            let mut fails = a.fails.lock().await;
            fails.retain(|_, f| {
                f.retain(|t| *t > now - 900);
                !f.is_empty()
            });
            if fails.len()>=4096 && !fails.contains_key(&ip){return error(429,"Try again later")}
            let list = fails.entry(ip).or_default();
            if list.len() >= 8 {
                return error(
                    429,
                    "تلاش‌های ناموفق زیاد بود؛ ۱۵ دقیقه‌ی دیگر دوباره امتحان کنید",
                );
            }
            let user = if reauth { panel.user.as_str() } else { text(&input, "user") };
            let verifier=panel.clone();
            let username=user.to_owned();
            let password=text(&input,if change_password{"old"}else{"pass"}).to_owned();
            let verified=tokio::task::spawn_blocking(move||verifier.check_password(&username,&password)).await.unwrap_or(false);
            if !verified {
                list.push(now);
                if list.len()==5 && a.store.get().controls.telegram{
                    let _=a.eng.ledger.alerts.try_send("DARVAZEH: پنج تلاش ناموفق ورود".into());
                }
                drop(fails);
                tokio::time::sleep(Duration::from_millis(700)).await;
                return error(if reauth { 403 } else { 401 }, "نام کاربری یا رمز درست نیست");
            }
            fails.remove(&ip);
            drop(fails);
            if a.store.get().panel!=*panel{return error(401,"وارد نشده‌اید")}
            if change_password{
                let mut updated=panel.clone();
                let Ok(user)=config::Panel::username(text(&input,"user")) else{return error(400,"نام کاربری معتبر نیست")};
                updated.user=user.into();
                let pass=text(&input,"new").to_owned();
                if pass.chars().count()<8 || pass.len()>1024{return error(400,"رمز تازه حداقل ۸ حرف باشد")}
                let Ok(updated)=tokio::task::spawn_blocking(move||{
                    updated.set_password(&pass);
                    updated.key=config::random_string(32);
                    updated
                }).await else{return error(500,"Password update failed")};
                if a.store.update(|cfg|{
                    if cfg.panel!=*panel{return Err("Panel changed".into())}
                    cfg.panel=updated;
                    Ok(())
                }).is_err(){return error(409,"Password update failed")}
                a.eng.bot.reset();
                return ([("cache-control","no-store")],Json(json!({"ok":true}))).into_response()
            }
            if api=="login" && a.store.get().controls.telegram{
                let _=a.eng.ledger.alerts.try_send("DARVAZEH: ورود مدیر به پنل".into());
            }
            if api == "username" {
                return a.rename(panel, text(&input, "user"));
            }
            if api == "panel-address" {
                let Some(port) = input["port"].as_u64().and_then(|p| u16::try_from(p).ok()) else {
                    return error(400, "پورت معتبر وارد کنید.");
                };
                return a.change_address(panel, port, text(&input, "path")).await;
            }
            if api == "restore" {
                let mut config = input["config"].take();
                let phrase=text(&input,"phrase").to_owned();
                if config.get("format").is_some() || !phrase.is_empty(){
                    config=match tokio::task::spawn_blocking(move||crate::controls::decrypt(&phrase,config)).await {
                        Ok(Ok(value))=>value,
                        _=>return error(400,"Invalid encrypted backup or passphrase"),
                    };
                }
                // Complete the transaction even if the browser disconnects.
                return match tokio::spawn(async move { a.restore(c, config).await }).await {
                    Ok(Ok(())) => Json(json!({"ok":true})).into_response(),
                    Ok(Err(message)) => error(400, &message),
                    Err(_) => error(500, "بازیابی انجام نشد؛ وضعیت سرور را بررسی کنید."),
                };
            }
            if api=="backup-schedule" {
                return match crate::scheduled_backup::configure(&a.store,&a.eng,&c,&input).await{
                    Ok(info)=>Json(info).into_response(),
                    Err(_)=>error(400,"اتصال مدیر، فاصلهٔ ارسال و رمز پشتیبان را بررسی کنید"),
                }
            }
            if api == "backup" {
                let Ok(bytes) = serde_json::to_vec_pretty(&c) else {
                    return error(500, "ساخت فایل پشتیبان ناموفق بود");
                };
                let phrase=text(&input,"phrase").to_owned();
                let bytes=if !phrase.is_empty(){
                    match tokio::task::spawn_blocking(move||crate::controls::encrypt(&phrase,bytes)).await{
                        Ok(Ok(value))=>value,
                        _=>return error(400,"Use a passphrase of 12+ characters; backup must fit within 1.9 MB"),
                    }
                }else{bytes};
                let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
                return ([
                    ("content-type", "application/json".to_owned()),
                    ("content-disposition", format!("attachment; filename=darvazeh-config-{stamp}.json")),
                    ("cache-control", "private, no-store".to_owned()),
                    ("x-content-type-options", "nosniff".to_owned()),
                ], bytes).into_response();
            }
            let mut sessions=a.sessions.lock().await;
            sessions.retain(|_,(key,until)|key==&panel.key && *until>now);
            sessions.remove(token);
            if sessions.len()>=64{
                if let Some(old)=sessions.iter().min_by_key(|(_,(_,until))|*until).map(|(id,_)|id.clone()){
                    sessions.remove(&old);
                }
            }
            let id=config::random_string(52);
            sessions.insert(id.clone(),(panel.key.clone(),now+604800));
            cookie = format!(
                "darvazeh={}; Max-Age=604800; Path={base}; HttpOnly; SameSite=Strict",
                id
            );
        }
        if tls {
            cookie.push_str("; Secure")
        }
        return ([("set-cookie", cookie),("cache-control","no-store".to_owned())], Json(json!({"ok":true}))).into_response();
    }
    if method == Method::GET {
        if let Some(name) = api.strip_prefix("routing/files/") {
            let Some(mut reader) = policy::file(name) else {
                return error(404, "");
            };
            let (tx, rx) = tokio::sync::mpsc::channel(2);
            tokio::task::spawn_blocking(move || {
                use std::io::Read;
                let mut buf = [0; 65536];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => if tx.blocking_send(Ok(Bytes::copy_from_slice(&buf[..n]))).is_err() { break; },
                        Err(e) => { let _ = tx.blocking_send(Err(e)); break; }
                    }
                }
            });
            let stream = futures::stream::unfold(rx, |mut rx| async move {
                rx.recv().await.map(|item| (item, rx))
            });
            return (
                [
                    ("content-type", "application/octet-stream".to_string()),
                    (
                        "content-disposition",
                        format!("attachment; filename=darvazeh-{name}"),
                    ),
                ],
                axum::body::Body::from_stream(stream),
            )
                .into_response();
        }
    }
    if !local && !tls && api.starts_with("addons/") && input.get("password").is_some(){
        return error(403,"HTTPS required");
    }
    let mut res = match a.api(method.as_str(), api, input).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => error(
            if e.starts_with("تنظیمات تغییر") {
                409
            } else {
                400
            },
            &e,
        ),
    };
    res.headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    res
}
impl App {
    async fn restore(&self, old: Config, data: Value) -> Result<(), String> {
        let _schedule=crate::scheduled_backup::LOCK.lock().await;
        let invalid = "فایل پشتیبان ناقص یا ناسازگار است.";
        if !data["network"]["Main"].is_object() || !data["panel"].is_object()
            || !data["exits"].is_array() || !data["services"].is_array()
            || !data["auto_rotate"].is_boolean() || !data["same_country"].is_boolean()
        {
            return Err(invalid.into());
        }
        let mut next: Config = serde_json::from_value(data).map_err(|_| invalid)?;
        // Imported credentials must never silently opt this host into sending alerts.
        if next.controls.token!=old.controls.token || next.controls.chat!=old.controls.chat
            || !old.controls.telegram {
            next.controls.telegram=false;
        }
        next.panel = old.panel.clone();
        next.controls.bot_admin=false;
        next.controls.iran_updates=false;
        if !(2..=720).contains(&next.check_minutes) || !(1..=30).contains(&next.rotate_hourly)
            || !matches!(next.proxy.listen.as_str(), "127.0.0.1" | "0.0.0.0")
        {
            return Err(invalid.into());
        }
        let valid_id = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b));
        let mut services = std::collections::HashSet::new();
        for svc in &next.services {
            if !valid_id(&svc.id) || !services.insert(&svc.id) || svc.domains.is_empty() {
                return Err(invalid.into());
            }
        }
        for x in &next.exits {
            if !valid_id(&x.id) || matches!(x.id.as_str(), "direct" | "block") {
                return Err(invalid.into());
            }
            if x.enabled && matches!(x.kind.as_str(), config::OPERA | config::PSIPHON | config::HOLA)
                && !crate::addons::ready(self.eng.data_dir(), &old, &x.kind)
            {
                return Err(format!("ابتدا افزونهٔ {} را نصب کنید.", x.kind));
            }
        }
        next.validate().map_err(|_| "گذرگاه‌ها، مسیرها یا پورت‌های فایل معتبر نیستند.")?;
        let mut group = self.group.lock().await;
        if self.store.get() != old {
            return Err("تنظیمات تغییر کرده است؛ دوباره تلاش کنید.".into());
        }
        // Bind before saving so a busy port never becomes the startup config.
        let ports = group.bind(&next).await;
        let failure = match ports {
            Ok(bound) => {
                let result = self.store.update(|current| {
                    if *current != old {
                        return Err("تنظیمات هم‌زمان تغییر کرد؛ دوباره تلاش کنید.".into());
                    }
                    *current = next;
                    Ok(())
                });
                match result {
                    Ok(()) => {
                        self.eng.ledger.configure(&self.store.get().controls);
                        self.eng.ledger.lanes(&self.store.get().network);
                        self.eng.bot.reset();
                        let _=crate::scheduled_backup::clear(self.eng.data_dir());
                        group.serve(bound, self.eng.clone());
                        self.eng.reload().await;
                        self.eng.check_now();
                        return Ok(());
                    }
                    Err(message) => message,
                }
            }
            Err(_) => "پورت‌های فایل در دسترس نیستند. تنظیمات قبلی حفظ شد.".into(),
        };
        group.restart(&self.store.get(), self.eng.clone()).await
            .map_err(|_| "راه‌اندازی دوبارهٔ پروکسی قبلی ناموفق بود؛ پورت‌ها را بررسی کنید.")?;
        Err(failure)
    }

    async fn api(&self, m: &str, path: &str, v: Value) -> Result<Value, String> {
        let e = &self.eng;
        let parts = path.split('/').collect::<Vec<_>>();
        let ok = json!({"ok":true});
        match (m, parts.as_slice()) {
            ("GET", ["state"]) => return Ok(self.state(&self.store.get())),
            ("GET", ["controls"]) => return Ok(e.controls()),
            ("GET", ["backup-schedule"])=>return Ok(crate::scheduled_backup::status(e.data_dir(),&self.store.get())),
            ("POST", ["iran-update"]) => return crate::iran::refresh(e.data_dir()).await,
            ("POST", ["lane-learning"])=>{
                let id=text(&v,"id");
                if !self.store.get().network.extra.iter().any(|l|l.id==id && !l.profile.lane.is_empty()){
                    return Err("Unknown lane".into())
                }
                return e.monitor.learn(id,text(&v,"action"))
            }
            ("POST", ["controls"]) => {
                let _schedule=crate::scheduled_backup::LOCK.lock().await;
                let clear=v["clear_token"].as_bool()==Some(true);
                let mut options:config::Controls=serde_json::from_value(v).map_err(|_|"Invalid controls")?;
                self.store.update(|cfg|{
                    if clear {options.token.clear();}
                    else if options.token.is_empty(){options.token.clone_from(&cfg.controls.token);}
                    if options.rules.keys().any(|id|cfg.service(id).is_none())
                        || options.limits.keys().any(|id|cfg.exit(id).is_none()){
                        return Err("Unknown service or exit".into())
                    }
                    let reset=cfg.controls.token!=options.token || cfg.controls.chat!=options.chat || !options.bot_admin || !options.telegram;
                    cfg.controls=options;
                    if reset {
                        cfg.validate()?;
                        crate::scheduled_backup::clear(e.data_dir()).map_err(|_|"Cannot disable scheduled backups")?;
                        e.bot.reset();
                    }
                    Ok(())
                })?;
                e.ledger.configure(&self.store.get().controls);
                e.refresh_selection();
                e.check_now();
                return Ok(ok)
            }
            ("POST", ["telegram-pair"]) => {
                let _schedule=crate::scheduled_backup::LOCK.lock().await;
                let c=self.store.get();
                if !c.controls.bot_admin{return Err("ابتدا مدیریت ربات را ذخیره کنید".into())}
                let chat=match v.get("chat"){None=>&c.controls.chat,Some(x)=>x.as_str().ok_or("Invalid chat")?};
                let role=match v.get("role"){None if chat==c.controls.chat=>"admin",Some(x)=>x.as_str().ok_or("Invalid role")?,_=>return Err("Select a role".into())};
                if chat==c.controls.chat && role=="viewer" && crate::scheduled_backup::status(e.data_dir(),&c)["hours"]!=0{
                    return Err("ابتدا ارسال خودکار پشتیبان را متوقف کنید".into())
                }
                return Ok(json!({"code":e.bot.issue(&c.controls,chat,role)?}))
            }
            ("GET", ["telegram-sessions"]) => return Ok(e.bot.list()),
            ("POST", ["telegram-revoke"]) => {
                let _schedule=crate::scheduled_backup::LOCK.lock().await;
                let chat=text(&v,"chat");
                if chat.is_empty() || chat==self.store.get().controls.chat{
                    crate::scheduled_backup::clear(e.data_dir()).map_err(|_|"Cannot disable scheduled backups")?;
                }
                e.bot.revoke(text(&v,"chat"))?;
                return Ok(ok)
            }
            ("POST", ["telegram-check"]) => {
                let c=self.store.get();
                crate::controls::bot_check(&c.controls).await?;
                return Ok(json!({"paired":e.bot.owner_paired(&c.controls),"enabled":c.controls.telegram&&c.controls.bot_admin}))
            }
            ("POST", ["telegram-test"]) => {
                let c=self.store.get();
                if !c.controls.telegram{return Err("Telegram disabled".into())}
                crate::controls::bot_check(&c.controls).await?;
                let mut display=c.controls.clone();
                crate::telegram::localize(e.data_dir(),&mut display,&c.controls.chat);
                crate::controls::send_as(&display,crate::telegram::tr(&display,"✅ پیام آزمایشی دروازه","✅ DARVAZEH test notification"),
                    false,"",None,crate::telegram::simple(e.data_dir(),&display),None).await?;
                return Ok(ok)
            }
            ("GET", ["exits", id, "wireguard"]) => {
                let cfg = self.store.get();
                let x = cfg.exit(id).filter(|x| matches!(x.kind.as_str(), config::WG | config::PROTON))
                    .ok_or("WireGuard exit not found")?;
                return Ok(json!({"config": crate::warp::editable_conf(&x.key)}));
            }
            ("POST", ["certificate"]) => {
                self.certificates.issue(text(&v,"domain"),v["staging"].as_bool().unwrap_or(false)).await?;
                return Ok(self.certificates.status());
            }
            ("GET", ["observe"]) => return Ok(e.monitor.snapshot()),
            ("POST", ["disconnect"]) => {
                e.monitor.disconnect(text(&v,"id"))?;
                return Ok(ok);
            }
            ("POST", ["speed"]) => return Ok(json!(e.speed(text(&v,"exit")).await?)),
            ("POST", ["smart"]) => {
                let enabled = v["enabled"].as_bool().ok_or("وضعیت نامعتبر")?;
                self.store.update(|c| { c.smart=enabled; Ok(()) })?;
                e.refresh_selection();
                return Ok(ok);
            }
            ("GET", ["routing"]) => return Ok(self.network(&self.store.get())),
            ("POST", ["check"]) => e.check_now(),
            ("POST", ["addons", kind, action]) if matches!(*kind,config::XPROTON|config::HIDEROUTE)
                && matches!(*action,"prepare"|"install"|"forget") => {
                let _guard=crate::addons::LOGIN.try_lock().map_err(|_|"راه‌اندازی دیگری در حال انجام است")?;
                let mut cfg=self.store.get();
                if *action=="forget"{
                    crate::addons::forget(e.data_dir(),kind,&cfg.panel.key)?;
                    return Ok(ok);
                }
                if *action=="prepare"{
                    crate::addons::prepare(e.data_dir(),&cfg,kind).await?;
                    let locations=crate::addons::locations(e.data_dir(),kind);
                    return Ok(json!({"locations":locations}))
                }
                let id=text(&v,"id");
                let previous=if id.is_empty(){None}else{
                    Some(cfg.exit(id).filter(|x|x.kind==*kind).ok_or("Invalid exit")?.clone())
                };
                let mut x=previous.clone().unwrap_or_else(||config::Exit{
                    id:cfg.new_exit_id(kind),kind:kind.to_string(),..Default::default()
                });
                x.name=text(&v,"name").trim().into();
                if x.name.is_empty() || x.name.chars().count()>40{return Err("نام گذرگاه معتبر نیست".into())}
                let reservation=self.store.reserve_exit_name(&x.id,&x.name)?;
                return reservation.scope(async {
                crate::addons::prepare(e.data_dir(),&cfg,kind).await?;
                let locations=crate::addons::locations(e.data_dir(),kind);
                let address=text(&v,"address");
                let (code,_)=locations.iter().find(|(_,p)|address==format!("127.0.0.1:{p}"))
                    .ok_or("کشور انتخاب‌شده معتبر نیست")?;
                let region=match code.split('-').next().unwrap_or(""){"UK"=>"GB",other=>other};
                x.enabled=true;
                x.region=region.into();
                x.address=address.into();
                if let Some(old)=cfg.exit_mut(&x.id){*old=x.clone()}else{cfg.exits.push(x.clone())}
                cfg.validate()?;
                if v["reuse"]==true && v["confirm_shared"]!=true && crate::addons::signed_in(e.data_dir(),kind,&cfg.panel.key) && crate::addons::competing_exit(&cfg,&x){
                    return Ok(json!({"confirm_shared":true}));
                }
                x.key=crate::addons::provision(e.data_dir(),kind,code,&v,&cfg.panel.key).await?;
                let response=json!({"id":x.id,"connected":true});
                e.activate_provider(x.clone(),previous,&cfg.panel.key).await?;
                crate::addons::bind_hide(e.data_dir(),&x,&cfg.panel.key);
                Ok(response)
                }).await;
            }
            ("POST", ["addons", kind, "install"]) => {
                let cfg = self.store.get();
                crate::addons::install(e.data_dir(), &cfg, kind).await?;
                if cfg.exits.iter().any(|x| x.enabled && x.kind == *kind) {
                    e.reload().await;
                }
            }
            ("POST", ["exits", id, "rotate"]) => e.rotate_manual(id).await?,
            ("POST", ["routing", "preview"]) => {
                let profile = serde_json::from_value(v["Profile"].clone())
                    .map_err(|_| "پیش‌نویس مسیر معتبر نیست")?;
                let q = serde_json::from_value(v).map_err(|_| "مقصد نامعتبر")?;
                let decision = tokio::time::timeout(Duration::from_secs(10), e.preview(&q, profile))
                    .await
                    .map_err(|_| "زمان بررسی مسیر تمام شد")??;
                return Ok(json!(decision));
            }
            ("POST", ["routing", "test"]) => {
                let q = serde_json::from_value(v).map_err(|_| "مقصد نامعتبر")?;
                return Ok(json!(
                    tokio::time::timeout(Duration::from_secs(10), e.decide(&q))
                        .await
                        .map_err(|_| "timeout")??
                        .0
                ));
            }
            ("POST", ["dns", "test"]) => {
                let host = text(&v, "Host");
                if host.is_empty() {
                    return Err("دامنه نامعتبر".into());
                }
                let (a, r, err) = tokio::time::timeout(
                    Duration::from_secs(10),
                    self.store.get().network.lookup(host),
                )
                .await
                .map_err(|_| "timeout")?;
                if let Some(x) = err {
                    return Err(x);
                }
                return Ok(json!({"addresses":a,"resolver":r}));
            }
            ("POST", ["inspect"]) => {
                return Ok(json!(tokio::time::timeout(
                    Duration::from_secs(45),
                    e.inspect(text(&v, "Service"), text(&v, "Exit"))
                )
                .await
                .map_err(|_| "timeout")??))
            }
            ("PUT", ["routing" | "proxy"]) => {
                let mut group = self.group.lock().await;
                let old = self.store.get();
                self.store.update(|c| {
                    if path == "routing" {
                        if c.network
                            != serde_json::from_value::<policy::Config>(v["Previous"].clone())
                                .map_err(|_| "درخواست نامعتبر")?
                        {
                            return Err("تنظیمات تغییر کرده است، صفحه را تازه کنید.".into());
                        }
                        c.network = serde_json::from_value(v["Config"].clone())
                            .map_err(|_| "درخواست نامعتبر")?;
                    } else {
                        c.proxy = serde_json::from_value(v).map_err(|_| "درخواست نامعتبر")?;
                        if !matches!(c.proxy.listen.as_str(), "127.0.0.1" | "0.0.0.0") {
                            return Err("bad listen address".into());
                        }
                    }
                    Ok(())
                })?;
                if let Err(err) = group.restart(&self.store.get(), e.clone()).await {
                    self.store.update(|c| {
                        c.network = old.network;
                        c.proxy = old.proxy;
                        Ok(())
                    })?;
                    group
                        .restart(&self.store.get(), e.clone())
                        .await
                        .map_err(|x| x.to_string())?;
                    return Err(format!("پورت باز نشد: {err}"));
                }
                if path == "routing" {
                    let current=self.store.get();
                    for l in &old.network.extra{
                        if !current.network.extra.contains(l){e.monitor.close_listener(&l.id)}
                    }
                    return Ok(self.network(&self.store.get()));
                }
            }
            ("POST", ["routing", "install"]) => {
                let dir = std::path::Path::new("/usr/local/x-ui/bin");
                if !cfg!(unix) || !dir.is_dir() {
                    return Err("مسیر نصب 3x-ui روی سرور پیدا نشد".into());
                }
                for name in ["geosite.dat", "geoip.dat"] {
                    let tmp = dir.join(config::random_string(20));
                    std::fs::File::create_new(&tmp)
                        .and_then(|mut f| std::io::copy(&mut policy::file(name).unwrap(), &mut f))
                        .and_then(|_| std::fs::rename(&tmp, dir.join(format!("darvazeh-{name}"))))
                        .map_err(|e| e.to_string())?
                }
                return Ok(json!(true));
            }
            ("GET", ["release"]) => return release().await,
            ("GET", ["release", "status"]) => return Ok(update_status()),
            ("POST", ["release"]) => {
                static LOCK: Mutex<()> = Mutex::const_new(());
                let lock = LOCK.try_lock().map_err(|_| "نصب در حال انجام است")?;
                let current = update_status();
                if current["phase"] == "restart" && current["error"] == "" {
                    return Err("تأیید سلامت نسخه هنوز تمام نشده است".into());
                }
                let tag = text(&v, "Tag").to_owned();
                semver::Version::parse(tag.strip_prefix('v').ok_or("invalid release tag")?)
                    .map_err(|_| "invalid release tag")?;
                *UPDATE.lock().unwrap() = Some(Update {
                    tag: tag.clone(), phase: "check", ..Default::default()
                });
                // The browser can leave the page without interrupting the replacement.
                let job = tokio::spawn(async move {
                    let _guard = lock;
                    let result = run_update(&tag).await;
                    if let Err(message) = &result {
                        if let Some(state) = UPDATE.lock().unwrap().as_mut() {
                            state.error = message.clone();
                        }
                    }
                    result
                });
                if v["Background"] != true {
                    job.await.map_err(|e| e.to_string())??;
                }
                return Ok(json!(true));
            }
            _ => {
                if m == "POST" && path == "exits" {
                    let kind = text(&v, "kind");
                    if matches!(kind,config::XPROTON|config::HIDEROUTE){
                        return Err("ابتدا با حساب ارائه‌دهنده وارد شوید".into());
                    }
                    if matches!(kind, config::PSIPHON | config::HOLA | config::OPERA)
                        && !crate::addons::ready(e.data_dir(), &self.store.get(), kind)
                    {
                        return Err("ابتدا افزونهٔ این خروجی را نصب یا فعال کنید".into());
                    }
                }
                let mut response = ok;
                self.store
                    .update(|c| edit(c, m, &parts, &v, &mut response))?;
                if m == "PUT" && matches!(parts.as_slice(), ["exits", _])
                    && v.get("recover_ip").is_some() && v.as_object().is_some_and(|o| o.len()==1)
                {
                    if v["recover_ip"] == true { e.check_now(); }
                    return Ok(response);
                }
                if m == "PUT"
                    && matches!(parts.as_slice(), ["services", _])
                    && v.as_object().is_some_and(|o| {
                        o.len() == 1 && (o.contains_key("pin") || o.contains_key("priority"))
                    })
                {
                    e.refresh_selection();
                    e.check_now();
                    return Ok(response);
                }
                e.reload().await;
                e.check_now();
                return Ok(response);
            }
        }
        Ok(ok)
    }
}
pub(crate) fn edit(c: &mut Config, m: &str, p: &[&str], v: &Value, out: &mut Value) -> Result<(), String> {
    match (m, p) {
        ("PUT", ["settings"]) => {
            let n = v["check_minutes"].as_i64().unwrap_or(0);
            let limit = v["rotate_hourly"].as_i64().unwrap_or(0);
            if !(2..=720).contains(&n) {
                return Err("فاصله‌ی تست باید بین ۲ تا ۷۲۰ دقیقه باشد".into());
            }
            if !(0..=30).contains(&limit) {
                return Err("سقف IP تازه باید بین ۰ تا ۳۰ در ساعت باشد".into());
            }
            c.check_minutes = n;
            if limit > 0 {
                c.rotate_hourly = limit
            }
            c.same_country = v["same_country"] == true;
            c.auto_rotate = v["auto_rotate"] == true;
            c.other = text(v, "other").into();
        }
        ("POST", ["exits", id, "move"]) => {
            let i = c
                .exits
                .iter()
                .position(|x| x.id == *id)
                .ok_or("exit not found")?;
            let j = i
                .checked_add_signed(v["dir"].as_i64().unwrap_or(0) as isize)
                .filter(|j| *j < c.exits.len())
                .ok_or("bad direction")?;
            c.exits.swap(i, j)
        }
        ("DELETE", ["exits", id]) => {
            if let Some(s) = c
                .services
                .iter()
                .find(|s| s.priority.iter().any(|x| x == id))
            {
                return Err(format!(
                    "ابتدا این خروجی را از فهرست اولویت {} بردارید",
                    s.name
                ));
            }
            c.exits.retain(|x| x.id != *id);
            c.controls.limits.remove(*id);
            for s in &mut c.services {
                if s.pin == *id {
                    s.pin.clear()
                }
            }
            if c.other == *id {
                c.other.clear()
            }
        }
        ("POST", ["exits"]) | ("PUT", ["exits", _]) => {
            let x = if m == "POST" {
                let kind = text(v, "kind");
                if !config::kinds().contains(&kind) {
                    return Err("نوع خروجی را انتخاب کنید".into());
                }
                let id = c.new_exit_id(kind);
                *out = json!({"id":id});
                c.exits.push(config::Exit {
                    id,
                    kind: kind.into(),
                    enabled: true,
                    ..Default::default()
                });
                c.exits.last_mut().unwrap()
            } else {
                c.exit_mut(p[1]).ok_or("exit not found")?
            };
            let old = x.address.clone();
            if matches!(x.kind.as_str(),config::XPROTON|config::HIDEROUTE)
                && (v["address"].as_str().is_some_and(|a|a!=x.address)
                    || v["region"].as_str().is_some_and(|r|r!=x.region)){
                return Err("برای تغییر کشور دوباره وارد حساب شوید".into());
            }
            for (k, d) in [
                ("name", &mut x.name),
                ("address", &mut x.address),
                ("region", &mut x.region),
                ("user", &mut x.user),
                ("pass", &mut x.pass),
            ] {
                if let Some(s) = v[k].as_str() {
                    *d = s.into()
                }
            }
            x.name = x.name.trim().into();
            if x.name.is_empty() {return Err(config::EMPTY_EXIT_NAME.into())}
            x.region = x.region.trim().to_uppercase();
            if x.kind == "opera" && x.region.is_empty() {
                x.region = "EU".into()
            }
            x.enabled = v["enabled"].as_bool().unwrap_or(x.enabled);
            if let Some(value) = v.get("recover_ip") {
                if x.kind != config::WARP {
                    return Err("تعویض خودکار IP فقط برای WARP است.".into());
                }
                x.recover_ip = value.as_bool().ok_or("وضعیت نامعتبر")?;
            }
            x.address = x.address.trim().into();
            if x.address.contains("://") {
                let u = url::Url::parse(&x.address).map_err(|_| "bad proxy URL")?;
                x.address = config::join_host_port(
                    u.host_str().ok_or("bad host")?,
                    &u.port_or_known_default().ok_or("bad port")?.to_string(),
                );
                x.user = u.username().into();
                x.pass = u.password().unwrap_or("").into()
            }
            if matches!(x.kind.as_str(), config::WG | config::PROTON) {
                if !text(v, "key").trim().is_empty() {
                    x.key = crate::warp::merge_conf(text(v, "key").trim(), &x.key)?;
                } else {
                    crate::warp::parse_conf(&x.key)?;
                }
            }
            if x.kind == "ssh" {
                if !x.address.contains(':') && !x.address.is_empty() {
                    x.address.push_str(":22")
                }
                if old != x.address {
                    x.host_key.clear()
                }
                if !text(v, "key").trim().is_empty() {
                    x.key = format!("{}\n", text(v, "key").trim())
                }
            }
            if let Some(license) = v["license"].as_str() {
                if x.license != license.trim() {
                    x.license = license.trim().into();
                    x.account = None
                }
            }
        }
        ("DELETE", ["services", id]) => {
            if !c.service(id).is_some_and(|s| s.custom) {
                return Err("سرویس پیش‌فرض حذف نمی‌شود".into());
            }
            c.controls.rules.remove(*id);
            c.services.retain(|s| s.id != *id)
        }
        ("POST", ["services"]) | ("PUT", ["services", _]) => {
            let s = if m == "POST" {
                let id = c.new_service_id(text(v, "name"));
                *out = json!({"id":id});
                c.services.push(config::Service {
                    id,
                    custom: true,
                    enabled: true,
                    ..Default::default()
                });
                c.services.last_mut().unwrap()
            } else {
                c.service_mut(p[1]).ok_or("service not found")?
            };
            if let Some(n) = v["name"].as_str() {
                s.name = n.trim().into()
            }
            if let Some(order) = v.get("priority") {
                if v.get("pin").is_some() {
                    return Err("مسیر ثابت و فهرست اولویت را هم‌زمان انتخاب نکنید".into());
                }
                s.priority =
                    serde_json::from_value(order.clone()).map_err(|_| "فهرست اولویت معتبر نیست")?;
                s.pin.clear();
            } else if let Some(pin) = v["pin"].as_str() {
                s.pin = pin.into();
                s.priority.clear();
            }
            s.enabled = v["enabled"].as_bool().unwrap_or(s.enabled);
            if !v["domains"].is_null() {
                s.domains = config::normalize_domains(
                    &serde_json::from_value::<Vec<String>>(v["domains"].clone())
                        .map_err(|_| "دامنه نامعتبر")?,
                )?
            }
            if s.name.is_empty() || s.domains.is_empty() {
                return Err("نام و دامنه را وارد کنید".into());
            }
        }
        _ => return Err("درخواست نامعتبر".into()),
    }
    Ok(())
}
#[derive(Default, serde::Serialize)]
struct Update {
    tag: String,
    phase: &'static str,
    received: usize,
    total: Option<u64>,
    error: String,
}
static UPDATE: std::sync::Mutex<Option<Update>> = std::sync::Mutex::new(None);

fn update_status() -> Value {
    let state = UPDATE.lock().unwrap();
    let mut data = match state.as_ref() {
        Some(progress) => json!(progress),
        None => json!({"phase":"idle"}),
    };
    data["version"] = json!(crate::VERSION);
    if state.is_none() && std::env::current_exe().is_ok_and(|p| p == std::path::Path::new("/usr/local/bin/darvazeh")) {
        if let Ok(status) = std::fs::read_to_string("/etc/darvazeh/recovery/status") {
            if let Some((tag, phase)) = status.trim().split_once(' ') {
                let error = match phase {
                    "restored" => "نسخهٔ تازه پایدار نبود؛ برنامه و تنظیمات قبلی بازیابی شدند.",
                    "failed" => "بازیابی تأیید نشد؛ وضعیت سرویس را در سرور بررسی کنید.",
                    _ => "",
                };
                if phase != "ready" {
                    data = json!({"version":crate::VERSION,"phase":"restart","guard":phase,"tag":tag,"error":error});
                }
            }
        }
    }
    data
}

fn progress(phase: &'static str) {
    if let Some(state) = UPDATE.lock().unwrap().as_mut() {
        state.phase = phase;
    }
}

async fn run_update(tag: &str) -> Result<(), String> {
    let info = release().await?;
    if info["Install"] != true || info["New"] != true || info["Tag"] != tag {
        return Err("نصب نسخه ممکن نیست؛ انتشار جدید را دوباره بررسی کنید.".into());
    }
    #[cfg(target_os = "linux")]
    install(tag).await.map_err(|e| e.to_string())?;
    Ok(())
}

async fn release() -> Result<Value, String> {
    let repo = std::env::var("DARVAZEH_REPO").unwrap_or_default();
    if !regex::Regex::new(r"^[A-Za-z0-9_-]+/[A-Za-z0-9_-][A-Za-z0-9_.-]*$")
        .unwrap()
        .is_match(&repo)
    {
        return Ok(json!({"Tag":"","Notes":"","URL":"","New":false,"Install":false}));
    }
    let data = download(
        &format!("https://api.github.com/repos/{repo}/releases/latest"),
        2 << 20,
    )
    .await
    .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let tag = text(&v, "tag_name");
    let version = semver::Version::parse(tag.strip_prefix('v').ok_or("invalid release tag")?)
        .map_err(|e| e.to_string())?;
    let can_install = cfg!(target_os = "linux")
        && std::env::var_os("INVOCATION_ID").is_some()
        && std::env::current_exe()
            .is_ok_and(|p| p == std::path::Path::new("/usr/local/bin/darvazeh"));
    let newer = semver::Version::parse(crate::VERSION.trim_start_matches('v'))
        .is_ok_and(|current| version > current);
    Ok(
        json!({"Tag":tag,"Notes":v["body"],"URL":format!("https://github.com/{repo}/releases/tag/{tag}"),"New":newer,"Install":can_install}),
    )
}
pub(crate) async fn download(url: &str, max: usize) -> anyhow::Result<Vec<u8>> {
    download_file(url, max, false).await
}

async fn download_file(url: &str, max: usize, track: bool) -> anyhow::Result<Vec<u8>> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(120))
        .user_agent("darvazeh")
        .build()?;
    let mut resp = client.get(url).send().await?.error_for_status()?;
    let total = resp.content_length();
    let mut data = vec![];
    while let Some(b) = resp.chunk().await? {
        anyhow::ensure!(data.len() + b.len() <= max, "اندازهٔ فایل معتبر نیست");
        data.extend_from_slice(&b);
        if track {
            if let Some(state) = UPDATE.lock().unwrap().as_mut() {
                state.received = data.len();
                state.total = total;
            }
        }
    }
    anyhow::ensure!(!data.is_empty(), "اندازهٔ فایل معتبر نیست");
    Ok(data)
}
#[cfg(target_os = "linux")]
async fn install(tag: &str) -> anyhow::Result<()> {
    use sha2::Digest;
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let repo = std::env::var("DARVAZEH_REPO")?;
    let base = format!("https://github.com/{repo}/releases/download/{tag}/");
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => anyhow::bail!("unsupported architecture"),
    };
    let name = format!("darvazeh-linux-{arch}");
    progress("manifest");
    let sums = String::from_utf8(download(&format!("{base}SHA256SUMS"), 1 << 20).await?)?;
    progress("download");
    let data = download_file(&format!("{base}{name}"), 160 << 20, true).await?;
    progress("verify");
    let expected = format!("{:x}  {name}", sha2::Sha256::digest(&data));
    anyhow::ensure!(
        sums.lines().any(|line| line == expected),
        "کنترل SHA256 ناموفق بود"
    );
    progress("install");
    let tmp = format!("/usr/local/bin/.darvazeh-{}", config::random_string(18));
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o755)
        .open(&tmp)?;
    let result = f.write_all(&data).and_then(|_| f.sync_all());
    drop(f);
    let staged = async {
        result?;
        let check = tokio::time::timeout(
            Duration::from_secs(10),
            tokio::process::Command::new(&tmp).arg("version").kill_on_drop(true).output(),
        ).await??;
        anyhow::ensure!(check.status.success() && String::from_utf8_lossy(&check.stdout).trim() == tag,
            "نسخهٔ فایل دریافتی درست نیست");
        let recovery = std::path::Path::new("/etc/darvazeh/recovery");
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().mode(0o700).recursive(true).create(recovery)?;
        std::fs::set_permissions(recovery, std::fs::Permissions::from_mode(0o700))?;
        for (source, name) in [
            ("/usr/local/bin/darvazeh","previous"),
            ("/etc/darvazeh/config.json","config.json"),
            ("/etc/darvazeh/panel.crt","panel.crt"),
            ("/etc/darvazeh/panel.key","panel.key"),
            ("/etc/darvazeh/release.env","release.env"),
        ] {
            let dest = recovery.join(name);
            if name != "previous" && name != "config.json" && !std::path::Path::new(source).try_exists()? {
                if dest.exists() { std::fs::remove_file(dest)?; }
                continue;
            }
            let pending = recovery.join("backup.new");
            std::fs::copy(source,&pending)?;
            std::fs::File::open(&pending)?.sync_all()?;
            std::fs::rename(&pending,dest)?;
        }
        let script = recovery.join("guard.sh");
        std::fs::write(&script,include_str!("upgrade-guard.sh").replace("\r\n","\n"))?;
        progress("restart");
        anyhow::ensure!(tokio::process::Command::new("systemd-run")
            .args(["--unit=darvazeh-upgrade","--collect","--property=Type=exec","/bin/bash"])
            .arg(script).arg(tag).arg(&tmp).status().await?.success(),
            "راه‌اندازی محافظ بازیابی ناموفق بود");
        Ok::<(), anyhow::Error>(())
    }.await;
    if staged.is_err() {
        let _ = std::fs::remove_file(&tmp);
        staged?;
    }
    Ok(())
}
