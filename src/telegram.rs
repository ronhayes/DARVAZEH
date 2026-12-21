use crate::{config::{Config,Controls,Store},engine::Engine,policy};
use serde_json::{json,Value};
use std::{sync::{Arc,Mutex},time::{Duration,Instant}};

#[derive(Default)]
pub struct Pairing(Mutex<std::collections::HashMap<String,Session>>);
struct Session {
    token:String,owner:String,code:Option<String>,expires:Instant,
    viewer:bool,generation:u64,
    pending:Option<(String,String,Instant,Config)>,
    wizard:Option<(String,Option<String>,Instant)>,
}
impl Pairing {
    pub fn owner_paired(&self,c:&Controls)->bool{
        self.0.lock().unwrap().get(&c.chat).is_some_and(|s|!s.viewer && s.code.is_none() && s.owner==c.chat && s.token==c.token)
    }
    pub fn reset(&self){self.0.lock().unwrap().clear();}
    pub fn issue(&self,c:&Controls,chat:&str,role:&str)->Result<String,String>{
        if !matches!(role,"admin"|"viewer") || !chat.parse::<i64>().is_ok_and(|v|v>0&&v.to_string()==chat){
            return Err("شناسه خصوصی یا نقش نامعتبر است".into())
        }
        let mut sessions=self.0.lock().unwrap();
        if sessions.len()>=8 && !sessions.contains_key(chat){return Err("حداکثر ۸ کاربر".into())}
        let code=format!("{:016x}",rand::random::<u64>());
        sessions.insert(chat.into(),Session{token:c.token.clone(),owner:c.chat.clone(),
            viewer:role=="viewer",generation:rand::random(),
            code:Some(code.clone()),expires:Instant::now()+Duration::from_secs(120),pending:None,wizard:None});
        Ok(code)
    }
    pub fn list(&self)->Value{
        Value::Array(self.0.lock().unwrap().iter().map(|(chat,s)|json!({
            "chat":chat,"role":if s.viewer{"viewer"}else{"admin"},"paired":s.code.is_none()
        })).collect())
    }
    pub fn revoke(&self,chat:&str){
        if chat.is_empty(){self.reset()}else{self.0.lock().unwrap().remove(chat);}
    }
}
fn private(m:&Value,c:&Controls,now:i64)->bool {
    let Some(id)=m["from"]["id"].as_i64() else{return false};
    c.bot_admin && c.telegram && id>0 && id.to_string()==c.chat && m["chat"]["type"]=="private"
        && m["chat"]["id"]==id && m["from"]["is_bot"]==false
        && m.get("forward_origin").is_none() && m.get("via_bot").is_none()
        && m["date"].as_i64().is_some_and(|d| (now-60..=now+5).contains(&d))
}

