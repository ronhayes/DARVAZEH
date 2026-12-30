//! Optional exits are provisioned explicitly. Discover existing helpers without
//! starting them or contacting a provider when the panel reads its state.
use crate::config::{self, Config, HOLA, OPERA, PSIPHON, XPROTON, HIDEROUTE};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

static INSTALL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub static LOGIN:tokio::sync::Mutex<()>=tokio::sync::Mutex::const_new(());

pub fn competing_exit(cfg:&Config,x:&config::Exit)->bool{
    cfg.exits.iter().any(|other|other.kind==x.kind && other.id!=x.id
        && other.enabled && other.tunnel())
}



fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file() && meta.len() > 0
}

pub async fn prepare(dir:&Path,cfg:&Config,kind:&str)->Result<(),String>{
    install(dir,cfg,kind).await?;
    if kind==HIDEROUTE {
        let ca=dir.join("addons/hideroute/CA.pem");
        let digest="ac48597e72486e4dbcc06e7439e64d96d1997dfd7ea3ed054ef2697ab69af977";
        if !std::fs::read(&ca).is_ok_and(|bytes|hex::encode(Sha256::digest(bytes))==digest) {
            let bytes=crate::web::download("https://raw.githubusercontent.com/eventure/hide.client.linux/v0.9.14/CA.pem",65536)
                .await.map_err(|_|"Could not download hide.me CA")?;
            if hex::encode(Sha256::digest(&bytes))!=digest{return Err("Invalid hide.me CA".into())}
            write_package(&ca,&bytes,false).map_err(|_|"Could not save hide.me CA")?;
        }
    }
    run_login(dir,kind,serde_json::json!({"check":true})).await?;
    Ok(())
}

async fn run_login(dir:&Path,kind:&str,mut request:serde_json::Value)->Result<String,String>{
    use tokio::io::AsyncWriteExt;
    use std::process::Stdio;
    if !matches!(kind,XPROTON|HIDEROUTE){return Err("Invalid provider".into())}
    request["kind"]=kind.into();
    request["root"]=serde_json::json!(dir.join("addons").join(kind));
    let mut child=tokio::process::Command::new("/usr/bin/python3")
        .env_clear().args(["-I","-B","-S","-c",include_str!("provider_login.py")])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .kill_on_drop(true).spawn().map_err(|_|"Python 3 is required on the server")?;
    let output=tokio::time::timeout(std::time::Duration::from_secs(90),async move {
        let mut input=child.stdin.take().unwrap();
        input.write_all(request.to_string().as_bytes()).await?;
        drop(input);
        child.wait_with_output().await
    }).await.map_err(|_|"مهلت اتصال به ارائه‌دهنده تمام شد")?.map_err(|_|"Provider login failed")?;
    match output.status.code(){
        Some(0)=>String::from_utf8(output.stdout).map_err(|_|"Invalid provider response".into()),
        Some(11)=>Err("Provider files failed verification".into()),
        Some(12)=>Err("ورود ناموفق بود؛ حساب، رمز و کد یک‌بارمصرف را بررسی کنید".into()),
        Some(13)=>Err("سرور رایگان در این کشور موجود نیست".into()),
        Some(15)=>Err("Proton نسخهٔ برنامه را نمی‌پذیرد؛ افزونه نیاز به به‌روزرسانی دارد (5003)".into()),
        Some(16)=>Err("Proton برای ورود کپچا می‌خواهد (9001)؛ ورود خودکار ممکن نیست".into()),
        Some(17)=>Err("Proton نام کاربری یا رمز را نپذیرفت (8001)".into()),
        Some(18)=>Err("کد دومرحله‌ای Proton لازم است یا کد واردشده معتبر نیست".into()),
        Some(19)=>Err("ورود با حساب دورمزی Proton پشتیبانی نمی‌شود (10013)".into()),
        Some(20)=>Err("تعداد درخواست‌های Proton زیاد است؛ بعداً تلاش کنید".into()),
        Some(21)=>Err("Proton درخواست ورود را رد کرد؛ علت مشخص نیست".into()),
        Some(22)=>Err("نشست معتبر نیست؛ «ورود دوباره» را بزنید".into()),
        _=>Err("برقراری ارتباط با ارائه‌دهنده ناموفق بود؛ شبکه و محدودیت حساب را بررسی کنید".into()),
    }
}

