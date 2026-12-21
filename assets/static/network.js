"use strict";

const netButton = (text, onclick, variant=false) =>
  h("button",{type:"button",class:variant===true?"pill dark":variant?`pill ${variant}`:"pill",onclick},text);
const netField = (title,control) => h("label",{class:"field"},h("span",{},title),control);
const netRow = (...children) => h("div",{class:"net-row"},...children);
const netCard = (name,...items) => h("section",{class:"card net-card"},h("h2",{class:"card-title"},name),...items);
const netNote = text => h("p",{class:"muted"},text);
const netOutput = () => h("div",{class:"net-output",role:"status"});
const netSelect = (items,current="",onchange) => h("select",{onchange},
  items.map(([key,label])=>h("option",{value:key,selected:key===current},label)));
const targets = () => [["direct",i18n("مستقیم","Direct")],["block",i18n("مسدود","Block")],...S.exits.map(x=>[x.id,x.name+(x.enabled?"":i18n(" · خاموش"," \u00b7 Off"))])];
const routeName = id => targets().find(x=>x[0]===id)?.[1] || id;
const netInput = (value="",placeholder="",type="text") => h("input",{dir:"ltr",type,value,placeholder,autocomplete:"off"});
const netText = (value="",placeholder="",rows=2) => h("textarea",{dir:"ltr",rows,placeholder,spellcheck:"false"},value);
function netAction(label,output,task,primary=false) {
  return netButton(label,async ev=>{
    const btn=ev.currentTarget;
    btn.disabled=true;
    output.textContent=i18n("در حال بررسی…","Checking\u2026");
    try { const result=await task(); output.replaceChildren(result || i18n("انجام شد.","Done.")); }
    catch(err){output.textContent=err.message;}
    finally {btn.disabled=false;}
  },primary);
}

function inspectBox(sv,exit=liveSvc(sv.id).exit){
  const pick=netSelect(S.exits.filter(x=>x.enabled).map(x=>[x.id,x.name]),exit);
  const out=netOutput();
  return h("details",{class:"net-detail"},h("summary",{},i18n("آزمایش واقعی سرویس","Live service test")),
    netNote(i18n("این آزمون مستقیماً سرویس را از گذرگاه انتخابی بررسی می‌کند.","This probes the service directly through the chosen exit.")),
    netField(i18n("گذرگاه آزمایش","Test exit"),pick),
    netAction(i18n("باز کن و ببین","Inspect"),out,async()=>{
      const answers=await api("POST","inspect",{Service:sv.id,Exit:pick.value});
      return h("div",{class:"stack"},(answers||[]).map(a=>h("div",{},
        h("b",{},stateWord(sv.id,a.State)||a.State," · ",a.Code||"—"),
        h("p",{dir:"ltr"},a.URL),h("p",{},a.Title),netNote(a.Detail),
        ...[[i18n("متن صفحه","Page text"),a.Text],[i18n("کد پاسخ","Response code"),a.Source]].map(([title,text])=>
          h("details",{},h("summary",{},title),h("pre",{dir:"auto"},text))))));
    }),out);
}

let selectedListener=history.state?.listener||"";
function laneKinds(){
  return [["",i18n("عمومی","Standard")],["gaming",i18n("فقط بازی","Gaming only")],["iran-only",i18n("فقط ایران","Iran only")],["iran-split",i18n("ایران و جهان","Iran split")],["fixed",i18n("خروجی ثابت","Fixed exit")],["custom",i18n("سفارشی","Custom")]];
}
function viewRouting(){
  return h("div",{class:"routing-desk desk desk-routing"},
    deskTitle("paths",i18n("راه‌نامه","Routing")),networkPanel("routing"));
}