fn change(cfg:&mut Config,cmd:&str)->Result<(),String>{
    let parts=cmd.split_whitespace().collect::<Vec<_>>();
    let invalid="فرمان یا شناسه معتبر نیست";
    match parts.as_slice(){
        ["/new",id,port,mode,exit] if id.len()<=32 && id.bytes().all(|b|b.is_ascii_alphanumeric() || b==b'-')=>{
            let port=port.parse::<u16>().map_err(|_|invalid)?;
            if port<1024 || cfg.network.extra.len()>=128{return Err(invalid.into())}
            cfg.network.extra.push(policy::Listener{id:id.to_string(),name:id.to_string(),port:i64::from(port),listen:"127.0.0.1".into(),
                profile:policy::Profile{lane:mode.to_string(),primary:exit.to_string(),world:"direct".into(),..Default::default()},..Default::default()});
        }
        ["/create",name,host] if policy::valid_domain(host)=>{
            let mut output=Value::Null;
            crate::web::edit(cfg,"POST",&["services"],&json!({"name":name,"domains":[host]}),&mut output)?;
        }
        ["/quota",id,day,month]=>{
            let p=&mut cfg.network.extra.iter_mut().find(|l|l.id==*id && !l.profile.lane.is_empty()).ok_or(invalid)?.profile;
            let mib=|n:&str|n.parse::<u64>().ok().and_then(|v|v.checked_mul(1048576)).ok_or(invalid);
            p.daily=mib(day)?;
            p.monthly=mib(month)?;
        }
        ["/exit",id,v @ ("on"|"off")]=>{
            cfg.exits.iter_mut().find(|x|x.id==*id).ok_or(invalid)?.enabled=*v=="on";
        }
        ["/service",id,v @ ("on"|"off")]=>{
            cfg.service_mut(id).ok_or(invalid)?.enabled=*v=="on";
        }
        ["/priority",id,order]=>{
            let s=cfg.service_mut(id).ok_or(invalid)?;
            s.pin.clear();
            s.priority=if *order=="auto"{vec![]}else{order.split(',').map(String::from).collect()};
        }
        ["/domain",id,host] if policy::valid_domain(host)=>{
            let s=cfg.service_mut(id).ok_or(invalid)?;
            s.domains.push(host.to_ascii_lowercase());
            s.domains=crate::config::normalize_domains(&s.domains)?;
        }
        ["/undomain",id,host] if policy::valid_domain(host)=>{
            let svc=cfg.service_mut(id).ok_or(invalid)?;
            svc.domains.retain(|s|!s.eq_ignore_ascii_case(host));
            if svc.domains.is_empty(){return Err(invalid.into())}
        }
        ["/delete-service",id]=>{
            let mut output=Value::Null;
            crate::web::edit(cfg,"DELETE",&["services",id],&Value::Null,&mut output)?;
        }
        ["/rule",id,domain,target] if policy::valid_domain(domain)=>{
            let lane=cfg.network.extra.iter_mut().find(|l|l.id==*id && l.profile.lane=="custom").ok_or(invalid)?;
            lane.profile.rules.insert(0,policy::Rule{name:format!("Telegram: {domain}"),domains:domain.to_string(),
                target:target.to_string(),..Default::default()});
        }
        [op,id,value]=>{
            let l=cfg.network.extra.iter_mut().find(|l|l.id==*id && !l.profile.lane.is_empty()).ok_or(invalid)?;
            let p=&mut l.profile;
            match *op{
                "/lane" if matches!(*value,"on"|"off")=>p.paused=*value=="off",
                "/primary"=>p.primary=value.to_string(),
                "/backup"=>p.alternate=if *value=="none"{String::new()}else{value.to_string()},
                "/world" if p.lane=="iran-split"=>p.world=value.to_string(),
                "/udp" if matches!(*value,"on"|"off")=>p.no_udp=*value=="off",
                "/quic" if matches!(*value,"on"|"off")=>p.no_quic=*value=="off",
                "/dns" if value.parse::<std::net::IpAddr>().is_ok()=>p.lane_dns=value.to_string(),
                "/allow"|"/block"|"/remove" if policy::valid_domain(value)=>{
                    for list in [&mut p.allow_domains,&mut p.deny_domains]{
                        *list=policy::split(list).into_iter().filter(|d|!d.eq_ignore_ascii_case(value)).collect::<Vec<_>>().join("\n");
                    }
                    if *op!="/remove"{
                        let list=if *op=="/allow"{&mut p.allow_domains}else{&mut p.deny_domains};
                        if !list.is_empty(){list.push('\n')}
                        list.push_str(&value.to_ascii_lowercase());
                    }
                }
                _=>return Err(invalid.into())
            }
        }
        _=>return Err(invalid.into())
    }
    cfg.validate()
}
pub fn tr<'a>(c:&Controls,fa:&'a str,en:&'a str)->&'a str{
    if c.bot_language=="en"{en}else{fa}
}

