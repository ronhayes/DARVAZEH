"use strict";

const netButton = (text, onclick, primary=false) =>
  h("button",{type:"button",class:primary?"pill dark":"pill",onclick},text);
const netField = (title,control) => h("label",{class:"field"},h("span",{},title),control);
const netRow = (...children) => h("div",{class:"net-row"},...children);
const netCard = (name,...items) => h("section",{class:"card net-card"},h("h2",{class:"card-title"},name),...items);
const netNote = text => h("p",{class:"muted"},text);
const netOutput = () => h("div",{class:"net-output",role:"status"});
const netSelect = (items,current="",onchange) => h("select",{onchange},
  items.map(([key,label])=>h("option",{value:key,selected:key===current},label)));
const targets = () => [["direct","مستقیم"],["block","مسدود"],...S.exits.map(x=>[x.id,x.name+(x.enabled?"":" · خاموش")])];
const routeName = id => targets().find(x=>x[0]===id)?.[1] || id;
const netInput = (value="",placeholder="",type="text") => h("input",{dir:"ltr",type,value,placeholder,autocomplete:"off"});
const netText = (value="",placeholder="",rows=2) => h("textarea",{dir:"ltr",rows,placeholder,spellcheck:"false"},value);
function netAction(label,output,task,primary=false) {
  return netButton(label,async ev=>{
    const btn=ev.currentTarget;
    btn.disabled=true;
    output.textContent="در حال بررسی…";
    try { const result=await task(); output.replaceChildren(result || "انجام شد."); }
    catch(err){output.textContent=err.message;}
    finally {btn.disabled=false;}
  },primary);
}

function inspectBox(sv){
  const pick=netSelect(S.exits.filter(x=>x.enabled).map(x=>[x.id,x.name]),liveSvc(sv.id).exit);
  const out=netOutput();
  return h("details",{class:"net-detail"},h("summary",{},"بررسی پاسخ سایت"),
    netField("گذرگاه آزمایش",pick),
    netAction("باز کن و ببین",out,async()=>{
      const answers=await api("POST","inspect",{Service:sv.id,Exit:pick.value});
      return h("div",{class:"stack"},(answers||[]).map(a=>h("div",{},
        h("b",{},stateWord(sv.id,a.State)||a.State," · ",a.Code||"—"),
        h("p",{dir:"ltr"},a.URL),h("p",{},a.Title),netNote(a.Detail),
        ...[["متن صفحه",a.Text],["کد پاسخ",a.Source]].map(([title,text])=>
          h("details",{},h("summary",{},title),h("pre",{dir:"auto"},text))))));
    }),out);
}

let selectedListener="";
function viewRouting(){
  return h("div",{class:"routing-desk"},
    h("div",{class:"routing-heading"},routeIcon("paths"),h("h1",{},"مرکز مسیریابی"),
      netButton("مدیریت پروکسی‌ها",()=>location.hash="#connect")),networkPanel("routing"));
}

