use serde_json::{json,Value};
use std::{path::{Path,PathBuf},sync::{Arc,RwLock},time::Duration};
use tokio::process::Command;
use tokio_rustls::TlsAcceptor;

struct Active {
    tls: Option<TlsAcceptor>,
    domain: String,
    expires: i64,
    failure: Option<String>,
}

pub struct Manager {
    root: PathBuf,
    active: RwLock<Active>,
    job: tokio::sync::Mutex<()>,
}

fn certbot()->PathBuf{
    std::env::var_os("DARVAZEH_CERTBOT").map(PathBuf::from)
        .filter(|p|p.is_absolute()).unwrap_or_else(||"/usr/bin/certbot".into())
}
fn ip_target(name:&str)->bool{name.parse::<std::net::IpAddr>().is_ok()}
fn target_ok(name:&str)->bool{
    if let Ok(ip)=name.parse::<std::net::IpAddr>(){
        return crate::policy::allowed(ip,"") && match ip{
            std::net::IpAddr::V4(v)=>!v.is_documentation() && v.octets()[0]!=0,
            std::net::IpAddr::V6(v)=>v.segments()[0]&0xe000==0x2000 && v.segments()[..2]!=[0x2001,0xdb8],
        }
    }
    domain_ok(name)
}
fn domain_ok(name:&str)->bool {
    name.len()<=253 && name.contains('.') && name.parse::<std::net::IpAddr>().is_err()
        && name.split('.').all(|part| !part.is_empty() && part.len()<=63
            && !part.starts_with('-') && !part.ends_with('-')
            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b==b'-'))
        && name.rsplit('.').next().is_some_and(|t|t.len()>=2 && t.bytes().any(|b|b.is_ascii_alphabetic()))
}