pub fn keyboard(c:&Controls,message:&str,viewer:bool)->Value{
    let b=|fa:&str,en:&str,cmd:&str|json!({"text":tr(c,fa,en),"callback_data":cmd});
    let mut rows=vec![];
    if !viewer{
        if let Some(cmd)=message.lines().find(|v|v.starts_with("/confirm ") && v.len()<=64){
            rows.push(json!([b("✅ تأیید","✅ Confirm",cmd),b("❌ لغو","❌ Cancel","/cancel")]));
        }
    }
    rows.push(json!([b("📊 وضعیت","📊 Status","/status"),b("📈 مصرف","📈 Usage","/usage")]));
    rows.push(json!([b("🏛 دالان‌ها","🏛 Lanes","/lanes"),b("🧭 سرویس‌ها","🧭 Services","/services")]));
    if !viewer{
        rows.push(json!([b("➕ افزودن دامنه","➕ Add domain","/allow"),b("⛔ مسدودسازی","⛔ Block domain","/block")]));
        rows.push(json!([b("🔎 آزمون فوری","🔎 Check now","/check"),b("↩️ لغو","↩️ Cancel","/cancel")]));
    }
    rows.push(json!([b("📜 وقایع‌نامه","📜 Events","/events"),b("💡 راهنما","💡 Help","/help")]));
    json!({"inline_keyboard":rows})
}

pub fn alert_text(c:&Controls,message:&str)->String{
    let mut text=message.to_owned();
    for (fa,en) in [
        ("رفع هشدار:","Resolved:"),("پنج تلاش ناموفق ورود","Five failed sign-in attempts"),
        ("ورود مدیر به پنل","Administrator signed in"),("راه‌اندازی انجام شد","Server started"),
        ("انقضای گواهی در کمتر از ۱۴ روز یا گواهی منقضی","Certificate expired or expires within 14 days"),
        ("خطای دریافت گواهی","Certificate issuance failed"),("تأخیر بیش از ۲ ثانیه","Latency above 2 seconds"),
        ("خطای گذرگاه","Gateway error"),("گذرگاه تأییدشدهٔ ایران در دسترس نیست","Verified Iranian exit unavailable"),
        ("به‌روزرسانی فهرست ایران ناموفق بود","Iran prefix update failed"),
        ("همهٔ مسیرها قطع‌اند","No routes available"),(" · قطع تونل"," · Tunnel down"),
        (" · قطع"," · Offline"),(" · آنلاین"," · Online"),("تغییر نشانی IP","IP changed"),
        ("پردازنده بیش از ۹۵٪","CPU > 95%"),("حافظه بیش از ۹۰٪","memory > 90%"),("دیسک بیش از ۹۰٪","disk > 90%"),
        ("سهمیهٔ روزانه به ۹۰٪ رسید","day quota ≥ 90%"),("سهمیهٔ ماهانه به ۹۰٪ رسید","month quota ≥ 90%"),
        (" بازیابی شد"," recovered"),(" قطع شد ("," down ("),("(سهمیه)","(quota)"),("(قطع ارتباط)","(offline)"),
        ("(خطای DNS)","(dns)"),("(برقراری تونل)","(handshake)"),("(پایان مهلت)","(timeout)"),
        ("(اتصال)","(connect)"),("(آزمون سلامت)","(probe)"),("دروازه:","DARVAZEH:"),
    ]{
        if c.bot_language=="en"{text=text.replace(fa,en)}else{text=text.replace(en,fa)}
    }
    text
}

fn help(c:&Controls,viewer:bool)->String{
    if viewer{return tr(c,"👁 فقط مشاهده · از دکمه‌های زیر استفاده کنید.","👁 View only · Use the buttons below.").into()}
    format!("{}\n{}",tr(c,"🏛 دروازه · از دکمه‌ها یا فرمان‌های زیر استفاده کنید. تغییرها نیاز به تأیید دارند.","🏛 DARVAZEH · Use the buttons or commands below. Changes require confirmation."),HELP)
}
const HELP:&str="
/status /lanes /services /check
/new ID PORT gaming|custom|iran-only|iran-split EXIT
/allow LANE game.example
/block LANE example.com
/remove LANE example.com
/lane ID on|off
/primary LANE EXIT
/backup LANE EXIT|none
/world LANE EXIT
/dns LANE IP
/udp LANE on|off
/quic LANE on|off
/quota LANE DAY_MiB MONTH_MiB
/create NAME example.com
/domain SERVICE example.com
/undomain SERVICE example.com
/delete-service SERVICE
/rule CUSTOM_LANE example.com EXIT
/priority SERVICE exit1,exit2
/exit ID on|off
/service ID on|off
/cancel";

