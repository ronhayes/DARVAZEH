"use strict";

const activeIssues=new Map(), pastIssues=[];
function updateIssues(){
  const banner=$("#issues"),list=$("#issue-list"),toggle=$("button",banner);
  const next=new Map(),now=Date.now();
  function add(id,title,description,link,at,urgent=true){
    const start=activeIssues.get(id)?.start||Date.parse(at)||now;
    next.set(id,{start,title,description,link,urgent,at:Date.parse(at)||now});
  }
  for(const x of S.exits.filter(x=>x.enabled)){
    const e=liveExit(x.id);
    if(!e.up&&(e.checked_at||e.err&&!e.checking)){
      add("exit:"+x.id,x.name,/DNS|lookup/i.test(e.err||"")?
        i18n("پاسخ DNS دریافت نشد. تنظیمات DNS و تونل را بررسی کنید.","DNS failed. Check the resolver and tunnel settings."):
        i18n("خروجی در دسترس نیست. اتصال و تنظیمات آن را بررسی کنید.","Exit unavailable. Check connectivity and exit settings."),"#dashboard",e.checked_at);
    }
    for(const [id,r] of Object.entries(e.results||{})){
      const sv=S.services.find(s=>s.id===id&&s.enabled);
      if(!sv||r.state!=="error"||!e.up)continue;
      const dns=/DNS|lookup/i.test(r.detail||"");
      if(!dns&&!r.detail?.includes("پاسخ اولیه"))continue;
      add("reply:"+x.id+":"+id,sv.name+" · "+x.name,dns?
        i18n("DNS پاسخ نداد. مسیر حل نام را بررسی کنید.","DNS failed. Check the resolver route."):
        i18n("پاسخ اولیه نرسید. خروجی جایگزین را بررسی کنید.","No initial response. Check the next exit."),"#tests",r.at,false);
    }
  }
  for(const sv of S.services.filter(s=>s.enabled)){
    const l=liveSvc(sv.id);
    if(l.state!=="down"||!S.live.last_run||S.live.running&&!activeIssues.has("svc:"+sv.id))continue;
    const mode=sv.pin?i18n("ثابت","Pinned"):sv.priority?.length?i18n("اولویت دستی","Priority"):i18n("خودکار","Automatic");
    add("svc:"+sv.id,sv.name+" · "+mode,i18n("مسیر سالم پیدا نشد. خروجی‌های مجاز را بررسی کنید.","No healthy route. Review allowed exits."),"#routing",S.live.last_run);
  }
  const c=S.certificate;
  if(c?.error||c?.expires&&c.expires*1000-now<14*86400000)
    add("tls","SSL / TLS",c.error?i18n("گواهی فعال نشد. DNS و پورت ۸۰ را بررسی کنید.","Certificate activation failed. Check DNS and port 80."):i18n("گواهی به‌زودی منقضی می‌شود. تمدید را بررسی کنید.","Certificate expires soon. Check renewal."),"#ssl");
  if(S.update?.error)add("update",i18n("به‌روزرسانی","Update"),i18n("نصب ناموفق بود. گزارش را بررسی کنید.","Installation failed. Review update status."),"#update");
  for(const [id,issue] of activeIssues){
    if(!next.has(id))pastIssues.unshift({...issue,end:now});
  }
  pastIssues.length=Math.min(pastIssues.length,50);
  activeIssues.clear();
  next.forEach((v,k)=>activeIssues.set(k,v));
  banner.hidden=!next.size;
  if(!next.size){list.hidden=true;list.replaceChildren();}
  $("strong",banner).textContent=i18n(`${fa(next.size)} مشکل فعال`,`${fa(next.size)} active issues`);
  toggle.textContent=i18n("بررسی مشکلات","Review issues");
  toggle.setAttribute("aria-expanded",String(!list.hidden));
  const draw=()=>{
    if(list.hidden)return;
    fill(list,...Array.from(activeIssues.values(),issueRow),
      netRow(netButton(i18n("بررسی مجدد مسیرها","Recheck routes"),()=>$("#check-now").click()),
        h("a",{href:"#history"},i18n("تاریخچه","History"))));
  };
  toggle.onclick=()=>{list.hidden=!list.hidden;toggle.setAttribute("aria-expanded",String(!list.hidden));draw();};
  if(!list.contains(document.activeElement))draw();
}
function issueRow(item){
  const stamp=t=>new Date(t).toLocaleString(LOCALE);
  const severity=item.end?i18n("رفع شد","Resolved"):item.urgent?i18n("خطا","Error"):i18n("هشدار","Warning");
  return h("article",{},h("a",{href:item.link},severity+" · ",h("bdi",{},item.title)),
    netNote(item.description),h("small",{},i18n("شروع: ","Started: ")+stamp(item.start),
      item.end?i18n(" · پایان: "," · Ended: ")+stamp(item.end):i18n(" · بررسی: "," · Checked: ")+stamp(item.at)));
}
function certificateError(message){
  const hints={
    "Invalid domain":"نام دامنه معتبر نیست.",
    "HTTPS required":"ابتدا HTTPS پنل را فعال کنید.",
    "DNS unavailable":"پاسخ DNS دریافت نشد.",
    "Public DNS required":"دامنه باید به نشانی عمومی سرور اشاره کند.",
    "Certificate request in progress":"درخواست دیگری در حال اجراست.",
    "Certbot unavailable":"Certbot در دسترس نیست.",
    "ACME validation failed":"تأیید مالکیت ناموفق بود. دامنه و دسترسی به پورت ۸۰ را بررسی کنید.",
    "Certificate validation failed":"اعتبار گواهی یا تطابق کلید تأیید نشد.",
    "Certificate request timed out":"زمان درخواست گواهی تمام شد.",
    "Certificate storage unavailable":"ذخیرهٔ گواهی ممکن نیست."
  };
  if(message==="TCP 80 unavailable")return i18n("پورت ۸۰ آزاد نیست. سرویس استفاده‌کننده را بررسی کنید و پس از آزاد شدن پورت دوباره تلاش کنید.","TCP 80 is busy. Check which service owns it and retry when the port is free.");
  return i18n(hints[message]||message,message);
}
function certificatePanel(){
  const c=S.certificate||{};
  const domain=netInput(c.domain||"","panel.example.org"),out=netOutput(),status=netOutput();
  const draft=netOutput();
  const sync=()=>{
    const dirty=domain.value.trim().toLowerCase()!==(S.certificate?.domain||"");
    draft.dataset.dirty=String(dirty);
    draft.textContent=dirty?i18n("دامنهٔ جدید هنوز فعال نشده است.","New domain not activated yet."):"";
  };
  domain.oninput=sync;
  const describe=state=>{
    const end=state.expires?new Date(state.expires*1000).toLocaleDateString(LOCALE):"—";
    status.textContent=state.domain?`${state.domain} · ${i18n("انقضا","Expires")}: ${end} · ${i18n("تمدید خودکار","Auto-renewal")}`:
      state.https?i18n("گواهی محلی پنل","Local panel certificate"):i18n("HTTPS خاموش است","HTTPS is off");
    if(state.error)status.textContent+=" · "+certificateError(state.error);
    sync();
  };
  describe(c);
  const action=staging=>netAction(staging?i18n("آزمون مالکیت","Test ownership"):i18n("دریافت یا تمدید گواهی","Issue or renew certificate"),out,async()=>{
    if(!staging&&!confirm(i18n("شرایط Let’s Encrypt را می‌پذیرید؟ ثبت بدون ایمیل انجام می‌شود.","Accept Let's Encrypt terms and register without email?")))return i18n("لغو شد","Cancelled");
    const state=await api("POST","certificate",{domain:domain.value.trim(),staging})
      .catch(e=>{throw Error(certificateError(e.message));});
    S.certificate=state;describe(state);
    return staging?i18n("اعتبارسنجی موفق بود؛ گواهی تغییری نکرد.","Validation passed. Certificate unchanged."):i18n("گواهی فعال شد.","Certificate activated.");
  },!staging);
  const card=netCard(i18n("گواهی SSL","SSL certificate"),status,
    netNote(i18n("دامنه را به سرور وصل کنید. پورت ۸۰ باید آزاد و از اینترنت قابل دسترس باشد. سرویس دیگری متوقف نمی‌شود. تمدید در ۳۰ روز پایانی بررسی می‌شود.","Point the domain to this server. TCP port 80 must be free and publicly reachable. Other services stay running. Renewal checks begin 30 days before expiry.")),
    !c.available?netNote(i18n("برای صدور گواهی، Certbot و OpenSSL در /usr/bin لازم‌اند.","Issuance requires Certbot and OpenSSL in /usr/bin.")):null,
    netField(i18n("دامنهٔ پنل","Panel domain"),domain),draft,
    h("a",{href:"https://letsencrypt.org/repository/",rel:"noreferrer",target:"_blank"},"Let’s Encrypt · "+i18n("شرایط","Terms")),
    netRow(action(true),action(false)),out);
  card.classList.add("certificate-panel");
  card.refreshLive=()=>describe(S.certificate||{});
  return card;
}