fn session_path(dir:&Path,kind:&str,panel:&str)->PathBuf{
    let id=hex::encode(Sha256::digest(format!("provider:{kind}:{panel}")));
    dir.join("provider-sessions").join(id)
}

pub fn signed_in(dir:&Path,kind:&str,panel:&str)->bool{
    session_path(dir,kind,panel).is_file()
}

// Never use a newly selected account to repair an unrelated older tunnel.
fn binding(dir:&Path,x:&config::Exit,panel:&str)->Option<[u8;32]>{
    let session=std::fs::read(session_path(dir,&x.kind,panel)).ok()?;
    Some(Sha256::new().chain_update(session).chain_update(x.id.as_bytes())
        .chain_update(x.key.as_bytes()).finalize().into())
}

pub fn bind_hide(dir:&Path,x:&config::Exit,panel:&str){
    if x.kind==HIDEROUTE {
        if let Some(tag)=binding(dir,x,panel){
            let _=write_package(&session_path(dir,HIDEROUTE,panel).with_extension("binding"),&tag,false);
        }
    }
}

pub fn can_repair_hide(dir:&Path,cfg:&Config,x:&config::Exit)->bool{
    if x.kind!=HIDEROUTE || !x.enabled || !x.tunnel() || competing_exit(cfg,x){return false}
    let path=session_path(dir,HIDEROUTE,&cfg.panel.key).with_extension("binding");
    binding(dir,x,&cfg.panel.key).is_some_and(|tag|std::fs::read(path).is_ok_and(|bytes|bytes==tag))
}

pub fn forget(dir:&Path,kind:&str,panel:&str)->Result<(),String>{
    let _=std::fs::remove_file(session_path(dir,kind,panel).with_extension("binding"));
    match std::fs::remove_file(session_path(dir,kind,panel)){
        Ok(())=>Ok(()),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),
        Err(_)=>Err("Could not remove provider session".into())
    }
}

pub async fn provision(dir:&Path,kind:&str,code:&str,v:&serde_json::Value,panel:&str)->Result<String,String>{
    use base64::Engine as _;
    let user=v["login"].as_str().unwrap_or("").trim();
    let pass=v["password"].as_str().unwrap_or("");
    let otp=v["otp"].as_str().unwrap_or("");
    let reuse=v["reuse"]==true;
    if !reuse && (user.is_empty() || user.len()>320 || pass.is_empty() || pass.len()>1024 ||
        (!otp.is_empty() && (kind!=XPROTON || otp.len()!=6 || !otp.bytes().all(|c|c.is_ascii_digit())))) {
        return Err("اطلاعات ورود نامعتبر است".into());
    }
    if panel.is_empty(){return Err("Missing panel key".into())}
    let path=session_path(dir,kind,panel);
    let phrase=format!("provider-session:{kind}:{panel}");
    let mut auth=serde_json::json!({"authenticate":true,"code":code});
    if reuse {
        let file=path.clone();
        let secret=phrase.clone();
        auth["session"]=tokio::task::spawn_blocking(move ||{
            let bytes=std::fs::read(file).ok()?;
            crate::controls::decrypt(&secret,serde_json::from_slice(&bytes).ok()?).ok()
        }).await.ok().flatten().ok_or("نشست پیدا نشد؛ «ورود دوباره» را بزنید")?;
    }else{
        auth["user"]=user.into();
        auth["password"]=pass.into();
        auth["otp"]=otp.into();
    }
    let raw=run_login(dir,kind,auth.clone()).await?;
    let session:serde_json::Value=serde_json::from_str(&raw).map_err(|_|"Invalid session")?;
    if !reuse || session!=auth["session"]{
        tokio::task::spawn_blocking(move ||{
            let bytes=crate::controls::encrypt(&phrase,raw.into_bytes()).ok()?;
            write_package(&path,&bytes,false).ok()
        }).await.ok().flatten().ok_or("ذخیرهٔ نشست ناموفق بود")?;
    }
    let mut request=serde_json::json!({"session":session,"code":code});
    if kind==HIDEROUTE {
        let secret=boringtun::x25519::StaticSecret::from(rand::random::<[u8;32]>());
        let public=boringtun::x25519::PublicKey::from(&secret);
        let b64=base64::engine::general_purpose::STANDARD;
        request["private"]=b64.encode(secret.to_bytes()).into();
        request["public"]=b64.encode(public.as_bytes()).into();
    }
    let key=run_login(dir,kind,request).await?;
    crate::warp::parse_conf(&key)?;
    Ok(key)
}

