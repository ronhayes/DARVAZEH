"use strict";

function routeIcon(key){
  const paths={
    settings:"M3 6h4m4 0h10M3 18h10m4 0h4M9 3v6m6 6v6M3 12h12m4 0h2M17 9v6",
    history:"M5 4h14v16H5zM3 8h4m-4 8h4m3-8h6m-6 4h6m-6 4h4",
    lock:"M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3m-4 4v3",
    cert:"M12 16a7 7 0 1 0 0-14 7 7 0 1 0 0 14M8 15l-1 7 5-3 5 3-1-7M9 9l2 2 4-4",
    backup:"M4 8h16v13H4zM3 3h18v5H3zm6 10h6",
    update:"M4 10a8 8 0 1 1 1 7M4 4v6h6m2 6V8m-3 3 3-3 3 3",
    rules:"M9 5h12M9 12h12M9 19h12M3 5h1M3 12h1M3 19h1",
    paths:"M3 5h5c5 0 3 14 8 14h5m-4-4 4 4-4 4M3 19h4c2 0 3-2 4-4m2-6c1-2 2-4 4-4h4m-4-4 4 4-4 4",
    layers:"m12 2 10 5-10 5L2 7zM2 12l10 5 10-5M2 17l10 5 10-5",
    test:"M2 12h5l3-9 4 18 3-9h5",
    dns:"M2 12a10 10 0 1 0 20 0 10 10 0 1 0-20 0M2 12h20M12 2q-9 10 0 20 9-10 0-20",
    stats:"M3 3v18h18M8 16v-4M13 16V5M18 16V9"
  };
  return s("svg",{viewBox:"0 0 24 24",width:22,height:22,fill:"none",stroke:"currentColor",
    "stroke-width":1.7,"stroke-linecap":"round","stroke-linejoin":"round","aria-hidden":"true"},s("path",{d:paths[key]}));
}

function routeMetric(label,value){
  return h("div",{},h("small",{},label),h("b",{},value));
}

function serviceRoutes(){
  const rows=h("div",{class:"path-register"});
  let signature="";
  function refresh(){
    const enabled=S.services.filter(sv=>sv.enabled);
    const next=JSON.stringify(enabled.map(sv=>{
      const l=liveSvc(sv.id),x=liveExit(l.exit);
      return [sv,l,exitOf(l.exit)?.name,x.up,x.trace?.ip];
    }));
    if(signature===next)return;
    signature=next;
    fill(rows,enabled.length?enabled.map(sv=>{
      const l=liveSvc(sv.id),x=exitOf(l.exit);
      const mode=sv.priority?.length?sv.priority.map(routeName).join(" → "):sv.pin?i18n("ثابت","Pinned"):i18n("خودکار","Automatic");
      const result=netOutput();
      const test=netAction(i18n("بررسی مسیر","Check route"),result,async()=>{
        const d=await api("POST","routing/test",{Host:sv.domains[0],Port:443,Network:"tcp",Listener:selectedListener});
        return `${routeName(d.Target)} · ${d.DNS||"—"}`;
      });
      const stamp=t=>new Date(t).toLocaleString(LOCALE);
      return h("div",{class:"path-record"},
        h("div",{class:"path-brand"},serviceLogo(sv),h("div",{},h("bdi",{},sv.name),h("small",{},ltr(sv.domains[0])))),
        h("div",{class:"stack"},h("bdi",{dir:"ltr"},mode),h("span",{class:"path-link","data-ok":String(l.state==="ok")},l.reason||i18n("در حال بررسی","Checking")),
          l.last_failure?h("small",{},i18n("آخرین خطا: ","Last failure: ")+i18n(l.last_failure,l.last_failure.includes("پاسخ")?"No response":"Connection failed")):null,
          l.last_response?h("small",{},i18n("آخرین پاسخ: ","Last response: ")+routeName(l.last_response_exit)+" · "+stamp(l.last_response)):null),
        h("div",{class:"path-brand"},x?gatewayLogo(x.kind):null,h("div",{},h("bdi",{},x?.name||i18n("بدون مسیر","No route")),
          l.state==="ok"?measuredIP(l.exit):h("small",{},stateWord(sv.id,l.state)||i18n("نامشخص","Unknown")))),
        h("div",{class:"path-actions"},netButton(i18n("تنظیم اولویت","Set priority"),()=>openPriority(sv)),test,result,
          x&&liveExit(x.id).last_success?h("small",{},i18n("آخرین آزمون موفق: ","Last successful check: ")+stamp(liveExit(x.id).last_success)):null));
    }):netNote(i18n("سرویسی روشن نیست.","No services enabled.")));
  }
  refresh();
  return {node:netCard(i18n("مسیرهای فعال سرویس‌ها","Active service routes"),
    netNote(i18n("انتخاب سراسری سرویس‌ها پیش از اعمال قوانین پورت. تغییر اولویت از همین بخش بلافاصله ذخیره می‌شود.","Global service choices before port rules. Priority changes here are saved immediately.")),rows,
    netButton(i18n("مدیریت همهٔ سرویس‌ها","Manage all services"),()=>location.hash="#services")),refresh};
}