function networkPanel(section){
  const root=h("div",{class:"net-panel"},netNote("در حال دریافت تنظیمات شبکه…"));
  let activePane="rules";
  function draw(data){
    if (!root.isConnected) return;
    const draft=structuredClone(data.config);
    draft.Extra ||= [];
    if(!draft.Extra.some(l=>l.ID===selectedListener)) selectedListener="";
    const out=netOutput();
    async function save(){
      const updated=await api("PUT","routing",{Previous:data.config,Config:draft});
      draw(updated);
      toast("تنظیمات شبکه ذخیره شد");
    }
    if(section==="connect"){
      root.replaceChildren(proxyPanel(draft,save,out));
    } else if(section==="merge"){
      root.replaceChildren(mergePanel(data.categories));
    } else if(section==="settings"){
      const allow=netText(draft.Exceptions,"10.0.0.8/32");
      root.replaceChildren(netCard("حفاظت شبکه داخلی",
        netNote("اتصال پروکسی به آدرس‌های خصوصی، محلی و لینک‌محلی به‌صورت پیش‌فرض بسته است. فقط مقصدهای مورد اعتماد را مستثنا کنید."),
        netField("استثناهای IP یا CIDR، هر خط یک مورد",allow),
        netNote("برای اجازه به یک دستگاه، فقط IP آن را وارد کنید. با خالی کردن فهرست و ذخیره، همهٔ استثناها حذف می‌شوند."),
        netAction("ذخیره استثناها",out,async()=>{draft.Exceptions=allow.value.trim();await save();},true),out));
    } else {
      const listener=draft.Extra.find(l=>l.ID===selectedListener);
      const profile=listener?.Profile||draft.Main;
      const pick=netSelect([["","پروکسی اصلی · "+S.proxy.port],...draft.Extra.map(x=>[x.ID,x.Name+" · "+x.Port])],
        selectedListener,ev=>{
          if(JSON.stringify(draft)!==baseline && !confirm("تغییرات ذخیره‌نشده کنار گذاشته شود؟")){ev.target.value=selectedListener;return;}
          selectedListener=ev.target.value;draw(data);
        });
      const editor=profileEditor(profile,data.categories,data.traffic[selectedListener]||[],!!listener);
      const dns=dnsEditor(draft);
      const baseline=JSON.stringify(draft);
      const state=h("span",{class:"route-state",role:"status"});
      const reset=netButton("بازگردانی",()=>{if(confirm("تغییرات ذخیره‌نشده کنار گذاشته شود؟"))draw(data);});
      const commit=netAction("اعمال تغییرات",out,async()=>{
        desk.inert=true;
        try{await save();}finally{desk.inert=false;}
      },true);
      const test=routeTester(selectedListener,profile);
      const bulk=batchTester(selectedListener,profile);
      const live=serviceRoutes();
      const roster=serviceRoutes();
      const stats=routeMeters(selectedListener,data);
      const tools=ruleFiles(profile,editor.redraw);
      const panes=[
        ["rules","قوانین مسیر",h("div",{class:"stack"},editor.manual,roster.node,tools)],
        ["paths","مسیر سرویس‌ها",live.node],
        ["layers","دسته‌ها و پیش‌فرض",editor.categories],
        ["test","آزمایش مسیر",h("div",{class:"stack"},test.node,bulk.node)],
        ["dns","DNS و جغرافیا",h("div",{class:"stack"},dns,geoPanel())],
        ["stats","آمار قوانین",stats.node]
      ];
      const nav=h("nav",{class:"route-nav","aria-label":"ابزارهای روتینگ"});
      const content=h("div",{class:"route-body"});
      function show(key){
        activePane=key;
        panes.forEach(([id,,node],i)=>{
          node.hidden=id!==key;
          nav.children[i].setAttribute("aria-pressed",String(id===key));
        });
        if(key==="stats")stats.refresh();
        if(key==="paths")live.refresh();
        if(key==="rules")roster.refresh();
      }
      for(const [id,title,node] of panes){
        nav.append(h("button",{type:"button",onclick:()=>show(id)},routeIcon(id),title));
        content.append(node);
      }
      const summary=h("div",{class:"route-summary"});
      function totals(){
        const count=profile.Rules.filter(r=>!r.Disabled).length;
        const fallback=profile.Fixed||profile.Default||(listener && draft.Main.Default)||S.settings.other||"direct";
        fill(summary,routeMetric("قانون فعال",fa(count)),routeMetric("سرویس روشن",fa(S.services.filter(s=>s.enabled).length)),
          routeMetric("گذرگاه متصل",fa(S.exits.filter(x=>x.enabled&&liveExit(x.id).up).length)),
          routeMetric(profile.Fixed?"خروجی ثابت":"مسیر پیش‌فرض",routeName(fallback)));
      }
      let previous=baseline;
      function sync(){
        const current=JSON.stringify(draft);
        const dirty=current!==baseline;
        state.textContent=dirty?"تغییرات ذخیره نشده":"تنظیمات ذخیره شده";
        state.dataset.dirty=String(dirty);
        reset.hidden=!dirty;
        roster.node.hidden=!!profile.Fixed || !!profile.Rules.length;
        commit.disabled=!dirty;
        if(previous!==current){
          previous=current;
          test.invalidate();
          bulk.invalidate();
          totals();
          out.replaceChildren();
        }
      }
      const desk=h("div",{class:"route-work",oninput:sync,onchange:sync,onclick:sync},
        h("div",{class:"route-bar"},netField("پورت ورودی",pick),netRow(state,reset,commit),out),
        summary,h("div",{class:"route-layout"},nav,content));
      desk.refreshLive=()=>{
        totals();
        if(activePane==="paths")live.refresh();
        if(activePane==="rules"&&!roster.node.hidden)roster.refresh();
        if(activePane==="stats")stats.refresh();
      };
      desk.addEventListener("rulesimported",sync);
      root.replaceChildren(desk);
      totals();
      show(activePane);
      sync();
    }
  }
  function load(){api("GET","routing").then(draw).catch(e=>root.replaceChildren(netNote(e.message),netButton("تلاش دوباره",load)));}
  load();
  return root;
}

