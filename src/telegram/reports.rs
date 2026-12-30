use super::{alert_text,tr,Controls};
use std::collections::{HashSet,BTreeSet};

pub(super) fn changes(old:&HashSet<String>,new:&HashSet<String>)->String{
    new.difference(old).map(|s|format!("⚠️ {s}"))
        .chain(old.difference(new).map(|s|format!("✅ رفع هشدار: {s}")))
        .collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join("\n")
}

pub(crate) fn urgent(s:&str)->bool{
    s.lines().any(|line|!line.starts_with("✅") && !line.ends_with(" recovered") &&
        ["پنج تلاش","همهٔ مسیرها قطع‌اند","TLS:","پشتیبان","backup delivery"]
        .iter().any(|part|line.contains(part)))
}

fn category(s:&str)->usize{
    if s.starts_with("✅") || s.ends_with(" recovered") || s.ends_with(" · آنلاین"){1}
    else if urgent(s) || s.starts_with("⚠") || s.contains("ناموفق") || s.contains(" down (") || s.contains(" · قطع"){0}
    else{2}
}

// Input is the existing notification stream, never raw provider errors or credentials.
pub(crate) fn timed_digest(c:&Controls,batch:&[String],time:&str,times:&[String],names:Option<&super::names::Names<'_>>)->Vec<String>{
    let mut groups:[Vec<String>;3]=Default::default();
    let mut seen=HashSet::new();
    for (i,line) in batch.iter().enumerate().flat_map(|(i,s)|s.lines().map(move |l|(i,l.trim()))).filter(|(_,s)|!s.is_empty()){
        if !seen.insert(line){continue}
        let line_text=line.trim_start_matches("DARVAZEH: ").trim_start_matches("⚠️ ")
            .trim_start_matches("✅ رفع هشدار: ");
        let localized=names.map_or_else(||alert_text(c,line_text),|n|n.alert(c,line_text));
        let row=if category(line)==1{
            let (name,reason)=localized.split_once(": ").or_else(||localized.split_once(" / ")).or_else(||localized.split_once(" · ")).unwrap_or(("DARVAZEH",&localized));
            let stamp=super::display::digits(c,times.get(i).map(String::as_str).unwrap_or(time));
            if line.ends_with(" recovered") || line.ends_with(" · آنلاین"){
                format!("{name}: {reason} · {stamp}")
            }else{
                format!("{name}: {} · {reason} · {stamp}",tr(c,"رفع شد","Resolved"))
            }
        }else{localized};
        groups[category(line)].push(row);
    }
    let total=seen.len();
    if total==0{return vec![]}
    let titles=[tr(c,"🔴 خطا و هشدار","🔴 Errors and warnings"),tr(c,"✅ رفع هشدارها","✅ Resolved alerts"),tr(c,"🔵 تغییرات","🔵 Updates")];
    let header=format!("{} · {total}\n🕒 {time} UTC",tr(c,"گزارش دروازه","DARVAZEH report"));
    let mut parts=vec![];
    let mut body=String::new();
    for (i,items) in groups.iter().enumerate(){
        let heading=format!("\n{} ({})",titles[i],super::display::items(c,items.len()));
        if items.is_empty(){continue}
        let mut first=true;
        for item in items{
            // A single unusually long item may span multiple sections; never cut UTF-8.
            let mut rest=item.as_str();
            while !rest.is_empty(){
                let end=rest.char_indices().nth(1500).map_or(rest.len(),|(n,_)|n);
                let row=format!("\n• {}",&rest[..end]);
                if body.encode_utf16().count()+heading.encode_utf16().count()+row.encode_utf16().count()>3700{
                    parts.push(std::mem::take(&mut body));
                    first=true;
                }
                if first{body.push_str(&heading);first=false}
                body.push_str(&row);
                rest=&rest[end..];
            }
        }
    }
    parts.push(body);
    let n=parts.len();
    parts.into_iter().enumerate().map(|(i,body)|{
        let number=if n>1{format!(" · {}/{n}",i+1)}else{String::new()};
        format!("{header}{number}{body}")
    }).collect()
}