function batchTester(id,profile){
  const input=netText("","example.com\n1.1.1.1",4);
  const protocol=netSelect([["tcp","TCP"],["udp","UDP"]]);
  const port=netInput("443","","number");
  const output=netOutput();
  let serial=0;
  function invalidate(){serial++;run.disabled=false;output.replaceChildren();}
  const run=netButton(i18n("بررسی گروهی","Run batch test"),async()=>{
    const hosts=[...new Set(input.value.split(/\s+/).filter(Boolean))];
    if(!hosts.length || hosts.length>30 || !Number.isInteger(+port.value) || +port.value<1 || +port.value>65535){
      output.textContent=i18n("۱ تا ۳۰ مقصد و پورت بین ۱ و ۶۵۵۳۵ وارد کنید.","Enter 1\u201330 destinations and a port from 1 to 65535.");
      return;
    }
    const token=++serial;
    run.disabled=true;
    const progress=h("b");
    const list=h("div",{class:"batch-rows"});
    fill(output,progress,list);
    let changed=0,failed=0;
    for(const [i,host] of hosts.entries()){
      if(token!==serial || !output.isConnected)return;
      progress.textContent=i18n(`بررسی ${fa(i+1)} از ${fa(hosts.length)}`,`Checking ${fa(i+1)} of ${fa(hosts.length)}`);
      const q={Listener:id,Host:host,Network:protocol.value,Port:+port.value};
      const row=h("div",{},ltr(host));
      try{
        const [a,b]=await Promise.all([api("POST","routing/test",q),api("POST","routing/preview",{...q,Profile:profile})]);
        if(a.Target!==b.Target){changed++;row.className="changed";}
        row.append(h("span",{},i18n("فعلی: ","Current: "),routeName(a.Target)),h("b",{},i18n("پیشنهادی: ","Proposed: "),routeName(b.Target)),
          h("small",{},b.Index?i18n(`قانون ${fa(b.Index)} · `,`Rule ${fa(b.Index)} · `):"",b.Reason));
      }catch(e){failed++;row.append(h("span",{class:"bad"},e.message));}
      list.append(row);
    }
    if(token===serial){
      progress.textContent=i18n(`${fa(hosts.length)} مقصد · ${fa(changed)} تغییر خروجی · ${fa(failed)} خطا`,`${fa(hosts.length)} destinations · ${fa(changed)} exit changes · ${fa(failed)} errors`);
      run.disabled=false;
    }
  },true);
  const populate=netButton(i18n("درج سرویس‌های روشن","Insert enabled services"),()=>{
    input.value=S.services.filter(sv=>sv.enabled).map(sv=>sv.domains[0]).slice(0,30).join("\n");
    invalidate();
  });
  const node=netCard(i18n("آزمایش گروهی","Batch test"),netField(i18n("دامنه یا IP · حداکثر ۳۰ مقصد با DNS ذخیره‌شده","Domain or IP \u00b7 up to 30 destinations using saved DNS"),input),
    h("div",{class:"row2"},netField(i18n("شبکه","Network"),protocol),netField(i18n("پورت","Port"),port)),netRow(run,populate),output);
  node.oninput=invalidate;
  return {node,invalidate};
}