function profileEditor(profile,categories,traffic,extra){
  profile.Rules ||= [];
  profile.Categories ||= {};
  const rows=h("div",{class:"rule-list"});
  const rules=profile.Rules;
  const meters=new Map(rules.map((r,i)=>[r,traffic[i]]));
  const search=netInput("","جست‌وجوی نام، دامنه، IP یا خروجی","search");
  search.dir="auto";
  search.setAttribute("aria-label","جست‌وجوی قوانین");
  const countLabel=h("span",{class:"muted"});
  const selected=new Set();
  const selection=h("span",{role:"status"});
  const selectAll=h("input",{type:"checkbox","aria-label":"انتخاب قوانین نمایان",onchange:()=>{
    rules.forEach((r,i)=>{
      if(!rows.children[i].hidden)selectAll.checked?selected.add(r):selected.delete(r);
    });
    summarize();
  }});
  function applyGroup(action){
    if(action==="delete"&&!confirm(`${fa(selected.size)} قانون انتخاب‌شده از پیش‌نویس حذف شود؟`))return;
    for(let i=rules.length-1;i>=0;i--){
      if(!selected.has(rules[i]))continue;
      if(action==="delete")rules.splice(i,1);
      else rules[i].Disabled=action==="off";
    }
    selected.clear();
    redraw();
  }
  const groupActions=netRow(selection,netButton("فعال‌سازی",()=>applyGroup("on")),
    netButton("غیرفعال‌سازی",()=>applyGroup("off")),netButton("حذف گروهی",()=>applyGroup("delete")));
  const group=h("div",{class:"rule-group"},h("label",{},selectAll," انتخاب همهٔ نتایج"),groupActions);
  const warning=h("div",{class:"rule-warning",role:"status"});
  const filter=netSelect([["","همهٔ خروجی‌ها"],...targets()],"",()=>summarize());
  filter.setAttribute("aria-label","فیلتر خروجی قوانین");
  const noMatch=netNote("قانونی با این مشخصات پیدا نشد.");
  function summarize(){
    const query=search.value.trim().toLowerCase();
    const all=rules.findIndex(r=>!r.Disabled && !r.Domains && !r.IPs && !r.Ports && !r.Network && !r.Torrent);
    const shadow=all>=0 && rules.slice(all+1).some(r=>!r.Disabled);
    warning.hidden=all<0;
    warning.textContent=all<0?"":`قانون ${fa(all+1)} بدون شرط است و همهٔ مقصدها را پوشش می‌دهد.`+
      (shadow?" قوانین بعدی به مرحلهٔ تطبیق نمی‌رسند.":"");
    let shown=0;
    rules.forEach((r,i)=>{
      const show=(!filter.value||filter.value===r.Target) && (!query || [r.Name,r.Domains,r.IPs,r.Ports,r.Network,routeName(r.Target)]
        .some(v=>v?.toLowerCase().includes(query)));
      rows.children[i].hidden=!show;
      if(!show)selected.delete(r);
      $(".rule-check",rows.children[i]).checked=selected.has(r);
      if(show) shown++;
    });
    group.hidden=!shown;
    groupActions.hidden=!selected.size;
    selection.textContent=fa(selected.size)+" انتخاب";
    selectAll.checked=shown>0&&selected.size===shown;
    selectAll.indeterminate=selected.size>0&&selected.size<shown;
    noMatch.hidden=!rules.length || shown>0;
    countLabel.textContent=query||filter.value?`${fa(shown)} از ${fa(rules.length)} قانون`:
      `${fa(rules.filter(r=>!r.Disabled).length)} قانون فعال`;
  }
  search.oninput=summarize;
  function redraw(open=-1){
    if(open>=0) search.value=filter.value="";
    rows.replaceChildren();
    if(!rules.length) rows.append(netNote("هنوز قانون دستی ندارید. سرویس‌ها و دسته‌های فعال مسیر را تعیین می‌کنند."));
    rules.forEach((r,i)=>{
      const line=h("details",{class:"net-detail",open:i===open});
      const title=h("summary");
      const count=meters.get(r);
      function caption(){
        const x=exitOf(r.Target);
        const conditions=[r.Domains?.split("\n")[0],r.IPs?.split("\n")[0],r.Ports,r.Network?.toUpperCase(),r.Torrent?"BitTorrent":""].filter(Boolean);
        title.className="rule-summary";
        line.classList.toggle("rule-disabled",!!r.Disabled);
        fill(title,h("span",{class:"rule-number"},fa(i+1)),
          h("span",{class:"rule-title"},h("b",{},r.Name||"قانون تازه"),
            h("small",{dir:"auto"},conditions.join(" · ")||"همهٔ مقصدها")),
          h("span",{class:"rule-to"},x?gatewayLogo(x.kind):null,r.Disabled?"خاموش":routeName(r.Target)),
          h("span",{class:"rule-caret","aria-hidden":"true"},"⌄"));
      }
      caption();
      function field(key,label,placeholder,multi=false){
        const input=multi?netText(r[key],placeholder):netInput(r[key],placeholder);
        if(key==="Name")input.dir="auto";
        input.oninput=()=>{r[key]=input.value.trim();caption();};
        return netField(label,input);
      }
      function move(delta){
        rules.splice(i,1);rules.splice(i+delta,0,r);redraw(i+delta);
      }
      line.append(title,
        netNote(`${fa(count?.Connections||0)} اتصال · ${fa(count?.Bytes||0)} بایت از شروع برنامه`),
        h("div",{class:"row2"},field("Name","نام قانون","نام"),
          netField("خروجی",netSelect(targets(),r.Target,ev=>{r.Target=ev.target.value;caption();}))),
        field("Domains","دامنه‌ها · هر خط یک الگو","example.com\nfull:example.org\nkeyword:news\nregexp:^api\\.\ngeosite:google",true),
        field("IPs","IP و محدوده","1.1.1.1\n8.8.8.0/24\ngeoip:ir",true),
        h("div",{class:"row2"},field("Ports","پورت یا بازه","80,443,8000-9000"),
          netField("شبکه",netSelect([["","همه"],["tcp","TCP"],["udp","UDP"]],r.Network,e=>{r.Network=e.target.value;caption();}))),
        h("label",{},h("input",{type:"checkbox",checked:r.Torrent,onchange:e=>{r.Torrent=e.target.checked;caption();}})," فقط دست‌دهی BitTorrent روی TCP"),
        netRow(i>0&&netButton("↑ بالاتر",()=>move(-1)),i<rules.length-1&&netButton("↓ پایین‌تر",()=>move(1)),
          netButton(r.Disabled?"روشن":"خاموش",()=>{r.Disabled=!r.Disabled;redraw(i);}),
          netButton("تکثیر",()=>{rules.splice(i+1,0,{...r,Name:(r.Name||"قانون")+" · کپی"});redraw(i+1);}),
          netButton("حذف",()=>{if(confirm("این قانون حذف شود؟")){selected.delete(r);rules.splice(i,1);redraw();}})));
      const check=h("input",{type:"checkbox",class:"rule-check","aria-label":"انتخاب قانون "+fa(i+1),
        onchange:()=>{check.checked?selected.add(r):selected.delete(r);summarize();}});
      rows.append(h("div",{class:"rule-item"},check,line));
    });
    summarize();
  }
  rows.oninput=rows.onchange=e=>{if(!search.value&&!filter.value&&!e.target.matches(".rule-check"))summarize();};
  redraw();
  function create(initial){
    rules.push({Name:"",Target:"direct",...initial});
    redraw(rules.length-1);
    const row=$("details[open]",rows);
    row.scrollIntoView({block:"nearest"});
    $("input",row).focus({preventScroll:true});
  }
  const destination=netInput("","example.com / 192.0.2.1");
  const quickTarget=netSelect(targets(),"direct"),quickError=netOutput();
  function quickRule(){
    const value=destination.value.trim();
    const ip=value.includes(":")||/^[\d.]+(?:\/\d+)?$/.test(value);
    if(!value || (ip ? !/^[a-f\d.:]+(?:\/\d+)?$/i.test(value) :
      !/^[\p{L}\p{N}_-]+(?:\.[\p{L}\p{N}_-]+)*\.?$/u.test(value))){
      quickError.textContent="فقط دامنه یا IP را بدون پروتکل و مسیر وارد کنید.";
      return;
    }
    create({Name:value,Target:quickTarget.value,...(ip?{IPs:value}:{Domains:value.replace(/\.$/,"")})});
    destination.value="";
    quickError.replaceChildren();
  }
  const manual=netCard("ترتیب اجرای قوانین",
    h("details",{class:"net-detail"},h("summary",{},"افزودن سریع دامنه یا IP"),
      netRow(netField("مقصد",destination),netField("خروجی",quickTarget),netButton("افزودن به پیش‌نویس",quickRule)),quickError),
    h("div",{class:"rule-tools field"},search,filter,countLabel,netButton("＋ افزودن قانون",()=>create({}),true)),
    h("div",{class:"rule-presets"},h("b",{},"الگوی آماده"),
      [["تبلیغات",{Domains:"geosite:category-ads-all",Target:"block"}],["ایران مستقیم",{IPs:"geoip:ir"}],
       ["وب امن",{Ports:"443",Network:"tcp"}],["مسدودسازی تورنت",{Network:"tcp",Torrent:true,Target:"block"}]]
       .map(([name,fields])=>netButton(name,()=>create({Name:name,...fields})))),
    warning,group,rows,noMatch,
    netNote("اولین قانون منطبق ملاک است. مسیر ثابت و اولویت سرویس بر قوانین عادی مقدم‌اند؛ قانون مسدودسازیِ منطبق همچنان اعمال می‌شود."),
    h("details",{class:"net-detail"},h("summary",{},"راهنمای الگوها"),
      netNote("دامنه ساده شامل زیردامنه است. برای تطبیق دقیق، بخشی و عبارت منظم از full:، keyword: و regexp: استفاده کنید. فهرست‌های داخلی با geosite: و geoip: و فایل‌های پوشه geo یا 3x-ui با ext:filename.dat:tag خوانده می‌شوند.")));
  const categoriesCard=netCard("دسته‌های هوشمند",netNote("پس از قوانین دستی، ابتدا مسیر سرویس‌های روشن و سپس دسته‌های زیر بررسی می‌شود."),
    h("div",{class:"net-cats"},categories.map(c=>netField(c.Name,netSelect([["","بدون قانون"],...targets()],profile.Categories[c.ID],
      ev=>profile.Categories[c.ID]=ev.target.value)))),
    netField("سایر مقصدها",netSelect([["",extra?"طبق پروکسی اصلی":"طبق تنظیمات عمومی"],...targets()],profile.Default,e=>profile.Default=e.target.value)));
  const fixed=netNote("پورت خروجی ثابت دارد. برای اجرای قوانین، در «دسته‌ها و پیش‌فرض» حالت «با روتینگ» را انتخاب کنید.");
  function mode(){
    manual.hidden=categoriesCard.hidden=!!profile.Fixed;
    fixed.hidden=!profile.Fixed;
  }
  mode();
  return {manual:h("div",{class:"stack"},fixed,manual),redraw,
    categories:h("div",{class:"stack"},extra&&netCard("حالت پروکسی",
      netField("مسیر",netSelect([["","با روتینگ"],...targets().map(([id,t])=>[id,"ثابت · "+t])],profile.Fixed,e=>{profile.Fixed=e.target.value;mode();})),
      netNote("در حالت ثابت اگر گذرگاه در دسترس نباشد، اتصال رد می‌شود.")),categoriesCard)};
}

