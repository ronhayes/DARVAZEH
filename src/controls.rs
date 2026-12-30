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
    pub(crate) display_locations:Mutex<crate::telegram::names::Locations>,
    receiver:tokio::sync::Mutex<tokio::sync::mpsc::Receiver<String>>,
}
impl Ledger{
    pub fn new(dir:&str,c:&Controls)->Self{
        let path=PathBuf::from(dir).join("limits.json");
        let bytes=std::fs::read(&path).unwrap_or_default();
        let disk=serde_json::from_slice::<Disk>(&bytes).unwrap_or_default();
        let (alerts,receiver)=tokio::sync::mpsc::channel(32);
        let ledger=Self{path,usage:Mutex::new(disk.usage.into_iter().map(|(k,v)|(k,Arc::new(Mutex::new(v)))).collect()),
            incidents:Mutex::new(disk.incidents),last:Mutex::new(bytes),alerts,display_locations:Mutex::default(),receiver:tokio::sync::Mutex::new(receiver)};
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
        self.forward_alerts(store,|c,part|async move{
            let simple=self.path.parent().is_some_and(|dir|crate::telegram::simple(dir,&c));
            send_as(&c,&part,false,"",None,simple,None).await
        }).await
    }
    async fn forward_alerts<F,Fut>(&self,store:&crate::config::Store,deliver:F)
    where F:Fn(Controls,String)->Fut,Fut:std::future::Future<Output=Result<(),String>>{
        let mut rx=self.receiver.lock().await;
        // Keep failed deliveries in memory, scoped to the original recipient.
        // Drain new events during backoff so a failed send need not block an urgent report.
        use tokio::time::Instant;
        struct Delivery{
            language:String,
            parts:std::collections::VecDeque<String>,
            urgent:bool,
            retry:Instant,
            delay:u64,
        }
        let mut pending:Vec<Delivery>=Vec::new();
        let mut owner=None;
        let mut available=Instant::now();
        loop{
            let now=Instant::now().max(available);
            let next=pending.iter().enumerate().min_by_key(|(_,d)|(d.retry.max(now),!d.urgent,d.retry))
                .map(|(i,d)|(i,d.retry.max(available)));
            let message=tokio::select!{
                biased;
                _=tokio::time::sleep_until(next.map_or(available,|v|v.1)),if next.is_some()=>{
                    let cfg=store.get();
                    if owner.as_ref()!=Some(&cfg.controls){pending.clear();continue}
                    let (i,_)=next.unwrap();
                    let item=&mut pending[i];
                    let mut recipient=cfg.controls;
                    recipient.bot_language=item.language.clone();
                    let result=deliver(recipient,item.parts.front().unwrap().clone()).await;
                    available=Instant::now()+Duration::from_secs(1);
                    if result.is_ok(){
                        item.parts.pop_front();
                        item.delay=2;
                        if item.parts.is_empty(){pending.remove(i);}
                    }else{
                        if item.delay==2{eprintln!("DARVAZEH: Telegram delivery pending; retry scheduled")}
                        item.retry=Instant::now()+Duration::from_secs(item.delay);
                        item.delay=(item.delay*2).min(60);
                    }
                    continue
                }
                message=rx.recv(),if pending.len()<128=>{
                    let Some(message)=message else{return};
                    message
                }
            };
            let cfg=store.get();
            if owner.as_ref()!=Some(&cfg.controls){
                pending.clear();
                owner=Some(cfg.controls.clone());
            }
            if !cfg.controls.telegram{continue}
            let stamp=Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let mut batch=vec![message];
            let clock=||Utc::now().format("%H:%M:%S").to_string();
            let mut times=vec![clock()];
            let deadline=tokio::time::Instant::now()+Duration::from_secs(4);
            while batch.len()<256{
                if let Ok(next)=rx.try_recv(){batch.push(next);times.push(clock());continue}
                if batch.iter().any(|s|crate::telegram::urgent(s)){break}
                match tokio::time::timeout_at(deadline,rx.recv()).await{
                    Ok(Some(next))=>{batch.push(next);times.push(clock())},_=>break
                }
            }
            let mut language=cfg.controls.clone();
            if let Some(dir)=self.path.parent(){
                crate::telegram::localize(dir,&mut language,&cfg.controls.chat);
            }
            let names=crate::telegram::names::Names::new(&cfg,&self.display_locations.lock().unwrap(),language.bot_language=="en");
            let parts=crate::telegram::timed_digest(&language,&batch,&stamp,&times,Some(&names));
            if !parts.is_empty(){
                pending.push(Delivery{language:language.bot_language,parts:parts.into(),urgent:batch.iter().any(|s|crate::telegram::urgent(s)),
                    retry:Instant::now(),delay:2});
            }
        }
    }
}