function networkPanel(section){
  const root=h("div",{class:"net-panel"},netNote(i18n("در حال دریافت تنظیمات شبکه…","Loading network settings\u2026")));
  let activePane=history.state?.pane||"paths";
  let comparing=history.state?.compare??(location.hash==="#tests");
  function draw(data){
    if (!root.isConnected) return;
    const draft=structuredClone(data.config);
    draft.Extra ||= [];
    if(section==="routing"&&!draft.Extra.some(l=>l.ID===selectedListener)) selectedListener="";
    const out=netOutput();
    async function save(){
      const updated=await api("PUT","routing",{Previous:data.config,Config:draft});
      draw(updated);
      toast(i18n("تنظیمات شبکه ذخیره شد","Network settings saved"));
    }
    if(section==="lanes"){
      root.replaceChildren(proxyPanel(draft,save,out,data.usage||{},data.lanes||{}));
    } else if(section==="merge"){
      root.replaceChildren(mergePanel(data.categories));
    } else if(section==="settings"){
      const allow=netText(draft.Exceptions,"10.0.0.8/32");
      const state=netOutput();
      state.textContent=i18n("تنظیمات ذخیره شده","Settings saved");
      const values=()=>[allow.value,draft.DNS||"",draft.IranDNS||""].join("\0");
      const baseline=values();
      root.dataset.dirty="false";
      root.oninput=()=>{
        root.dataset.dirty=String(values()!==baseline);
        state.textContent=values()===baseline?i18n("تنظیمات ذخیره شده","Settings saved"):i18n("تغییرات ذخیره نشده","Unsaved changes");
      };
      root.replaceChildren(netCard(i18n("حفاظت شبکه داخلی","Private network protection"),
        netNote(i18n("اتصال پروکسی به آدرس‌های خصوصی، محلی و لینک‌محلی به‌صورت پیش‌فرض بسته است. فقط مقصدهای مورد اعتماد را مستثنا کنید.","Private, local and link-local destinations are blocked by default. Only allow trusted destinations.")),
        netField(i18n("استثناهای IP یا CIDR، هر خط یک مورد","IP or CIDR exceptions, one per line"),allow),
        netNote(i18n("برای اجازه به یک دستگاه، فقط IP آن را وارد کنید. با خالی کردن فهرست و ذخیره، همهٔ استثناها حذف می‌شوند.","Enter one device IP to allow just that device. Save an empty list to remove all exceptions.")),
        ),dnsEditor(draft),state,
        netAction(i18n("ذخیره شبکه و DNS","Save network and DNS"),out,async()=>{draft.Exceptions=allow.value.trim();await save();},true),out);
    } else {
      const listener=draft.Extra.find(l=>l.ID===selectedListener);
      const profile=listener?.Profile||draft.Main;
      const inputs=[{ID:"",Name:i18n("پروکسی اصلی","Main proxy"),Port:S.proxy.port,Profile:draft.Main},...draft.Extra];
      const pick=h("div",{class:"inbound-list",role:"group","aria-label":i18n("پورت ورودی","Inbound port")},inputs.map(x=>{
        const p=x.Profile,kind=p.Fixed?"fixed":p.Lane||"";
        return h("button",{type:"button","aria-pressed":String(x.ID===selectedListener),onclick:()=>{
          if(x.ID===selectedListener)return;
          if(JSON.stringify(draft)!==baseline&&!confirm(i18n("تغییرات ذخیره‌نشده کنار گذاشته شود؟","Discard unsaved changes?")))return;
          selectedListener=x.ID;comparing=false;draw(data);
          root.querySelector('.inbound-list [aria-pressed=true]')?.focus({preventScroll:true});
        }},h("bdi",{class:"port-number",dir:"ltr"},x.Port),h("strong",{dir:"auto"},x.Name),
          h("small",{},laneKinds().find(([k])=>k===kind)?.[1],p.Paused?i18n(" · متوقف"," · Paused"):""));
      }));
      const editor=profileEditor(profile,data.categories,data.traffic[selectedListener]||[],!!listener);
      const shared=!profile.Lane&&!profile.Fixed;
      const baseline=JSON.stringify(draft);
      const state=h("span",{class:"route-state",role:"status"});
      const reset=netButton(i18n("بازگردانی","Reset"),()=>{if(confirm(i18n("تغییرات ذخیره‌نشده کنار گذاشته شود؟","Discard unsaved changes?")))draw(data);});
      const commit=netAction(i18n("اعمال تغییرات","Apply changes"),out,async()=>{
        desk.inert=true;
        try{await save();}finally{desk.inert=false;}
      },true);
      const test=routeTester(selectedListener,profile,()=>JSON.stringify(draft)!==baseline);
      const bulk=batchTester(selectedListener,profile);
      const services=shared?viewServices():null;
      const comparison=h("div",{hidden:true});
      const stats=routeMeters(selectedListener,data);
      const tools=ruleFiles(profile,editor.redraw);
      const fold=(label,...items)=>h("details",{class:"net-detail"},h("summary",{},label),...items);
      const panes=[
        shared&&["paths",i18n("سرویس‌ها","Services"),h("div",{class:"stack"},services,comparison)],
        ["rules",i18n("قوانین","Rules"),h("div",{class:"stack"},
          !shared&&netCard(listener.Name,
            netNote(profile.Fixed?i18n("گذرگاه ثابت: ","Fixed exit: ")+routeName(profile.Fixed):
              i18n("این دالان مستقل است. برای تغییر فهرست مقصدها و گذرگاه، دالان را ویرایش کنید.","This lane is independent. Edit the lane to change its destinations and exit.")),
            netButton(i18n("ویرایش دالان","Edit lane"),()=>{editLaneID=listener.ID;location.hash="#lanes";})),
          !profile.Fixed&&editor.manual,
          shared&&fold(i18n("دسته‌ها و مسیر پیش‌فرض","Categories and default"),editor.categories),
          !profile.Fixed&&fold(i18n("ورود و خروج فایل قوانین","Import and export rules"),tools),
          fold(i18n("آمار قوانین","Rule statistics"),stats.node))],
        ["test",i18n("آزمایش مسیر","Test route"),h("div",{class:"stack"},test.node,fold(i18n("آزمایش گروهی","Batch test"),bulk.node))]
      ].filter(Boolean);
      const nav=h("nav",{class:"route-nav","aria-label":i18n("ابزارهای روتینگ","Routing tools")});
      const content=h("div",{class:"route-body"});
      function show(key){
        activePane=panes.some(([id])=>id===key)?key:"rules";
        history.replaceState({pane:activePane,listener:selectedListener,compare:comparing},"");
        panes.forEach(([id,,node],i)=>{
          node.hidden=id!==activePane;
          nav.children[i].setAttribute("aria-pressed",String(id===activePane));
        });
        if(activePane==="paths")desk.refreshLive();
      }
      for(const [id,title,node] of panes){
        nav.append(h("button",{type:"button",onclick:()=>show(id)},routeIcon(id),title));
        content.append(node);
      }
      const summary=h("div",{class:"route-summary"});
      function totals(){
        const count=profile.Rules.filter(r=>!r.Disabled).length;
        const fallback=profile.Lane?(profile.Lane==="iran-split"?profile.World:"block"):profile.Fixed||profile.Default||(listener && draft.Main.Default)||S.settings.other||"direct";
        fill(summary,routeMetric(i18n("قانون فعال","Active rules"),fa(count)),shared?routeMetric(i18n("سرویس روشن","Enabled services"),fa(S.services.filter(s=>s.enabled).length)):routeMetric(i18n("گذرگاه","Exit"),routeName(profile.Fixed||profile.Primary)),
          routeMetric(i18n("گذرگاه متصل","Online exits"),fa(S.exits.filter(x=>x.enabled&&liveExit(x.id).up).length)),
          routeMetric(profile.Fixed?i18n("خروجی ثابت","Fixed exit"):i18n("مسیر پیش‌فرض","Default route"),routeName(fallback)));
      }
      let previous=baseline;
      function sync(){
        const current=JSON.stringify(draft);
        const dirty=current!==baseline;
        state.textContent=dirty?i18n("تغییرات ذخیره نشده","Unsaved changes"):i18n("تنظیمات ذخیره شده","Settings saved");
        state.dataset.dirty=String(dirty);
        reset.hidden=!dirty;
        commit.hidden=!dirty;
        state.hidden=!dirty;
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
        h("div",{class:"route-bar"},h("div",{class:"inbound-title"},routeIcon("paths"),
          h("strong",{},i18n("پورت ورودی","Inbound port")),h("a",{href:"#lanes"},i18n("مدیریت دالان‌ها","Manage lanes"))),
          pick,netRow(state,reset,commit),out),
        profile.Lane&&netNote(i18n("دالان مستقل است. دسته‌ها و مسیر سرویس‌های عمومی اعمال نمی‌شوند. فقط دالان سفارشی قوانین دستی مجاز را می‌پذیرد؛ در بقیه فقط قوانین مسدودسازی اعمال می‌شوند.","Independent lane. Global services and categories are ignored. Manual rules are deny-only outside Custom mode.")),
        h("div",{class:"route-layout"},nav,content));
      panes.find(([key])=>key==="rules")[2].prepend(summary);
      desk.compare=enabled=>{
        comparing=enabled;
        services.hidden=enabled;
        comparison.hidden=!enabled;
        if(enabled){
          access.compare=true;
          comparison.replaceChildren(viewTests());
        }
        show("paths");
      };
      desk.testService=sv=>{show("test");test.run(sv);};
      desk.refreshLive=()=>{
        totals();
        if(activePane==="paths" && shared){
          if(!comparing)refreshServices(services);
          else if(!comparison.contains(document.activeElement)){
            const offset=$(".matrix-scroll",comparison)?.scrollLeft;
            drawAccess($(".access-results",comparison));
            if(offset && $(".matrix-scroll",comparison))$(".matrix-scroll",comparison).scrollLeft=offset;
          }
        }
        if(activePane==="rules" && stats.node.parentElement.open)stats.refresh();
      };
      stats.node.parentElement.ontoggle=()=>{if(stats.node.parentElement.open)stats.refresh();};
      desk.addEventListener("rulesimported",sync);
      root.replaceChildren(desk);
      totals();
      const initial=takePanelIndex(panes.length,-1);
      if(shared&&comparing){const previous=activePane;desk.compare(true);activePane=previous;}
      show(initial<0 ? activePane : panes[initial][0]);
      sync();
    }
  }
  function load(){api("GET","routing").then(draw).catch(e=>root.replaceChildren(netNote(e.message),netButton(i18n("تلاش دوباره","Retry"),load)));}
  load();
  return root;
}

