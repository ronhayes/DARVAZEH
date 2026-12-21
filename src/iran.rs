use crate::{config::Store,engine::Engine};
use ipnet::IpNet;
use serde_json::{json,Value};
use std::{net::IpAddr,path::Path,sync::{Arc,RwLock},time::Duration};

static TABLE:RwLock<Vec<IpNet>>=RwLock::new(Vec::new());
static REFRESH:tokio::sync::Mutex<()>=tokio::sync::Mutex::const_new(());
const SOURCE:&str="https://stat.ripe.net/data/country-resource-list/data.json?resource=IR&v4_format=prefix";

pub fn contains(ip:IpAddr)->bool{
    let table=TABLE.read().unwrap();
    let i=table.partition_point(|n|n.network()<=ip);
    i>0 && table[i-1].contains(&ip)
}

fn parse(bytes:&[u8])->Option<(Value,Vec<IpNet>)>{
    if bytes.len()>512*1024{return None}
    let v:Value=serde_json::from_slice(bytes).ok()?;
    let data=&v["data"];
    let date=data["query_time"].as_str()?;
    chrono::NaiveDateTime::parse_from_str(date,"%Y-%m-%dT%H:%M:%S").ok()?;
    let mut nets=std::collections::HashSet::new();
    let mut meta=json!({"date":date});
    for (kind,key,min) in [("ipv4","v4",1200),("ipv6","v6",300)]{
        let list=data["resources"][kind].as_array()?;
        if !(min..=12000).contains(&list.len()){return None}
        for s in list{
            let net=s.as_str()?.parse::<IpNet>().ok()?;
            if net.addr()!=net.network() || net.addr().is_ipv4()!=(kind=="ipv4")
                || net.prefix_len()<if kind=="ipv4"{10}else{19} || !nets.insert(net){return None}
        }
        meta[key]=json!(list.len());
    }
    let mut table=IpNet::aggregate(&nets.into_iter().collect::<Vec<_>>());
    table.sort_by_key(IpNet::network);
    Some((meta,table))
}
pub fn load(dir:&Path){
    if let Some((_,table))=std::fs::read(dir.join("iran.json")).ok().and_then(|b|parse(&b)){
        *TABLE.write().unwrap()=table;
    }
}
pub async fn refresh(dir:&Path)->Result<Value,String>{
    let _lock=REFRESH.try_lock().map_err(|_|"Update already running")?;
    let error="RIPEstat unavailable or invalid; retained previous data";
    let mut response=reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15)).build().map_err(|_|error)?.get(SOURCE).send().await
        .and_then(|r|r.error_for_status()).map_err(|_|error)?;
    let mut bytes=Vec::new();
    while let Some(part)=response.chunk().await.map_err(|_|error)?{
        if bytes.len()+part.len()>512*1024{return Err(error.into())}
        bytes.extend_from_slice(&part);
    }
    let (meta,table)=parse(&bytes).ok_or(error)?;
    let path=dir.join("iran.json");
    if let Ok(old)=std::fs::read(&path){
        if let Some((previous,_))=parse(&old){
            if previous["date"].as_str()>meta["date"].as_str(){return Err(error.into())}
            std::fs::write(dir.join("iran.previous.json"),old).map_err(|_|error)?;
        }
    }
    let tmp=dir.join("iran.tmp");
    std::fs::write(&tmp,bytes).and_then(|_|std::fs::rename(tmp,path)).map_err(|_|error)?;
    *TABLE.write().unwrap()=table;
    Ok(meta)
}
pub async fn run(store:Arc<Store>,e:Arc<Engine>){
    let mut last=None;
    loop{
        let c=store.get().controls;
        if c.iran_updates && last.is_none_or(|t:std::time::Instant|t.elapsed().as_secs()>=86400){
            last=Some(std::time::Instant::now());
            match refresh(e.data_dir()).await{
                Ok(v)=>e.event("iran",v.to_string()),
                Err(err)=>{
                    e.event("iran",err.clone());
                    if c.telegram{let _=e.ledger.alerts.try_send("RIPEstat: به‌روزرسانی فهرست ایران ناموفق بود".into());}
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}