impl Manager {
    pub fn new(dir:&Path, tls:Option<TlsAcceptor>)->Arc<Self> {
        let root=dir.join("acme");
        let mut active=Active{tls,domain:String::new(),expires:0,failure:None};
        if active.tls.is_some() {
            if let Ok(name)=std::fs::read_to_string(root.join("active")) {
                if target_ok(&name) {
                    active.domain=name;
                    match validate(&root,&active.domain) {
                        Ok((tls,expires))=>{active.tls=Some(tls);active.expires=expires;}
                        Err(e)=>active.failure=Some(e.into()),
                    }
                }
            }
        }
        let manager=Arc::new(Self{root,active:RwLock::new(active),job:Default::default()});
        let weak=Arc::downgrade(&manager);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(6*3600)).await;
                let Some(m)=weak.upgrade() else {break};
                let domain={
                    let a=m.active.read().unwrap();
                    let window=if ip_target(&a.domain){3}else{30};
                    if a.domain.is_empty() || a.expires>chrono::Utc::now().timestamp()+window*86400 {continue;}
                    a.domain.clone()
                };
                let _=m.issue(&domain,false).await;
            }
        });
        manager
    }
    pub fn current(&self)->Option<TlsAcceptor>{self.active.read().unwrap().tls.clone()}
    pub fn status(&self)->Value {
        let a=self.active.read().unwrap();
        json!({"https":a.tls.is_some(),"domain":a.domain,"expires":a.expires,"error":a.failure,
            "ip":ip_target(&a.domain),"warning_days":if ip_target(&a.domain){1}else{14},
            "busy":self.job.try_lock().is_err(),"available":certbot().is_file() && Path::new("/usr/bin/openssl").is_file()})
    }
    pub async fn issue(&self,raw:&str,staging:bool)->Result<(),String>{
        let _job=self.job.try_lock().map_err(|_|"Certificate request in progress")?;
        let name=raw.trim().to_ascii_lowercase();
        if !target_ok(&name){return Err("Invalid domain or public IP".into());}
        let name=name.parse::<std::net::IpAddr>().map(|ip|ip.to_string()).unwrap_or(name);
        if self.current().is_none(){return Err("HTTPS required".into());}
        let result=self.request(&name,staging).await;
        if !staging {
            self.active.write().unwrap().failure=result.as_ref().err().cloned();
        }
        result
    }
    async fn request(&self,name:&str,staging:bool)->Result<(),String>{
        if !certbot().is_file(){return Err("Certbot unavailable".into())}
        let ips=tokio::time::timeout(Duration::from_secs(5),tokio::net::lookup_host((name,80)))
            .await.ok().and_then(Result::ok).ok_or("DNS unavailable")?;
        let mut found=false;
        for addr in ips {
            if !crate::policy::allowed(addr.ip(),""){return Err("Public DNS required".into());}
            found=true;
        }
        if !found{return Err("Public DNS required".into());}
        for addr in ["0.0.0.0:80","[::]:80"] {
            if let Err(e)=tokio::net::TcpListener::bind(addr).await {
                if e.kind()!=std::io::ErrorKind::AddrNotAvailable {return Err("TCP 80 unavailable".into());}
            }
        }
        let root=if staging {self.root.join("staging")} else {self.root.clone()};
        std::fs::create_dir_all(&root).map_err(|_|"Certificate storage unavailable")?;
        let mut cmd=Command::new(certbot());
        cmd.args(["certonly","--standalone","--non-interactive","--agree-tos","--register-unsafely-without-email",
            "--keep-until-expiring","--cert-name",name])
            .arg("--config-dir").arg(root.join("config"))
            .arg("--work-dir").arg(root.join("work"))
            .arg("--logs-dir").arg(root.join("logs"))
            .arg("--config").arg("/dev/null")
            .kill_on_drop(true);
        if ip_target(name){
            cmd.args(["--ip-address",name,"--required-profile","shortlived"]);
        }else{cmd.args(["-d",name]);}
        if staging {cmd.arg("--dry-run");}
        let output=tokio::time::timeout(Duration::from_secs(180),cmd.output()).await
            .map_err(|_|"Certificate request timed out")?.map_err(|_|"Certbot unavailable")?;
        if !output.status.success(){
            if String::from_utf8_lossy(&output.stderr).contains("unrecognized arguments"){
                return Err("Update Certbot for IP certificates".into())
            }
            return Err("ACME validation failed".into());
        }
        if staging {return Ok(());}
        let domain=name.to_owned();
        let (tls,expires)=tokio::task::spawn_blocking(move||validate(&root,&domain)).await
            .map_err(|_|"Certificate validation failed")??;
        let tmp=self.root.join("active.tmp");
        std::fs::write(&tmp,name).and_then(|_|std::fs::rename(tmp,self.root.join("active")))
            .map_err(|_|"Certificate storage unavailable")?;
        *self.active.write().unwrap()=Active{tls:Some(tls),domain:name.into(),expires,failure:None};
        Ok(())
    }
}

fn validate(root:&Path,name:&str)->Result<(TlsAcceptor,i64),&'static str>{
    const BAD:&str="Certificate validation failed";
    let dir=root.join("config/live").join(name);
    let cp=dir.join("fullchain.pem");
    let kp=dir.join("privkey.pem");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if kp.metadata().map_err(|_|BAD)?.permissions().mode()&0o077!=0 {return Err(BAD);}
    }
    let openssl=||std::process::Command::new("/usr/bin/openssl");
    let flag=if ip_target(name){"-verify_ip"}else{"-verify_hostname"};
    let verification=openssl().args(["verify","-purpose","sslserver",flag,name,"-untrusted"])
        .arg(&cp).arg(&cp).output().map_err(|_|BAD)?;
    if !verification.status.success(){return Err(BAD);}
    let end=openssl().args(["x509","-noout","-enddate","-in"]).arg(&cp).output().map_err(|_|BAD)?;
    let text=String::from_utf8(end.stdout).map_err(|_|BAD)?;
    let expires=chrono::NaiveDateTime::parse_from_str(text.trim(),"notAfter=%b %e %T %Y GMT")
        .map_err(|_|BAD)?.and_utc().timestamp();
    Ok((crate::load_pair(&cp,&kp).map_err(|_|BAD)?,expires))
}