fn destination(dir: &Path, kind: &str) -> Option<PathBuf> {
    let suffix = std::env::consts::EXE_SUFFIX;
    Some(match kind {
        PSIPHON => dir.join(format!("psiphon/psiphon-client{suffix}")),
        HOLA => dir.join(format!("addons/hola-proxy{suffix}")),
        OPERA => dir.join("addons/opera.enabled"),
        XPROTON => dir.join("addons/xproton/xproton"),
        HIDEROUTE => dir.join("addons/hideroute/bin/hm"),
        _ => return None,
    })
}

pub fn helper(dir: &Path, kind: &str) -> Option<PathBuf> {
    let path = destination(dir, kind)?;
    if executable(&path) {
        return path.canonicalize().ok();
    }
    if kind == HOLA {
        let paths = std::env::var_os("PATH")?;
        return std::env::split_paths(&paths)
            .filter(|p| p.is_absolute())
            .map(|p| p.join(path.file_name().unwrap()))
            .find(|p| executable(p));
    }
    None
}

pub fn ready(dir: &Path, cfg: &Config, kind: &str) -> bool {
    match kind {
        OPERA => {
            cfg.exits.iter().any(|e| e.kind == OPERA) || dir.join("addons/opera.enabled").is_file()
        }
        PSIPHON | HOLA => helper(dir, kind).is_some(),
        XPROTON | HIDEROUTE => helper(dir,kind).is_some() && !locations(dir,kind).is_empty(),
        _ => false,
    }
}

fn package(kind: &str) -> Option<(&'static str, &'static str)> {
    match (kind, std::env::consts::OS, std::env::consts::ARCH) {
        (XPROTON,"linux",_) => Some((
            "https://codeload.github.com/IzumiRain/xProton/tar.gz/b7a1ef8687f15b1e3fa87d3afcdc3f1b8b527bf1",
            "50ae777f046aed44d402c75fb18e8ef7649df587437351b7070ab1ab3958c70b")),
        (HIDEROUTE,"linux",_) => Some((
            "https://codeload.github.com/icubaby/HideRoute/tar.gz/635db8b5311ab38ba037295b5d834d9824eb8eed",
            "1558641638c1e221af9bfd6ca5a8f326456b704ff84075c10150614f1c7ccbbe")),
        (PSIPHON, "linux", "x86_64") => Some((
            "https://raw.githubusercontent.com/Psiphon-Labs/psiphon-tunnel-core-binaries/5ef8dc79dc7cb19b0db998bbe6c595e856f49439/linux/psiphon-tunnel-core-x86_64",
            "1bc1bffba94284562e3387e45be184ccfc9edbd753da6f9d058d4c9c167e3cfb",
        )),
        (PSIPHON, "windows", "x86_64" | "x86") => Some((
            "https://raw.githubusercontent.com/Psiphon-Labs/psiphon-tunnel-core-binaries/5ef8dc79dc7cb19b0db998bbe6c595e856f49439/windows/psiphon-tunnel-core-i686.exe",
            "1e211bdd7a584faa9f9bad345595ed57249e6b867d17bb5da4c70a6f0e041db4",
        )),
        (HOLA, "linux", "x86_64") => Some((
            "https://github.com/snawoot-proxies-forks/hola-proxy/releases/download/v1.18.2-fork/hola-proxy.linux-amd64",
            "558279149334988ea163786b92195593dc86dc41b86e122f4a6f8edca711b96c",
        )),
        (HOLA, "linux", "aarch64") => Some((
            "https://github.com/snawoot-proxies-forks/hola-proxy/releases/download/v1.18.2-fork/hola-proxy.linux-arm64",
            "aad21d03bc84f399b0b1b0126b8a82319cc9916271a8a2c81c7d9b5d8cec198a",
        )),
        (HOLA, "windows", "x86_64") => Some((
            "https://github.com/snawoot-proxies-forks/hola-proxy/releases/download/v1.18.2-fork/hola-proxy.windows-amd64.exe",
            "44400c296cc9f4b8c7b9587ba111d7b390216f6128191afeca8c75e4da538873",
        )),
        _ => None,
    }
}

