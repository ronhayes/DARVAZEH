use crate::config::Controls;
use chrono::{Datelike,Utc};
use base64::{Engine as _,engine::general_purpose::STANDARD};
use ring::{aead,pbkdf2};
use serde::{Deserialize,Serialize};
use std::{collections::HashMap,path::PathBuf,sync::{Arc,Mutex},time::Duration};

#[derive(Clone,Default,Debug,Serialize,Deserialize,PartialEq)]
#[serde(default)]
pub struct Limit {pub day:u64,pub month:u64}

#[derive(Default,Clone,Serialize,Deserialize)]
pub struct Usage {
    date:i32,period:i32,day:u64,month:u64,
    #[serde(skip)]
    pub limit:Limit,
    #[serde(skip)]
    rate:u32,
    #[serde(skip)]
    next:Option<tokio::time::Instant>,
}
impl Usage {
    pub fn pace(&mut self,cx:&mut std::task::Context<'_>,timer:&mut Option<std::pin::Pin<Box<tokio::time::Sleep>>>)->std::task::Poll<usize>{
        if self.rate==0{return std::task::Poll::Ready(usize::MAX)}
        if let Some(at)=self.next.filter(|at|*at>tokio::time::Instant::now()){
            let wait=timer.get_or_insert_with(||Box::pin(tokio::time::sleep_until(at)));
            if wait.deadline()!=at{wait.as_mut().reset(at)}
            std::task::ready!(std::future::Future::poll(wait.as_mut(),cx));
        }
        std::task::Poll::Ready((self.rate as usize/20).max(1))
    }
    fn rollover(&mut self,date:chrono::NaiveDate){
        let period=date.year()*12+date.month() as i32;
        if self.period!=period {self.period=period;self.month=0}
        if self.date!=date.num_days_from_ce(){self.date=date.num_days_from_ce();self.day=0}
    }
    pub fn left(&mut self)->usize{
        self.rollover(Utc::now().date_naive());
        let remaining=|cap:u64,used|if cap==0{u64::MAX}else{cap.saturating_sub(used)};
        remaining(self.limit.day,self.day).min(remaining(self.limit.month,self.month)) as usize
    }
    pub fn charge(&mut self,n:usize){
        if n!=0 && self.rate>0{
            self.next=Some(tokio::time::Instant::now()+Duration::from_secs_f64(n as f64/self.rate as f64));
        }
        self.day=self.day.saturating_add(n as u64);
        self.month=self.month.saturating_add(n as u64);
    }
}

#[derive(Clone,Serialize,Deserialize)]
pub struct Incident{
    pub service:String,pub exit:String,pub replacement:String,pub reason:String,
    pub start:i64,pub end:Option<i64>,
}

#[derive(Default,Serialize,Deserialize)]
struct Disk {
    usage:HashMap<String,Usage>,
    incidents:Vec<Incident>,
}

