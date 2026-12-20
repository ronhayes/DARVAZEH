"use strict";

const releaseSteps = [
  ["check",i18n("بررسی انتشار و سازگاری","Check release compatibility")],
  ["manifest",i18n("دریافت فهرست SHA256","Fetch SHA256 manifest")],
  ["download",i18n("دانلود فایل اجرایی","Download binary")],
  ["verify",i18n("تطبیق SHA256 فایل","Verify SHA256")],
  ["install",i18n("بررسی و آماده‌سازی نسخهٔ دانلودشده","Prepare downloaded version")],
  ["restart",i18n("راه‌اندازی مجدد و تأیید نسخه","Restart and verify version")]
];
const releaseUI = {next:0, info:null, job:null, timer:0, epoch:0, checking:false, message:""};
const releaseKey = "darvazeh-update-target";

function stopReleaseWatch(){
  clearTimeout(releaseUI.timer);
  Object.assign(releaseUI,{epoch:releaseUI.epoch+1,job:null,info:null,checking:false,next:0,message:""});
  $("#release-banner").hidden=true;
}

function updatePanel(){
  const card=netCard(i18n("به‌روزرسانی دروازه","Update DARVAZEH"),h("div",{id:"release-body",class:"stack"}));
  drawRelease(card.querySelector("#release-body"));
  return card;
}

function drawRelease(body=$("#release-body")){
  const {job,info,checking,message}=releaseUI;
  const banner=$("#release-banner");
  const active=job && !job.error && job.phase!=="done";
  banner.hidden=!(active || info?.New || job?.error);
  const label=active ? i18n(`در حال نصب ${job.tag} · ${releaseSteps.find(([key])=>key===job.phase)?.[1]||"بررسی وضعیت"}`,`Installing ${job.tag} · ${releaseSteps.find(([key])=>key===job.phase)?.[1]||"Checking status"}`) :
    job?.error ? i18n("به‌روزرسانی کامل نشد","Update failed") : i18n(`نسخهٔ تازهٔ دروازه ${info?.Tag||""} منتشر شد`,`DARVAZEH ${info?.Tag||""} is available`);
  const title=banner.querySelector("strong");
  if(title.textContent!==label)title.textContent=label;
  banner.querySelector("button").onclick=()=>{
    if(view==="settings"){
      $(".control-nav button:last-child")?.click();
      $("#release-body")?.scrollIntoView({block:"center"});
    }else location.hash="#update";
  };
  if(!body)return;
  const check=netButton(i18n("بررسی نسخهٔ جدید","Check for updates"),()=>checkReleaseNotice(true));
  check.disabled=!!active||checking;
  const install=info?.New && info.Install && !active && job?.phase!=="done" ?
    netButton(i18n("نصب و شروع مجدد","Install and restart"),()=>startRelease(info.Tag),true):null;
  if(install)install.disabled=checking;
  fill(body,netRow(h("b",{},i18n("نسخهٔ نصب‌شده: ","Installed version: "),ltr(job?.phase==="done"?job.tag:S.version)),check),
    checking ? netNote(i18n("در حال بررسی انتشارها…","Checking releases\u2026")) : message && netNote(message),
    info?.New && h("div",{class:"stack"},h("strong",{},i18n("تغییرات نسخهٔ ","Changes in "),ltr(info.Tag)),
      h("div",{class:"release-notes",dir:"auto"},info.Notes||i18n("توضیحی ثبت نشده است.","No release notes.")),
      h("a",{href:info.URL,target:"_blank",rel:"noreferrer"},i18n("مشاهده در GitHub ↗","View on GitHub \u2197")),
      !info.Install && netNote(i18n("نصب از پنل در این محیط در دسترس نیست.","Panel installation unavailable in this environment."))),
    job && releaseProgress(job),install,
    job?.phase==="done" && netButton(i18n("بارگذاری پنل تازه","Reload panel"),()=>location.reload(),true));
}

function releaseProgress(job){
  const done=job.phase==="done";
  const step=done ? releaseSteps.length : Math.max(0,releaseSteps.findIndex(([id])=>id===job.phase));
  const download=job.phase==="download";
  const ratio=download && job.total ? Math.min(1,job.received/job.total) : null;
  const meter=h("progress",{max:download?1:releaseSteps.length,
    value:download?ratio:step,"aria-label":download?i18n("پیشرفت دانلود","Download progress"):i18n("مراحل تکمیل‌شده","Completed steps")});
  const mb=n=>fa(Math.round(n/1048576*10)/10);
  const status=done ? i18n(`نسخهٔ ${job.tag} فعال شد.`,`Version ${job.tag} is active.`) : job.error || (job.guard==="restoring"?i18n("در حال بازگردانی نسخهٔ قبلی…","Restoring previous version\u2026"):"") ||
    (job.disconnected?i18n("در انتظار اتصال دوباره به پنل…","Waiting for the panel to reconnect\u2026"):i18n(`مرحلهٔ ${fa(step+1)} از ${fa(releaseSteps.length)} · ${releaseSteps[step][1]}`,`Step ${fa(step+1)} of ${fa(releaseSteps.length)} · ${releaseSteps[step][1]}`));
  return h("section",{id:"release-progress"},
    h("b",{role:"status"},status),meter,
    download && h("small",{},ratio==null?i18n(`${mb(job.received)} مگابایت دریافت شد`,`${mb(job.received)} MB downloaded`):
      i18n(`${fa(Math.floor(100*ratio))}٪ · ${mb(job.received)} از ${mb(job.total)} مگابایت`,`${fa(Math.floor(100*ratio))}% · ${mb(job.received)} of ${mb(job.total)} MB`)),
    h("ol",{},releaseSteps.map(([id,name],i)=>{
      const state=i<step?"done":i>step?"pending":job.error?"error":"active";
      return h("li",{"data-phase":id,"data-state":state},name,
        h("small",{},({done:i18n("✓ انجام شد","\u2713 Done"),active:i18n("در حال انجام","In progress"),pending:i18n("در انتظار","Pending"),error:i18n("ناموفق","Failed")})[state]));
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
    ui.message=!info.Tag?i18n("مخزن انتشار تنظیم نشده است.","Release repository not configured."):!info.New?i18n("نسخهٔ جدیدتری منتشر نشده است.","You have the latest version."):"";
    ui.next=Date.now()+6*3600000;
  }catch{
    if(ui.epoch!==epoch)return;
    ui.message=i18n("ارتباط با مخزن انتشار برقرار نشد. دوباره امتحان کنید.","Cannot reach the release repository. Try again.");
    ui.next=Date.now()+3600000;
  }finally{
    if(ui.epoch===epoch){ui.checking=false;drawRelease();}
  }
}

async function startRelease(tag){
  if(!confirm(i18n(`نسخهٔ ${tag} نصب شود؟ اتصال‌های جاری قطع خواهند شد.`,`Install ${tag}? Current connections will close.`)))return;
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
      if(state.version===tag && !state.guard){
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
      ui.job.error=i18n("فعال شدن نسخه تأیید نشد. وضعیت سرویس را روی سرور بررسی کنید.","Version activation could not be verified. Check the service on the server.");
    }
    drawRelease();
    if(ui.job.error || ui.job.phase==="done"){
      try{sessionStorage.removeItem(releaseKey);}catch{}
      if(ui.job.error && !ui.info)checkReleaseNotice(true);
    }else ui.timer=setTimeout(tick,800);
  }
  tick();
}