pub async fn install(dir: &Path, cfg: &Config, kind: &str) -> Result<(), String> {
    let path = destination(dir, kind).ok_or("افزونه معتبر نیست")?;
    let _guard = INSTALL.lock().await;
    if ready(dir, cfg, kind) {
        return Ok(());
    }
    let bytes = if kind == OPERA {
        b"enabled\n".to_vec()
    } else {
        let (url, digest) = package(kind).ok_or("برای این سیستم نصب دستی لازم است")?;
        let data = crate::web::download(url, 64 << 20)
            .await
            .map_err(|_| "دریافت افزونه ناموفق بود. اتصال سرور به گیت‌هاب را بررسی کنید.")?;
        if hex::encode(Sha256::digest(&data)) != digest {
            return Err("کنترل SHA256 ناموفق بود؛ فایل نصب نشد".into());
        }
        data
    };
    if matches!(kind,XPROTON|HIDEROUTE) {
        let root=dir.to_owned();
        let name=kind.to_owned();
        return tokio::task::spawn_blocking(move||install_scripts(&root,&name,&bytes))
            .await.map_err(|_|"Package installation interrupted")?
            .map_err(|_|"Could not unpack provider scripts. Check tar, gzip and data directory permissions.".into());
    }
    write_package(&path, &bytes, kind != OPERA)
        .map_err(|_| "ذخیرهٔ افزونه ممکن نشد؛ مجوز و فضای پوشهٔ داده را بررسی کنید".to_string())
}

// Read the pinned provider's location table as data; never source shell/Python in the panel.
pub fn locations(dir:&Path,kind:&str)->Vec<(String,u16)> {
    let file=match kind {
        XPROTON=>"addons/xproton/xpl/consts.py",
        HIDEROUTE=>"addons/hideroute/modules/locations.sh",
        _=>return vec![],
    };
    let Ok(source)=std::fs::read_to_string(dir.join(file)) else{return vec![]};
    source.lines().filter_map(|line|{
        let (code,port)=if kind==XPROTON {
            let (cc,p)=line.trim().strip_prefix("(\"")?.split_once("\",")?;
            (cc,p.split_once(')')?.0.trim())
        } else {
            let mut fields=line.split('|');
            fields.next()?.parse::<u16>().ok()?;
            (fields.next()?,fields.nth(3)?)
        };
        if !code.bytes().all(|c|c.is_ascii_uppercase()||c==b'-') || code.len()<2{return None}
        Some((code.to_string(),port.parse().ok()?))
    }).collect()
}

fn install_scripts(dir:&Path,kind:&str,bytes:&[u8])->std::io::Result<()> {
    let base=dir.join("addons");
    let stage=base.join(format!(".stage-{}",config::random_string(20)));
    let unpack=stage.join("addons").join(kind);
    std::fs::create_dir_all(&base)?;
    std::fs::create_dir(&stage)?;
    let result=(||{
        std::fs::create_dir_all(&unpack)?;
        write_package(&stage.join("package.tgz"),bytes,false)?;
        let status=std::process::Command::new("/usr/bin/tar")
            .env_clear().env("PATH","/usr/bin:/bin").current_dir(&stage)
            .args(["--no-same-owner","--no-same-permissions","--strip-components=1","-xzf","package.tgz","-C"])
            .arg(format!("addons/{kind}")).status()?;
        if !status.success() || locations(&stage,kind).is_empty(){
            return Err(std::io::Error::other("invalid provider package"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(destination(&stage,kind).unwrap(),std::fs::Permissions::from_mode(0o700))?;
        }
        std::fs::rename(&unpack,base.join(kind))
    })();
    let _=std::fs::remove_dir_all(stage);
    result
}

fn write_package(path: &Path, data: &[u8], binary: bool) -> std::io::Result<()> {
    let parent = path.parent().unwrap();
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".install-{}", config::random_string(20)));
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)?;
    let result = (|| {
        file.write_all(data)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(if binary {
                0o700
            } else {
                0o600
            }))?;
        }
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}
