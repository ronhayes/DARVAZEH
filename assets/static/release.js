"use strict";

const releaseSteps = [
  ["check","بررسی انتشار و سازگاری"],
  ["manifest","دریافت فهرست SHA256"],
  ["download","دانلود فایل اجرایی"],
  ["verify","تطبیق SHA256 فایل"],
  ["install","بررسی نسخه و جایگزینی فایل"],
  ["restart","راه‌اندازی مجدد و تأیید نسخه"]
];
const releaseUI = {next:0, info:null, job:null, timer:0, epoch:0, checking:false, message:""};
const releaseKey = "darvazeh-update-target";

function stopReleaseWatch(){
  clearTimeout(releaseUI.timer);
  Object.assign(releaseUI,{epoch:releaseUI.epoch+1,job:null,info:null,checking:false,next:0,message:""});
  $("#release-banner").hidden=true;
}

function updatePanel(){
  const card=netCard("به‌روزرسانی دروازه",h("div",{id:"release-body",class:"stack"}));
  drawRelease(card.querySelector("#release-body"));
  return card;
}

function drawRelease(body=$("#release-body")){
  const {job,info,checking,message}=releaseUI;
  const banner=$("#release-banner");
  const active=job && !job.error && job.phase!=="done";
  banner.hidden=!(active || info?.New || job?.error);
  const label=active ? `در حال نصب ${job.tag} · ${releaseSteps.find(([key])=>key===job.phase)?.[1]||"بررسی وضعیت"}` :
    job?.error ? "به‌روزرسانی کامل نشد" : `نسخهٔ تازهٔ دروازه ${info?.Tag||""} منتشر شد`;
  const title=banner.querySelector("strong");
  if(title.textContent!==label)title.textContent=label;
  banner.querySelector("button").onclick=()=>{
    if(view==="settings"){
      $(".control-nav button:last-child")?.click();
      $("#release-body")?.scrollIntoView({block:"center"});
    }else location.hash="#update";
  };
  if(!body)return;
  const check=netButton("بررسی نسخهٔ جدید",()=>checkReleaseNotice(true));
  check.disabled=!!active||checking;
  const install=info?.New && info.Install && !active && job?.phase!=="done" ?
    netButton("نصب و شروع مجدد",()=>startRelease(info.Tag),true):null;
  if(install)install.disabled=checking;
  fill(body,netRow(h("b",{},"نسخهٔ نصب‌شده: ",ltr(job?.phase==="done"?job.tag:S.version)),check),
    checking ? netNote("در حال بررسی انتشارها…") : message && netNote(message),
    info?.New && h("div",{class:"stack"},h("strong",{},"تغییرات نسخهٔ ",ltr(info.Tag)),
      h("div",{class:"release-notes",dir:"auto"},info.Notes||"توضیحی ثبت نشده است."),
      h("a",{href:info.URL,target:"_blank",rel:"noreferrer"},"مشاهده در GitHub ↗"),
      !info.Install && netNote("نصب از پنل در این محیط در دسترس نیست.")),
    job && releaseProgress(job),install,
    job?.phase==="done" && netButton("بارگذاری پنل تازه",()=>location.reload(),true));
}

function releaseProgress(job){
  const done=job.phase==="done";
  const step=done ? releaseSteps.length : Math.max(0,releaseSteps.findIndex(([id])=>id===job.phase));
  const download=job.phase==="download";
  const ratio=download && job.total ? Math.min(1,job.received/job.total) : null;
  const meter=h("progress",{max:download?1:releaseSteps.length,
    value:download?ratio:step,"aria-label":download?"پیشرفت دانلود":"مراحل تکمیل‌شده"});
  const mb=n=>fa(Math.round(n/1048576*10)/10);
  const status=done ? `نسخهٔ ${job.tag} فعال شد.` : job.error ||
    (job.disconnected?"در انتظار اتصال دوباره به پنل…":`مرحلهٔ ${fa(step+1)} از ${fa(releaseSteps.length)} · ${releaseSteps[step][1]}`);
  return h("section",{id:"release-progress"},
    h("b",{role:"status"},status),meter,
    download && h("small",{},ratio==null?`${mb(job.received)} مگابایت دریافت شد`:
      `${fa(Math.floor(100*ratio))}٪ · ${mb(job.received)} از ${mb(job.total)} مگابایت`),
    h("ol",{},releaseSteps.map(([id,name],i)=>{
      const state=i<step?"done":i>step?"pending":job.error?"error":"active";
      return h("li",{"data-phase":id,"data-state":state},name,
        h("small",{},({done:"✓ انجام شد",active:"در حال انجام",pending:"در انتظار",error:"ناموفق"})[state]));
    })));
}