pub fn valid_token(token:&str)->bool{
    token.split_once(':').is_some_and(|(id,key)|id.parse::<u64>().is_ok() && !key.is_empty()
        && key.bytes().all(|c|c.is_ascii_alphanumeric() || b"_-".contains(&c)))
}
pub async fn send(c:&Controls,message:&str)->Result<(),String>{
    send_as(c,message,false,"",None,false,None).await
}
pub fn telegram_error(status:u16)->&'static str{
    match status{
        401|404=>"Telegram: invalid or revoked bot token",
        400=>"Telegram: check chat ID and send /start first",
        403=>"Telegram: bot blocked or chat inaccessible",
        409=>"Telegram: webhook or another poller is active",
        429=>"Telegram: rate limit reached",
        _=>"Telegram delivery failed"
    }
}
pub async fn bot_check(c:&Controls)->Result<(),String>{
    if !valid_token(&c.token){return Err(telegram_error(401).into())}
    let client=reqwest::Client::builder().redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8)).no_proxy().build().map_err(|_|telegram_error(0))?;
    let r=client.post(format!("https://api.telegram.org/bot{}/getWebhookInfo",c.token))
        .send().await.map_err(|_|"Telegram unreachable")?;
    if !r.status().is_success(){return Err(telegram_error(r.status().as_u16()).into())}
    let body=r.json::<serde_json::Value>().await.map_err(|_|telegram_error(0))?;
    if body["ok"]!=true{return Err(telegram_error(0).into())}
    if c.bot_admin && body["result"]["url"].as_str().is_some_and(|url|!url.is_empty()){
        return Err(telegram_error(409).into())
    }
    Ok(())
}
fn payload(c:&Controls,message:&str,viewer:bool,page:&str)->serde_json::Value{
    let mut out=serde_json::json!({"chat_id":c.chat,"parse_mode":"HTML","link_preview_options":{"is_disabled":true}});
    let text=if c.bot_admin && !page.is_empty(){
        out["reply_markup"]=crate::telegram::keyboard(c,message,viewer,page);
        crate::telegram::screen(c,message,page)
    }else{message.to_owned()};
    out["text"]=serde_json::json!(crate::telegram::formatted(c,&text));
    out["rich_message"]=crate::telegram::blocks(c,&text);
    out
}

pub async fn send_as(c:&Controls,message:&str,viewer:bool,page:&str,edit:Option<i64>,simple:bool,choices:Option<serde_json::Value>)->Result<(),String>{
    let err="Telegram delivery failed";
    if !valid_token(&c.token)||c.chat.parse::<i64>().is_err(){return Err(err.into())}
    let client=reqwest::Client::builder().redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6)).no_proxy().build().map_err(|_|err)?;
    let mut message=payload(c,message,viewer,page);
    if let Some(choices)=choices{message["reply_markup"]=choices;}
    if simple{message.as_object_mut().unwrap().remove("rich_message");}
    deliver(&client,&format!("https://api.telegram.org/bot{}",c.token),message,edit).await
}

async fn deliver(client:&reqwest::Client,base:&str,mut payload:serde_json::Value,edit:Option<i64>)->Result<(),String>{
    let err="Telegram delivery failed";
    let mut rich=payload.clone();
    if let Some(keyboard)=rich.get("reply_markup").cloned(){
        crate::telegram::buttons(&mut rich["rich_message"],&keyboard);
        rich.as_object_mut().unwrap().remove("reply_markup");
    }
    for key in ["text","parse_mode","link_preview_options"]{rich.as_object_mut().unwrap().remove(key);}
    payload.as_object_mut().unwrap().remove("rich_message");
    let mut editing=edit.filter(|id|*id>0);
    let mut native=rich.get("rich_message").is_some();
    loop{
        let mut body=if native{rich.clone()}else{payload.clone()};
        let method=if let Some(id)=editing{
            body["message_id"]=serde_json::json!(id);
            "editMessageText"
        }else if native{"sendRichMessage"}else{"sendMessage"};
        let res=client.post(format!("{base}/{method}")).json(&body).send().await.map_err(|_|err)?;
        let status=res.status().as_u16();
        if native && status==404{native=false;continue}
        let result=res.json::<serde_json::Value>().await.map_err(|_|err)?;
        if status==200 && result["ok"]==true{return Ok(())}
        if status!=400{return Err(telegram_error(status).into())}
        let why=result["description"].as_str().unwrap_or("");
        if editing.is_some() && why.contains("message is not modified"){return Ok(())}
        if editing.is_some() && (why.contains("message to edit not found") || why.contains("message can't be edited")){
            editing=None;continue
        }
        if native{native=false;continue}
        if editing.take().is_none(){return Err(telegram_error(status).into())}
    }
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
