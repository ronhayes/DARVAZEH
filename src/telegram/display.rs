use super::{Controls,tr};
use std::path::Path;

// Presentation preferences are separate from signed pairing records and config.
fn preference(dir:&Path,c:&Controls,chat:&str)->std::path::PathBuf{
    use sha2::{Digest,Sha256};
    let bot=c.token.split_once(':').map_or("",|(id,_)|id);
    let key=hex::encode(Sha256::digest(format!("telegram-language:{bot}:{chat}")));
    dir.join(format!("telegram-lang-{key}"))
}

pub(crate) fn localize(dir:&Path,c:&mut Controls,chat:&str){
    if dir.as_os_str().is_empty(){return}
    if let Ok(lang)=std::fs::read_to_string(preference(dir,c,chat)){
        if matches!(lang.as_str(),"en"|"fa"){c.bot_language=lang}
    }
}

pub(super) fn save(dir:&Path,c:&Controls,chat:&str,lang:&str)->std::io::Result<()>{
    use std::io::Write;
    if dir.as_os_str().is_empty() || !matches!(lang,"fa"|"en"|"simple"|"rich"){
        return Err(std::io::ErrorKind::InvalidInput.into())
    }
    let mut path=preference(dir,c,chat);
    if matches!(lang,"simple"|"rich"){path.set_extension("format");}
    let tmp=path.with_extension(crate::config::random_string(16));
    let mut opts=std::fs::OpenOptions::new();
    #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
    let mut f=opts.write(true).create_new(true).open(&tmp)?;
    let result=f.write_all(lang.as_bytes()).and_then(|_|f.sync_all()).and_then(|_|std::fs::rename(&tmp,path));
    if result.is_err(){let _=std::fs::remove_file(tmp);}
    result
}

pub(crate) fn simple(dir:&Path,c:&Controls)->bool{
    !dir.as_os_str().is_empty() && std::fs::read_to_string(preference(dir,c,&c.chat).with_extension("format")).is_ok_and(|v|v=="simple")
}


pub(crate) fn buttons(message:&mut serde_json::Value,keyboard:&serde_json::Value){
    let Some(blocks)=message["blocks"].as_array_mut() else{return};
    for row in keyboard["inline_keyboard"].as_array().into_iter().flatten(){
        let mut buttons=vec![];
        for button in row.as_array().into_iter().flatten(){
            let Some(data)=button["callback_data"].as_str() else{continue};
            let Some(text)=button["text"].as_str() else{continue};
            let style=match button["style"].as_str(){Some("danger")=>"danger",Some("primary")=>"primary",_=>"success"};
            buttons.push(serde_json::json!({"text":text,"callback_data":data,"style":style}));
        }
        if !buttons.is_empty(){
            blocks.push(serde_json::json!({"type":"buttons","buttons":buttons,"align":"center"}))
        }
    }
}

