//! Presentation only. Resolve typed references before formatting; never substitute
//! substrings in translated messages, user labels or executable commands.
use super::{Config,Controls};
use crate::engine::{Snapshot,Event};
use std::collections::HashMap;

pub(crate) type Locations=HashMap<(String,String,String),String>;
pub(crate) fn locations(cfg:&Config,live:&Snapshot)->Locations{
    cfg.exits.iter().filter(|x|matches!(x.kind.as_str(),"xproton"|"hideroute")).filter_map(|x|{
        let v=live.exits.iter().find(|v|v.id==x.id)?;
        if v.trace.ip.parse::<std::net::IpAddr>().is_err() || !(v.last_success.is_some() || (v.up && v.err.is_empty())){return None}
        Some(((x.id.clone(),x.kind.clone(),x.address.clone()),v.trace.country.clone()))
    }).collect()
}

fn country(code:&str,en:bool)->Option<&'static str>{
    let (fa,english)=match code.to_ascii_uppercase().as_str(){
        "CA"=>("کانادا","Canada"),"CH"=>("سوئیس","Switzerland"),"DE"=>("آلمان","Germany"),
        "FI"=>("فنلاند","Finland"),"FR"=>("فرانسه","France"),"JP"=>("ژاپن","Japan"),
        "MX"=>("مکزیک","Mexico"),"NL"=>("هلند","Netherlands"),"NO"=>("نروژ","Norway"),
        "PL"=>("لهستان","Poland"),"RO"=>("رومانی","Romania"),"SE"=>("سوئد","Sweden"),
        "SG"=>("سنگاپور","Singapore"),"TR"=>("ترکیه","Türkiye"),"UK"|"GB"=>("بریتانیا","United Kingdom"),
        "US"=>("آمریکا","United States"),"AT"=>("اتریش","Austria"),"AU"=>("استرالیا","Australia"),
        "BE"=>("بلژیک","Belgium"),"BR"=>("برزیل","Brazil"),"ES"=>("اسپانیا","Spain"),
        "IT"=>("ایتالیا","Italy"),"IN"=>("هند","India"),"CZ"=>("چک","Czechia"),
        "IE"=>("ایرلند","Ireland"),"DK"=>("دانمارک","Denmark"),"HK"=>("هنگ‌کنگ","Hong Kong"),
        "IR"=>("ایران","Iran"),"AE"=>("امارات","United Arab Emirates"),_=>return None
    };
    Some(if en{english}else{fa})
}

