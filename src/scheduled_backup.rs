//! Local-only delivery settings. Never serialize the passphrase into Config.
use crate::{config::{Config,Store},engine::Engine,telegram::tr};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{fs,io::Write,path::Path,sync::Arc,time::Duration};

#[derive(Serialize,Deserialize)]
struct Schedule {
    hours:u64,
    next:i64,
    sent:Option<i64>,
    failed:bool,
    owner:String,
    wrapped:Value,
}
const FILE:&str="telegram-schedule.json";
pub(crate) static LOCK:tokio::sync::Mutex<()>=tokio::sync::Mutex::const_new(());
fn owner(c:&Config)->String{
    hex::encode(Sha256::digest(format!("{}\0{}\0{}",c.panel.key,c.controls.chat,c.controls.token)))
}
fn read(dir:&Path,c:&Config)->Option<Schedule>{
    if !c.controls.telegram || !c.controls.bot_admin || !c.controls.chat.parse::<u64>().is_ok_and(|n|n>0){return None}
    let plan:Schedule=serde_json::from_slice(&fs::read(dir.join(FILE)).ok()?).ok()?;
    ((1..=720).contains(&plan.hours) && plan.owner==owner(c)).then_some(plan)
}
fn write(dir:&Path,plan:&Schedule)->std::io::Result<()>{
    let temp=dir.join(format!(".schedule-{}",crate::config::random_string(16)));
    let mut opts=fs::OpenOptions::new();
    #[cfg(unix)]
    {use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
    let mut file=opts.create_new(true).write(true).open(&temp)?;
    let result=file.write_all(&serde_json::to_vec(plan)?).and_then(|_|file.sync_all())
        .and_then(|_|fs::rename(&temp,dir.join(FILE)));
    if result.is_err(){let _=fs::remove_file(temp);}
    result
}
pub fn status(dir:&Path,c:&Config)->Value{
    match read(dir,c){
        Some(p)=>json!({"hours":p.hours,"next":p.next,"sent":p.sent,"failed":p.failed}),
        None=>json!({"hours":0}),
    }
}
pub fn clear(dir:&Path)->std::io::Result<()>{
    match fs::remove_file(dir.join(FILE)){
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),
        result=>result,
    }
}
pub async fn configure(store:&Store,e:&Engine,c:&Config,input:&Value)->Result<Value,()>{
    let _guard=LOCK.lock().await;
    let dir=e.data_dir();
    let hours=input["hours"].as_u64().filter(|v|*v<=720).ok_or(())?;
    if store.get()!=*c{return Err(())}
    if hours==0{clear(dir).map_err(|_|())?;return Ok(json!({"hours":0}))}
    if !c.controls.bot_admin || !c.controls.telegram || !e.bot.owner_paired(&c.controls){return Err(())}
    let phrase=input["phrase"].as_str().filter(|p|p.trim().chars().count()>=12 && p.len()<=1024 && Some(*p)!=input["pass"].as_str()).ok_or(())?;
    let key=c.panel.key.clone();
    let bytes=serde_json::to_vec(phrase).map_err(|_|())?;
    let wrapped=tokio::task::spawn_blocking(move||crate::controls::encrypt(&key,bytes)).await.map_err(|_|())??;
    if store.get()!=*c || !e.bot.owner_paired(&c.controls){return Err(())}
    let plan=Schedule{owner:owner(c),hours,next:chrono::Utc::now().timestamp()+hours as i64*3600,
        sent:None,failed:false,wrapped:serde_json::from_slice(&wrapped).map_err(|_|())?};
    write(dir,&plan).map_err(|_|())?;
    Ok(status(dir,c))
}
fn archive(c:&Config,wrapped:Value)->Result<Vec<u8>,()>{
    let phrase=crate::controls::decrypt(&c.panel.key,wrapped)?;
    crate::controls::encrypt(phrase.as_str().ok_or(())?,serde_json::to_vec_pretty(c).map_err(|_|())?)
}
async fn deliver(store:&Store,dir:&Path,c:&Config,p:&Schedule)->Result<(),()>{
    let snapshot=c.clone();
    let wrapped=p.wrapped.clone();
    let bytes=tokio::task::spawn_blocking(move||archive(&snapshot,wrapped)).await.map_err(|_|())??;
    let ctl=&c.controls;
    let boundary=crate::config::random_string(36);
    let stamp=chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let caption=tr(ctl,"🔐 پشتیبان رمزگذاری‌شدهٔ دروازه","🔐 Encrypted DARVAZEH backup");
    let mut body=Vec::new();
    for (field,value) in [("chat_id",ctl.chat.as_str()),("caption",caption),("protect_content","true")]{
        write!(body,"--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n").map_err(|_|())?;
    }
    write!(body,"--{boundary}\r\nContent-Disposition: form-data; name=\"document\"; filename=\"darvazeh-{stamp}.json\"\r\nContent-Type: application/json\r\n\r\n").map_err(|_|())?;
    body.extend(bytes);
    write!(body,"\r\n--{boundary}--\r\n").map_err(|_|())?;
    let client=reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30)).build().map_err(|_|())?;
    if store.get()!=*c || read(dir,c).is_none_or(|cur|cur.wrapped!=p.wrapped){return Err(())}
    let response=client.post(format!("https://api.telegram.org/bot{}/sendDocument",ctl.token))
        .header("Content-Type",format!("multipart/form-data; boundary={boundary}")).body(body)
        .send().await.map_err(|_|())?;
    if response.status().is_success() && response.json::<Value>().await.map_err(|_|())?["ok"]==true{Ok(())}else{Err(())}
}
pub async fn run(store:Arc<Store>,e:Arc<Engine>){
    loop{
        tokio::time::sleep(Duration::from_secs(30)).await;
        let _guard=LOCK.lock().await;
        let c=store.get();
        let dir=e.data_dir();
        let Some(mut p)=read(dir,&c) else{continue};
        let now=chrono::Utc::now().timestamp();
        if now<p.next{continue}
        // Reserve this interval before any upload, including across restarts.
        p.next=now+p.hours as i64*3600;
        p.failed=true;
        if write(dir,&p).is_err(){e.event("error","Telegram backup schedule write failed".into());continue}
        let ok=deliver(&store,dir,&c,&p).await.is_ok();
        if read(dir,&store.get()).is_none_or(|cur|cur.wrapped!=p.wrapped){continue}
        if ok{
            p.failed=false;
            p.sent=Some(now);
            if write(dir,&p).is_err(){e.event("error","Telegram backup status write failed".into())}
        }else{
            let msg=tr(&c.controls,"⚠️ ارسال پشتیبان رمزگذاری‌شده ناموفق بود","⚠️ Encrypted backup delivery failed");
            e.event("error",msg.into());
            let _=e.ledger.alerts.try_send(msg.into());
        }
    }
}