pub struct Ledger {
    path:PathBuf,
    usage:Mutex<HashMap<String,Arc<Mutex<Usage>>>>,
    incidents:Mutex<Vec<Incident>>,
    last:Mutex<Vec<u8>>,
    pub alerts:tokio::sync::mpsc::Sender<String>,
    receiver:tokio::sync::Mutex<tokio::sync::mpsc::Receiver<String>>,
}
impl Ledger{
    pub fn new(dir:&str,c:&Controls)->Self{
        let path=PathBuf::from(dir).join("limits.json");
        let bytes=std::fs::read(&path).unwrap_or_default();
        let disk=serde_json::from_slice::<Disk>(&bytes).unwrap_or_default();
        let (alerts,receiver)=tokio::sync::mpsc::channel(32);
        let ledger=Self{path,usage:Mutex::new(disk.usage.into_iter().map(|(k,v)|(k,Arc::new(Mutex::new(v)))).collect()),
            incidents:Mutex::new(disk.incidents),last:Mutex::new(bytes),alerts,receiver:tokio::sync::Mutex::new(receiver)};
        ledger.configure(c);
        ledger
    }
    pub fn configure(&self,c:&Controls){
        let mut usage=self.usage.lock().unwrap();
        for id in c.limits.keys(){usage.entry(id.clone()).or_default();}
        for (id,slot) in usage.iter(){
            if id.starts_with("lane:"){continue}
            slot.lock().unwrap().limit=c.limits.get(id).cloned().unwrap_or_default();
        }
    }
    pub fn lanes(&self,c:&crate::policy::Config){
        let mut usage=self.usage.lock().unwrap();
        for x in &c.extra{
            let key=format!("lane:{}",x.id);
            if !x.profile.lane.is_empty() || usage.contains_key(&key){
                let mut slot=usage.entry(key).or_default().lock().unwrap();
                let rate=if x.profile.lane.is_empty(){0}else{x.profile.bytes_per_second};
                if slot.rate!=rate{slot.rate=rate;slot.next=None;}
                slot.limit=if x.profile.lane.is_empty(){Limit::default()}
                    else{Limit{day:x.profile.daily,month:x.profile.monthly}};
            }
        }
    }
    pub fn slot(&self,id:&str)->Option<Arc<Mutex<Usage>>>{
        self.usage.lock().unwrap().get(id).cloned()
    }
    pub fn track(&self,id:&str)->Arc<Mutex<Usage>>{
        self.usage.lock().unwrap().entry(id.into()).or_default().clone()
    }
    pub fn blocked(&self,id:&str)->bool{
        self.slot(id).is_some_and(|v|v.lock().unwrap().left()==0)
    }
    pub fn incident(&self,service:&str,exit:&str,replacement:&str,reason:&str,notify:bool){
        let mut events=self.incidents.lock().unwrap();
        if events.iter().any(|e|e.service==service && e.exit==exit && e.end.is_none()){return}
        if events.len()>=200{
            let i=events.iter().position(|e|e.end.is_some()).unwrap_or(0);
            events.remove(i);
        }
        events.push(Incident{service:service.into(),exit:exit.into(),replacement:replacement.into(),
            reason:reason.into(),start:Utc::now().timestamp(),end:None});
        if notify{let _=self.alerts.try_send(format!("DARVAZEH: {service} / {exit} down ({reason})"));}
    }
    pub fn recover(&self,service:&str,exit:&str,notify:bool){
        for e in self.incidents.lock().unwrap().iter_mut().filter(|e|e.service==service && e.exit==exit && e.end.is_none()){
            e.end=Some(Utc::now().timestamp());
            if notify{let _=self.alerts.try_send(format!("DARVAZEH: {service} / {exit} recovered"));}
        }
    }
    fn snapshot(&self)->Disk{
        let usage=self.usage.lock().unwrap().iter().map(|(id,u)|{
            let mut slot=u.lock().unwrap();
            slot.left();
            (id.clone(),slot.clone())
        }).collect();
        Disk{usage,incidents:self.incidents.lock().unwrap().clone()}
    }
    pub fn report(&self)->serde_json::Value{serde_json::json!(self.snapshot())}
    pub fn flush(&self){
        let mut last=self.last.lock().unwrap();
        let data=self.snapshot();
        if data.usage.is_empty() && data.incidents.is_empty() {return}
        let Ok(bytes)=serde_json::to_vec(&data) else{return};
        if bytes==*last{return}
        let tmp=self.path.with_extension("tmp");
        let mut opts=std::fs::OpenOptions::new();
        #[cfg(unix)]
        {use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
        use std::io::Write;
        if opts.write(true).truncate(true).create(true).open(&tmp)
            .and_then(|mut f|{f.write_all(&bytes)?;f.sync_all()})
            .and_then(|_|std::fs::rename(tmp,&self.path)).is_ok(){
            *last=bytes;
        }else{eprintln!("DARVAZEH: could not persist traffic limits")}
    }
    pub async fn notifications(&self,store:&crate::config::Store){
        let mut rx=self.receiver.lock().await;
        while let Some(message)=rx.recv().await{
            let cfg=store.get();
            let message=crate::telegram::alert_text(&cfg.controls,&message);
            if cfg.controls.telegram && send(&cfg.controls,&message).await.is_err(){
                tokio::time::sleep(Duration::from_secs(4)).await;
                if store.get().controls==cfg.controls && send(&cfg.controls,&message).await.is_err(){
                    eprintln!("DARVAZEH: Telegram delivery failed after retry")
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
}

pub fn valid_token(token:&str)->bool{
    token.split_once(':').is_some_and(|(id,key)|id.parse::<u64>().is_ok() && !key.is_empty()
        && key.bytes().all(|c|c.is_ascii_alphanumeric() || b"_-".contains(&c)))
}
pub async fn send(c:&Controls,message:&str)->Result<(),String>{
    send_as(c,message,false,false).await
}
pub async fn send_as(c:&Controls,message:&str,viewer:bool,remove:bool)->Result<(),String>{
    let err="Telegram delivery failed";
    if !valid_token(&c.token)||c.chat.parse::<i64>().is_err(){return Err(err.into())}
    let client=reqwest::Client::builder().redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6)).no_proxy().build().map_err(|_|err)?;
    let mut payload=serde_json::json!({"chat_id":c.chat,"text":message,"link_preview_options":{"is_disabled":true}});
    if remove{
        payload["reply_markup"]=serde_json::json!({"remove_keyboard":true});
    }else if c.bot_admin{
        payload["reply_markup"]=crate::telegram::keyboard(c,message,viewer);
    }
    let response=client.post(format!("https://api.telegram.org/bot{}/sendMessage",c.token))
        .json(&payload).send().await.map_err(|_|err)?;
    if !response.status().is_success() || response.json::<serde_json::Value>().await
        .ok().is_none_or(|v|v["ok"]!=true){return Err(err.into())}
    Ok(())
}

const FORMAT:&str="DARVAZEH-1";
fn backup_key(phrase:&str,salt:&[u8])->Result<aead::LessSafeKey,()>{
    if phrase.chars().count()<12 || phrase.len()>1024 || salt.len()!=16{return Err(())}
    let mut key=[0;32];
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256,std::num::NonZeroU32::new(600_000).unwrap(),
        salt,phrase.as_bytes(),&mut key);
    Ok(aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM,&key).map_err(|_|())?))
}
pub fn encrypt(phrase:&str,mut bytes:Vec<u8>)->Result<Vec<u8>,()>{
    let salt=rand::random::<[u8;16]>();
    let nonce=rand::random::<[u8;12]>();
    backup_key(phrase,&salt)?.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(nonce),
        aead::Aad::from(FORMAT.as_bytes()),&mut bytes).map_err(|_|())?;
    let encoded=serde_json::to_vec(&serde_json::json!({"format":FORMAT,"salt":STANDARD.encode(salt),
        "nonce":STANDARD.encode(nonce),"data":STANDARD.encode(bytes)})).map_err(|_|())?;
    if encoded.len()>1900000{return Err(())}
    Ok(encoded)
}
pub fn decrypt(phrase:&str,v:serde_json::Value)->Result<serde_json::Value,()>{
    if v["format"]!=FORMAT{return Err(())}
    let decode=|key:&str|STANDARD.decode(v[key].as_str().ok_or(())?).map_err(|_|());
    let nonce=aead::Nonce::try_assume_unique_for_key(&decode("nonce")?).map_err(|_|())?;
    let mut bytes=decode("data")?;
    let plain=backup_key(phrase,&decode("salt")?)?.open_in_place(nonce,
        aead::Aad::from(FORMAT.as_bytes()),&mut bytes).map_err(|_|())?;
    serde_json::from_slice(plain).map_err(|_|())
}