function profileEditor(profile,categories,traffic,extra){
  const denyOnly=profile.Lane && profile.Lane!=="custom";
  const choices=denyOnly?targets().filter(([id])=>id==="block"):targets();
  profile.Rules ||= [];
  profile.Categories ||= {};
  const rows=h("div",{class:"rule-list"});
  const rules=profile.Rules;
  const meters=new Map(rules.map((r,i)=>[r,traffic[i]]));
  const search=netInput("",i18n("جست‌وجوی نام، دامنه، IP یا خروجی","Search name, domain, IP or exit"),"search");
  search.dir="auto";
  search.setAttribute("aria-label",i18n("جست‌وجوی قوانین","Search rules"));
  const countLabel=h("span",{class:"muted"});
  const selected=new Set();
  const selection=h("span",{role:"status"});
  const selectAll=h("input",{type:"checkbox","aria-label":i18n("انتخاب قوانین نمایان","Select visible rules"),onchange:()=>{
    rules.forEach((r,i)=>{
      if(!rows.children[i].hidden)selectAll.checked?selected.add(r):selected.delete(r);
    });
    summarize();
  }});
  function applyGroup(action){
    if(action==="delete"&&!confirm(i18n(`${fa(selected.size)} قانون انتخاب‌شده از پیش‌نویس حذف شود؟`,`Delete ${fa(selected.size)} selected rules from the draft?`)))return;
    for(let i=rules.length-1;i>=0;i--){
      if(!selected.has(rules[i]))continue;
      if(action==="delete")rules.splice(i,1);
      else rules[i].Disabled=action==="off";
    }
    selected.clear();
    redraw();
  }
  const groupActions=netRow(selection,netButton(i18n("فعال‌سازی","Enable"),()=>applyGroup("on")),
    netButton(i18n("غیرفعال‌سازی","Disable"),()=>applyGroup("off")),netButton(i18n("حذف گروهی","Delete selected"),()=>applyGroup("delete"),"danger"));
  const group=h("div",{class:"rule-group"},h("label",{},selectAll,i18n(" انتخاب همهٔ نتایج"," Select all results")),groupActions);
  const warning=h("div",{class:"rule-warning",role:"status"});
  const filter=netSelect([["",i18n("همهٔ خروجی‌ها","All exits")],...targets()],"",()=>summarize());
  filter.setAttribute("aria-label",i18n("فیلتر خروجی قوانین","Filter by exit"));
  const noMatch=netNote(i18n("قانونی با این مشخصات پیدا نشد.","No matching rules."));
  function summarize(){
    const query=search.value.trim().toLowerCase();
    const all=rules.findIndex(r=>!r.Disabled && !r.Domains && !r.IPs && !r.Ports && !r.Network && !r.Torrent);
    const shadow=all>=0 && rules.slice(all+1).some(r=>!r.Disabled);
    warning.hidden=all<0;
    warning.textContent=all<0?"":i18n(`قانون ${fa(all+1)} بدون شرط است و همهٔ مقصدها را پوشش می‌دهد.`,`Rule ${fa(all+1)} has no conditions and matches all destinations.`)+
      (shadow?i18n(" قوانین بعدی به مرحلهٔ تطبیق نمی‌رسند."," Later rules will never match."):"");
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
    selection.textContent=fa(selected.size)+i18n(" انتخاب"," selected");
    selectAll.checked=shown>0&&selected.size===shown;
    selectAll.indeterminate=selected.size>0&&selected.size<shown;
    noMatch.hidden=!rules.length || shown>0;
    countLabel.textContent=query||filter.value?i18n(`${fa(shown)} از ${fa(rules.length)} قانون`,`${fa(shown)} of ${fa(rules.length)} rules`):
      i18n(`${fa(rules.filter(r=>!r.Disabled).length)} قانون فعال`,`${fa(rules.filter(r=>!r.Disabled).length)} active rules`);
  }
  search.oninput=summarize;
  function redraw(open=-1){
    if(open>=0) search.value=filter.value="";
    rows.replaceChildren();
    if(!rules.length) rows.append(h("div",{class:"rule-empty"},routeIcon("paths"),
      h("div",{},h("b",{},i18n("مسیریابی خودکار است","Automatic routing")),netNote(i18n("هنوز قانون دستی ندارید. مسیرها از روی سرویس‌ها و دسته‌های فعال انتخاب می‌شوند.","No manual rules yet. Enabled services and categories determine the route.")))));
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
          h("span",{class:"rule-title"},h("b",{},r.Name||i18n("قانون تازه","New rule")),
            h("small",{dir:"auto"},conditions.join(" · ")||i18n("همهٔ مقصدها","All destinations"))),
          h("span",{class:"rule-to"},x?gatewayLogo(x.kind):null,r.Disabled?i18n("خاموش","Off"):routeName(r.Target)),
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
        netNote(i18n(`${fa(count?.Connections||0)} اتصال · ${fa(count?.Bytes||0)} بایت از شروع برنامه`,`${fa(count?.Connections||0)} connections · ${fa(count?.Bytes||0)} bytes since startup`)),
        h("div",{class:"row2"},field("Name",i18n("نام قانون","Rule name"),i18n("نام","Name")),
          netField(i18n("خروجی","Exit"),netSelect(choices,r.Target,ev=>{r.Target=ev.target.value;caption();}))),
        field("Domains",i18n("دامنه‌ها · هر خط یک الگو","Domain patterns, one per line"),"example.com\nfull:example.org\nkeyword:news\nregexp:^api\\.\ngeosite:google",true),
        field("IPs",i18n("IP و محدوده","IPs and ranges"),"1.1.1.1\n8.8.8.0/24\ngeoip:ir",true),
        h("div",{class:"row2"},field("Ports",i18n("پورت یا بازه","Port or range"),"80,443,8000-9000"),
          netField(i18n("شبکه","Network"),netSelect([["",i18n("همه","All")],["tcp","TCP"],["udp","UDP"]],r.Network,e=>{r.Network=e.target.value;caption();}))),
        h("label",{},h("input",{type:"checkbox",checked:r.Torrent,onchange:e=>{r.Torrent=e.target.checked;caption();}}),i18n(" فقط دست‌دهی BitTorrent روی TCP"," BitTorrent handshake only (TCP)")),
        netRow(i>0&&netButton(i18n("↑ بالاتر","\u2191 Up"),()=>move(-1)),i<rules.length-1&&netButton(i18n("↓ پایین‌تر","\u2193 Down"),()=>move(1)),
          netButton(r.Disabled?i18n("روشن","On"):i18n("خاموش","Off"),()=>{r.Disabled=!r.Disabled;redraw(i);}),
          netButton(i18n("تکثیر","Duplicate"),()=>{rules.splice(i+1,0,{...r,Name:(r.Name||i18n("قانون","Rule"))+i18n(" · کپی"," \u00b7 Copy")});redraw(i+1);}),
          netButton(i18n("حذف","Delete"),()=>{if(confirm(i18n("این قانون حذف شود؟","Delete this rule?"))){selected.delete(r);rules.splice(i,1);redraw();}},"danger")));
      const check=h("input",{type:"checkbox",class:"rule-check","aria-label":i18n("انتخاب قانون ","Select rule ")+fa(i+1),
        onchange:()=>{check.checked?selected.add(r):selected.delete(r);summarize();}});
      rows.append(h("div",{class:"rule-item"},check,line));
    });
    summarize();
  }
  rows.oninput=rows.onchange=e=>{if(!search.value&&!filter.value&&!e.target.matches(".rule-check"))summarize();};
  redraw();
  function create(initial){
    rules.push({Name:"",Target:denyOnly?"block":"direct",...initial});
    redraw(rules.length-1);
    const row=$("details[open]",rows);
    row.scrollIntoView({block:"nearest"});
    $("input",row).focus({preventScroll:true});
  }
  const destination=netInput("","example.com / 192.0.2.1");
  const quickTarget=netSelect(choices,denyOnly?"block":"direct"),quickError=netOutput();
  function quickRule(){
    const value=destination.value.trim();
    const ip=value.includes(":")||/^[\d.]+(?:\/\d+)?$/.test(value);
    if(!value || (ip ? !/^[a-f\d.:]+(?:\/\d+)?$/i.test(value) :
      !/^[\p{L}\p{N}_-]+(?:\.[\p{L}\p{N}_-]+)*\.?$/u.test(value))){
      quickError.textContent=i18n("فقط دامنه یا IP را بدون پروتکل و مسیر وارد کنید.","Enter a domain or IP without protocol or path.");
      return;
    }
    create({Name:value,Target:quickTarget.value,...(ip?{IPs:value}:{Domains:value.replace(/\.$/,"")})});
    destination.value="";
    quickError.replaceChildren();
  }
  const manual=netCard(h("span",{class:"rules-title"},i18n("ترتیب اجرای قوانین","Rule order"),countLabel),
    h("div",{class:"rule-tools field"},search,filter,netButton(i18n("＋ افزودن قانون","\uff0b Add rule"),()=>create({}),true)),
    h("details",{class:"net-detail"},h("summary",{},i18n("افزودن سریع دامنه یا IP","Quick add domain or IP")),
      netRow(netField(i18n("مقصد","Destination"),destination),netField(i18n("خروجی","Exit"),quickTarget),netButton(i18n("افزودن به پیش‌نویس","Add to draft"),quickRule)),quickError),
    !denyOnly&&h("div",{class:"rule-presets"},h("b",{},i18n("الگوی آماده","Presets")),
      [[i18n("تبلیغات","Ads"),{Domains:"geosite:category-ads-all",Target:"block"}],[i18n("ایران مستقیم","Iran direct"),{IPs:"geoip:ir"}],
       [i18n("وب امن","HTTPS"),{Ports:"443",Network:"tcp"}],[i18n("مسدودسازی تورنت","Block torrents"),{Network:"tcp",Torrent:true,Target:"block"}]]
       .map(([name,fields])=>netButton(name,()=>create({Name:name,...fields})))),
    warning,group,rows,noMatch,
    !profile.Lane&&netNote(i18n("اولین قانون منطبق ملاک است. مسیر ثابت و اولویت سرویس بر قوانین عادی مقدم‌اند؛ قانون مسدودسازیِ منطبق همچنان اعمال می‌شود.","The first matching rule counts. Pins and priorities override ordinary routes. A matching block still applies.")),
    h("details",{class:"net-detail"},h("summary",{},i18n("راهنمای الگوها","Pattern guide")),
      netNote(i18n("دامنه ساده شامل زیردامنه است. برای تطبیق دقیق، بخشی و عبارت منظم از full:، keyword: و regexp: استفاده کنید. فهرست‌های داخلی با geosite: و geoip: و فایل‌های پوشه geo یا 3x-ui با ext:filename.dat:tag خوانده می‌شوند.","Domains include subdomains. Use full: for exact matches, keyword: for substrings and regexp: for regex. Use geosite: or geoip: for built-in lists and ext:filename.dat:tag for geo or 3x-ui files."))));
  const categoriesCard=netCard(i18n("دسته‌های هوشمند","Smart categories"),netNote(i18n("پس از قوانین دستی، ابتدا مسیر سرویس‌های روشن و سپس دسته‌های زیر بررسی می‌شود.","After manual rules, enabled services are checked before these categories.")),
    h("div",{class:"net-cats"},categories.map(c=>netField(c.Name,netSelect([["",i18n("بدون قانون","No rule")],...targets()],profile.Categories[c.ID],
      ev=>profile.Categories[c.ID]=ev.target.value)))),
    netField(i18n("سایر مقصدها","Other destinations"),netSelect([["",extra?i18n("طبق پروکسی اصلی","Use main proxy settings"):i18n("طبق تنظیمات عمومی","Use global settings")],...targets()],profile.Default,e=>profile.Default=e.target.value)));
  const fixed=netNote(i18n("پورت خروجی ثابت دارد. برای اجرای قوانین، در «دسته‌ها و پیش‌فرض» حالت «با روتینگ» را انتخاب کنید.","This port has a fixed exit. Choose Routed in Categories and default to use rules."));
  function mode(){
    manual.hidden=categoriesCard.hidden=!!profile.Fixed;
    fixed.hidden=!profile.Fixed;
  }
  mode();
  return {manual:h("div",{class:"stack"},fixed,manual),redraw,
    categories:h("div",{class:"stack"},extra&&netCard(i18n("حالت پروکسی","Proxy mode"),
      netField(i18n("مسیر","Route"),netSelect([["",i18n("با روتینگ","Routed")],...targets().map(([id,t])=>[id,i18n("ثابت · ","Fixed \u00b7 ")+t])],profile.Fixed,e=>{profile.Fixed=e.target.value;mode();})),
      netNote(i18n("در حالت ثابت اگر گذرگاه در دسترس نباشد، اتصال رد می‌شود.","Fixed mode rejects connections if the selected exit is unavailable."))),categoriesCard)};
}