pub(crate) fn handle(e:&Engine,cfg:&Config,chat:&str,text:&str)->Option<(String,Option<(Config,String,u64)>)>{
    let c=&cfg.controls;
    let live=matches!(text,"/status"|"/events").then(||e.snapshot());
    let mut guard=e.bot.0.lock().unwrap();
    let s=guard.get_mut(chat).filter(|s|s.token==c.token && s.owner==c.chat && c.bot_admin && c.telegram)?;
    let now=Instant::now();
    let reply=|v:String|Some((v,None));
    if let Some(code)=&s.code{
        if now>=s.expires || text.strip_prefix("/pair ")!=Some(code){return None}
        s.code=None;
        return reply(help(c,s.viewer))
    }
    if s.viewer && !matches!(text,"/status"|"/events"|"/lanes"|"/usage"|"/services"){
        return reply(help(c,true))
    }
    let command;
    if matches!(text,"➕ دامنه"|"⛔ مسدودسازی"|"/allow"|"/block"){
        let list=cfg.network.extra.iter().filter(|l|!l.profile.lane.is_empty())
            .map(|l|format!("{} · {} ({})",l.id,l.name,l.profile.lane)).collect::<Vec<_>>();
        if list.is_empty(){return reply(tr(c,"ابتدا یک دالان بسازید.","Create a lane first.").into())}
        s.pending=None;
        let op=if matches!(text,"➕ دامنه"|"/allow"){"/allow"}else{"/block"};
        s.wizard=Some((op.into(),None,now+Duration::from_secs(120)));
        return reply(format!("{}\n{}",tr(c,"شناسهٔ دالان را بفرستید:","Send the lane ID:"),list.join("\n")))
    }
    let text=if !text.starts_with('/') && s.wizard.is_some(){
        let (op,lane,until)=s.wizard.take()?;
        if now>=until{return reply(tr(c,"زمان انتخاب تمام شد.","Selection expired.").into())}
        if let Some(id)=lane{
            if !policy::valid_domain(text){return reply(tr(c,"دامنه معتبر نیست.","Invalid domain.").into())}
            command=format!("{op} {id} {text}");
            command.as_str()
        }else{
            let Some(l)=cfg.network.extra.iter().find(|l|l.id==text && !l.profile.lane.is_empty())
                else{return reply(tr(c,"شناسهٔ دالان معتبر نیست.","Invalid lane ID.").into())};
            s.wizard=Some((op,Some(l.id.clone()),until));
            return reply(format!("{} · {}",l.name,tr(c,"دامنه را بدون https:// بفرستید.","Send the domain without https://.")))
        }
    }else{s.wizard=None;text};
    match text{
        "/check"=>{e.check_now();reply(tr(c,"🔎 بررسی در صف قرار گرفت","🔎 Health check queued").into())}
        "/usage"=>reply(format!("{}\n{}",tr(c,"📈 مصرف روز / ماه (MiB)","📈 Daily / monthly usage (MiB)"),e.ledger.report()["usage"].as_object().into_iter().flatten()
            .map(|(k,v)|format!("{}: {} / {}",k,v["day"].as_u64().unwrap_or_default()/1048576,
                v["month"].as_u64().unwrap_or_default()/1048576)).collect::<Vec<_>>().join("\n"))),
        "/events"=>reply(format!("{}\n{}",tr(c,"📜 وقایع‌نامه","📜 Events"),live.as_ref().unwrap().events.iter().take(15)
            .map(|v|format!("{} · {}",v.at,match v.kind.as_str(){
                "switch"=>tr(c,"تغییر مسیر","Route change"),"rotate"=>tr(c,"تغییر نشانی","IP change"),
                "down"=>tr(c,"قطعی","Outage"),"error"=>tr(c,"خطا","Error"),"telegram"=>tr(c,"تلگرام","Telegram"),
                "iran"=>tr(c,"بانک ایران","Iran prefixes"),_=>tr(c,"اطلاع","Info")
            })).collect::<Vec<_>>().join("\n"))),
        "/status"=>{
            let r=e.monitor.resources();
            let cpu=r["cpu"].as_f64().map(|v|format!("{v:.0}%")).unwrap_or_else(||"—".into());
            reply(format!("📊 {}: {cpu} · {}: {}\n{}",tr(c,"پردازنده","CPU"),tr(c,"اتصال فعال","Active connections"),r["count"],cfg.exits.iter().map(|x|
                format!("{} {}",x.id,if !x.enabled{tr(c,"⚪ خاموش","⚪ Off")}else if live.as_ref().unwrap().exits.iter().any(|v|v.id==x.id && v.up){"🟢"}else{"🔴"})).collect::<Vec<_>>().join("\n")))
        }
        "/lanes"=>reply(format!("{}\n{}",tr(c,"🏛 دالان‌ها","🏛 Lanes"),cfg.network.extra.iter().filter(|l|!l.profile.lane.is_empty()).map(|l|
            format!("{} · {} · {} → {} {}",l.id,l.name,l.port,l.profile.primary,if l.profile.paused{"⏸"}else{"▶"})).collect::<Vec<_>>().join("\n"))),
        "/services"=>reply(format!("{}\n{}",tr(c,"🧭 سرویس‌ها","🧭 Services"),cfg.services.iter().map(|x|format!("{} {}",x.id,if x.enabled{tr(c,"🟢 روشن","🟢 Enabled")}else{tr(c,"⚪ خاموش","⚪ Disabled")})).collect::<Vec<_>>().join("\n"))),
        "/cancel"=>{s.pending=None;reply(tr(c,"لغو شد","Cancelled").into())}
        _ if text.starts_with("/confirm ")=>{
            if s.pending.as_ref().is_some_and(|p|p.0!=text[9..]){return reply(tr(c,"تأیید نامعتبر","Invalid confirmation").into())}
            let (_,cmd,until,old)=s.pending.take()?;
            if now>=until || old!=*cfg{return reply(tr(c,"تأیید منقضی یا نامعتبر","Expired or invalid confirmation").into())}
            Some((String::new(),Some((old,cmd,s.generation))))
        }
        _=>{
            if text.len()>512 || text.chars().any(char::is_control) || change(&mut cfg.clone(),text).is_err(){return reply(help(c,false))}
            let nonce=format!("{:016x}",rand::random::<u64>());
            s.pending=Some((nonce.clone(),text.into(),now+Duration::from_secs(60),cfg.clone()));
            reply(format!("{}\n{text}\n/confirm {nonce}",tr(c,"تأیید تغییر تا ۶۰ ثانیه:","Confirm this change within 60 seconds:")))
        }
    }
}

