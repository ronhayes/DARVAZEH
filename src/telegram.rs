use crate::{config::{Config,Controls,Store},engine::Engine,policy};
use serde_json::{json,Value};
use std::{sync::{Arc,Mutex},time::{Duration,Instant}};
mod reports;
mod forms;
mod display;
pub(crate) mod names;
pub(crate) use display::{localize,simple,buttons,blocks};
pub(crate) use reports::{timed_digest,urgent};

#[derive(Default)]
pub struct Pairing(Mutex<std::collections::HashMap<String,Session>>,std::path::PathBuf,Mutex<String>,Mutex<Option<usize>>);
struct Session {
    token:String,owner:String,code:Option<String>,expires:Instant,
    viewer:bool,generation:u64,
    pending:Option<(String,String,Instant,Config)>,
    wizard:Option<(String,Option<String>,Instant)>,
}
impl Pairing {
    fn signing_key(panel:&str,token:&str,owner:&str)->ring::hmac::Key{
        ring::hmac::Key::new(ring::hmac::HMAC_SHA256,format!("telegram-v1\0{panel}\0{token}\0{owner}").as_bytes())
    }
    pub fn load(dir:&str,cfg:&Config)->Self{
        let path=std::path::Path::new(dir).join("telegram-paired.bin");
        let c=&cfg.controls;
        let mut users=std::collections::HashMap::new();
        if c.telegram && c.bot_admin && !cfg.panel.key.is_empty(){
            if let Ok(bytes)=std::fs::read(&path){
                let key=Self::signing_key(&cfg.panel.key,&c.token,&c.chat);
                if bytes.len()>32 && ring::hmac::verify(&key,&bytes[32..],&bytes[..32]).is_ok(){
                    if let Ok(rows)=serde_json::from_slice::<Vec<(String,bool)>>(&bytes[32..]){
                        for (chat,viewer) in rows.into_iter().take(8){
                            users.insert(chat,Session{token:c.token.clone(),owner:c.chat.clone(),viewer,
                                generation:rand::random(),code:None,expires:Instant::now(),pending:None,wizard:None});
                        }
                    }
                }
            }
        }
        Self(Mutex::new(users),path,Mutex::new(cfg.panel.key.clone()),Mutex::default())
    }
    fn save(&self,users:&std::collections::HashMap<String,Session>)->std::io::Result<()>{
        use std::io::Write;
        if self.1.as_os_str().is_empty(){return Ok(())}
        let rows:Vec<_>=users.iter().filter(|(_,s)|s.code.is_none()).collect();
        let Some((_,first))=rows.first() else{
            return match std::fs::remove_file(&self.1){
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),other=>other
            }
        };
        let key=Self::signing_key(&self.2.lock().unwrap(),&first.token,&first.owner);
        let data=serde_json::to_vec(&rows.iter().filter(|(_,s)|s.token==first.token&&s.owner==first.owner)
            .map(|(id,s)|(id,s.viewer)).collect::<Vec<_>>())?;
        let tmp=self.1.with_extension(crate::config::random_string(20));
        let mut opts=std::fs::OpenOptions::new();
        #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
        let mut f=opts.create_new(true).write(true).open(&tmp)?;
        f.write_all(ring::hmac::sign(&key,&data).as_ref())?;
        f.write_all(&data)?;
        f.sync_all()?;
        std::fs::rename(tmp,&self.1)
    }
    pub fn owner_paired(&self,c:&Controls)->bool{
        self.0.lock().unwrap().get(&c.chat).is_some_and(|s|!s.viewer && s.code.is_none() && s.owner==c.chat && s.token==c.token)
    }
    pub fn reset(&self){let mut users=self.0.lock().unwrap();users.clear();let _=self.save(&users);}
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
        self.save(&sessions).map_err(|_|"Cannot update bot access")?;
        Ok(code)
    }
    pub fn list(&self)->Value{
        Value::Array(self.0.lock().unwrap().iter().map(|(chat,s)|json!({
            "chat":chat,"role":if s.viewer{"viewer"}else{"admin"},"paired":s.code.is_none()
        })).collect())
    }
    pub fn revoke(&self,chat:&str)->Result<(),String>{
        let mut users=self.0.lock().unwrap();
        if chat.is_empty(){users.clear()}else{users.remove(chat);}
        self.save(&users).map_err(|_|"Cannot persist revocation".into())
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

pub fn formatted(c:&Controls,message:&str)->String{
    let rtl=tr(c,"\u{200f}","");
    message.lines().enumerate().map(|(i,line)|{
        let safe=display::command_bidi(c,line).replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;");
        if i==0 {format!("{rtl}<b>{safe}</b>")}
        else if line.starts_with("📊 ") || line.starts_with("🔴 ") || line.starts_with("✅ ") || line.starts_with("🔵 ") {format!("<blockquote>{rtl}<b>{safe}</b></blockquote>")}
        else if line.starts_with("• ") {format!("{rtl}{safe}")}
        else if let Some((label,value))=safe.split_once(": "){
            format!("{rtl}<b>{label}:</b> <code>{value}</code>")
        }else if line.starts_with('/') || line=="example.com" {format!("<code>{safe}</code>")}
        else{format!("{rtl}{safe}")}
    }).collect::<Vec<_>>().join("\n")
}

fn section(cmd:&str)->Option<(&str,usize)>{
    let (name,n)=cmd.split_once('#').unwrap_or((cmd,"0"));
    if !matches!(name,"/lanes"|"/services"|"/usage"|"/status"|"/events"|"/blocked") || n.len()>5 || !n.bytes().all(|b|b.is_ascii_digit()){return None}
    Some((name,n.parse().ok()?))
}

// Only split between entries. Keep space for localized headings and controls.
fn pages(message:&str)->Vec<String>{
    let mut lines=message.lines();
    let title=lines.next().unwrap_or("");
    let mut out=vec![title.to_owned()];
    let mut size=title.encode_utf16().count();
    for (i,line) in lines.enumerate(){
        let len=line.encode_utf16().count()+2;
        if (i>0 && i%8==0) || size+len>3300{
            out.push(title.to_owned());
            size=title.encode_utf16().count();
        }
        let p=out.last_mut().unwrap();
        p.push('\n');
        p.push_str(line);
        size+=len;
    }
    out
}

pub(crate) fn screen(c:&Controls,message:&str,page:&str)->String{
    if let Some((_,index))=section(page){
        let list=pages(message);
        let i=index.min(list.len()-1);
        let mut text=list[i].clone();
        if !text.contains('\n'){text.push_str(tr(c,"\nهنوز موردی ثبت نشده است.","\nNo entries yet."))}
        if list.len()>1{
            let number=display::digits(c,&format!("{}/{}",i+1,list.len()));
            text.push_str(&format!("\n📄 \u{2066}{number}\u{2069}"));
        }
        return text
    }
    if let Some((body,nonce))=message.rsplit_once("\n/confirm "){
        if nonce.len()==16 && nonce.bytes().all(|b|b.is_ascii_hexdigit()){return body.to_owned()}
    }
    if message.encode_utf16().count()>3700{
        let mut short=message.chars().take(1700).collect::<String>();
        short.push_str(tr(c,"\n… فهرست کامل در بخش دالان‌هاست.","\n… See Lanes for the complete list."));
        return short
    }
    message.to_owned()
}

pub fn keyboard(c:&Controls,message:&str,viewer:bool,page:&str)->Value{
    let b=|fa:&str,en:&str,cmd:&str|{
        let mut button=json!({"text":tr(c,fa,en),"callback_data":cmd});
        let style=match cmd{
            "/block"|"/cancel"|"form:/delete-service"|"form:/remove"=>"danger",
            "/allow"|"/check"=> "success",
            _ if cmd.starts_with("/confirm ") && ["/delete-service ","/block ","/remove "].iter().any(|op|message.lines().any(|l|l.starts_with(op)))=>"danger",
            _ if cmd.starts_with("/confirm ")=>"success",
            _=>"primary"
        };
        button["style"]=json!(style);
        button
    };
    let mut rows=vec![];
    if !viewer{
        if let Some(cmd)=message.lines().last().filter(|v|v.strip_prefix("/confirm ").is_some_and(|id|id.len()==16 && id.bytes().all(|b|b.is_ascii_hexdigit()))){
            return json!({"inline_keyboard":[[b("✅ تأیید","✅ Confirm",cmd),b("❌ لغو","❌ Cancel","/cancel")]]})
        }
    }
    let home=b("🏠 منوی اصلی","🏠 Home","/start");
    if let Some((name,index))=section(page){
        let count=pages(message).len();
        let i=index.min(count-1);
        let mut nav=vec![];
        if i>0{nav.push(b("قبلی","Previous",&format!("{name}#{}",i-1)))}
        if i+1<count{nav.push(b("بعدی","Next",&format!("{name}#{}",i+1)))}
        if !nav.is_empty(){rows.push(json!(nav))}
        if name=="/status" && !viewer{rows.push(json!([b("🔎 آزمون اتصال‌ها","🔎 Check now","/check")]))}
        if name=="/blocked" && !viewer{rows.push(json!([b("مسدودسازی","Block","/block"),b("حذف قانون","Remove rule","form:/remove")]))}
        if name=="/lanes" && !viewer{rows.push(json!([b("🌐 مدیریت دامنه‌ها","🌐 Manage domains","/domains")]))}
        if !viewer{match name{
            "/lanes"=>rows.push(json!([b("⚙️ مدیریت دالان‌ها","⚙️ Manage lanes","/lane-tools")])),
            "/services"=>rows.push(json!([b("⚙️ مدیریت سرویس‌ها","⚙️ Manage services","/service-tools")])),
            "/status"=>rows.push(json!([b("⚙️ روشن یا خاموش کردن گذرگاه","⚙️ Toggle exit","form:/exit")])),
            _=>{}
        }}
        rows.push(json!([b("🔄 تازه‌سازی","🔄 Refresh",page),home]));
    }else if matches!(page,"/lane-tools"|"/service-tools") && !viewer{
        let tools=forms::FORMS.iter().filter(|f|f.menu==page)
            .map(|f|b(f.fa,f.en,&format!("form:{}",f.cmd))).collect::<Vec<_>>();
        for pair in tools.chunks(2){rows.push(json!(pair))}
        let back=if page=="/lane-tools"{"/lanes"}else{"/services"};
        rows.push(json!([b("↩️ بازگشت","↩️ Back",back),home]));
    }else if page=="/domains" && !viewer{
        rows.push(json!([b("➕ افزودن دامنه","➕ Allow","/allow"),b("⛔ مسدودسازی","⛔ Block","/block")]));
        rows.push(json!([b("پاک‌کردن قانون دامنه","Remove domain rule","form:/remove")]));
        rows.push(json!([home]));
    }else if !page.is_empty() && !matches!(page,"/start"|"/fa"|"/en") && !page.starts_with("/pair "){
        if page=="/check" && !viewer{rows.push(json!([b("📊 مشاهدهٔ وضعیت","📊 View status","/status")]))}
        if !viewer && (matches!(page,"/allow"|"/block") || !page.starts_with('/')){
            let parent=forms::find(page).map(|f|f.menu).unwrap_or("/domains");
            rows.push(json!([b("↩️ بازگشت","↩️ Back",parent),b("لغو عملیات","Cancel","/cancel")]))
        }
        if page=="/help" && !viewer{rows.push(json!([b("📋 فهرست فرمان‌ها","📋 Commands","/commands")]))}
        if page=="/help"{rows.push(json!([b("متن ساده","Simple text","/simple"),b("جدول بومی","Rich tables","/rich")]))}
        if page=="/commands" && !viewer{rows.push(json!([b("💡 راهنما","💡 Help","/help")]))}
        rows.push(json!([home]));
    }else{
        rows.push(json!([b("📊 وضعیت","📊 Status","/status"),b("🛤 دالان‌ها","🛤 Lanes","/lanes")]));
        rows.push(json!([b("🧩 سرویس‌ها","🧩 Services","/services"),b("⏱ مصرف","⏱ Usage","/usage")]));
        if !viewer{
            rows.push(json!([b("🕒 وقایع","🕒 Events","/events"),b("🛡 مسدودها","🛡 Blocked","/blocked")]));
            rows.push(json!([b("🔎 آزمون","🔎 Check","/check"),b("🌐 افزودن دامنه","🌐 Add domain","/allow")]));
        }else{rows.push(json!([b("🕒 وقایع","🕒 Events","/events")]))}
        rows.push(json!([b("❔ راهنما","❔ Help","/help")]));
        rows.push(json!([b("🌐 فارسی","🌐 فارسی","/fa"),b("🌐 English","🌐 English","/en")]));
    }
    // Keep only short labels side by side, including translated labels.
    let rows=rows.into_iter().flat_map(|row|{
        let items=row.as_array().cloned().unwrap_or_default();
        if items.len()>1 && items.iter().any(|b|b["text"].as_str().unwrap_or("").chars().count()>16){
            items.into_iter().map(|b|json!([b])).collect::<Vec<_>>()
        }else{vec![json!(items)]}
    }).collect::<Vec<_>>();
    json!({"inline_keyboard":rows})
}

fn lane_options(cfg:&Config,c:&Controls,page:usize)->Value{
    let lanes=cfg.network.extra.iter().filter(|l|!l.profile.lane.is_empty() && !l.id.is_empty()
        && l.id.len()<=59 && l.id.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-".contains(&b)))
        .collect::<Vec<_>>();
    let pages=lanes.len().max(1).div_ceil(8);
    let page=page.min(pages-1);
    let mut rows=lanes.iter().skip(page*8).take(8).map(|l|json!([{
        "text":format!("{} · {}",if l.name.trim().is_empty(){tr(c,"دالان بدون نام","Unnamed lane")}else{&l.name},l.port),
        "callback_data":format!("pick:{}",l.id),"style":"primary"
    }])).collect::<Vec<_>>();
    let mut nav=vec![];
    if page>0{nav.push(json!({"text":tr(c,"قبلی","Previous"),"callback_data":format!("lanepage:{}",page-1)}))}
    if page+1<pages{nav.push(json!({"text":tr(c,"بعدی","Next"),"callback_data":format!("lanepage:{}",page+1)}))}
    if !nav.is_empty(){rows.push(json!(nav))}
    rows.push(json!([{"text":tr(c,"↩️ بازگشت","↩️ Back"),"callback_data":"/domains","style":"primary"},
        {"text":tr(c,"❌ لغو","❌ Cancel"),"callback_data":"/cancel","style":"danger"}]));
    json!({"inline_keyboard":rows})
}

pub fn alert_text(c:&Controls,message:&str)->String{
    let mut text=message.to_owned();
    for (fa,en) in [
        ("رفع هشدار:","Resolved:"),("پنج تلاش ناموفق ورود","Five failed sign-in attempts"),
        ("ارسال پشتیبان رمزگذاری‌شده ناموفق بود","Encrypted backup delivery failed"),
        ("انقضای گواهی نزدیک است یا گواهی منقضی شده","certificate expired or expiring soon"),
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
    let base=tr(c,"💡 راهنمای دروازه\n📊 وضعیت: اتصال‌ها و گذرگاه‌ها\n📈 مصرف: امروز و این ماه\n📜 رویدادها: آخرین تغییرها\n/start","💡 DARVAZEH help\n📊 Status: connections and exits\n📈 Usage: today and this month\n📜 Events: recent changes\n/start");
    let note=if viewer{tr(c,"👁 فقط مشاهده · دالان‌ها و سرویس‌ها را از منوی اصلی ببینید.","👁 View only · Open lanes and services from Home.")}
        else{tr(c,"🔎 آزمون را از وضعیت سرور اجرا کنید.\n🌐 برای تغییر دامنه، دالان را انتخاب کنید و دامنه را بدون نشانی کامل بفرستید.\nتأیید تغییر تا ۶۰ ثانیه معتبر است.\n/cancel","🔎 Run checks from Server Status.\n🌐 Choose a lane and send a bare domain.\nConfirm changes within 60 seconds.\n/cancel")};
    let info=tr(c,"تعداد دالان‌های روشن از تنظیمات پنل است و تضمین اتصال نیست. زمان‌ها به UTC هستند.","Enabled lane counts match panel settings and do not guarantee connectivity. Times are UTC.");
    format!("{base}\n{info}\n{note}")
}
const HELP:&str="
/status /usage /events /lanes /services /check
/allow game example.com
/block game example.com
/remove LANE DOMAIN
/new ID PORT MODE EXIT
/lane ID on|off
/primary LANE EXIT
/backup LANE EXIT|none
/world LANE EXIT
/dns LANE IP
/udp LANE on|off
/quic LANE on|off
/quota LANE DAY_MiB MONTH_MiB
/rule LANE DOMAIN EXIT
/priority SERVICE EXIT1,EXIT2
/exit ID on|off
/service ID on|off
/create NAME DOMAIN
/domain SERVICE DOMAIN
/undomain SERVICE DOMAIN
/delete-service SERVICE
/cancel";

fn fresh_sample(now:chrono::DateTime<chrono::Utc>,time:Option<chrono::DateTime<chrono::Utc>>,minutes:i64)->bool{
    let interval=if minutes>0{minutes}else{10};
    time.is_some_and(|stamp|{
        let age=(now-stamp).num_seconds();
        (-300..=(15_i64.max(3*interval)*60)).contains(&age)
    })
}

pub(crate) fn handle(e:&Engine,cfg:&Config,chat:&str,text:&str)->Option<(String,Option<(Config,String,u64)>)>{
    let mut display_controls=cfg.controls.clone();
    let dir=std::path::Path::new(e.data_dir());
    localize(dir,&mut display_controls,chat);
    let c=&display_controls;
    let text=section(text).map_or(text,|(name,_)|name);
    let home=matches!(text,"/start"|"/fa"|"/en") || text.starts_with("/pair ");
    let live=(home || matches!(text,"/status"|"/events"|"/services"|"/lanes"|"/usage") || text.starts_with("form:") || !text.starts_with('/') || text.contains(' ')).then(||e.snapshot());
    let loc=live.as_ref().map(|v|names::locations(cfg,v)).unwrap_or_default();
    let labels=names::Names::new(cfg,&loc,c.bot_language=="en");
    let fresh=|time|fresh_sample(chrono::Utc::now(),time,cfg.check_minutes);
    let welcome=|_viewer:bool,c:&Controls|{
        let live=live.as_ref().unwrap();
        let lanes=cfg.network.extra.iter().filter(|l|!l.profile.lane.is_empty());
        let total=lanes.clone().count();
        let online=lanes.filter(|l|!l.profile.paused).count();
        let active=cfg.services.iter().filter(|s|s.enabled).count();
        let services=cfg.services.len();
        let count=e.bot.3.lock().unwrap().map(|n|display::items(c,n)).unwrap_or_else(||"—".into());
        let last=live.last_run.map(|dt|dt.format("%H:%M").to_string()).unwrap_or_else(||"—".into());
        let text=if c.bot_language=="en"{
            format!("👋 Welcome to DARVAZEH. Monitor and manage your services here.\n📊 Status overview\n🌐 Lanes enabled: {online} of {total}\n🧩 Services: {active} of {services} enabled\n⚠️ Active alerts: {count}\n🕒 Last check: {last}")
        }else{
            format!("👋 به دروازه خوش آمدید. وضعیت و مدیریت سرویس‌ها را از اینجا دنبال کنید.\n📊 خلاصه وضعیت\n🌐 دالان‌های روشن: {online} از {total}\n🧩 سرویس‌ها: {active} از {services} فعال\n⚠️ هشدارهای فعال: {count}\n🕒 آخرین بررسی: {last}")
        };
        display::digits(c,&text)
    };
    let mut guard=e.bot.0.lock().unwrap();
    let s=guard.get_mut(chat).filter(|s|s.token==c.token && s.owner==c.chat && c.bot_admin && c.telegram)?;
    let now=Instant::now();
    let reply=|v:String|Some((v,None));
    if let Some(code)=&s.code{
        if now>=s.expires || text.strip_prefix("/pair ")!=Some(code){return None}
        s.code=None;
        let viewer=s.viewer;
        *e.bot.2.lock().unwrap()=cfg.panel.key.clone();
        if e.bot.save(&guard).is_err(){
            guard.remove(chat);
            return None
        }
        drop(guard);
        return reply(welcome(viewer,c))
    }
    if matches!(text,"/start"|"/en"|"/fa"){
        let mut selected=c.clone();
        if text!="/start"{
            if display::save(dir,c,chat,&text[1..]).is_err(){
                return reply(tr(c,"⚠️ ذخیرهٔ زبان ممکن نشد.","⚠️ Could not save language.").into())
            }
            selected.bot_language=text[1..].to_owned();
        }
        s.wizard=None;
        s.pending=None;
        let viewer=s.viewer;
        drop(guard);
        return reply(welcome(viewer,&selected))
    }
    if matches!(text,"/simple"|"/rich"){
        if display::save(dir,c,chat,&text[1..]).is_err(){return reply(tr(c,"⚠️ ذخیرهٔ قالب ممکن نشد.","⚠️ Could not save format.").into())}
        return reply(if text=="/simple"{tr(c,"✅ نمایش ساده فعال شد.","✅ Simple text enabled.")}else{tr(c,"✅ جدول بومی فعال شد.","✅ Rich tables enabled.")}.into())
    }
    if s.viewer && !matches!(text,"/status"|"/events"|"/lanes"|"/usage"|"/services"){
        return reply(help(c,true))
    }
    if text.starts_with("lanepage:") && s.wizard.as_ref().is_some_and(|(op,lane,until)|
        matches!(op.as_str(),"/allow"|"/block") && lane.is_none() && now<*until){
        return reply(tr(c,"🏛 مرحلهٔ ۱ از ۲ · انتخاب دالان\nدالان موردنظر را انتخاب کنید.","🏛 Step 1 of 2 · Select a lane\nChoose a lane.").into())
    }
    let command;
    if let Some(form)=forms::find(text){
        s.pending=None;
        s.wizard=Some((text.to_owned(),None,now+Duration::from_secs(120)));
        return reply(form.step(c,"",&labels).unwrap_err())
    }
    if matches!(text,"➕ دامنه"|"⛔ مسدودسازی"|"/allow"|"/block"){
        if !cfg.network.extra.iter().any(|l|!l.profile.lane.is_empty()){return reply(tr(c,"ابتدا یک دالان بسازید.","Create a lane first.").into())}
        s.pending=None;
        let op=if matches!(text,"➕ دامنه"|"/allow"){"/allow"}else{"/block"};
        s.wizard=Some((op.into(),None,now+Duration::from_secs(120)));
        return reply(tr(c,"🏛 مرحلهٔ ۱ از ۲ · انتخاب دالان\nدالان موردنظر را انتخاب کنید.","🏛 Step 1 of 2 · Select a lane\nChoose a lane.").into())
    }
    let text=if !text.starts_with('/') && s.wizard.is_some(){
        let (op,lane,until)=s.wizard.take()?;
        if now>=until{return reply(tr(c,"زمان انتخاب تمام شد.","Selection expired.").into())}
        if let Some(form)=forms::find(&op){
            let previous=lane.unwrap_or_default();
            if text.is_empty() || text.contains(char::is_whitespace) || text.chars().any(char::is_control) || previous.len()+text.len()>510{
                s.wizard=Some((op,Some(previous),until));
                return reply(tr(c,"⚠️ یک مقدار کوتاه و بدون فاصله بفرستید.","⚠️ Send one short value without spaces.").into())
            }
            let args=format!("{previous} {text}").trim().to_owned();
            match form.step(c,&args,&labels){
                Err(prompt)=>{s.wizard=Some((op,Some(args),until));return reply(prompt)}
                Ok(cmd)=>{command=cmd;command.as_str()}
            }
        }else if let Some(id)=lane{
            if !policy::valid_domain(text){
                s.wizard=Some((op,Some(id),until));
                return reply(tr(c,"⚠️ دامنه معتبر نیست.\nفقط نام دامنه را بفرستید:\nexample.com","⚠️ Invalid domain.\nSend just the domain:\nexample.com").into())
            }
            command=format!("{op} {id} {text}");
            command.as_str()
        }else{
            let chosen=text.strip_prefix("pick:").unwrap_or(text);
            let Some(l)=cfg.network.extra.iter().find(|l|l.id==chosen && !l.profile.lane.is_empty())
                else{s.wizard=Some((op,None,until));return reply(tr(c,"⚠️ شناسهٔ دالان معتبر نیست.\nشناسه را دوباره بفرستید.","⚠️ Invalid lane ID.\nSend the ID again.").into())};
            s.wizard=Some((op,Some(l.id.clone()),until));
            return reply(format!("{}\n🏛 {}: {}\n{}\nexample.com",tr(c,"🌐 مرحلهٔ ۲ از ۲ · دامنه","🌐 Step 2 of 2 · Domain"),tr(c,"دالان","Lane"),l.name,tr(c,"دامنه را بدون https:// بفرستید.","Send the domain without https://.")))
        }
    }else{s.wizard=None;text};
    match text{
        "/lane-tools"=>reply(tr(c,"⚙️ مدیریت دالان‌ها\nعملیات را انتخاب کنید. پیش از ذخیره، فرمان را بازبینی کنید.","⚙️ Manage lanes\nChoose an action. Review the command before saving.").into()),
        "/service-tools"=>reply(tr(c,"⚙️ مدیریت سرویس‌ها\nعملیات را انتخاب کنید. پیش از ذخیره، فرمان را بازبینی کنید.","⚙️ Manage services\nChoose an action. Review the command before saving.").into()),
        "/help"=>reply(help(c,false)),
        "/blocked"=>reply(format!("{}\n{}",tr(c,"مسدودشده‌ها","Blocked domains"),cfg.network.extra.iter()
            .filter(|l|!l.profile.lane.is_empty()).flat_map(|l|l.profile.deny_domains.split(|ch:char|ch==','||ch.is_whitespace())
            .filter(|d|!d.is_empty()).map(move |d|format!("{}: {d}",l.name))).collect::<Vec<_>>().join("\n"))),
        "/commands"=>reply(format!("{}{HELP}",tr(c,"📋 فرمان‌های مدیر","📋 Admin commands"))),
        "/domains"=>reply(tr(c,"🌐 مدیریت دامنه‌ها\nعملیات و دالان را انتخاب کنید، سپس دامنه را بفرستید.","🌐 Manage domains\nChoose an action and lane, then send the domain.").into()),
        "/check"=>{e.check_now();reply(tr(c,"🔎 بررسی در صف قرار گرفت","🔎 Health check queued").into())}
        "/usage"=>reply(format!("{}\n{}",tr(c,"📈 مصرف روز / ماه (MiB)","📈 Daily / monthly usage (MiB)"),e.ledger.report()["usage"].as_object().into_iter().flatten()
            .map(|(k,v)|format!("{}: {} / {}",labels.usage(k),v["day"].as_u64().unwrap_or_default()/1048576,
                v["month"].as_u64().unwrap_or_default()/1048576)).collect::<Vec<_>>().join("\n"))),
        "/events"=>reply(format!("{}\n{}",tr(c,"📜 وقایع‌نامه","📜 Events"),live.as_ref().unwrap().events.iter().take(10)
            .map(|v|format!("\u{2066}{}\u{2069}: {}{}",v.at.format("%m-%d %H:%M UTC"),match v.kind.as_str(){
                "switch"=>tr(c,"تغییر مسیر","Route change"),"rotate"=>tr(c,"تغییر نشانی","IP change"),
                "down"=>tr(c,"قطعی","Outage"),"error"=>tr(c,"خطا","Error"),"telegram"=>tr(c,"تلگرام","Telegram"),
                "iran"=>tr(c,"بانک ایران","Iran prefixes"),_=>tr(c,"اطلاع","Info")
            },labels.event(v).map(|name|format!(" · {name}")).unwrap_or_default())).collect::<Vec<_>>().join("\n"))),
        "/status"=>{
            let r=e.monitor.resources();
            let cpu=r["cpu"].as_f64().map(|v|format!("{v:.0}%")).unwrap_or_else(||"—".into());
            let marks=cfg.exits.iter().map(|x|{
                let state=live.as_ref().unwrap().exits.iter().find(|v|v.id==x.id);
                let mut text=if !x.enabled{tr(c,"⚪ خاموش","⚪ Off").to_owned()}else{match state{
                    Some(v) if v.checking=>tr(c,"⏳ بررسی","⏳ Checking").to_owned(),
                    Some(v) if v.up && !v.trace.ip.is_empty() && v.err.is_empty() && fresh(v.checked_at)=>tr(c,"🟢 متصل","🟢 Online").to_owned(),
                    Some(v) if v.up && v.err.is_empty() && !v.trace.ip.is_empty() && !fresh(v.checked_at)=>tr(c,"⏳ نتیجه قدیمی؛ نیازمند بررسی","⏳ Stale result; check needed").to_owned(),
                    Some(v) if v.up && v.err.is_empty() && v.trace.ip.is_empty()=>tr(c,"⏳ IP تأیید نشده","⏳ IP not verified").to_owned(),
                    Some(v) if !v.err.is_empty() || (!v.up && v.checked_at.is_some())=>{
                        let retry=serde_json::to_value(v).ok().and_then(|s|s["hola_retry_at"].as_i64()).filter(|t|*t>0);
                        let reason=if x.kind=="hola" && retry.is_some(){
                            tr(c,"محدودیت موقت Hola","Temporary Hola restriction")
                        }else{match v.err.as_str(){
                            "سرور Hide به درخواست اتصال پاسخ نداد"=>tr(c,"سرور Hide پاسخ نداد","Hide server did not respond"),
                            "سرور Proton به درخواست اتصال پاسخ نداد"=>tr(c,"سرور Proton پاسخ نداد","Proton server did not respond"),
                            "جواب نداد (timeout)"=>tr(c,"پایان مهلت اتصال","Connection timed out"),
                            "اتصال رد شد"=>tr(c,"اتصال رد شد","Connection refused"),
                            "این سرور IPv6 ندارد"=>tr(c,"IPv6 موجود نیست","IPv6 unavailable"),
                            ""=>tr(c,"پاسخی دریافت نشد","No response"),
                            _=>tr(c,"جزئیات در پنل","See panel for details")
                        }};
                        format!("{} · {reason}",tr(c,"🔴 قطع","🔴 Offline"))
                    },
                    _=>tr(c,"⏳ تأیید نشده","⏳ Unverified").to_owned()
                }};
                if let Some(v)=state{
                    if let Some(stamp)=v.checked_at{text.push_str(&format!(" · {} \u{2066}{}\u{2069}",
                        tr(c,"آخرین بررسی","Checked"),stamp.format("%Y-%m-%d %H:%M UTC")))}
                    let retry=serde_json::to_value(v).ok().and_then(|s|s["hola_retry_at"].as_i64()).filter(|t|*t>0);
                    if let Some(stamp)=retry.and_then(|t|chrono::DateTime::from_timestamp(t,0)){
                        let title=if stamp<=chrono::Utc::now(){tr(c,"زمان تلاش ثبت‌شده سپری شد","Recorded retry time passed")}else{tr(c,"تلاش بعدی","Next retry")};
                        text.push_str(&format!(" · {title} \u{2066}{}\u{2069}",stamp.format("%Y-%m-%d %H:%M UTC")));
                    }
                }
                format!("{}: {text}",labels.exit(&x.id))
            }).collect::<Vec<_>>();
            let percent=|key:&str|match (r[key][0].as_f64(),r[key][1].as_f64()){
                (Some(used),Some(total)) if total>0.=>format!("{:.0}%",100.*used/total),
                _=>"—".to_owned()
            };
            reply(format!("{}\n🖥 {}: {cpu}\n💾 {}: {}\n🗄 {}: {}\n🔗 {}: {}\n{}",
                tr(c,"📊 وضعیت سرور","📊 Server status"),tr(c,"پردازنده","CPU"),
                tr(c,"حافظه","Memory"),percent("memory"),tr(c,"دیسک","Disk"),percent("disk"),
                tr(c,"اتصال فعال","Active connections"),r["count"],
                marks.join("\n")))
        }
        "/lanes"=>reply(format!("{}\n{}",tr(c,"🏛 دالان‌ها","🏛 Lanes"),cfg.network.extra.iter().filter(|l|!l.profile.lane.is_empty()).map(|l|
            format!("{}: {} → {} {}",l.name,l.port,labels.exit(&l.profile.primary),if l.profile.paused{"⏸"}else{"▶"})).collect::<Vec<_>>().join("\n"))),
        "/services"=>reply(format!("{}\n🕒 {}: \u{2066}{}\u{2069}\n{}",tr(c,"🧭 سرویس‌ها","🧭 Services"),
            tr(c,"آخرین بررسی","Last checked"),
            live.as_ref().unwrap().last_run.map(|v|v.format("%Y-%m-%d %H:%M UTC").to_string()).unwrap_or_else(||"—".into()),
            cfg.services.iter().map(|x|{
            let state=live.as_ref().unwrap().services.iter().find(|v|v.id==x.id);
            let label=if !x.enabled{tr(c,"⚪ خاموش","⚪ Disabled").to_owned()}else{match state{
                Some(_) if !fresh(live.as_ref().unwrap().last_run)=>tr(c,"⏳ نتیجه قدیمی یا ناموجود","⏳ Stale or unavailable").to_owned(),
                Some(v) if v.state=="ok" && fresh(live.as_ref().unwrap().last_run)=>format!("🟢 {}",labels.exit(&v.exit)),
                Some(v) if v.state=="blocked"=>tr(c,"🔴 مسدود","🔴 Blocked").to_owned(),
                Some(v) if v.state=="down" && live.as_ref().unwrap().last_run.is_some()=>tr(c,"🔴 قطع","🔴 Offline").to_owned(),
                _=>tr(c,"⏳ وضعیت نامشخص","⏳ Unknown").to_owned()
            }};
            format!("{}: {label}",x.name)
        }).collect::<Vec<_>>().join("\n"))),
        "/cancel"=>{s.pending=None;reply(tr(c,"↩️ عملیات لغو شد.","↩️ Cancelled.").into())}
        _ if text.starts_with("/confirm ")=>{
            if s.pending.as_ref().is_some_and(|p|p.0!=text[9..]){return reply(tr(c,"تأیید نامعتبر","Invalid confirmation").into())}
            let Some((_,cmd,until,old))=s.pending.take() else{return reply(tr(c,"این تأیید قبلاً استفاده شده یا منقضی است.","Confirmation used or expired.").into())};
            if now>=until || old!=*cfg{return reply(tr(c,"تأیید منقضی یا نامعتبر","Expired or invalid confirmation").into())}
            Some((String::new(),Some((old,cmd,s.generation))))
        }
        _=>{
            if text.len()>512 || text.chars().any(char::is_control) || change(&mut cfg.clone(),text).is_err(){return reply(tr(c,"⚠️ فرمان یا مقدار معتبر نیست.\nنمونه‌ها را در /help ببینید.","⚠️ Invalid command or value.\nSee /help for examples.").into())}
            let nonce=format!("{:016x}",rand::random::<u64>());
            s.pending=Some((nonce.clone(),text.into(),now+Duration::from_secs(60),cfg.clone()));
            reply(format!("{}\n{}\n/confirm {nonce}",tr(c,"تأیید تغییر تا ۶۰ ثانیه:","Confirm this change within 60 seconds:"),labels.command(text)))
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
    if section(cmd).is_some() || forms::find(cmd).is_some() || matches!(cmd,"/start"|"/fa"|"/en"|"/simple"|"/rich"|"/domains"|"/lane-tools"|"/service-tools"|"/commands"|"/check"|"/cancel"|"/help"|"/allow"|"/block")
        || cmd.strip_prefix("pick:").is_some_and(|id|!id.is_empty() && id.len()<=59 && id.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-".contains(&b)))
        || cmd.strip_prefix("lanepage:").is_some_and(|n|!n.is_empty() && n.len()<=3 && n.bytes().all(|b|b.is_ascii_digit()))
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
            let dir=std::path::Path::new(e.data_dir());
            localize(dir,&mut recipient,&sender.to_string());
            let text=if inline{
                let Some(cmd)=callback(m) else{continue};
                let paired=e.bot.0.lock().unwrap().get(&recipient.chat).is_some_and(|s|s.code.is_none());
                let mut answer=json!({"callback_query_id":m["id"]});
                if !paired{
                    answer["show_alert"]=json!(true);
                    answer["text"]=json!(tr(&recipient,"ابتدا از دیوان‌خانه ← تلگرام کد اتصال بگیرید و در همین گفت‌وگو بفرستید.","Pair first: get a code in Settings → Telegram and send it here."));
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
            let Some((mut reply,action))=handle(&e,&cfg,&recipient.chat,text.trim()) else{
                if !inline && (text.trim()=="/start" || text.starts_with("/pair ")) &&
                    (recipient.chat==c.chat || e.bot.0.lock().unwrap().contains_key(&recipient.chat)){
                    let mut notice=recipient.clone();
                    notice.bot_admin=false;
                    let _=crate::controls::send(&notice,tr(&recipient,"از تنظیمات تلگرام پنل، کد اتصال جدید بگیرید و دستور /pair را ظرف دو دقیقه بفرستید.","Get a new pairing code in Telegram settings and send /pair within two minutes.")).await;
                }
                continue
            };
            if let Some((old,cmd,generation))=action{
                reply=if commit(&store,&e,&group,&old,&cmd,&recipient.chat,generation).await.is_ok(){
                    e.event("telegram",format!("{}: {}",recipient.chat,cmd));
                    let current=store.get();
                    for l in &old.network.extra{
                        if !current.network.extra.contains(l){e.monitor.close_listener(&l.id)}
                    }
                    e.reload().await;
                    e.check_now();
                    tr(&recipient,"✅ ذخیره شد","✅ Saved")
                }else{tr(&recipient,"❌ تغییر اعمال نشد","❌ Change failed")}.into();
            }
            let role=e.bot.0.lock().unwrap().get(&recipient.chat).filter(|s|s.code.is_none()).map(|s|!s.viewer);
            if let Some(admin)=role.filter(|_|store.get().controls==c){
                if matches!(text.trim(),"/fa"|"/en"){localize(dir,&mut recipient,&sender.to_string())}
                let edit=if inline{m["message"]["message_id"].as_i64()}else{None};
                let wizard=e.bot.0.lock().unwrap().get(&recipient.chat).and_then(|s|s.wizard.clone());
                let choices=wizard.as_ref().filter(|(op,lane,until)|admin && matches!(op.as_str(),"/allow"|"/block") && lane.is_none() && Instant::now()<*until)
                    .map(|_|lane_options(&cfg,&recipient,text.strip_prefix("lanepage:").and_then(|n|n.parse().ok()).unwrap_or(0)));
                if crate::controls::send_as(&recipient,&reply,!admin,wizard.as_ref().map(|w|w.0.as_str()).unwrap_or(text.trim()),edit,simple(dir,&recipient),choices).await.is_err(){
                    eprintln!("DARVAZEH: Telegram reply delivery failed");
                }
            }
        }
    }
}

pub async fn alerts(store:Arc<Store>,e:Arc<Engine>,certificates:Arc<crate::certificates::Manager>){
    let mut active=std::collections::HashSet::new();
    if store.get().controls.telegram{let _=e.ledger.alerts.send("DARVAZEH: راه‌اندازی انجام شد".into()).await;}
    loop{
        let cfg=store.get();
        if cfg.controls.telegram{
            let mut warnings=std::collections::HashSet::new();
            let cert=certificates.status();
            if cert["expires"].as_i64().is_some_and(|t|t>0 && t<chrono::Utc::now().timestamp()+cert["warning_days"].as_i64().unwrap_or(14)*86400){
                warnings.insert(tr(&cfg.controls,"TLS: انقضای گواهی نزدیک است یا گواهی منقضی شده","TLS: certificate expired or expiring soon").into());
            }
            if !cert["error"].is_null(){warnings.insert("TLS: خطای دریافت گواهی".into());}
            let live=e.snapshot();
            *e.ledger.display_locations.lock().unwrap()=names::locations(&cfg,&live);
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
            *e.bot.3.lock().unwrap()=Some(warnings.len());
            let report=reports::changes(&active,&warnings);
            if !report.is_empty() && e.ledger.alerts.send(report).await.is_err(){return}
            active=warnings;
        }else{active.clear()}
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}