function routeTester(id,profile){
  const host=netInput("","example.com"),port=netInput("443","","number"),protocol=netSelect([["tcp","TCP"],["udp","UDP"],["torrent","BitTorrent"]]);
  const out=netOutput();
  host.required=port.required=true;
  port.min=1;port.max=65535;
  const run=h("button",{class:"pill dark",type:"submit"},"مقایسه مسیرها");
  let revision=0;
  function invalidate(){revision++;out.replaceChildren();run.disabled=false;}
  function result(title,d){
    const x=exitOf(d.Target);
    const stages={protection:"حفاظت",fixed:"پورت ثابت",deny:"منع دستی",selection:"انتخاب سرویس",
      manual:"قانون دستی",automatic:"انتخاب خودکار",category:"دسته",fallback:"پیش‌فرض"};
    if(d.Stage==="udp")stages.udp="محدودیت UDP";
    return h("div",{class:"route-result","data-block":String(d.Target==="block")},
      h("ol",{class:"route-stages","aria-label":"ترتیب تصمیم‌گیری"},Object.entries(stages).map(([id,label],i)=>
        h("li",{"aria-current":d.Stage===id?"step":null},fa(i+1)+"‌ · "+label))),
      h("small",{},title),netRow(x?gatewayLogo(x.kind):null,h("b",{},routeName(d.Target)),
        x ? measuredIP(x.id) || "خروجی در دسترس نیست" : null),
      h("span",{},d.Index?`قانون ${fa(d.Index)} · `:"",d.Reason),
      h("small",{},"IP مقصد: ",ltr(d.Address||"—")," · DNS: ",d.DNS||"—"));
  }
  async function compare(ev){
    ev.preventDefault();
    const token=++revision;
    const q={Listener:id,Host:host.value.trim(),Port:Number(port.value),Network:protocol.value==="udp"?"udp":"tcp",Torrent:protocol.value==="torrent"};
    run.disabled=true;
    out.textContent="در حال بررسی مسیرها…";
    try{
      const [saved,preview]=await Promise.all([api("POST","routing/test",q),api("POST","routing/preview",{...q,Profile:profile})]);
      if(token!==revision)return;
      fill(out,h("strong",{},saved.Target===preview.Target?"خروجی تغییر نمی‌کند":"خروجی تغییر می‌کند"),
        h("div",{class:"route-pair"},result("مسیر ذخیره‌شده",saved),result("پیش‌نمایش قوانین",preview)));
    }catch(err){if(token===revision)out.textContent=err.message;}
    finally{if(token===revision)run.disabled=false;}
  }
  const form=h("form",{class:"route-query",onsubmit:compare,oninput:invalidate},
    netField("دامنه یا IP",host),netField("پورت",port),netField("شبکه",protocol),run);
  const sites=S.services.filter(x=>x.enabled && x.domains?.length).slice(0,6);
  const node=netCard("آزمایش مسیر",form,sites.length?netRow(...sites.map(sv=>
    netButton(sv.name,()=>{host.value=sv.domains[0];invalidate();form.requestSubmit();}))):null,
    out,netNote("هر دو مسیر با DNS ذخیره‌شده بررسی می‌شوند. این آزمون مسیر را مشخص می‌کند و اتصال به سایت را نمی‌سنجد."));
  return {node,invalidate};
}
function dnsEditor(draft){
  const host=netInput("","example.ir"),out=netOutput();
  function field(label,key){
    const box=netText(draft[key],"IP");
    box.oninput=()=>draft[key]=box.value.trim();
    return netField(label,box);
  }
  return netCard("DNS تفکیکی",netNote("روی همهٔ پروکسی‌ها اعمال می‌شود. هر خط یک IP. خالی گذاشتن DNS ایران تفکیک را خاموش می‌کند."),
    field("DNS ایران برای دامنه‌های ایرانی","IranDNS"),field("DNS عمومی · خالی یعنی سیستم","DNS"),
    netField("آزمایش تنظیمات ذخیره‌شده",host),
    netAction("امتحان DNS",out,async()=>{
      const result=await api("POST","dns/test",{Host:host.value.trim()});
      return h("div",{},result.resolver,h("p",{dir:"ltr"},result.addresses.join(" · ")));
    }),out);
}
function geoPanel(){
  const out=netOutput();
  return netCard("فهرست‌های جغرافیایی",netNote("داده‌های V2Fly و DB-IP برای قوانین دامنه و IP. در Xray از نام فایل‌های دانلودشده استفاده کنید."),
    netRow(...["geosite.dat","geoip.dat"].map(name=>h("a",{href:"api/routing/files/"+name,download:"darvazeh-"+name},name))),
    netAction("نصب کنار 3x-ui",out,async()=>{
      if(!confirm("فایل‌های جغرافیایی دروازه در پوشهٔ 3x-ui نصب شوند؟"))return "لغو شد";
      await api("POST","routing/install");return "نصب شد. Xray را دوباره راه‌اندازی کنید.";
    }),out);
}