async fn commit(store:&Store,e:&Arc<Engine>,group:&tokio::sync::Mutex<crate::proxy::Group>,old:&Config,cmd:&str,chat:&str,generation:u64)->Result<(),String>{
    let mut group=group.lock().await;
    let mut next=old.clone();
    change(&mut next,cmd)?;
    let ports=if next.network.extra.len()>old.network.extra.len(){
        Some(crate::proxy::Group::bind_local(next.network.extra.last().unwrap()).await.map_err(|_|"port unavailable")?)
    }else{None};
    store.update(|current|{
        if current!=old{return Err("stale".into())}
        let sessions=e.bot.0.lock().unwrap();
        if !sessions.get(chat).is_some_and(|s|!s.viewer && s.code.is_none() && s.generation==generation
            && s.owner==current.controls.chat && s.token==current.controls.token && current.controls.bot_admin && current.controls.telegram){
            return Err("revoked".into())
        }
        *current=next;
        Ok(())
    })?;
    e.ledger.lanes(&store.get().network);
    if let Some(bound)=ports{group.serve(bound,e.clone())}
    Ok(())
}

fn callback(q:&Value)->Option<&str>{
    let sender=q["from"]["id"].as_i64()?;
    let m=&q["message"];
    let cmd=q["data"].as_str()?;
    if sender<=0 || q["from"]["is_bot"]!=false || m["chat"]["type"]!="private" ||
        m["chat"]["id"]!=sender || m["from"]["is_bot"]!=true || q["id"].as_str().is_none(){return None}
    if matches!(cmd,"/status"|"/usage"|"/events"|"/check"|"/cancel"|"/help"|"/allow"|"/block"|"/lanes"|"/services")
        || cmd.strip_prefix("/confirm ").is_some_and(|n|n.len()==16 && n.bytes().all(|v|v.is_ascii_hexdigit())){Some(cmd)}else{None}
}

