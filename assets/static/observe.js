"use strict";

function volume(bytes){
  const units=["B","KiB","MiB","GiB","TiB","PiB"];
  let i=0;
  while(bytes>=1024 && i<units.length-1){bytes/=1024;i++;}
  return Number(bytes.toFixed(2))+" "+units[i];
}

function resourcePanel(data={},dashboard=false){
  const usage=(id,title,pair)=>instrument(id,title,pair?.[1]?100*pair[0]/pair[1]:null,
    pair?.[1]?ltr(volume(pair[0])+" / "+volume(pair[1])):i18n("داده‌ای موجود نیست","No data"));
  return h("section",{class:"resource-panel","aria-label":dashboard?i18n("منابع سرور و دسترسی","Server resources and availability"):i18n("منابع سرور","Server resources")},
    h("div",{class:dashboard?"instruments dashboard-dials":"instruments"},
      instrument("cpu",i18n("پردازنده","CPU"),data.cpu,data.cpu==null?i18n("در حال نمونه‌گیری…","Sampling\u2026"):i18n("میانگین ۳ ثانیهٔ اخیر","3-second average")),
      usage("memory",i18n("حافظه","Memory"),data.memory),usage("disk",i18n("دیسک سیستم","System disk"),data.disk),
      dashboard&&gaugeCard()),
    h("div",{class:"resource-foot"},h("small",{class:"observe-status"},
      data.save_error?i18n("ذخیرهٔ تاریخچه ناموفق بود؛ فضای دیسک را بررسی کنید.","History could not be saved. Check disk space."):data.now?i18n("آخرین دریافت · ","Last update \u00b7 ")+new Date(data.now*1000).toLocaleTimeString(LOCALE):""),
      dashboard?h("a",{href:"#observe"},i18n("دیده‌بان ←","Live monitor \u2192")):null));
}

function usageSeries(data,period,exit){
  const hour=Math.floor(data.now/3600);
  const length={hour:24,day:30,month:12}[period];
  return Array.from({length},(_,i)=>{
    const offset=i-length+1;
    const date=new Date(hour*3600000);
    let buckets=[];
    if(period==="month"){
      date.setUTCDate(1);
      date.setUTCMonth(date.getUTCMonth()+offset);
      buckets=[data.months[date.getUTCFullYear()*100+date.getUTCMonth()+1]];
    }else if(period==="day"){
      date.setUTCDate(date.getUTCDate()+offset);
      const start=(Math.floor(hour/24)+offset)*24;
      buckets=Array.from({length:24},(_,k)=>data.hours[start+k]);
    }else{
      date.setUTCHours(date.getUTCHours()+offset);
      buckets=[data.hours[hour+offset]];
    }
    let up=0,down=0;
    for(const bucket of buckets){
      for(const [id,pair] of Object.entries(bucket||{})){
        if(!exit || id===exit){up+=pair[0];down+=pair[1];}
      }
    }
    const stamp=date.toISOString();
    const label=period==="month"?stamp.slice(0,7):period==="day"?stamp.slice(5,10):stamp.slice(11,16);
    return {label,up,down};
  });
}

function usageChart(data,period,exit,selected,onSelect){
  const series=usageSeries(data,period,exit);
  const max=Math.max(1,...series.map(x=>x.up+x.down));
  const summary=h("div",{class:"usage-summary"});
  const graph=h("div",{class:"usage-bars",dir:"ltr"});
  const detail=h("div",{class:"usage-detail",role:"status"});
  const sum=k=>series.reduce((n,x)=>n+x[k],0);
  fill(summary,routeMetric(i18n("دریافت ↓","Download \u2193"),ltr(volume(sum("down")))),routeMetric(i18n("ارسال ↑","Upload \u2191"),ltr(volume(sum("up")))),
    routeMetric(i18n("کل دوره","Total"),ltr(volume(sum("down")+sum("up")))));
  function select(i){
    const point=series[i];
    [...graph.children].forEach((b,k)=>b.setAttribute("aria-pressed",String(k===i)));
    fill(detail,ltr(point.label+" UTC"),i18n(" · دریافت "," \u00b7 Download "),ltr(volume(point.down)),i18n(" · ارسال "," \u00b7 Upload "),ltr(volume(point.up)));
    onSelect(i);
  }
  series.forEach((x,i)=>{
    const label=i18n(`${x.label} · دریافت ${volume(x.down)} · ارسال ${volume(x.up)}`,`${x.label} · Download ${volume(x.down)} · Upload ${volume(x.up)}`);
    graph.append(h("button",{type:"button",title:label,"aria-label":label,onclick:()=>select(i)},
      h("i",{style:`height:${100*x.up/max}%`}),h("i",{style:`height:${100*x.down/max}%`})));
  });
  select(Math.min(selected??series.length-1,series.length-1));
  const ticks=[0,.25,.5,.75,1].map(t=>ltr(series[Math.round(t*(series.length-1))].label));
  const scale=h("div",{class:"usage-scale",dir:"ltr"},[1,.75,.5,.25,0].map(t=>ltr(volume(max*t))));
  return h("div",{class:"usage-plot"},summary,
    h("div",{class:"usage-grid",dir:"ltr"},sum("up")+sum("down")?scale:null,graph,
      h("div",{class:"usage-axis"},ticks),
      sum("up")+sum("down")?null:h("span",{class:"usage-empty",dir:"rtl"},i18n("در این بازه ترافیکی ثبت نشده است.","No traffic recorded in this period."))),detail);
}