function proxyPanel(draft,save,out){
  const rows=h("div",{class:"stack"});
  const main={ID:"",Name:"اصلی",Port:S.proxy.port,Listen:S.proxy.listen,User:S.proxy.user,Pass:S.proxy.pass};
  function renderRows(){
    rows.replaceChildren();
    for(const x of [main,...draft.Extra]){
      const address=x.Listen==="127.0.0.1"?"127.0.0.1":location.hostname;
      const credentials=x.User?`${encodeURIComponent(x.User)}:${encodeURIComponent(x.Pass)}@`:"";
      const server={address,port:x.Port};
      if(x.User)server.users=[{user:x.User,pass:x.Pass}];
      const snippet={tag:x.ID?"darvazeh-"+x.ID:"darvazeh",protocol:"socks",settings:{servers:[server]}};
      rows.append(h("div",{class:"net-port"},h("b",{},x.Name," · ",ltr(`${address}:${x.Port}`)),
        netRow(netButton("روتینگ",()=>{selectedListener=x.ID;location.hash="#routing";}),
          netButton("کپی SOCKS5",()=>copy(`socks5://${credentials}${address}:${x.Port}`)),
          netButton("کپی Xray",()=>copy(JSON.stringify(snippet,null,2))),
          x.ID&&netButton("ویرایش",()=>edit(x)),
          x.ID&&netButton("حذف",async()=>{if(confirm("پورت و قوانین آن حذف شوند؟")){
            const prev=draft.Extra;draft.Extra=prev.filter(y=>y!==x);
            try{await save();}catch(e){draft.Extra=prev;toast(e.message,true);}
          }}))));
    }
  }
  const form=h("div",{class:"stack",hidden:true});
  function edit(x){
    const name=netInput(x?.Name),port=netInput(x?.Port,"1081","number"),user=netInput(x?.User),pass=netInput(x?.Pass,"","password");
    name.dir="auto";
    const listen=netSelect([["127.0.0.1","فقط سرور"],["0.0.0.0","عمومی با رمز"]],x?.Listen);
    const fixed=netSelect([["","با روتینگ"],...targets().map(([id,n])=>[id,"ثابت · "+n])],x?.Profile.Fixed);
    form.hidden=false;
    form.replaceChildren(h("div",{class:"net-cats"},netField("نام",name),netField("پورت",port),
      netField("دسترسی",listen),netField("حالت",fixed),netField("نام کاربری",user),netField("رمز · عمومی حداقل ۸ حرف",pass)),
      netRow(netAction("ذخیره پورت",out,async()=>{
        const item={ID:x?.ID||"p"+crypto.getRandomValues(new Uint32Array(1))[0],Name:name.value.trim(),Port:Number(port.value),
          Listen:listen.value,User:user.value.trim(),Pass:pass.value,Profile:{...x?.Profile,Fixed:fixed.value}};
        const prev=draft.Extra;
        draft.Extra=x?prev.map(y=>y===x?item:y):[...prev,item];
        try{await save();}finally{draft.Extra=prev;}
      },true),netButton("انصراف",()=>form.hidden=true)),out);
    form.scrollIntoView({block:"nearest"});
  }
  renderRows();
  return netCard("پورت‌های پروکسی",netNote("برای برنامه‌هایی که به قوانین جدا نیاز دارند پورت جدید بسازید. حالت «ثابت» فقط از خروجی انتخابی استفاده می‌کند. در حالت «با روتینگ» از دکمهٔ روتینگ همان پورت برای تنظیم قوانین استفاده کنید."),
    netNote("نشانی SOCKS5 و پیکربندی Xray در صورت فعال بودن احراز هویت، رمز پروکسی را هم کپی می‌کنند."),rows,netButton("＋ افزودن پروکسی",()=>edit(),true),form);
}