pub async fn run(store:Arc<Store>,e:Arc<Engine>,group:Arc<tokio::sync::Mutex<crate::proxy::Group>>){
    let Ok(client)=reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30)).build() else{return};
    let mut offset=0;
    let mut token=String::new();
    loop{
        tokio::time::sleep(Duration::from_secs(1)).await;
        {
            let mut guard=e.bot.0.lock().unwrap();
            guard.retain(|_,s|s.code.is_none() || Instant::now()<s.expires);
        }
        let c=store.get().controls;
        if !c.bot_admin || !c.telegram{continue}
        if token!=c.token{offset=0;token=c.token.clone()}
        let res=client.post(format!("https://api.telegram.org/bot{}/getUpdates",c.token))
            .json(&json!({"offset":offset,"timeout":22,"limit":20,"allowed_updates":["message","callback_query"]})).send().await;
        let body=match res{Ok(r) if r.status().is_success()=>r.json::<Value>().await.ok(),_=>None};
        let Some(updates)=body.as_ref().and_then(|b|b["result"].as_array()) else{
            tokio::time::sleep(Duration::from_secs(10)).await;continue
        };
        for u in updates{
            let Some(id)=u["update_id"].as_i64().filter(|id|*id>=offset) else{continue};
            offset=id.saturating_add(1);
            let inline=u.get("callback_query").is_some();
            let m=if inline{&u["callback_query"]}else{&u["message"]};
            let Some(sender)=m["from"]["id"].as_i64() else{continue};
            let mut recipient=c.clone();
            recipient.chat=sender.to_string();
            let text=if inline{
                let Some(cmd)=callback(m) else{continue};
                let paired=e.bot.0.lock().unwrap().get(&recipient.chat).is_some_and(|s|s.code.is_none());
                let mut answer=json!({"callback_query_id":m["id"]});
                if !paired{
                    answer["show_alert"]=json!(true);
                    answer["text"]=json!(tr(&c,"ابتدا از دیوان‌خانه ← تلگرام کد اتصال بگیرید و در همین گفت‌وگو بفرستید.","Pair first: get a code in Settings → Telegram and send it here."));
                }
                let _=client.post(format!("https://api.telegram.org/bot{}/answerCallbackQuery",c.token))
                    .timeout(Duration::from_secs(3)).json(&answer).send().await;
                if !paired{continue}
                cmd
            }else{
                if !private(m,&recipient,chrono::Utc::now().timestamp()){continue}
                let Some(text)=m["text"].as_str() else{continue};
                text
            };
            let cfg=store.get();
            if cfg.controls!=c{break}
            let Some((mut reply,action))=handle(&e,&cfg,&recipient.chat,text.trim()) else{continue};
            if let Some((old,cmd,generation))=action{
                reply=if commit(&store,&e,&group,&old,&cmd,&recipient.chat,generation).await.is_ok(){
                    e.event("telegram",format!("{}: {}",recipient.chat,cmd));
                    let current=store.get();
                    for l in &old.network.extra{
                        if !current.network.extra.contains(l){e.monitor.close_listener(&l.id)}
                    }
                    e.reload().await;
                    e.check_now();
                    tr(&c,"✅ ذخیره شد","✅ Saved")
                }else{tr(&c,"❌ تغییر اعمال نشد","❌ Change failed")}.into();
            }
            let role=e.bot.0.lock().unwrap().get(&recipient.chat).filter(|s|s.code.is_none()).map(|s|!s.viewer);
            if let Some(admin)=role.filter(|_|store.get().controls==c){
                if text.starts_with("/pair ") || text=="/start"{
                    let _=crate::controls::send_as(&recipient,tr(&c,"🏛 دروازه","🏛 DARVAZEH"),!admin,true).await;
                }
                let _=crate::controls::send_as(&recipient,&reply.chars().take(3500).collect::<String>(),!admin,false).await;
            }
        }
    }
}