function routeMeters(id,initial){
  const body=h("div",{class:"route-meters"});
  const status=netOutput();
  let busy=false;
  function draw(data){
    const rules=(id?data.config.Extra.find(x=>x.ID===id)?.Profile:data.config.Main)?.Rules||[];
    const stats=data.traffic[id]||[];
    const max=Math.max(1,...stats.map(x=>x.Bytes));
    fill(body,rules.length?rules.map((r,i)=>{
      const m=stats[i]||{Connections:0,Bytes:0};
      return h("div",{},h("b",{},fa(i+1)+". "+r.Name),h("span",{},routeName(r.Target)),
        h("span",{},fa(m.Connections)+i18n(" اتصال"," connections")),h("span",{},fa(m.Bytes)+i18n(" بایت"," bytes")),
        h("progress",{max,value:m.Bytes,"aria-label":i18n("حجم نسبی ","Relative volume ")+r.Name}));
    }):netNote(i18n("هنوز قانونی برای این پورت ذخیره نشده است.","No saved rules for this port.")));
  }
  async function refresh(){
    if(busy)return;
    busy=true;
    try{draw(await api("GET","routing"));status.textContent=i18n("به‌روزرسانی: ","Updated: ")+new Date().toLocaleTimeString(LOCALE);}
    catch(e){status.textContent=e.message;}
    finally{busy=false;}
  }
  draw(initial);
  return {node:netCard(i18n("ترافیک قوانین ذخیره‌شده","Traffic by saved rule"),netNote(i18n("اتصال‌ها و حجم عبوری هر قانون از شروع برنامه، به تفکیک پورت. طول هر نوار نسبت به پرمصرف‌ترین قانون است.","Connections and volume per rule since startup. Bars are relative to the busiest rule on this port.")),
    body,netRow(netButton(i18n("تازه‌سازی","Refresh"),refresh),status)),refresh};
}

function ruleFiles(profile,redraw){
  const output=netOutput();
  const file=h("input",{type:"file",accept:".json,application/json",hidden:true});
  const download=netButton(i18n("دریافت JSON","Download JSON"),()=>{
    const link=h("a",{download:"darvazeh-rules.json",href:URL.createObjectURL(new Blob(
      [JSON.stringify(profile.Rules,null,2)],{type:"application/json"}))});
    link.click();
    setTimeout(()=>URL.revokeObjectURL(link.href),1000);
  });
  file.onchange=async()=>{
    const source=file.files[0];file.value="";
    if(!source)return;
    try{
      if(source.size>256*1024)throw Error(i18n("حجم فایل بیش از ۲۵۶ کیلوبایت است.","File exceeds 256 KB."));
      const items=JSON.parse(await source.text());
      const fields=["Name","Domains","IPs","Ports","Target","Network","Disabled","Torrent"];
      const invalid=r=>!r || typeof r!=="object" || !r.Name || !r.Target ||
        Object.entries(r).some(([key,v])=>!fields.includes(key)||typeof v!==(["Disabled","Torrent"].includes(key)?"boolean":"string")) ||
        !targets().some(([id])=>id===r.Target) || !["","tcp","udp"].includes(r.Network??"");
      if(!Array.isArray(items)||!items.length||items.length>300||items.some(invalid))
        throw Error(i18n("ساختار قوانین یا شناسهٔ خروجی معتبر نیست. حداکثر ۳۰۰ قانون مجاز است.","Invalid rules or exit ID. Maximum 300 rules."));
      if(!confirm(i18n(`${fa(items.length)} قانون به انتهای پیش‌نویس اضافه شود؟`,`Append ${fa(items.length)} rules to the draft?`)))return;
      profile.Rules.push(...items);
      redraw();
      output.textContent=i18n("قوانین به پیش‌نویس اضافه شدند. پیش از اعمال، مسیرها را بررسی کنید.","Rules added to draft. Check routes before applying.");
      output.dispatchEvent(new Event("rulesimported",{bubbles:true}));
    }catch(e){output.textContent=e instanceof SyntaxError?i18n("فایل JSON معتبر نیست.","Invalid JSON file."):e.message;}
  };
  return h("details",{class:"net-detail"},h("summary",{},i18n("ورود و خروج قوانین","Import and export rules")),
    netNote(i18n("فقط قوانین دستی همین پورت منتقل می‌شوند. فایل شامل رمزها، DNS و تنظیمات پروکسی نیست.","Only manual rules for this port are transferred. Passwords, DNS and proxy settings are excluded.")),
    netRow(download,netButton(i18n("افزودن از فایل","Add from file"),()=>file.click()),file),output);
}