function routeTester(id,profile,dirty){
  const host=netInput("","example.com"),port=netInput("443","","number"),protocol=netSelect([["tcp","TCP"],["udp","UDP"],["torrent","BitTorrent"]]);
  const out=netOutput();
  host.required=port.required=true;
  port.min=1;port.max=65535;
  const run=h("button",{class:"pill dark",type:"submit"},i18n("بررسی مسیر","Check route"));
  let revision=0;
  function invalidate(){revision++;out.replaceChildren();run.disabled=false;}
  function result(title,d){
    const x=exitOf(d.Target);
    const stages=profile.Lane?{protection:i18n("حفاظت","Protection"),lane:i18n("سیاست دالان","Lane policy"),"lane-iran":i18n("ایران","Iran"),"lane-default":i18n("خارج از فهرست","Unlisted")}:{protection:i18n("حفاظت","Protection"),fixed:i18n("پورت ثابت","Fixed port"),deny:i18n("منع دستی","Manual block"),selection:i18n("انتخاب سرویس","Service selection"),
      manual:i18n("قانون دستی","Manual rule"),automatic:i18n("انتخاب خودکار","Automatic"),category:i18n("دسته","Category"),fallback:i18n("پیش‌فرض","Default")};
    if(d.Stage==="udp")stages.udp=i18n("محدودیت UDP","UDP restriction");
    return h("div",{class:"route-result","data-block":String(d.Target==="block")},
      h("ol",{class:"route-stages","aria-label":i18n("ترتیب تصمیم‌گیری","Decision order")},Object.entries(stages).map(([id,label],i)=>
        h("li",{"aria-current":d.Stage===id?"step":null},fa(i+1)+" · "+label))),
      h("small",{},title),netRow(x?gatewayLogo(x.kind):null,h("b",{},routeName(d.Target)),
        x ? measuredIP(x.id) || i18n("خروجی در دسترس نیست","Exit unavailable") : null),
      h("span",{},d.Index?i18n(`قانون ${fa(d.Index)} · `,`Rule ${fa(d.Index)} · `):"",d.Reason),
      h("small",{},i18n("IP مقصد: ","Destination IP: "),ltr(d.Address||"—")," · DNS: ",d.DNS||"—"));
  }
  async function compare(ev){
    ev.preventDefault();
    const token=++revision;
    const q={Listener:id,Host:host.value.trim(),Port:Number(port.value),Network:protocol.value==="udp"?"udp":"tcp",Torrent:protocol.value==="torrent"};
    run.disabled=true;
    out.textContent=i18n("در حال بررسی مسیرها…","Checking routes\u2026");
    try{
      if(!dirty()){
        const saved=await api("POST","routing/test",q);
        if(token!==revision)return;
        const sv=!profile.Lane&&!profile.Fixed&&S.services.find(s=>s.enabled&&s.domains.some(d=>d.toLowerCase()===q.Host.toLowerCase()));
        fill(out,result(i18n("تصمیم قوانین ذخیره‌شده","Saved rule decision"),saved),
          sv&&q.Network==="tcp"&&q.Port===443&&!q.Torrent&&saved.Target!=="block"&&
            inspectBox(sv,saved.Target));
        return;
      }
      const [saved,preview]=await Promise.all([api("POST","routing/test",q),api("POST","routing/preview",{...q,Profile:profile})]);
      if(token!==revision)return;
      fill(out,h("strong",{},saved.Target===preview.Target?i18n("خروجی تغییر نمی‌کند","Exit unchanged"):i18n("خروجی تغییر می‌کند","Exit will change")),
        h("div",{class:"route-pair"},result(i18n("مسیر ذخیره‌شده","Saved route"),saved),result(i18n("پیش‌نمایش قوانین","Rule preview"),preview)));
    }catch(err){if(token===revision)out.textContent=err.message;}
    finally{if(token===revision)run.disabled=false;}
  }
  const form=h("form",{class:"route-query",onsubmit:compare,oninput:invalidate},
    netField(i18n("دامنه یا IP","Domain or IP"),host),netField(i18n("پورت","Port"),port),netField(i18n("شبکه","Network"),protocol),run);
  const sites=profile.Lane?[]:S.services.filter(x=>x.enabled && x.domains?.length).slice(0,6);
  const node=netCard(i18n("آزمایش مسیر","Test route"),form,sites.length?netRow(...sites.map(sv=>
    netButton(sv.name,()=>{host.value=sv.domains[0];invalidate();form.requestSubmit();}))):null,
    out,netNote(i18n("هر دو مسیر با DNS ذخیره‌شده بررسی می‌شوند. این آزمون مسیر را مشخص می‌کند و اتصال به سایت را نمی‌سنجد.","Both routes use saved DNS. This predicts routing without testing site access.")));
  return {node,invalidate,run(sv){
    host.value=sv.domains[0];protocol.value="tcp";port.value="443";
    invalidate();form.requestSubmit();host.focus();
  }};
}
function dnsEditor(draft){
  const host=netInput("","example.ir"),out=netOutput();
  const publicDns=netText(draft.DNS,"IP");
  publicDns.oninput=()=>draft.DNS=publicDns.value.trim();
  const preset=(label,ips)=>netButton(label,()=>{
    publicDns.value=ips.join("\n");
    publicDns.dispatchEvent(new Event("input",{bubbles:true}));
  });
  function field(label,key){
    const box=netText(draft[key],"IP");
    box.oninput=()=>draft[key]=box.value.trim();
    return netField(label,box);
  }
  return netCard(i18n("DNS تفکیکی","Split DNS"),netNote(i18n("روی همهٔ پروکسی‌ها اعمال می‌شود. هر خط یک IP. خالی گذاشتن DNS ایران تفکیک را خاموش می‌کند.","Applies to all proxies. One IP per line. Leave Iranian DNS blank to disable split DNS.")),
    field(i18n("DNS ایران برای دامنه‌های ایرانی","Iranian DNS for Iranian domains"),"IranDNS"),netField(i18n("DNS عمومی · خالی یعنی سیستم","Public DNS · blank for system default"),publicDns),
    netRow(preset("Quad9",["9.9.9.9","149.112.112.112"]),preset("Cloudflare Security",["1.1.1.2","1.0.0.2"])),
    netNote(i18n("این گزینه‌ها DNS عمومی را پس از ذخیره تغییر می‌دهند. دامنه‌های هدایت‌شده به WireGuard از DNS داخل تونل استفاده می‌کنند.","Presets change public DNS only after saving. Domains routed to WireGuard use in-tunnel DNS.")),
    netField(i18n("آزمایش تنظیمات ذخیره‌شده","Test saved settings"),host),
    netAction(i18n("امتحان DNS","Test DNS"),out,async()=>{
      const result=await api("POST","dns/test",{Host:host.value.trim()});
      return h("div",{},result.resolver,h("p",{dir:"ltr"},result.addresses.join(" · ")));
    }),out);
}
function geoPanel(){
  const out=netOutput();
  return netCard(i18n("فهرست‌های جغرافیایی","Geographic lists"),netNote(i18n("داده‌های V2Fly و DB-IP برای قوانین دامنه و IP. در Xray از نام فایل‌های دانلودشده استفاده کنید.","V2Fly and DB-IP data for domain and IP rules. Use the downloaded filenames in Xray.")),
    netRow(...["geosite.dat","geoip.dat"].map(name=>h("a",{href:"api/routing/files/"+name,download:"darvazeh-"+name},name))),
    netAction(i18n("نصب کنار 3x-ui","Install for 3x-ui"),out,async()=>{
      if(!confirm(i18n("فایل‌های جغرافیایی دروازه در پوشهٔ 3x-ui نصب شوند؟","Install geographic files in the 3x-ui folder?")))return i18n("لغو شد","Cancelled");
      await api("POST","routing/install");return i18n("نصب شد. Xray را دوباره راه‌اندازی کنید.","Installed. Restart Xray.");
    }),out);
}