pub async fn alerts(store:Arc<Store>,e:Arc<Engine>,certificates:Arc<crate::certificates::Manager>){
    let mut active=std::collections::HashSet::new();
    if store.get().controls.telegram{let _=e.ledger.alerts.try_send("DARVAZEH: راه‌اندازی انجام شد".into());}
    loop{
        let cfg=store.get();
        if cfg.controls.telegram{
            let mut warnings=std::collections::HashSet::new();
            let cert=certificates.status();
            if cert["expires"].as_i64().is_some_and(|t|t>0 && t<chrono::Utc::now().timestamp()+14*86400){
                warnings.insert("TLS: انقضای گواهی در کمتر از ۱۴ روز یا گواهی منقضی".into());
            }
            if !cert["error"].is_null(){warnings.insert("TLS: خطای دریافت گواهی".into());}
            let live=e.snapshot();
            for x in live.exits.iter().filter(|x|cfg.exit(&x.id).is_some_and(|v|v.enabled)){
                if x.up && x.trace.ms>2000{warnings.insert(format!("{}: تأخیر بیش از ۲ ثانیه",x.id));}
                if !x.up && !x.err.is_empty(){warnings.insert(format!("{}: خطای گذرگاه",x.id));}
            }
            for l in cfg.network.extra.iter().filter(|l|l.profile.lane.starts_with("iran-") && !l.profile.paused){
                if ![l.profile.primary.as_str(),l.profile.alternate.as_str()].into_iter().any(|id|live.exits.iter().any(|x|
                    x.id==id && x.up && x.trace.country=="IR")){
                    warnings.insert(format!("{}: گذرگاه تأییدشدهٔ ایران در دسترس نیست",l.id));
                }
            }
            let r=e.monitor.resources();
            if r["cpu"].as_f64().unwrap_or_default()>95.0{warnings.insert("CPU > 95%".to_string());}
            for key in ["memory","disk"]{
                if let (Some(used),Some(total))=(r[key][0].as_f64(),r[key][1].as_f64()){
                    if used>0.9*total{warnings.insert(format!("{key} > 90%"));}
                }
            }
            for (id,usage) in e.ledger.report()["usage"].as_object().into_iter().flatten(){
                let limit=if let Some(l)=cfg.network.extra.iter().find(|l|format!("lane:{}",l.id)==*id){
                    (l.profile.daily,l.profile.monthly)
                }else if let Some(l)=cfg.controls.limits.get(id){(l.day,l.month)}else{continue};
                for (k,max) in [("day",limit.0),("month",limit.1)]{
                    if max>0 && usage[k].as_u64().unwrap_or_default()>=max-max/10{
                        warnings.insert(format!("{id} · {k} quota ≥ 90%"));
                    }
                }
            }
            for msg in warnings.difference(&active){let _=e.ledger.alerts.try_send(format!("⚠️ {msg}"));}
            for msg in active.difference(&warnings){let _=e.ledger.alerts.try_send(format!("✅ رفع هشدار: {msg}"));}
            active=warnings;
        }else{active.clear()}
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}