function diagnosticTool(){
  const host=netInput("","example.com"),port=netInput("443","","number");
  const net=netSelect([["tcp","TCP"],["udp","UDP"]]);
  const result=netOutput();
  port.min=1;port.max=65535;
  const run=netAction(i18n("عیب‌یابی مقصد","Diagnose destination"),result,async()=>{
    const q={Host:host.value.trim(),Port:Number(port.value),Network:net.value,Listener:""};
    if(!q.Host||!Number.isInteger(q.Port)||q.Port<1||q.Port>65535)throw Error(i18n("دامنه یا IP و پورت معتبر وارد کنید.","Enter a valid host and port."));
    const [dns,route]=await Promise.allSettled([api("POST","dns/test",q),api("POST","routing/test",q)]);
    const rows=h("div",{class:"diagnosis"});
    function item(title,detail,warning=false){
      rows.append(h("div",{class:warning?"attention":""},h("b",{},title),netNote(detail)));
    }
    if(dns.status==="rejected")item(i18n("خطای DNS","DNS error"),dns.reason.message+i18n(" · نشانی مقصد و پاسخ سرور DNS را در روتینگ بررسی کنید."," \u00b7 Check the destination and DNS response in Routing."),true);
    else item(i18n("پاسخ DNS · ","DNS response \u00b7 ")+dns.value.resolver,dns.value.addresses.join(" · "));
    if(route.status==="rejected"){
      item(i18n("مسیر پیدا نشد","No route"),route.reason.message+i18n(" · خانوادهٔ IP و خروجی پیش‌فرض را بررسی کنید."," \u00b7 Check the IP family and default exit."),true);
      return rows;
    }
    const d=route.value;
    item(i18n("تصمیم مسیر · ","Routing decision \u00b7 ")+routeName(d.Target),d.Reason+(d.Index?i18n(" · قانون "," \u00b7 Rule ")+fa(d.Index):""));
    if(d.Target==="block"){
      const help={protection:i18n("مقصد محلی یا خصوصی است. فقط برای مقصد مورد اعتماد استثنای محدود بسازید.","Local or private destination. Add a narrow exception only for a trusted address."),
        deny:i18n("اولین قانون منطبق مسدودکننده است. ترتیب و شرط‌های آن را بررسی کنید.","The first matching rule blocks access. Check its order and conditions."),
        selection:i18n("هیچ خروجی مجاز سالم نیست. جدول آزمون این سرویس را بررسی کنید.","No healthy approved exits. Check this service\u2019s test results."),
        udp:i18n("برای UDP از مسیر مستقیم، WARP یا WireGuard استفاده کنید.","Use direct routing, WARP or WireGuard for UDP.")};
      item(i18n("اتصال مسدود است","Connection blocked"),help[d.Stage]||i18n("خروجی دسته و مسیر پیش‌فرض پورت را بررسی کنید.","Check category and default routes."),true);
    }else if(d.Target!=="direct"){
      const live=liveExit(d.Target);
      if(!live.up)item(i18n("گذرگاه آماده نیست","Exit unavailable"),live.err||i18n("آزمون فوری را اجرا کنید و وضعیت گذرگاه را ببینید.","Run Test now and check exit status."),true);
      else item(i18n("آخرین آزمون گذرگاه","Last exit test"),i18n(`${live.trace?.ip||"—"} · ${fa(live.trace?.ms||0)} میلی‌ثانیه`,`${live.trace?.ip||"—"} · ${fa(live.trace?.ms||0)} ms`));
      const domain=q.Host.toLowerCase().replace(/\.$/,"");
      for(const svc of S.services.filter(x=>x.enabled&&x.domains.some(d=>domain===d||domain.endsWith("."+d)))){
        const answer=live.results?.[svc.id];
        const help={geo:i18n("خروجی مجاز در کشور دیگری را بررسی کنید.","Check an approved exit in another country."),challenge:i18n("ارائه‌دهنده درخواست را محدود کرده است؛ پاسخ سایت را بررسی کنید.","Provider restriction. Inspect the site response."),
          error:i18n("پاسخ معتبر دریافت نشد؛ آزمون فوری را تکرار کنید.","Invalid response. Run the test again."),ok:i18n("آخرین آزمون سرویس موفق بوده است.","Last service test passed.")};
        item(svc.name+" · "+(stateWord(svc.id,answer?.state)||i18n("بدون آزمون","Not tested")),
          help[answer?.state]||i18n("نتیجه‌ای برای این سرویس و خروجی ثبت نشده است.","No result for this service and exit."),answer?.state!=="ok");
      }
    }
    return rows;
  },true);
  return netCard(i18n("عیب‌یابی مسیر","Route diagnostics"),netNote(i18n("پروکسی اصلی · DNS و قوانین فعلی با آخرین آزمون گذرگاه و سرویس مقایسه می‌شوند. این بررسی خودش به سایت درخواست نمی‌فرستد.","Main proxy \u00b7 Compares DNS and current rules with the latest exit and service tests without contacting the site.")),
    netField(i18n("دامنه یا IP","Domain or IP"),host),h("div",{class:"row2"},netField(i18n("پورت","Port"),port),netField(i18n("شبکه","Network"),net)),netRow(run),result);
}