let editLaneID="";
function proxyPanel(draft,save,out,usage={},stats={}){
  const modes=laneKinds();
  const rows=h("div",{class:"stack lane-list"});
  const readings=new Map();
  let nextRefresh=0;
  rows.refreshLive=async()=>{
      if(!readings.size || rows.hidden || Date.now()<nextRefresh)return;
    nextRefresh=Date.now()+10000;
    try{
      const data=await api("GET","routing");
      for(const [id,update] of readings)update(data.usage?.["lane:"+id],data.lanes?.[id]);
    }catch{for(const update of readings.values())update(null,null,true);}
  };
  const main={ID:"",Name:i18n("اصلی","Main"),Port:S.proxy.port,Listen:S.proxy.listen,User:S.proxy.user,Pass:S.proxy.pass};
  function renderRows(){
    rows.replaceChildren();
    for(const x of [main,...draft.Extra]){
      const address=x.Listen==="127.0.0.1"?"127.0.0.1":location.hostname;
      const credentials=x.User?`${encodeURIComponent(x.User)}:${encodeURIComponent(x.Pass)}@`:"";
      const server={address,port:x.Port};
      if(x.User)server.users=[{user:x.User,pass:x.Pass}];
      const snippet={tag:x.ID?"darvazeh-"+x.ID:"darvazeh",protocol:"socks",settings:{servers:[server]}};
      const observed=netOutput(),summary=h("small",{class:"lane-reading"});
      const profile=x.Profile||{},type=profile.Fixed?"fixed":profile.Lane||"";
      if(profile.Lane){
        const read=(u,s,failed)=>fill(summary,failed?i18n("دریافت آمار ناموفق بود","Statistics unavailable"):[
          [i18n("فعال","Active"),fa(s?.active||0)],[i18n("مسدود","Blocked"),fa(s?.blocked||0)],
          [i18n("امروز","Today"),volume(u?.day||0)],[i18n("ماه","Month"),volume(u?.month||0)]
        ].map(([label,value])=>h("span",{},label,h("bdi",{dir:"ltr"},value))));
        readings.set(x.ID,read);read(usage["lane:"+x.ID],stats[x.ID]);
      }
      const learn=action=>async()=>{
        try{
          const list=await api("POST","lane-learning",{id:x.ID,action});
          observed.replaceChildren(action==="start"?i18n("مشاهده برای ۵ دقیقه فعال شد.","Observing for five minutes."):
            list.length?h("pre",{dir:"ltr"},list.join("\n")):i18n("فهرست خالی است.","Empty list."));
        }catch(err){observed.textContent=err.message;}
      };
      const kind=modes.find(m=>m[0]===type)?.[1];
      rows.append(h("article",{class:"lane-record"},
        h("div",{class:"lane-caption"},h("bdi",{class:"port-number",dir:"ltr"},x.Port),
          h("strong",{dir:"auto"},x.Name),h("span",{},kind),profile.Lane&&profile.Paused&&h("b",{},i18n("متوقف","Paused"))),
        netRow(ltr(`${address}:${x.Port}`),routeIcon("paths"),h("bdi",{},type?routeName(profile.Fixed||profile.Primary):i18n("مسیرهای مشترک","Shared routes")),
          profile.Lane&&profile.Alternate&&netNote(i18n("جایگزین: ","Backup: ")+routeName(profile.Alternate))),
        profile.Lane&&summary,
        netRow(netButton(i18n("مدیریت","Manage"),()=>x.ID?edit(x):location.hash="#connect",true),
          netButton(i18n("راه‌نامه","Routing"),()=>{selectedListener=x.ID;location.hash="#routing";}),
          netButton(i18n("اتصال به اویرا","Connect to Ovira"),()=>{
            const tag=prompt(i18n("تگ اینباند اویرا یا Xray","Ovira or Xray inbound tag"))?.trim();
            if(tag)copy(JSON.stringify({outbounds:[snippet],routing:{rules:[{type:"field",inboundTag:[tag],outboundTag:snippet.tag}]}},null,2));
          })),
        h("details",{class:"net-detail"},h("summary",{},i18n("کپی و گزینه‌های بیشتر","Copy and more options")),
          x.ID&&netNote(i18n("شناسه ربات: ","Bot ID: ")+x.ID),netRow(
          netButton(i18n("کپی SOCKS5","Copy SOCKS5"),()=>copy(`socks5://${credentials}${address}:${x.Port}`)),
          netButton(i18n("کپی Xray","Copy Xray"),()=>copy(JSON.stringify(snippet,null,2))),
          x.ID&&netButton(i18n("تکثیر","Duplicate"),()=>edit({...structuredClone(x),ID:"",Port:"",User:"",Pass:"",Listen:"127.0.0.1"})),
          x.ID&&netButton(i18n("حذف","Delete"),async()=>{if(confirm(i18n("پورت و قوانین آن حذف شوند؟","Delete this port and its rules?"))){
            const prev=draft.Extra;draft.Extra=prev.filter(y=>y!==x);
            try{await save();}catch(e){draft.Extra=prev;toast(e.message,true);}
          }},"danger"))),
        x.Profile?.Lane&&h("details",{class:"net-detail"},h("summary",{},i18n("یادگیری مقصدها","Learn destinations")),
          netNote(i18n("حداکثر ۱۰۰ مقصد در حافظه برای ۵ دقیقه. شروع، فهرست قبلی را پاک می‌کند. مقصدها را پیش از افزودن دستی بررسی کنید.","Up to 100 destinations in memory for five minutes. Start clears the previous list. Review before adding manually.")),
          netRow(netButton(i18n("شروع","Start"),learn("start")),netButton(i18n("مشاهده","Show"),learn("show")),netButton(i18n("پاک کردن","Clear"),learn("clear"))),observed)));
    }
  }
  const form=h("div",{class:"stack lane-wizard",hidden:true});
  const create=netButton(i18n("＋ ساخت دالان","＋ New lane"),()=>edit(),true);
  function edit(x){
    const name=netInput(x?.Name),port=netInput(x?.Port,"1081","number"),user=netInput(x?.User),pass=netInput(x?.Pass,"","password");
    name.dir="auto";
    const listen=netSelect([["127.0.0.1",i18n("فقط سرور","Local only")],["0.0.0.0",i18n("عمومی با رمز","Public with password")]],x?.Listen);
    if(!x?.Port){
      const used=new Set([main.Port,...draft.Extra.map(row=>row.Port),S.panel_address.port]);
      let candidate=main.Port;
      do{candidate=candidate>=65535?1024:candidate+1;}while(used.has(candidate));
      port.value=candidate;
    }
    const p=structuredClone(x?.Profile||{}),fixed=netSelect(targets(),p.Fixed||"direct");
    let mode=p.Fixed?"fixed":p.Lane||"";
    let selected=!!x;
    const exits=targets().filter(([id])=>id!=="block");
    const primary=netSelect(exits,p.Primary||"direct"),alternate=netSelect([["","—"],...exits],p.Alternate),world=netSelect(targets(),p.World||"direct");
    const domains=netText(p.AllowDomains,"game.example"),deny=netText(p.DenyDomains,"example.com"),ips=netText(p.AllowIPs,"IP / CIDR"),dns=netInput(p.LaneDNS,i18n("سیستم","System"));
    const daily=netInput((p.Daily||0)/1048576,"0","number"),monthly=netInput((p.Monthly||0)/1048576,"0","number");
    const check=k=>h("input",{type:"checkbox",checked:!!p[k]});
    const paused=check("Paused"),udp=check("NoUdp"),quic=check("NoQuic"),smart=check("SmartGame");
    const max=netInput(p.MaxConnections||0,"0","number");
    const speed=netInput((p.BytesPerSecond||0)/1024,"0","number");
    const presets={"Steam":["steampowered.com","steamcommunity.com","steamserver.net"],"Xbox":["xboxlive.com","xboxservices.com"],"PlayStation":["playstation.net","playstation.com"],"Riot":["riotgames.com","pvp.net"],"Epic":["epicgames.com","easyanticheat.net"],"PUBG Mobile":["pubgmobile.com"],"Call of Duty":["callofduty.com","activision.com"]};
    const games=h("details",{class:"net-detail"},h("summary",{},i18n("دامنه‌های پیشنهادی بازی","Game domain suggestions")),
      netNote(i18n("هر دکمه دامنه‌های اولیه را برای بازبینی به فرم اضافه می‌کند. بعضی از آن‌ها سایت و فروشگاه را نیز باز می‌کنند. برای محدودیت دقیق‌تر فقط میزبان‌های مورد نیاز را نگه دارید.","Buttons add starter domains for review. Some include websites and stores. Keep only required hosts for stricter filtering.")),
      netRow(...Object.entries(presets).map(([title,entries])=>netButton(title,()=>{domains.value=[...new Set([...domains.value.split(/[\s,]+/).filter(Boolean),...entries])].join("\n");}))));
    const advanced=h("details",{class:"net-detail"},h("summary",{},i18n("پیشرفته · سرعت، مصرف، DNS و UDP","Advanced · rate, quotas, DNS and UDP")),
      netNote(i18n("صفر یعنی نامحدود. DNS تونل بر DNS دالان مقدم است.","Zero means unlimited. Tunnel DNS takes precedence.")),
      h("div",{class:"net-cats"},netField("DNS",dns),netField(i18n("روزانه (MiB)","Daily (MiB)"),daily),netField(i18n("ماهانه (MiB)","Monthly (MiB)"),monthly)),
      netField(i18n("سقف اتصال هم‌زمان","Concurrent sessions"),max),
      netField(i18n("مجموع سرعت ارسال و دریافت (KiB/s) · صفر نامحدود","Combined rate (KiB/s) · 0 unlimited"),speed),
      netRow(h("label",{},paused,i18n(" توقف"," Pause")),h("label",{},udp,i18n(" بستن UDP"," Block UDP")),h("label",{},quic,i18n(" بستن QUIC"," Block QUIC"))));
    const hints=[i18n("قوانین مشترک و اولویت سرویس‌ها","Shared rules and service priorities"),
      i18n("فقط مقصدهای بازی در فهرست مجاز","Only listed game destinations"),
      i18n("مسدودسازی مقصدهای غیرایرانی","Block non-Iranian destinations"),
      i18n("دو مسیر جدا برای ایران و جهان","Separate Iranian and global exits"),
      i18n("یک مسیر برای همهٔ مقصدها","One exit for every destination"),
      i18n("فهرست مجاز و قوانین مستقل","Independent allowlist and rules")];
    const choices=h("div",{class:"lane-choices"},modes.map(([key,label],i)=>
      h("button",{type:"button","data-mode":key,onclick:()=>{
        selected=true;
        if(mode!==key){
          if((domains.value||ips.value||p.Rules?.length)&&!confirm(i18n("با تغییر نوع دالان، فهرست مجاز و قوانین قبلی پاک می‌شوند. ادامه می‌دهید؟","Changing type clears the allowlist and previous rules. Continue?")))return;
          mode=key;form.dataset.dirty="true";
          domains.value=ips.value="";
          p.Rules=[];
        }
        step(1);
      }},routeIcon(["layers","test","dns","paths","lock","settings"][i]),h("b",{},label),h("small",{},hints[i]))));
    const connection=h("div",{class:"stack"},
      h("div",{class:"net-cats"},netField(i18n("نام","Name"),name),netField(i18n("پورت پیشنهادی","Suggested port"),port),
        netField(i18n("دسترسی","Access"),listen),netField(i18n("نام کاربری","Username"),user),netField(i18n("رمز · عمومی حداقل ۸ حرف","Password · at least 8 characters for public access"),pass)),
      netNote(i18n("آزاد بودن پورت هنگام ذخیره بررسی می‌شود. برای دسترسی عمومی، فایروال را محدود کنید.","The port is checked on save. Restrict public access with your firewall.")));
    const saveButton=netAction(i18n("ذخیره دالان","Save lane"),out,async()=>{
        if(!name.value.trim() || !Number.isInteger(+port.value) || +port.value<1 || +port.value>65535)throw Error(i18n("نام و پورت معتبر وارد کنید.","Enter a name and a valid port."));
        if(listen.value==="0.0.0.0" && x?.Listen!==listen.value&&!confirm(i18n("دسترسی عمومی فعال شود؟","Enable public access?")))return i18n("لغو شد","Cancelled");
        const item={ID:x?.ID||"p"+crypto.getRandomValues(new Uint32Array(1))[0],Name:name.value.trim(),Port:Number(port.value),
          Listen:listen.value,User:user.value.trim(),Pass:pass.value,Profile:{...p,Fixed:mode==="fixed"?fixed.value:"",Lane:mode==="fixed"?"":mode,
            SmartGame:mode==="gaming"&&smart.checked,
            Primary:primary.value,Alternate:alternate.value,World:world.value,AllowDomains:domains.value.trim(),DenyDomains:deny.value.trim(),AllowIPs:ips.value.trim(),LaneDNS:dns.value.trim(),
            BytesPerSecond:Math.round(Number(speed.value)*1024),MaxConnections:Number(max.value),Daily:Math.round(Number(daily.value)*1048576),Monthly:Math.round(Number(monthly.value)*1048576),Paused:paused.checked,NoUdp:udp.checked,NoQuic:quic.checked}};
        const prev=draft.Extra;
        draft.Extra=x?.ID?prev.map(y=>y===x?item:y):[...prev,item];
        form.inert=true;
        try{await save();}finally{draft.Extra=prev;form.inert=false;}
      },true);
    const heading=h("h3",{tabindex:"-1"});
    const content=h("div",{class:"stack"});
    const controls=netRow();
    function step(index){
      const iran=mode.startsWith("iran");
      const label=modes.find(([key])=>key===mode)[1];
      heading.textContent=fa(index+1)+" / "+fa(3)+" · "+[i18n("انتخاب کاربرد","Choose purpose"),label,i18n("اتصال","Connection")+" · "+label][index];
      for(const b of choices.children)b.setAttribute("aria-pressed",String(selected&&b.dataset.mode===mode));
      for(const select of [primary,alternate]){
        select.querySelector('[value="direct"]').disabled=iran;
        if(iran && select.value==="direct")select.value="";
        if(!iran && select===primary && !select.value)select.value="direct";
      }
      if(index===0)fill(content,choices);
      else if(index===2)fill(content,connection);
      else if(!mode)fill(content,netNote(i18n("سرویس‌های عمومی روی این ورودی اعمال می‌شوند. پس از ذخیره می‌توانید قوانین اختصاصی اضافه کنید.","Shared services apply. Add input rules after saving.")));
      else if(mode==="fixed")fill(content,netField(i18n("گذرگاه ثابت","Fixed exit"),fixed));
      else fill(content,
        netNote(iran?i18n("اتصال ایران فقط با گذرگاه تأییدشدهٔ IR ممکن است. دامنه و IP اضافی هم به ایران می‌روند.","Iran requires a verified IR exit. Additional domains and IPs also use Iran."):
          i18n("مقصدهای خارج از فهرست به‌صورت پیش‌فرض مسدودند.","Unlisted destinations are blocked by default.")),
        h("div",{class:"net-cats"},netField(iran?i18n("گذرگاه ایران","Iran exit"):i18n("گذرگاه اصلی","Primary exit"),primary),
          netField(i18n("جایگزین","Backup"),alternate),mode==="iran-split"&&netField(i18n("گذرگاه جهانی","World exit"),world)),
        mode==="gaming"&&h("label",{},smart,i18n(" انتخاب هوشمند بین دو گذرگاه با توجه به تأخیر، نوسان و خطاهای آزمون سلامت"," Choose between two exits using health probe delay, variation and failures")),
        mode==="gaming"&&games,netField(iran?i18n("دامنه‌های اضافی ایران","Additional Iranian domains"):i18n("دامنه‌های مجاز","Allowed domains"),domains),
        netField("IP / CIDR",ips),netField(i18n("دامنه‌های مسدود","Blocked domains"),deny),advanced);
      fill(controls,index>0&&netButton(i18n("قبلی","Back"),()=>step(index-1)),
        index===1&&netButton(i18n("ادامه","Next"),()=>{
          if(iran&&!primary.value){out.textContent=i18n("گذرگاه ایران را انتخاب کنید.","Choose an Iranian exit.");return;}
          if(mode==="gaming"&&smart.checked&&(!alternate.value||[primary.value,alternate.value].includes("direct"))){out.textContent=i18n("برای انتخاب هوشمند دو گذرگاه قابل پایش انتخاب کنید.","Select two monitored exits for smart routing.");return;}
          if(mode&&mode!=="fixed"&&primary.value===alternate.value){out.textContent=i18n("جایگزین باید متفاوت باشد.","Choose a different backup.");return;}
          step(2);
        },true),index===2&&saveButton,netButton(i18n("انصراف","Cancel"),()=>{
          if(form.dataset.dirty==="true"&&!confirm(i18n("تغییرات کنار گذاشته شود؟","Discard changes?")))return;
          form.hidden=true;form.dataset.dirty="false";rows.hidden=create.hidden=false;create.focus();
        }));
      out.replaceChildren();
      if(form.isConnected)heading.focus();
    }
    rows.hidden=create.hidden=true;form.hidden=false;form.dataset.dirty="false";
    form.oninput=()=>form.dataset.dirty="true";
    games.onclick=()=>form.dataset.dirty="true";
    form.replaceChildren(heading,content,controls,out);
    step(x?.ID?1:0);
  }
  renderRows();
  const target=draft.Extra.find(x=>x.ID===editLaneID);
  editLaneID="";
  if(target)edit(target);
  return netCard(i18n("ورودی‌های سرور","Server inputs"),create,form,
    netNote(i18n("هر دالان یک پورت با دسترسی مشخص است. تنظیمات کپی‌شده ممکن است شامل رمز باشند.","Each lane is a port with its own access policy. Copied configurations may include a password.")),rows);
}

