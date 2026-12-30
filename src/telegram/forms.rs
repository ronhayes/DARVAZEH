use super::{tr,Controls};

// Menu prompts for the existing command parser. These never write configuration.
pub(super) struct Form {
    pub menu:&'static str,
    pub cmd:&'static str,
    pub fa:&'static str,
    pub en:&'static str,
    fields:&'static [&'static str],
}

macro_rules! form {
    ($menu:literal,$cmd:literal,$fa:literal,$en:literal,$($field:literal),+) => {
        Form{menu:$menu,cmd:$cmd,fa:$fa,en:$en,fields:&[$($field),+]}
    }
}

pub(super) const FORMS:&[Form]=&[
    form!("/lane-tools","/new","دالان تازه","New lane","lane","port","mode","exit"),
    form!("/lane-tools","/lane","روشن یا خاموش","Enable / disable","lane","switch"),
    form!("/lane-tools","/primary","گذرگاه اصلی","Primary","lane","exit"),
    form!("/lane-tools","/backup","پشتیبان","Backup","lane","alternate"),
    form!("/lane-tools","/world","مسیر جهانی","World","lane","exit"),
    form!("/lane-tools","/dns","نشانی DNS","DNS address","lane","ip"),
    form!("/lane-tools","/udp","UDP","UDP","lane","switch"),
    form!("/lane-tools","/quic","QUIC","QUIC","lane","switch"),
    form!("/lane-tools","/quota","سقف مصرف","Quota","lane","day","month"),
    form!("/lane-tools","/rule","قانون سفارشی","Custom rule","lane","domain","exit"),
    form!("/service-tools","/create","سرویس تازه","New service","name","domain"),
    form!("/service-tools","/service","روشن یا خاموش","Enable / disable","service","switch"),
    form!("/service-tools","/domain","افزودن دامنه","Add domain","service","domain"),
    form!("/service-tools","/undomain","حذف دامنه","Remove domain","service","domain"),
    form!("/service-tools","/priority","اولویت","Priority","service","order"),
    form!("/service-tools","/delete-service","حذف سرویس","Delete service","service"),
    form!("/domains","/remove","پاک‌کردن قانون دامنه","Remove domain rule","lane","domain"),
    form!("/status","/exit","وضعیت گذرگاه","Toggle exit","exit","switch"),
];

pub(super) fn find(key:&str)->Option<&'static Form>{
    let cmd=key.strip_prefix("form:")?;
    FORMS.iter().find(|f|f.cmd==cmd)
}
impl Form{
    pub fn step(&self,c:&Controls,args:&str,names:&super::names::Names<'_>)->Result<String,String>{
        let n=args.split_whitespace().count();
        let Some(field)=self.fields.get(n) else{return Ok(format!("{} {args}",self.cmd))};
        let (fa,en)=match *field{
            "lane"=>("شناسهٔ دالان","Lane ID"),
            "service"=>("شناسهٔ سرویس","Service ID"),
            "name"=>("نام سرویس، بدون فاصله","Service name without spaces"),
            "domain"=>("نام دامنه مانند example.com","Domain such as example.com"),
            "port"=>("پورت از ۱۰۲۴ تا ۶۵۵۳۵","Port from 1024 to 65535"),
            "mode"=>("نوع دالان: gaming / custom / iran-only / iran-split","Mode: gaming / custom / iran-only / iran-split"),
            "switch"=>("وضعیت: on / off","State: on / off"),
            "alternate"=>("شناسهٔ گذرگاه یا none","Exit ID or none"),
            "order"=>("اولویت: exit1,exit2 یا auto","Order: exit1,exit2 or auto"),
            "day"=>("سقف روزانه به MiB","Daily limit in MiB"),
            "month"=>("سقف ماهانه به MiB","Monthly limit in MiB"),
            "ip"=>("نشانی IP","IP address"),
            _=>("شناسهٔ گذرگاه","Exit ID"),
        };
        let choices:Vec<_>=match *field{
            "exit"|"alternate"|"order"=>names.cfg.exits.iter().map(|x|(names.exit(&x.id),x.id.as_str())).collect(),
            "lane" if self.cmd!="/new"=>names.cfg.network.extra.iter().filter(|l|!l.profile.lane.is_empty()).map(|l|(l.name.as_str(),l.id.as_str())).collect(),
            "service"=>names.cfg.services.iter().map(|s|(s.name.as_str(),s.id.as_str())).collect(),
            _=>vec![]
        };
        let step=super::display::digits(c,&format!("{}/{}",n+1,self.fields.len()));
        let mut prompt=format!("📝 {} · \u{2066}{step}\u{2069}\n{}\n{}",tr(c,self.fa,self.en),tr(c,fa,en),names.command(&format!("{} {args}",self.cmd)));
        for (name,id) in choices{prompt.push_str(&format!("\n{name}: {id}"))}
        Err(prompt)
    }
}