function viewObserve(){
  const exits=S.exits.map(x=>[x.id,x.name]);
  const clock=sec=>new Date(sec*1000).toLocaleString(LOCALE);
  const resources=h("div",{class:"observe-head"},resourcePanel(S.resources));
  const chart=h("div"),ipRows=h("div",{class:"observe-list"}),flows=h("div",{class:"observe-list"});
  const msg=netOutput(),flowCount=h("b"),quality=h("div",{class:"observe-list"});
  let data,busy=false,selected;
  const period=netSelect([["hour",i18n("۲۴ ساعت","24 hours")],["day",i18n("۳۰ روز","30 days")],["month",i18n("۱۲ ماه","12 months")]],"hour",()=>{selected=null;plot();});
  const source=netSelect([["",i18n("همهٔ مسیرها","All routes")],["direct",i18n("مستقیم","Direct")],...exits],"",plot);
  const ipExit=netSelect([["",i18n("همهٔ گذرگاه‌ها","All exits")],...exits],"",showIPs);
  const query=netInput("",i18n("جست‌وجوی مقصد","Search destinations"));
  const flowExit=netSelect([["",i18n("همهٔ مسیرها","All routes")],["direct",i18n("مستقیم","Direct")],...exits],"",showFlows);
  const rates=h("div",{class:"usage-summary live-rates"});
  const samples=[];
  function trend(label,value,index){
    const values=samples.map(row=>row[index]);
    const max=Math.max(1,...values);
    const points=values.map((v,i)=>`${(30-values.length+i)*4},${28-26*v/max}`).join(" ");
    const metric=routeMetric(label,value);
    metric.append(s("svg",{viewBox:"0 0 116 32",preserveAspectRatio:"none","aria-hidden":"true"},
      s("polyline",{points,fill:"none",stroke:"currentColor","stroke-width":2,"vector-effect":"non-scaling-stroke"})));
    return metric;
  }
  let previous;
  query.oninput=showFlows;
  const speedExit=netSelect(exits.filter(([id])=>exitOf(id).enabled));
  const speedOut=netOutput(),smartOut=netOutput();
  const speed=netAction(i18n("شروع آزمون سرعت","Start speed test"),speedOut,async()=>{
    if(!speedExit.value)throw Error(i18n("گذرگاهی انتخاب نشده است.","Select an exit."));
    const id=speedExit.value;
    const r=await api("POST","speed",{exit:id});
    await refresh(false);
    return routeName(id)+" · "+speedLabel(r);
  },true);
  const smart=netAction("",smartOut,async()=>{
    const enabled=!S.settings.smart;
    await api("POST","smart",{enabled});
    await refresh(false);
    return enabled?i18n("انتخاب هوشمند فعال شد.","Smart routing enabled."):i18n("انتخاب هوشمند خاموش شد.","Smart routing disabled.");
  });
  const page=controlPage(i18n("دیده‌بان","Live monitor"),h("div",{class:"stack"},rates,resources),[
    [i18n("مصرف ترافیک","Traffic"),"stats",netCard(i18n("ترافیک پروکسی‌ها","Proxy traffic"),
      h("div",{class:"usage-filters"},netField(i18n("بازه","Period"),period),netField(i18n("مسیر خروجی","Exit route"),source)),chart,
      netNote(i18n("برای دیدن جزئیات، ستون را انتخاب کنید. زمان‌ها بر پایهٔ UTC هستند. فقط دادهٔ عبوری از پروکسی‌ها از زمان فعال شدن پایش شمرده می‌شود.","Select a bar for details. Times are UTC. Only proxy traffic since monitoring started is counted.")))],
    [i18n("اتصال‌های فعال","Active connections"),"paths",netCard(i18n("اتصال‌های فعال","Active connections"),flowCount,h("div",{class:"usage-filters"},netField(i18n("جست‌وجوی مقصد، پورت یا خروجی","Search destination, port or exit"),query),netField(i18n("خروجی","Exit"),flowExit)),msg,flows,
      netNote(i18n("مقصد اتصال فقط در حافظه می‌ماند. بستن اتصال، مانع اتصال دوبارهٔ برنامه نمی‌شود.","Destinations are held in memory only. Disconnected apps can reconnect.")))],
    [i18n("تاریخچهٔ IP","IP history"),"dns",netCard(i18n("تغییر نشانی خروجی","Exit IP changes"),netField(i18n("گذرگاه","Exit"),ipExit),ipRows,
      netNote(i18n("تا ۵۰۰ تغییر IP خروجی ثبت می‌شود. در WireGuard این نشانی را سایت مقصد می‌بیند و ممکن است با همان سرور تغییر کند. دروازه IP وایرگارد را تعویض نمی‌کند.","Up to 500 observed exit IP changes. A WireGuard provider may use different public IPs on the same server. DARVAZEH does not rotate WireGuard IPs.")))],
    [i18n("سرعت و انتخاب مسیر","Speed and routing"),"layers",h("div",{class:"stack"},
      netCard(i18n("آزمون سرعت","Speed test"),netField(i18n("گذرگاه آزمون","Test exit"),speedExit),
        netNote(i18n("آزمون با Cloudflare در سه اتصال ۳ مگابایت دریافت و در دو اتصال ۵۱۲ کیلوبایت ارسال می‌کند. زمان برقراری اتصال نیز محاسبه می‌شود.","The Cloudflare test downloads 3 MiB across three connections and uploads 512 KiB across two. Results include connection time.")),netRow(speed),speedOut,quality),
      netCard(i18n("انتخاب هوشمند مسیر","Smart routing"),netNote(i18n("فقط برای سرویس‌های خودکار؛ انتخاب ثابت و فهرست اولویت حفظ می‌شوند. تأخیر سرویس، پایداری آزمون‌ها و سرعت ثبت‌شده در ۲۴ ساعت گذشته ملاک‌اند. برای تغییر در یک کشور، مسیر تازه باید بیش از ۲۰٪ امتیاز بهتری بگیرد.","Only automatic routes change. Pins and priorities are preserved. Scoring uses latency, reliability and speed over 24 hours. Switching within a country requires a score improvement above 20%.")),
        netRow(smart),smartOut))],
    [i18n("عیب‌یابی","Diagnostics"),"test",diagnosticTool()]
  ]);
  page.classList.add("observatory");
  function speedLabel(r){return i18n(`دریافت ${fa(+r.download.toFixed(2))} · ارسال ${fa(+r.upload.toFixed(2))} Mbps`,`Download ${fa(+r.download.toFixed(2))} · Upload ${fa(+r.upload.toFixed(2))} Mbps`);}
  function plot(live=false){
    if(!data)return;
    if(live===true && chart.contains(document.activeElement))return;
    fill(chart,usageChart(data,period.value,source.value,selected,i=>selected=i));
  }
  function showIPs(){
    if(!data)return;
    const list=data.ips.filter(r=>!ipExit.value||ipExit.value===r.exit).reverse();
    fill(ipRows,list.length?list.map(r=>h("div",{},h("b",{},routeName(r.exit)),ltr(r.ip),
      h("span",{},country(r.country)),h("small",{},clock(r.at)))):netNote(i18n("هنوز نشانی ثبت نشده است.","No addresses recorded yet.")));
  }
  function showFlows(){
    if(!data||flows.contains(document.activeElement))return;
    const offset=flows.scrollTop;
    const list=data.flows.filter(f=>(!flowExit.value||f.exit===flowExit.value)&&[f.host,f.port,routeName(f.exit),f.network].join(" ").toLowerCase().includes(query.value.trim().toLowerCase()));
    flowCount.textContent=i18n(`${fa(data.count)} اتصال · نمایش ${fa(list.length)} مورد`,`${fa(data.count)} connections · Showing ${fa(list.length)}`)+(data.count>500?i18n(" از ۵۰۰ اتصال نمونه"," from a sample of 500 connections"):"");
    fill(flows,list.length?list.map(f=>{
      const close=netButton(i18n("قطع اتصال","Disconnect"),async()=>{
        if(!confirm(i18n(`اتصال ${f.host} روی پورت ${f.port} بسته شود؟`,`Disconnect ${f.host} on port ${f.port}?`)))return;
        close.disabled=true;
        try{await api("POST","disconnect",{id:f.id});msg.textContent=i18n("درخواست قطع فرستاده شد.","Disconnect requested.");close.blur();await load();}
        catch(e){msg.textContent=e.message;close.disabled=false;}
      });
      const listener=S.proxy.port;
      return h("div",{},h("div",{},ltr(`${f.host} : ${f.port}`),
        netNote(i18n(`${f.network.toUpperCase()} · ورودی ${f.listener||listener} · ${routeName(f.exit)} · ${fa(f.age)} ثانیه`,`${f.network.toUpperCase()} · Inbound ${f.listener||listener} · ${routeName(f.exit)} · ${fa(f.age)} s`))),
        ltr(`↓ ${volume(f.down)}  ↑ ${volume(f.up)}`),close);
    }):netNote(i18n("اتصالی برای نمایش وجود ندارد.","No active connections.")));
    flows.scrollTop=offset;
  }
  async function load(){
    if(busy)return;
    busy=true;
    try{
      data=await api("GET","observe");
      if(!page.isConnected)return;
      const now=performance.now(),totals=data.transferred||[0,0];
      const rate=i=>previous?Math.max(0,totals[i]-previous.totals[i])*1000/Math.max(1,now-previous.now):0;
      const row=[rate(1),rate(0),data.count];
      if(previous)samples.push(row);
      if(samples.length>30)samples.shift();
      const speed=i=>ltr(previous?volume(row[i])+"/s":"—");
      fill(rates,trend(i18n("دریافت ↓","Download ↓"),speed(0),0),trend(i18n("ارسال ↑","Upload ↑"),speed(1),1),
        trend(i18n("اتصال فعال","Active connections"),fa(data.count),2));
      previous={now,totals};
      fill(resources,resourcePanel(data));
      smart.textContent=S.settings.smart?i18n("غیرفعال کردن انتخاب هوشمند","Disable smart routing"):i18n("فعال کردن انتخاب هوشمند","Enable smart routing");
      smart.setAttribute("aria-pressed",String(S.settings.smart));
      fill(quality,S.live.exits.filter(e=>e.speed).map(e=>h("div",{},h("b",{},routeName(e.id)),speedLabel(e.speed),h("small",{},clock(e.speed.at)))));
      plot(true);showIPs();showFlows();
    }catch(e){$(".observe-status",resources).textContent=i18n("دریافت اطلاعات ناموفق بود: ","Could not load data: ")+e.message;}
    finally{busy=false;}
  }
  page.refreshLive=load;
  load();
  return page;
}
