//! Optional exits are provisioned explicitly. Discover existing helpers without
//! starting them or contacting a provider when the panel reads its state.
use crate::config::{self, Config, HOLA, OPERA, PSIPHON};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

static INSTALL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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

fn destination(dir: &Path, kind: &str) -> Option<PathBuf> {
    let suffix = std::env::consts::EXE_SUFFIX;
    Some(match kind {
        PSIPHON => dir.join(format!("psiphon/psiphon-client{suffix}")),
        HOLA => dir.join(format!("addons/hola-proxy{suffix}")),
        OPERA => dir.join("addons/opera.enabled"),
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
        _ => false,
    }
}

fn package(kind: &str) -> Option<(&'static str, &'static str)> {
    match (kind, std::env::consts::OS, std::env::consts::ARCH) {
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
    write_package(&path, &bytes, kind != OPERA)
        .map_err(|_| "ذخیرهٔ افزونه ممکن نشد؛ مجوز و فضای پوشهٔ داده را بررسی کنید".to_string())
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
