use flate2::{write::GzEncoder, Compression};
use std::{env, fs, io::Write, path::Path};

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(bytes).unwrap();
    enc.finish().unwrap()
}

fn varint(data: &[u8], at: &mut usize) -> usize {
    let mut value = 0;
    for shift in (0..32).step_by(7) {
        let b = data[*at];
        *at += 1;
        value |= usize::from(b & 127) << shift;
        if b < 128 { return value; }
    }
    panic!("invalid geodata length")
}

// A gzip member per protobuf group lets lookups inflate just the requested
// group. Concatenated members reproduce the original file byte for byte.
fn geo(out: &Path, name: &str) {
    let raw = fs::read(format!("assets/{name}.dat")).unwrap();
    let mut packed = Vec::new();
    let mut index = String::from("&[");
    let mut at = 0;
    while at < raw.len() {
        let start = at;
        assert_eq!(varint(&raw, &mut at), 10, "unexpected field in {name}");
        let end = varint(&raw, &mut at) + at;
        assert_eq!(varint(&raw, &mut at), 10, "missing tag in {name}");
        let len = varint(&raw, &mut at);
        let tag = std::str::from_utf8(&raw[at..at + len]).unwrap();
        assert!(at + len <= end);
        let offset = packed.len();
        packed.extend(gzip(&raw[start..end]));
        index.push_str(&format!("({tag:?},{offset},{}),\n", packed.len()));
        at = end;
    }
    index.push(']');
    fs::write(out.join(format!("{name}.gz")), packed).unwrap();
    fs::write(out.join(format!("{name}.rs")), index).unwrap();
}

fn panel(root: &Path, dir: &Path, out: &Path, code: &mut String) {
    let mut files: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    for path in files {
        if path.is_dir() {
            panel(root, &path, out, code);
            continue;
        }
        let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
        let data = fs::read(&path).unwrap();
        let compressed = gzip(&data);
        let use_gzip = compressed.len() < data.len();
        let dest = out.join("panel").join(&name);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, if use_gzip { compressed } else { data }).unwrap();
        let asset = format!("/panel/{name}");
        code.push_str(&format!("{name:?} => Some((include_bytes!(concat!(env!(\"OUT_DIR\"),{asset:?})),{use_gzip})),\n"));
    }
}

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let out = std::path::PathBuf::from(env::var_os("OUT_DIR").unwrap());
    geo(&out, "geoip");
    geo(&out, "geosite");
    let root = Path::new("assets/static");
    let mut code = String::from("fn asset(name: &str) -> Option<(&'static [u8], bool)> { match name {\n");
    panel(root, root, &out, &mut code);
    code.push_str("_ => None } }");
    fs::write(out.join("panel.rs"), code).unwrap();
}