pub(crate) struct Names<'a>{
    pub(super) cfg:&'a Config,
    pub exits:HashMap<String,String>,
    en:bool,
}
impl<'a> Names<'a>{
    pub(crate) fn new(cfg:&'a Config,loc:&Locations,en:bool)->Self{
        let exits=cfg.exits.iter().map(|x|{
            let provider=match x.kind.as_str(){
                "xproton"=>"Proton","hideroute"=>"Hide.me",
                _=>return (x.id.clone(),x.name.clone())
            };
            let trace=loc.get(&(x.id.clone(),x.kind.clone(),x.address.clone()));
            let place=country(&x.region,en).or_else(||country(trace?,en))
                .unwrap_or(if en{"Unknown location"}else{"موقعیت نامشخص"});
            let name=x.name.as_str();
            let code=if country(&x.region,en).is_some(){Some(x.region.as_str())}else{trace.map(String::as_str)};
            let already_located=code.is_some_and(|code|{
                [false,true].into_iter().filter_map(|lang|country(code,lang))
                    .any(|location|name.to_lowercase().contains(&location.to_lowercase()))
                    || name.split(|ch:char|!ch.is_alphanumeric())
                        .any(|part|part.eq_ignore_ascii_case(code))
            });
            let label=if name.trim().is_empty(){format!("{provider} · {place}")}
                else if already_located{name.to_owned()}
                else{format!("{name} · {place}")};
            (x.id.clone(),label)
        }).collect();
        Self{cfg,exits,en}
    }
    fn unknown(&self)->&'static str{if self.en{"Unknown"}else{"نامشخص"}}
    pub fn exit(&self,id:&str)->&str{
        self.exits.get(id).map(String::as_str).unwrap_or_else(||match id{
            "direct"=>if self.en{"Direct"}else{"مستقیم"},
            "block"=>if self.en{"Blocked"}else{"مسدود"},
            ""|"none"=>"—",_=>self.unknown()
        })
    }
    pub fn service(&self,id:&str)->&str{
        self.cfg.service(id).map(|s|s.name.as_str()).unwrap_or(self.unknown())
    }
    pub fn lane(&self,id:&str)->&str{
        self.cfg.network.extra.iter().find(|l|l.id==id).map(|l|l.name.as_str()).unwrap_or(self.unknown())
    }
    pub fn usage(&self,id:&str)->&str{
        id.strip_prefix("lane:").map_or_else(||self.exit(id),|id|self.lane(id))
    }
    pub fn command(&self,cmd:&str)->String{
        let mut parts=cmd.split_whitespace();
        let Some(op)=parts.next() else{return String::new()};
        let mut out=vec![op.to_owned()];
        for (i,arg) in parts.enumerate(){
            let label=match (op,i){
                ("/exit",0)|("/primary"|"/backup"|"/world",1)|("/rule",2)|("/new",3)=>self.exit(arg),
                ("/service"|"/domain"|"/undomain"|"/priority"|"/delete-service",0)=>self.service(arg),
                ("/priority",1) if arg!="auto"=>{out.push(arg.split(',').map(|v|self.exit(v)).collect::<Vec<_>>().join(", "));continue},
                ("/new"|"/create",_)=>arg,
                (_,0)=>self.lane(arg),_=>arg
            };
            out.push(label.to_owned());
        }
        out.join(" ")
    }
    pub fn alert(&self,c:&Controls,s:&str)->String{
        let translate=|s:&str|super::alert_text(c,s);
        if let Some((service,tail))=s.split_once(" / "){
            if let Some((exit,state))=tail.split_once(' '){
                return format!("{}: {} · {}",self.service(service),self.exit(exit),translate(&format!(" {state}")).trim())
            }
        }
        if let Some((id,tail))=s.split_once(" · "){
            if let Some((from,to))=tail.split_once(" → "){
                let target=if to=="همهٔ مسیرها قطع‌اند"{translate(to)}else{self.exit(to).to_owned()};
                return format!("{}: {} → {target}",self.service(id),self.exit(from))
            }
            let state=translate(&format!(" · {tail}"));
            return format!("{}: {}",self.usage(id),state.trim_start_matches(" · "))
        }
        if let Some(id)=s.strip_suffix(" IP changed"){
            return format!("{}: {}",self.exit(id),translate("IP changed"))
        }
        if let Some((id,reason))=s.split_once(": "){
            let name=match reason{
                "خطای گذرگاه"|"تأخیر بیش از ۲ ثانیه"=>self.exit(id),
                "گذرگاه تأییدشدهٔ ایران در دسترس نیست"=>self.lane(id),
                _=>return translate(s)
            };
            return format!("{name}: {}",translate(reason))
        }
        translate(s)
    }

    // The engine stores free text, not IDs. Only expose recognized subjects
    // from known templates to Telegram, never arbitrary log details.
    pub fn event(&self,event:&Event)->Option<String>{
        let text=event.text.as_str();
        if event.kind=="telegram"{
            let (_,cmd)=text.split_once(": ")?;
            let mut args=cmd.split_whitespace();
            let (op,id)=(args.next()?,args.next()?);
            return Some(match op{
                "/exit"=>self.exit(id),
                "/service"|"/domain"|"/undomain"|"/priority"|"/delete-service"=>self.service(id),
                "/new"|"/lane"|"/primary"|"/backup"|"/world"|"/dns"|"/udp"|"/quic"|"/quota"|"/rule"|"/allow"|"/block"|"/remove"=>self.lane(id),
                _=>return None,
            }.to_owned())
        }
        let resolve=|value:&str|{
            let mut matches=self.cfg.exits.iter().filter(|x|x.name==value||x.id==value);
            let x=matches.next()?;
            matches.next().is_none().then(||self.exit(&x.id))
        };
        if event.kind=="switch" || event.kind=="down"{
            let (svc,rest)=text.split_once(": ").or_else(||text.split_once(" از "))?;
            let mut services=self.cfg.services.iter().filter(|s|s.name==svc||s.id==svc);
            let name=&services.next()?.name;
            if services.next().is_some(){return None}
            if event.kind=="down"{return Some(name.clone())}
            if let Some((from,to))=rest.split_once(" رفت، چون ").and_then(|(path,_)|path.split_once(" به ")){
                return Some(format!("{name}: {} → {}",resolve(from)?,resolve(to)?))
            }
            return Some(format!("{name}: {}",resolve(rest)?))
        }
        let (subject,_)=text.split_once(": ")?;
        resolve(subject).map(str::to_owned)
    }

    pub fn panel_event(&self,event:&Event)->Option<String>{
        if event.kind=="telegram"{
            let (_,command)=event.text.split_once(": ")?;
            return Some(format!("Telegram · {}",self.command(command)))
        }
        let name=self.event(event)?;
        match event.kind.as_str(){
            "switch"=>Some(match event.text.split_once(" رفت، چون "){
                Some((_,why))=>format!("{name} · {why}"),None=>name
            }),
            _=>Some(format!("{name}: {}",event.text.split_once(": ")?.1))
        }
    }
}