pub(crate) fn blocks(c:&Controls,text:&str)->serde_json::Value{
    use serde_json::{json,Value};
    let align=tr(c,"right","left");
    let mut out:Vec<Value>=vec![];
    let mut table:Vec<Value>=vec![];
    let mut recovery=false;
    let mut summary=false;
    let mut usage=false;
    fn flush(out:&mut Vec<Value>,table:&mut Vec<Value>){
        if !table.is_empty(){out.push(json!({"type":"table","cells":std::mem::take(table),"is_bordered":true,"is_compact":true}))}
    }
    for (i,line) in text.lines().enumerate(){
        if line.is_empty(){continue}
        if i==0 && line.starts_with("👋 "){out.push(json!({"type":"paragraph","text":line}));continue}
        if i==0 && line==tr(c,"📈 مصرف روز / ماه (MiB)","📈 Daily / monthly usage (MiB)"){
            out.push(json!({"type":"heading","size":3,"text":line}));
            table.push(json!([{"text":tr(c,"نام","Name"),"is_header":true,"align":align},
                {"text":tr(c,"روز","Day"),"is_header":true,"align":align},
                {"text":tr(c,"ماه","Month"),"is_header":true,"align":align}]));
            usage=true;continue
        }
        if usage{
            if let Some((name,value))=line.split_once(": "){
                if let Some((day,month))=value.split_once(" / "){
                    table.push(json!([{"text":name,"align":align},{"text":format!("\u{2066}{day}\u{2069}"),"align":align},
                        {"text":format!("\u{2066}{month}\u{2069}"),"align":align}]));
                    continue
                }
            }
            flush(&mut out,&mut table);usage=false;
        }
        if i==1 && line==tr(c,"📊 خلاصه وضعیت","📊 Status overview"){
            table.push(json!([{"text":line,"is_header":true,"colspan":2,"align":align}]));
            summary=true;continue
        }
        if line.starts_with(tr(c,"✅ رفع هشدارها (","✅ Resolved alerts (")){
            flush(&mut out,&mut table);
            table.push(json!([{"text":line,"is_header":true,"colspan":3,"align":align}]));
            table.push(json!([{"text":tr(c,"سرویس","Service"),"is_header":true,"align":align},
                {"text":tr(c,"وضعیت بازیابی","Recovery status"),"is_header":true,"align":align},
                {"text":tr(c,"زمان","Time"),"is_header":true,"align":align}]));
            recovery=true;summary=false;continue
        }
        let entry=line.strip_prefix("• ");
        if recovery{
            if let Some((content,time))=entry.and_then(|s|s.rsplit_once(" · ")){
                let (name,status)=content.split_once(": ").unwrap_or(("DARVAZEH",content));
                table.push(json!([{"text":name,"align":align},{"text":status,"align":align},{"text":time,"align":align}]));
                continue
            }
            flush(&mut out,&mut table);recovery=false;
        }
        let cells=if i==0||line.starts_with('/')||(!summary && line.starts_with("🕒 ")){None}
            else if let Some(item)=entry{item.split_once(": ").or_else(||item.split_once(" · "))
                .or_else(||item.split_once(" / ")).or_else(||item.split_once(' ')).or(Some(("DARVAZEH",item)))}
            else{line.split_once(": ")};
        if let Some((label,value))=cells{
            table.push(json!([{"text":label,"is_header":true,"align":align},{"text":value,"align":align}]));
        }else{
            flush(&mut out,&mut table);summary=false;
            if i==0||["📊 ","🔴 ","✅ ","🔵 "].iter().any(|p|line.starts_with(p)){
                out.push(json!({"type":"heading","size":if i==0{3}else{4},"text":line}));
            }else{out.push(json!({"type":"paragraph","text":command_bidi(c,line)}))}
        }
    }
    flush(&mut out,&mut table);
    json!({"blocks":out,"is_rtl":tr(c,"fa","en")=="fa","skip_entity_detection":true})
}

pub(super) fn command_bidi(c:&Controls,text:&str)->String{
    if c.bot_language=="en"{return text.to_owned()}
    text.split_inclusive(char::is_whitespace).map(|part|{
        let trimmed=part.trim_end_matches(char::is_whitespace);
        let suffix=&part[trimmed.len()..];
        if trimmed.starts_with('/') && trimmed.len()>1 && trimmed.is_ascii(){
            format!("\u{2066}{trimmed}\u{2069}{suffix}")
        }else{part.to_owned()}
    }).collect()
}

pub(super) fn digits(c:&Controls,s:&str)->String{
    if c.bot_language=="en"{return s.into()}
    s.chars().map(|ch|if ch.is_ascii_digit(){char::from_u32(0x6f0+ch as u32-48).unwrap()}else{ch}).collect()
}
pub(super) fn items(c:&Controls,n:usize)->String{
    if c.bot_language=="en"{format!("{n} item{}",if n==1{""}else{"s"})}
    else{digits(c,&format!("{n} مورد"))}
}


// Rich HTML uses real table cells. Each section owns its own table.