async function checkReleaseNotice(manual=false){
  const ui=releaseUI;
  if(!ui.job){
    const server=S.update;
    let target="";
    try{target=sessionStorage.getItem(releaseKey);}catch{}
    if(server?.tag && !server.error)target=server.tag;
    if(target){
      watchRelease(target);
      return;
    }
    if(server?.error){ui.job=server; drawRelease();}
  }
  if(ui.checking || (ui.job && !ui.job.error && ui.job.phase!=="done") ||
    (!manual && (Date.now()<ui.next || document.hidden)))return;
  const epoch=ui.epoch;
  ui.checking=true;
  drawRelease();
  try{
    const info=await api("GET","release");
    if(ui.epoch!==epoch)return;
    if(ui.job?.phase==="done" && info.New)ui.job=null;
    ui.info=info;
    ui.message=!info.Tag?"مخزن انتشار تنظیم نشده است.":!info.New?"نسخهٔ جدیدتری منتشر نشده است.":"";
    ui.next=Date.now()+6*3600000;
  }catch{
    if(ui.epoch!==epoch)return;
    ui.message="ارتباط با مخزن انتشار برقرار نشد. دوباره امتحان کنید.";
    ui.next=Date.now()+3600000;
  }finally{
    if(ui.epoch===epoch){ui.checking=false;drawRelease();}
  }
}

async function startRelease(tag){
  if(!confirm(`نسخهٔ ${tag} نصب شود؟ اتصال‌های جاری قطع خواهند شد.`))return;
  const epoch=releaseUI.epoch;
  releaseUI.job={phase:"check",tag};
  drawRelease();
  try{
    await api("POST","release",{Tag:tag,Background:true});
    if(epoch===releaseUI.epoch)watchRelease(tag);
  }catch(e){
    if(epoch!==releaseUI.epoch)return;
    releaseUI.job.error=e.message;
    drawRelease();
  }
}

function watchRelease(tag){
  const ui=releaseUI,epoch=ui.epoch;
  ui.job={phase:"check",tag};
  try{sessionStorage.setItem(releaseKey,tag);}catch{}
  drawRelease();
  let missingSince=0;
  async function tick(){
    try{
      const state=await api("GET","release/status",undefined,AbortSignal.timeout?.(8000));
      if(epoch!==ui.epoch)return;
      if(state.version===tag){
        ui.job={tag,phase:"done"};
        ui.info=null;
        ui.message="";
      }else if(state.tag===tag && state.phase!=="idle"){
        ui.job=state;
        if(state.phase!=="restart")missingSince=0;
        else missingSince ||= Date.now();
      }else{
        missingSince ||= Date.now();
        ui.job.disconnected=true;
      }
    }catch{
      if(epoch!==ui.epoch)return;
      missingSince ||= Date.now();
      ui.job.disconnected=true;
    }
    if(missingSince && Date.now()-missingSince>60000 && ui.job.phase!=="done"){
      ui.job.error="فعال شدن نسخه تأیید نشد. وضعیت سرویس را روی سرور بررسی کنید.";
    }
    drawRelease();
    if(ui.job.error || ui.job.phase==="done"){
      try{sessionStorage.removeItem(releaseKey);}catch{}
      if(ui.job.error && !ui.info)checkReleaseNotice(true);
    }else ui.timer=setTimeout(tick,800);
  }
  tick();
}