function mergeXray(text,snippet,categories,choices){
  const config=JSON.parse(text);
  if(!Array.isArray(config?.outbounds)||!config.outbounds.length||!config.outbounds[0]?.protocol)
    throw Error("تنظیمات کامل Xray با خروجی پیش‌فرض لازم است.");
  config.routing ??= {};
  config.routing.rules ??= [];
  if(!Array.isArray(config.routing.rules))throw Error("ساختار routing.rules معتبر نیست.");
  const tag=snippet.outbound.tag;
  if(config.outbounds[0].tag===tag || config.outbounds.some(x=>x.tag===tag&&x.protocol!=="socks"))
    throw Error("تگ دروازه با خروجی پیش‌فرض یا خروجی دیگری تداخل دارد.");
  config.outbounds=config.outbounds.filter(x=>x.tag!==tag);
  config.outbounds.push(snippet.outbound);
  const tags=new Set(config.outbounds.map(x=>x.tag).filter(Boolean));
  const generated=[];
  if(snippet.rule.domain?.length)generated.push({...snippet.rule,ruleTag:"darvazeh/services"});
  for(const c of categories){
    const target=choices.get(c.ID);
    if(!target)continue;
    if(!tags.has(target))throw Error("تگ خروجی پیدا نشد: "+target);
    for(const [key,value] of [["domain",c.Domains],["ip",c.IPs]]){
      if(!value)continue;
      const patterns=value.split(/\s+/).map(v=>v.includes(":")?v.replace(/^(geoip|geosite):/,"ext:darvazeh-$1.dat:"):"domain:"+v);
      generated.push({type:"field",ruleTag:`darvazeh/${c.ID}/${key}`,outboundTag:target,[key]:patterns});
    }
  }
  const rules=config.routing.rules.filter(r=>!r.ruleTag?.startsWith("darvazeh/"));
  const priority=new Set(["api","block","blocked",config.api?.tag,...config.outbounds.filter(o=>o.protocol==="blackhole").map(o=>o.tag)].filter(Boolean));
  let pos=0;
  while(pos<rules.length && priority.has(rules[pos].outboundTag))pos++;
  rules.splice(pos,0,...generated);
  config.routing.rules=rules;
  return JSON.stringify(config,null,2);
}
function mergePanel(categories){
  const input=netText("",'{"outbounds":[...]}',6),output=netText("","",8),status=netOutput();
  output.readOnly=true;
  const choices=new Map();
  const result=h("div",{hidden:true},netField("خروجی آماده",output),netButton("کپی تنظیمات",()=>copy(output.value)));
  input.oninput=()=>result.hidden=true;
  return h("details",{class:"card net-detail"},h("summary",{},"ادغام تنظیمات Xray و روتینگ هوشمند"),
    netNote("تنظیمات JSON را از بخش Advanced در 3x-ui وارد کنید. پردازش در مرورگر انجام می‌شود. پیش از جایگزینی، نسخهٔ پشتیبان بگیرید."),
    netField("پیکربندی کامل Xray",input),
    h("details",{class:"net-detail"},h("summary",{},"روتینگ هوشمند اختیاری"),
      netNote("تگ خروجی موجود در Xray را برای هر دسته بنویسید. خانهٔ خالی یعنی بدون قانون. فایل‌های دروازه را از صفحهٔ روتینگ نصب کنید و Sniffing را در ورودی‌ها روشن کنید."),
      h("div",{class:"net-cats"},categories.map(c=>{
        const field=netInput("","outboundTag");
        field.oninput=()=>{choices.set(c.ID,field.value.trim());result.hidden=true;};
        return netField(c.Name,field);
      }))),
    netAction("ادغام",status,()=>{
      result.hidden=true;
      output.value=mergeXray(input.value,S.snippet,categories,choices);
      result.hidden=false;
      return "بعد از بررسی و ذخیره در 3x-ui، Xray را مجدداً اجرا کنید.";
    },true),status,result);
}
function updatePanel(){
  const out=netOutput();
  return netCard("به‌روزرسانی دروازه",netNote("نسخهٔ نصب‌شده: "+S.version),
    netAction("بررسی نسخهٔ جدید",out,async()=>{
      const info=await api("GET","release");
      if(!info.Tag)return "مخزن انتشار دروازه روی سرور تنظیم نشده است.";
      if(!info.New)return "نسخهٔ جدیدتری منتشر نشده است.";
      return releaseDetails(info);
    }),out);
}
function releaseDetails(info){
      const message=netOutput();
      return h("div",{class:"stack"},h("b",{},"نسخهٔ "+info.Tag),h("p",{class:"release-notes",dir:"auto"},info.Notes),
        h("a",{href:info.URL,target:"_blank",rel:"noopener noreferrer"},"صفحهٔ انتشار"),
        info.Install&&netAction("نصب و شروع مجدد",message,async()=>{
          if(!confirm("نسخهٔ "+info.Tag+" نصب شود؟ اتصال‌های جاری قطع خواهند شد."))return "لغو شد.";
          await api("POST","release",{Tag:info.Tag});
          return "نسخه نصب شد. پس از شروع مجدد، صفحه را تازه کنید.";
        }),message);
}
let nextReleaseCheck=0,announcedTag="";
async function checkReleaseNotice(){
  if(Date.now()<nextReleaseCheck || document.hidden)return;
  nextReleaseCheck=Date.now()+6*3600000;
  try{
    const info=await api("GET","release");
    if(!info.New || !info.Tag || info.Tag===announcedTag)return;
    try{if(localStorage.getItem("darvazeh-announced")===info.Tag)return;}catch{}
    if($("#app").hidden || $("dialog[open]") || document.hidden){
      nextReleaseCheck=Date.now()+60000;
      return;
    }
    const dialog=$("#release-dialog");
    fill(dialog,h("div",{class:"sheet-head"},h("h2",{id:"release-title"},"نسخهٔ تازه دروازه"),
      netButton("بعداً",()=>dialog.close())),releaseDetails(info));
    dialog.showModal();
    announcedTag=info.Tag;
    try{localStorage.setItem("darvazeh-announced",info.Tag);}catch{}
  }catch{nextReleaseCheck=Date.now()+3600000;}
}