function mergeXray(text,snippet,categories,choices){
  const config=JSON.parse(text);
  if(!Array.isArray(config?.outbounds)||!config.outbounds.length||!config.outbounds[0]?.protocol)
    throw Error(i18n("تنظیمات کامل Xray با خروجی پیش‌فرض لازم است.","Provide a full Xray configuration with a default outbound."));
  config.routing ??= {};
  config.routing.rules ??= [];
  if(!Array.isArray(config.routing.rules))throw Error(i18n("ساختار routing.rules معتبر نیست.","Invalid routing.rules structure."));
  const tag=snippet.outbound.tag;
  if(config.outbounds[0].tag===tag || config.outbounds.some(x=>x.tag===tag&&x.protocol!=="socks"))
    throw Error(i18n("تگ دروازه با خروجی پیش‌فرض یا خروجی دیگری تداخل دارد.","DARVAZEH tag conflicts with another outbound."));
  config.outbounds=config.outbounds.filter(x=>x.tag!==tag);
  config.outbounds.push(snippet.outbound);
  const tags=new Set(config.outbounds.map(x=>x.tag).filter(Boolean));
  const generated=[];
  if(snippet.rule.domain?.length)generated.push({...snippet.rule,ruleTag:"darvazeh/services"});
  for(const c of categories){
    const target=choices.get(c.ID);
    if(!target)continue;
    if(!tags.has(target))throw Error(i18n("تگ خروجی پیدا نشد: ","Outbound tag not found: ")+target);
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
  const result=h("div",{hidden:true},netField(i18n("خروجی آماده","Generated output"),output),netButton(i18n("کپی تنظیمات","Copy configuration"),()=>copy(output.value)));
  input.oninput=()=>result.hidden=true;
  return h("details",{class:"card net-detail"},h("summary",{},i18n("ادغام تنظیمات Xray و روتینگ هوشمند","Merge Xray and smart routing")),
    netNote(i18n("تنظیمات JSON را از بخش Advanced در 3x-ui وارد کنید. پردازش در مرورگر انجام می‌شود. پیش از جایگزینی، نسخهٔ پشتیبان بگیرید.","Paste JSON from Advanced in 3x-ui. Processing stays in this browser. Back up your settings first.")),
    netField(i18n("پیکربندی کامل Xray","Full Xray configuration"),input),
    h("details",{class:"net-detail"},h("summary",{},i18n("روتینگ هوشمند اختیاری","Optional smart routing")),
      netNote(i18n("تگ خروجی موجود در Xray را برای هر دسته بنویسید. خانهٔ خالی یعنی بدون قانون. فایل‌های دروازه را از صفحهٔ روتینگ نصب کنید و Sniffing را در ورودی‌ها روشن کنید.","Enter an existing Xray outbound tag per category. Leave blank for no rule. Install geographic files from Routing and enable inbound sniffing.")),
      h("div",{class:"net-cats"},categories.map(c=>{
        const field=netInput("","outboundTag");
        field.oninput=()=>{choices.set(c.ID,field.value.trim());result.hidden=true;};
        return netField(c.Name,field);
      }))),
    netAction(i18n("ادغام","Merge"),status,()=>{
      result.hidden=true;
      output.value=mergeXray(input.value,S.snippet,categories,choices);
      result.hidden=false;
      return i18n("بعد از بررسی و ذخیره در 3x-ui، Xray را مجدداً اجرا کنید.","Review and save in 3x-ui, then restart Xray.");
    },true),status,result);
}
