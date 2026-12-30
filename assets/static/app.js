"use strict";

/* ============================ helpers ============================ */

const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
localizeShell();
const fa = (n) => Number(n).toLocaleString(LOCALE);
const SVGNS = "http://www.w3.org/2000/svg";

function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  setAttrs(el, attrs);
  append(el, kids);
  return el;
}
function s(tag, attrs, ...kids) {
  const el = document.createElementNS(SVGNS, tag);
  setAttrs(el, attrs);
  append(el, kids);
  return el;
}
function setAttrs(el, attrs) {
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k === "class") el.setAttribute("class", v);
    else if (k === "style") el.style.cssText = v; // CSSOM: allowed by the panel's CSP
    else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v === true ? "" : v);
  }
}
function append(el, kids) {
  for (const k of kids.flat()) {
    if (k == null || k === false) continue;
    el.append(k instanceof Node ? k : document.createTextNode(String(k)));
  }
}
// replaceChildren, but skipping null/false like h() does.
function fill(el, ...kids) {
  el.replaceChildren();
  append(el, kids);
}
// Fixed, trusted SVG markup (icons) only.
function art(markup, cls) {
  const t = document.createElement("template");
  t.innerHTML = markup.trim();
  const el = t.content.firstChild;
  if (cls) el.setAttribute("class", cls);
  return el;
}
const ltr = (t, cls) => h("span", { class: "ltr" + (cls ? " " + cls : ""), dir: "ltr" }, t);

function ago(iso) {
  if (!iso || iso.startsWith("0001")) return i18n("هنوز تست نشده","Not tested yet");
  const sec = Math.max(0, (Date.now() - new Date(iso)) / 1000);
  if (sec < 50) return i18n("همین الان","Just now");
  if (sec < 3600) return fa(Math.round(sec / 60)) + i18n(" دقیقه پیش"," min ago");
  if (sec < 86400) return fa(Math.round(sec / 3600)) + i18n(" ساعت پیش"," hr ago");
  return fa(Math.round(sec / 86400)) + i18n(" روز پیش"," days ago");
}
function clock(iso) {
  const d = new Date(iso);
  return d.toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });
}
function day(iso) {
  const d = new Date(iso), now = new Date();
  if (d.toDateString() === now.toDateString()) return i18n("امروز","Today");
  const y = new Date(now - 864e5);
  if (d.toDateString() === y.toDateString()) return i18n("دیروز","Yesterday");
  return d.toLocaleDateString(LOCALE, { month: "long", day: "numeric" });
}

let toastTimer;
function toast(msg, bad) {
  const t = $("#toast");
  t.textContent = msg;
  t.className = "toast show" + (bad ? " bad" : "");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.className = "toast" + (bad ? " bad" : "")), 3200);
}

async function api(method, path, body, signal) {
  const r = await fetch("api/" + path, {
    method,
    headers: { "Content-Type": "application/json", "X-DARVAZEH": "1" },
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: "same-origin",
    signal,
  });
  const data = await r.json().catch(() => ({}));
  if (r.status === 401 && path !== "login") { if(!addressChanged)showLogin(); throw new Error(serverText(data.error) || i18n("وارد نشده‌اید","Sign in required")); }
  if (!r.ok) throw new Error(serverText(data.error) || r.statusText);
  if(path==="state"){
    const labels=data.display?.[LANG];
    for(const exit of data.exits){
      const label=labels?.exits?.[exit.id];
      if(typeof label==="string" && label!==exit.name){
        exit.originalName=exit.name;
        exit.name=label;
      }
    }
    data.live.events?.forEach((event,i)=>{if(labels?.events?.[i])event.text=labels.events[i]});
  }
  if(LANG==="en"){
    if(path==="state"){
      for(const exit of data.exits){
        if((exit.id==="ipv4" && exit.name==="IPv4 سرور")||(exit.id==="ipv6" && exit.name==="IPv6 سرور")){
          exit.originalName=exit.name;
          exit.name=serverText(exit.name);
        }
      }
      for(const exit of data.live.exits||[]){
        if(exit.err)exit.err=serverText(exit.err);
        for(const result of Object.values(exit.results||{}))if(result.detail)result.detail=serverText(result.detail);
      }
      for(const service of data.live.services||[])if(service.reason)service.reason=serverText(service.reason);
      for(const event of data.live.events||[])event.text=serverText(event.text);
    }
    if(path==="routing")for(const category of data.categories||[])category.Name=serverText(category.Name);
    if(path==="dns/test")data.resolver=serverText(data.resolver);
    if(path==="routing/test" || path==="routing/preview"){
      data.DNS=serverText(data.DNS);
      if(!data.Index)data.Reason=serverText(data.Reason);
    }
    if(path==="release/status" && data.error)data.error=serverText(data.error);
  }
  return data;
}

async function act(btn, fn, done) {
  if (btn) btn.disabled = true;
  try {
    await fn();
    if (done) toast(done);
    await refresh(true);
  } catch (e) {
    toast(e.message, true);
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function copy(text) {
  try { await navigator.clipboard.writeText(text); toast(i18n("کپی شد","Copied")); }
  catch { prompt(i18n("کپی کنید:","Copy:"), text); }
}

/* ============================ art ============================ */

const ART = {
  warp: `<svg viewBox="0 0 48 48" fill="none"><path d="M14 34h21a8 8 0 0 0 1.2-15.9A11 11 0 0 0 15.4 20 7 7 0 0 0 14 34z" fill="#ffd54d"/><path d="M14 34h21a8 8 0 0 0 1.2-15.9A11 11 0 0 0 15.4 20 7 7 0 0 0 14 34z" stroke="#2c2c2c" stroke-width="2"/><path d="M20 28h10m-4-4 4 4-4 4" stroke="#2c2c2c" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  direct4: `<svg viewBox="0 0 48 48" fill="none"><rect x="10" y="9" width="28" height="12" rx="3" fill="#2c2c2c"/><rect x="10" y="25" width="28" height="12" rx="3" stroke="#2c2c2c" stroke-width="2"/><circle cx="16" cy="15" r="1.8" fill="#ffd54d"/><circle cx="16" cy="31" r="1.8" fill="#2c2c2c"/><path d="M24 15h9M24 31h9" stroke="#8b8d91" stroke-width="2" stroke-linecap="round"/><path d="M24 41v-4" stroke="#2c2c2c" stroke-width="2"/></svg>`,
  direct6: `<svg viewBox="0 0 48 48" fill="none"><rect x="10" y="9" width="28" height="12" rx="3" stroke="#2c2c2c" stroke-width="2"/><rect x="10" y="25" width="28" height="12" rx="3" fill="#2c2c2c"/><circle cx="16" cy="15" r="1.8" fill="#2c2c2c"/><circle cx="16" cy="31" r="1.8" fill="#ffd54d"/><path d="M24 15h9M24 31h9" stroke="#8b8d91" stroke-width="2" stroke-linecap="round"/><path d="M24 41v-4" stroke="#2c2c2c" stroke-width="2"/></svg>`,
  socks5: `<svg viewBox="0 0 48 48" fill="none"><circle cx="24" cy="24" r="14" fill="#ffd54d"/><path d="M18 20v-5m12 5v-5M15 20h18v4a9 9 0 0 1-18 0v-4zM24 33v6" stroke="#2c2c2c" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  psiphon: `<svg viewBox="0 0 48 48" fill="none"><circle cx="24" cy="26" r="5" fill="#ffd54d" stroke="#2c2c2c" stroke-width="2"/><path d="M15.5 17.5a12 12 0 0 1 17 0M10.5 12.5a19 19 0 0 1 27 0" stroke="#2c2c2c" stroke-width="2" stroke-linecap="round"/><path d="M24 31v9" stroke="#2c2c2c" stroke-width="2" stroke-linecap="round"/></svg>`,
  opera: `<svg viewBox="0 0 48 48" fill="none"><circle cx="24" cy="24" r="14" stroke="#2c2c2c" stroke-width="2"/><ellipse cx="24" cy="24" rx="6" ry="14" stroke="#2c2c2c" stroke-width="2"/><path d="M10 24h28" stroke="#2c2c2c" stroke-width="2"/><circle cx="35" cy="13" r="5" fill="#ffd54d" stroke="#2c2c2c" stroke-width="2"/></svg>`,
  ssh: `<svg viewBox="0 0 48 48" fill="none"><rect x="8" y="11" width="32" height="26" rx="5" fill="#2c2c2c"/><path d="M15 21l5 4-5 4" stroke="#ffd54d" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/><path d="M24 30h8" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/></svg>`,
  http: `<svg viewBox="0 0 48 48" fill="none"><rect x="9" y="12" width="30" height="24" rx="5" stroke="#2c2c2c" stroke-width="2"/><path d="M9 19h30" stroke="#2c2c2c" stroke-width="2"/><circle cx="14" cy="15.5" r="1.3" fill="#2c2c2c"/><path d="M17 27h14m-4-4 4 4-4 4" stroke="#2c2c2c" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><rect x="28" y="7" width="12" height="7" rx="3.5" fill="#ffd54d"/></svg>`,
};
const genericProviderMark='<circle cx="24" cy="24" r="18" fill="#eac17d" stroke="#2c2c2c" stroke-width="2"/><path d="M12 24h24M24 6c-10 10-10 26 0 36M24 6c10 10 10 26 0 36" fill="none" stroke="#2c2c2c" stroke-width="2"/>';
const providerMarks={xproton:genericProviderMark,hideroute:genericProviderMark};
for(const [kind,mark] of Object.entries(providerMarks))ART[kind]=`<svg viewBox="0 0 48 48">${mark}</svg>`;
const thumb = (kind) => h("span", { class: "thumb", "aria-hidden": "true" }, art(ART[kind] || ART.http));
const ICON = {
  dots: `<svg viewBox="0 0 24 24"><circle cx="5" cy="12" r="1.6" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.6" fill="currentColor" stroke="none"/><circle cx="19" cy="12" r="1.6" fill="currentColor" stroke="none"/></svg>`,
  plus: `<svg viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>`,
  minus: `<svg viewBox="0 0 24 24"><path d="M5 12h14"/></svg>`,
  expand: `<svg viewBox="0 0 24 24"><path d="M4 9V4h5M20 15v5h-5M4 4l6 6M20 20l-6-6"/></svg>`,
  close: `<svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>`,
  copy: `<svg viewBox="0 0 24 24"><rect x="8" y="8" width="12" height="12" rx="3"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/></svg>`,
  spark: `<svg viewBox="0 0 24 24"><path d="M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5 18 18M6 18l2.5-2.5M15.5 8.5 18 6"/></svg>`,
  pin: `<svg viewBox="0 0 24 24"><path d="M14 2l8 8-3 1-4 4 1 5-2 2-5-5-5 5-1-1 5-5-5-5 2-2 5 1 4-4z"/></svg>`,
};
const icon = (name) => art(ICON[name]);

const serviceBrands = new Map([
  ["chatgpt","chatgpt.com/cdn/assets/startup-v2/optimized/assets/favicon-48x48.7d42b2e65f.png"],
  ["claude","claude.ai/favicon.ico"],
  ["gemini","www.gstatic.com/lamda/images/gemini_sparkle_4g_512_lt_f94943af3be039176192d.png"],
  ["copilot","copilot.microsoft.com/favicon.ico"],
  ["perplexity","www.perplexity.ai/favicon.ico"],
  ["grok","grok.com/favicon.ico"],
  ["youtube","www.youtube.com/favicon.ico"],
  ["instagram","static.cdninstagram.com/rsrc.php/yr/r/rzWiSjZRxk5.webp"]
]);
const logoRetry = new Map();
function serviceLogo(sv){
  const badge=h("span",{class:"svc-avatar service-brand","aria-hidden":"true"});
  const fallback=()=>badge.textContent=[...sv.name].slice(0,2).join("").toUpperCase();
  if(serviceBrands.has(sv.id)){
    if(logoRetry.get(sv.id)>Date.now())fallback();
    else badge.append(h("img",{referrerpolicy:"no-referrer",loading:"lazy",decoding:"async",
      width:30,height:30,alt:"",onerror:()=>{logoRetry.set(sv.id,Date.now()+300000);fallback();},
      src:"https://"+serviceBrands.get(sv.id).replace(/\.ico$/, ".ico?size=32")}));
  }else if(/^(?:my\s*)?ip(?:\s*check)?$/i.test(sv.name.trim())){
    badge.append(routeIcon("dns"),h("bdi",{class:"ip-mark"},"IP"));
  }else fallback();
  return badge;
}
// What a "geo" answer means differs for YouTube: Premium isn't sold there.
const stateWord = (svcId, st) => svcId === "youtube" && st === "geo" ? i18n("بدون Premium","No Premium") : STATE_WORD[st];

/* ============================ state ============================ */

let S = null;
let pollTimer;
let addressChanged=false;
let view = "dashboard";
const ui = { selected: undefined, zoom: 1, cx: 500, cy: 197, mapExpanded: false };

const STATE_WORD = { ok: i18n("باز","Available"), geo: i18n("کشور بسته","Region restricted"), challenge: i18n("کپچا","Challenge"), error: i18n("وصل نشد","Failed"), down: i18n("بسته","Unavailable") };
const KIND_WORD = { warp: "WARP", socks5: "SOCKS5", http: "HTTP", direct4: "IPv4", direct6: "IPv6", psiphon: i18n("سایفون","Psiphon"), opera: "Opera", ssh: "SSH" };
KIND_WORD.hola = "Hola";
KIND_WORD.xproton = "Proton";
KIND_WORD.hideroute = "Hide";
KIND_WORD.wireguard = "WireGuard";
KIND_WORD.proton = KIND_WORD.wireguard; // Existing preview configurations.
const OPERA_WORD = { EU: i18n("اروپا","Europe"), AS: i18n("آسیا","Asia"), AM: i18n("آمریکا","Americas") };
// What the small line under an exit's name says about its kind.
const kindLine = (x) => ["xproton","hideroute"].includes(x.kind) ? [KIND_WORD[x.kind],x.region,x.has_key?"WireGuard":x.address].filter(Boolean).join(" · ") : KIND_WORD[x.kind] + (x.plus ? "+" : "") +
  (x.kind === "opera" ? i18n("، ",", ") + OPERA_WORD[x.region] : ["psiphon","hola"].includes(x.kind) ? i18n("، ",", ") + (x.region ? country(x.region) : i18n("بهترین کشور","Best region")) : "");

const liveExit = (id) => {
  const live=(S.live.exits || []).find((x) => x.id === id) || { results: {}, trace: {} };
  if(!live.hola_retry_at)return live;
  const time=new Date(live.hola_retry_at*1000).toLocaleString(LOCALE,{dateStyle:"short",timeStyle:"short"});
  const due=live.hola_retry_at*1000<=Date.now();
  return {...live,err:due?
    i18n(`محدودیت موقت Hola · زمان تلاش ثبت‌شده سپری شده: ${time} به وقت دستگاه شما`,`Temporary Hola restriction · Recorded retry time has passed: ${time} local time`):
    i18n(`محدودیت موقت Hola · تلاش خودکار بعدی: ${time} به وقت دستگاه شما`,`Temporary Hola restriction · Next retry: ${time} local time`)};
};
const liveSvc = (id) => (S.live.services || []).find((x) => x.id === id) || {};
const exitOf = (id) => S.exits.find((x) => x.id === id);
const countryNames = LANG==="en" && Intl.DisplayNames ? new Intl.DisplayNames(["en"],{type:"region"}) : null;
const country = cc => LANG==="en" ? (/^[a-z]{2}$/i.test(cc)&&countryNames ? countryNames.of(cc.toUpperCase()) : cc||"Unknown") :
  (COUNTRIES[cc] || [0, 0, cc || "نامشخص"])[2];
const usersOf = (exitId) => S.services.filter((sv) => sv.enabled && liveSvc(sv.id).exit === exitId);

async function refresh(force) {
  const warning=$("#state-warning");
  try {
    S = await api("GET", "state");
    warning.hidden=true;
  } catch(error) {
    if(S && !addressChanged){
      warning.textContent=i18n("تازه‌سازی ناموفق بود. آخرین اطلاعات دریافتی نمایش داده می‌شود.","Refresh failed. Showing the last available data.");
      warning.hidden=false;
    }
    throw error;
  }
  if(addressChanged)return;
  if(dlg.open) updateLocations(editing?.kind || xf.querySelector("[name=kind]:checked")?.value);
  render(force);
  checkReleaseNotice();
}

function poll() {
  clearTimeout(pollTimer);
  if(addressChanged||document.hidden)return;
  const busy = S && (S.live.running || (S.live.exits || []).some((x) => x.checking));
  pollTimer = setTimeout(async () => {
    if (!document.hidden) { try { await refresh(false); } catch {} }
    poll();
  }, busy ? 2000 : 6000);
}
document.addEventListener("visibilitychange",()=>{
  clearTimeout(pollTimer);
  if(!document.hidden&&S&&!addressChanged)refresh(false).catch(()=>{}).finally(poll);
});

/* ============================ theme, login ============================ */

try { const t = localStorage.getItem("darvazeh-theme"); if (t) document.documentElement.dataset.theme = t; } catch {}
$("#theme").addEventListener("click", () => {
  const cur = document.documentElement.dataset.theme;
  const dark = cur ? cur === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
  document.documentElement.dataset.theme = dark ? "light" : "dark";
  try { localStorage.setItem("darvazeh-theme", dark ? "light" : "dark"); } catch {}
});

function showLogin() {
  $("#startup").hidden=true;
  $("#state-warning").hidden=true;
  activeIssues.clear();pastIssues.length=0;
  $("#view").replaceChildren();
  for(const d of $$("dialog[open]"))d.close();
  $("#service-body").replaceChildren();
  S=null;
  stopReleaseWatch();
  $("#app").hidden = true;
  $("#login").hidden = false;
  clearTimeout(pollTimer);
  $("#login-form [name=user]").focus();
}
$("#login-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  const submit=f.querySelector("[type=submit]");
  if(submit.disabled)return;
  submit.disabled=true;
  f.setAttribute("aria-busy","true");
  $("#login-error").textContent = "";
  try {
    await api("POST", "login", { user: f.user.value, pass: f.pass.value });
    f.pass.value = "";
    await start();
  } catch (e) { $("#login-error").textContent = e.message; }
  finally{submit.disabled=false;f.removeAttribute("aria-busy");}
});
$("#logout").addEventListener("click", async () => {
  if(dirtyPage()&&!confirm(i18n("تغییرات ذخیره‌نشده کنار گذاشته شود؟","Discard unsaved changes?")))return;
  try{await api("POST","logout");showLogin();}catch(err){toast(err.message,true);}
});
$("#check-now").addEventListener("click", (ev) => act(ev.currentTarget, () => api("POST", "check"), i18n("تست همه‌ی خروجی‌ها شروع شد","Testing all exits")).then(poll));

/* ============================ router ============================ */

const VIEWS = ["dashboard","lanes","connect","routing","observe","history","settings"];
const nav=$(".top .tabs");
const mobileNav=matchMedia("(max-width:700px)");
const more=netButton("",()=>toggleNav(!nav.classList.contains("expanded")),"nav-toggle");
function toggleNav(open){
  nav.classList.toggle("expanded",open);
  more.setAttribute("aria-expanded",String(open));
  more.textContent=open?i18n("بستن","Close"):i18n("بیشتر","More");
  more.title=more.textContent;
  more.setAttribute("aria-label",more.title);
}
nav.append(more);
toggleNav(false);
for(const [i,a] of $$("a",nav).entries()){
  a.title=i18n(["پیشخوان و وضعیت گذرگاه‌ها","ورودی‌ها و راهنمای اتصال","مسیریابی، قوانین و آزمون مسیر","پایش زنده و مصرف منابع","رویدادها و خطاها","تنظیمات پنل و تلگرام"][i],a.textContent);
  a.setAttribute("aria-label",a.textContent);
  a.prepend(routeIcon(["layers","lock","paths","test","history","settings"][i]));
}
mobileNav.onchange=()=>toggleNav(false);
nav.addEventListener("click",e=>{if(mobileNav.matches&&e.target.closest("a"))toggleNav(false);});
document.addEventListener("keydown",e=>{if(e.key==="Escape" && nav.classList.contains("expanded")){toggleNav(false);more.focus();}});
const dirtyPage=()=>!!$("#view [data-dirty=true]");
window.addEventListener("beforeunload",ev=>{if(dirtyPage()){ev.preventDefault();ev.returnValue="";}});
let currentHash="";
function route() {
  if(addressChanged)return;
  const hash=location.hash;
  const v = ["#update","#backup","#ssl"].includes(hash) ? "settings" :
    ["#services","#tests"].includes(hash)?"routing":hash.slice(1);
  if(currentHash!==hash && dirtyPage() &&
    !confirm(i18n("تغییرات ذخیره‌نشده کنار گذاشته شود؟","Discard unsaved changes?"))){
    history.replaceState(null,"",currentHash);
    return;
  }
  if(hash!==currentHash && view===v)$("#view").replaceChildren();
  currentHash=hash;
  if(v==="routing" && hash!=="#routing")selectedListener="";
  else if(v==="routing"&&history.state?.listener!=null)selectedListener=history.state.listener;
  view = VIEWS.includes(v) ? v : "dashboard";
  $("#check-now").hidden = view==="settings" || view==="connect";
  $$(".tabs a").forEach((a) => (a.dataset.view === (view==="connect"?"lanes":view) ? a.setAttribute("aria-current", "page") : a.removeAttribute("aria-current")));
  more.classList.toggle("current",["history","settings"].includes(view));
  if (S) {
    render(true);
    const main=$("#view");
    main.setAttribute("aria-label",view==="connect"?i18n("راهنمای اتصال","Connection guide"):$(".tabs [aria-current=page]").textContent);
    if(!$("#app").hidden)main.focus({preventScroll:true});
  }
  window.scrollTo({ top: 0 });
}
window.addEventListener("hashchange", route);

// Views with forms are drawn once; the rest redraw on every poll.
function render(force) {
  if (!S) return;
  updateIssues();
  const v = $("#view");
  const hasForm = view === "lanes" || view === "connect" || view === "settings" || view === "routing" || view === "observe";
  if ((!force && hasForm) || (view==="routing" && $(".routing-desk",v))) { updateLive(); return; }
  closeMenu();
  const fn = { dashboard: viewDashboard, observe:viewObserve, connect: viewConnect, lanes:()=>h("div",{class:"desk desk-routing"},deskTitle("paths",i18n("دالان‌ها","Lanes"),h("a",{class:"pill",href:"#connect"},i18n("راهنمای اتصال و دسترسی اصلی","Setup guide and main access"))),networkPanel("lanes")), routing:viewRouting, history: viewHistory, settings: viewSettings }[view];
  const previous = $(".svc-list", v);
  const offset = previous?.scrollTop || 0;
  const focused = document.activeElement.dataset.serviceId;
  const action = document.activeElement.dataset.action;
  if (view==="history" && $(".desk-history",v)) {
    $(".desk-history",v).refreshLive();
  } else {
    v.replaceChildren(fn());
  }
  const list = $(".svc-list", v);
  if (list && offset) list.scrollTop = offset;
  if (focused) $$("[data-service-id]", v).find(el => el.dataset.serviceId === focused && el.dataset.action === action)?.focus({preventScroll:true});
  $("#check-now").disabled = S.live.running;
  if (view === "dashboard") placePop();
}
function updateLive() {
  $("#check-now").disabled = S.live.running;
  $(".route-work")?.refreshLive?.();
  $(".lane-list")?.refreshLive?.();
  $(".observatory")?.refreshLive?.();
  $(".certificate-panel")?.refreshLive?.();
}


/* ============================ dashboard ============================ */

function summaryLine() {
  if (S.live.running) return i18n("در حال تست همه‌ی خروجی‌ها…","Testing all exits\u2026");
  const on = S.services.filter((x) => x.enabled);
  if(on.length && !freshSample(S.live.last_run))return i18n("نتیجهٔ سرویس‌ها قدیمی یا ناموجود است.","Service results are stale or unavailable.");
  const bad = on.filter((x) => !freshSample(S.live.last_run) || liveSvc(x.id).state !== "ok");
  if (!on.length) return i18n("هیچ سرویسی روشن نیست.","No services enabled.");
  return (bad.length ? bad.map((x) => x.name).join(i18n("، ",", ")) + i18n(" مشکل دارد. "," unavailable. ") : i18n("همه‌ی سرویس‌ها باز هستند. ","All services available. ")) + i18n("آخرین تست ","Last test: ") + ago(S.live.last_run) + ".";
}

function viewDashboard() {
  const host = S.host.hostname || i18n("این سرور","This server");
  const enabled = S.exits.filter(x=>x.enabled);
  const open = enabled.filter(x => verifiedExit(liveExit(x.id))).length;
  const services = S.services.filter(x => x.enabled);
  const reachable = services.filter(x => freshSample(S.live.last_run) && liveSvc(x.id).state === "ok").length;
  const state = S.live.running ? "pending" : reachable && reachable === services.length ? "ok" : "warn";
  return h("div", {class:"citadel ancient royal"},
    h("header", {class:"road-hero"},
      h("div", {class:"road-copy"},
        h("div", {class:"road-sign"}, i18n("دروازه‌خانه","DARVAZEH")),
        h("h1", {}, i18n("دروازه‌ای به ارتباط آزاد","Your gateway to the web")),
        h("p", {}, i18n("مدیریت مستقل مسیر خروجی و ترافیک شبکه","Manage outbound routes and network traffic")),
        h("div", {class:"court-actions"},
          h("button", {class:"pill", type:"button", onclick:()=>openExit(null)}, icon("plus"), i18n("افزودن گذرگاه","Add exit")),
          h("a", {class:"pill",href:"#lanes"}, i18n("مدیریت دالان‌ها","Manage lanes")))),
      h("img", {src:"dalan.svg", alt:"", class:"hall-art"})),
    h("div", {class:"road-report"},
      h("div", {class:"report-host", "data-status":state}, ltr(host), h("small", {}, summaryLine())),
      h("a", {href:"#tests"}, h("b", {}, fa(open)+i18n(" از "," of ")+fa(enabled.length)), i18n("گذرگاه با تأیید تازه","Recently verified exits")),
      h("a", {href:"#tests"}, h("b", {}, (freshSample(S.live.last_run)?fa(reachable):"—")+i18n(" از "," of ")+fa(services.length)), i18n("سرویس در دسترس","Services available"))),
    resourcePanel(S.resources,true),
    h("section", {class:"passage-hall"}, h("div", {class:"section-inscription"}, h("span", {}, i18n("۰۱","01")), h("h2", {}, i18n("گذرگاه‌ها","Exits")), h("small", {}, i18n("برای نمایش مسیر روی نقشه، گذرگاه را انتخاب کنید.","Select an exit to show its route on the map."))), exitRow()),
    h("div", {class:"road-atlas"}, h("section", {}, h("div", {class:"section-inscription"}, h("span", {}, i18n("۰۲","02")), h("h2", {}, i18n("اطلس راه‌ها","Route map"))), mapCard()), h("aside", {}, h("div", {class:"section-inscription"}, h("span", {}, i18n("۰۳","03")), h("h2", {}, i18n("دیده‌بانی","Overview"))), servicesCard())));
}

// Presentation freshness only; no probe or network behavior is changed.
const freshSample=stamp=>{
  const time=Date.parse(stamp||"");
  const minutes=Number(S.settings?.check_minutes)||10;
  const age=Date.now()-time;
  return Number.isFinite(time) && age>=-300000 && age<=Math.max(15,3*minutes)*60000;
};
const verifiedExit=live=>!!(live.up && !live.err && live.trace?.ip && freshSample(live.checked_at));
function exitLabel(x,live){
  if(!x.enabled)return i18n("غیرفعال","Disabled");
  if(live.checking)return i18n("در حال بررسی","Checking");
  if(verifiedExit(live))return i18n("متصل","Online");
  if(live.up && !live.err && live.trace?.ip && !freshSample(live.checked_at))return i18n("نتیجه قدیمی؛ نیازمند بررسی","Stale result; check needed");
  if(live.err||(!live.up&&live.checked_at))return i18n("اتصال ناموفق","Connection failed");
  return i18n("در انتظار تأیید","Awaiting verification");
}
function exitMeta(x) {
  const live = liveExit(x.id);
  if (!x.enabled) return [h("span", {}, i18n("خاموش","Off"))];
  if (live.checking) return [h("span", {}, i18n("در حال تست…","Testing\u2026"))];
  if (live.err) return [h("span", { class: live.err.startsWith(i18n("در حال","Starting")) ? "" : "bad" }, live.err)];
  if (!verifiedExit(live)) return [h("span", {},live.up&&live.trace?.ip&&!freshSample(live.checked_at)?i18n("نمونهٔ قدیمی است","Sample is stale"):live.checked_at&&!live.up?i18n("پاسخ دریافت نشد","No response"):i18n("IP خروجی هنوز تأیید نشده","Exit IP not verified yet"))];
  if (!live.trace.country || !project(live.trace.country))return [h("span",{},i18n("موقعیت روی نقشه نامشخص است","Map location unavailable"))];
  const n = usersOf(x.id).length;
  return [h("span", {}, country(live.trace.country)), h("span", {}, ltr(live.trace.ms + " ms")), n ? h("span", {}, fa(n) + i18n(" سرویس"," services")) : null];
}

function measuredIP(id) {
  if (!id || !exitOf(id)?.enabled) return null;
  const live = liveExit(id);
  if (!verifiedExit(live)) return null;
  return h("bdi", {class:"measured-ip",dir:"ltr",
    title:i18n("IP خروجی در آخرین آزمون موفق؛ ممکن است با هر اتصال تغییر کند","Last verified exit IP. It may change with each connection.")}, live.trace.ip);
}

function warpRecovery(x){
  const globalRotation=!!S.settings?.auto_rotate;
  const enabled=globalRotation || !!x.recover_ip;
  const label=i18n("تعویض خودکار IP برای ","Automatic IP recovery for ")+x.name;
  const hint=globalRotation?i18n("تعویض هنگام مسدودی IP برای همهٔ وارپ‌ها در تنظیمات پایش روشن است.","IP block recovery is enabled for all WARP exits in Monitoring."):i18n("پس از دو بار تأیید مسدودی IP، نشانی تازه فقط در صورت موفقیت همان سرویس جایگزین می‌شود.","After two explicit IP blocks, switch only if the same service works on the new IP.");
  return h("button",{type:"button",class:"warp-recovery",role:"switch",
    "aria-label":label,"aria-checked":String(enabled),title:hint,disabled:globalRotation,
    onclick:ev=>act(ev.currentTarget,
      ()=>api("PUT","exits/"+x.id,{recover_ip:!enabled}),
      enabled?i18n("تعویض خودکار این گذرگاه خاموش شد.","Automatic recovery disabled for this exit."):hint)},
    h("i",{"aria-hidden":"true"}),i18n("تعویض خودکار IP","Auto IP recovery"),h("small",{},enabled?i18n("روشن","On"):i18n("خاموش","Off")));
}

function exitRow() {
  const row = h("div", { class: "exits", role: "list", "aria-label": i18n("خروجی‌ها","Exits") });
  for (const x of S.exits) {
    const live=liveExit(x.id);
    const card = h("div", {
      class: "card exit-card" + (x.enabled ? "" : " off"), "data-state": !x.enabled ? "off" : live.checking ? "pending" : verifiedExit(live) ? "up" : live.err||(!live.up&&live.checked_at) ? "down":"pending", role: "listitem", tabindex: "0",
      "aria-pressed": ui.selected === x.id ? "true" : "false",
      onclick: (ev) => { if (!ev.target.closest("button")) selectExit(x.id); },
      ondblclick: (ev) => { if (!ev.target.closest("button")) openExit(x); },
      title: i18n("دو بار بزنید تا ویرایش شود","Double-click to edit"),
      onkeydown: (ev) => { if (ev.target===ev.currentTarget && (ev.key === "Enter" || ev.key === " ")) { ev.preventDefault(); selectExit(x.id); } },
    },
      h("span",{class:"thumb","aria-hidden":"true"},gatewayLogo(x.kind)),
      h("div", { class:"gate-info" },
        h("div", { class: "name" }, x.name, x.plus ? h("span", { class: "chip" }, "+") : null),
        h("div", {class:"gate-status"},exitLabel(x,live)),
        measuredIP(x.id),
        x.enabled&&!liveExit(x.id).checking?h("div", { class: "sub" }, exitMeta(x)):null),
      x.kind==="warp" ? warpRecovery(x) : null,
      ["wireguard","proton"].includes(x.kind) ? h("button",{type:"button",class:"pill",
        onclick:()=>openExit(x)},i18n("مشاهده و ویرایش فایل","View and edit file")) : null,
      h("button", { class: "round small more", type: "button", "aria-label": i18n("کارهای ","Actions for ") + x.name, "aria-haspopup": "menu",
        onclick: (ev) => { ev.stopPropagation(); exitMenu(ev.currentTarget, x); } }, icon("dots")));
    row.append(card);
  }
  row.append(h("button", { class: "card exit-card add-card", type: "button", onclick: () => openExit(null) },
    h("span", { class: "thumb" }, icon("plus")), h("span", {}, i18n("گشایش گذرگاه","Add exit"))));
  return row;
}

function selectExit(id) {
  ui.selected = ui.selected === id ? null : id;
  render(true);
}

/* ---------- map ---------- */

// Local vector marks also work when the panel has no external asset access.
const gatewayMarks = {
  ...providerMarks,
  opera: genericProviderMark,
  psiphon: genericProviderMark,
  warp: genericProviderMark,
  hola: genericProviderMark,
};
function gatewayLogo(kind) {
  const server = kind==="direct4" || kind==="direct6";
  const mark = server ?
    `<rect x="2" y="7" width="44" height="34" rx="8" fill="${kind==="direct4"?"#126159":"#354a88"}"/><path d="M9 16h9M9 24h9M9 32h9" stroke="#f8dc8f" stroke-width="3" stroke-linecap="round"/><path d="${kind==="direct4"?"M34 34V14l-10 14h15":"M36 14q-12 1-11 14a6 6 0 1 0 1-4"}" stroke="white" stroke-width="3.5" stroke-linejoin="round" stroke-linecap="round"/>` :
    gatewayMarks[kind];
  const node=art(mark ? `<svg viewBox="0 0 48 48" fill="none">${mark}</svg>` : ART[kind] || ART.http,"gateway-logo");
  if (!mark) node.setAttribute("viewBox","7 7 34 34");
  node.setAttribute("aria-hidden","true");
  return node;
}

function project(cc) {
  const c = COUNTRIES[cc];
  if (!c) return null;
  return { x: ((c[1] + 180) / 360) * WORLD.w, y: ((WORLD.lat0 - c[0]) / 360) * WORLD.w };
}

function mapPoints() {
  const pts = [];
  const home = S.exits.map((x) => liveExit(x.id)).find((l, i) => S.exits[i].kind === "direct4" && l.trace && l.trace.country)
    || S.exits.map((x) => liveExit(x.id)).find((l, i) => S.exits[i].kind.startsWith("direct") && l.trace && l.trace.country);
  const homeCC = home ? home.trace.country : null;
  const byCC = {};
  for (const x of S.exits) {
    const l = liveExit(x.id);
    if (!x.enabled || !verifiedExit(l) || !l.trace.country) continue;
    (byCC[l.trace.country] ||= []).push(x);
  }
  const homePoint = homeCC && project(homeCC);
  const size = markerScale();
  const occupied = homePoint ? [homePoint] : [];
  for (const [cc, list] of Object.entries(byCC)) {
    const p = project(cc);
    if (!p) continue;
    list.forEach(x => {
      let point=p;
      // Reserve the country centre for the first seal, then fan out nearby
      // exits, including those in neighbouring countries, without overlap.
      for(let i=0;i<180;i++){
        const ring=Math.ceil((Math.sqrt(1+4*i/3)-1)/2);
        const angle=ring ? (i-1-3*ring*(ring-1))*Math.PI/(3*ring) : 0;
        const radius=ring*40*size;
        const pos={x:p.x+radius*Math.cos(angle), y:p.y+radius*Math.sin(angle)};
        if(Math.min(pos.x,pos.y,WORLD.w-pos.x,WORLD.h-pos.y)<19*size) continue;
        if(occupied.some(o=>Math.hypot(o.x-pos.x,o.y-pos.y)<38*size)) continue;
        point=pos; break;
      }
      occupied.push(point);
      pts.push({x,cc,px:point.x,py:point.y,anchor:p});
    });
  }
  return { pts, home: homePoint ? { cc: homeCC, ...homePoint } : null };
}

function markerScale() {
  return (window.innerWidth < 370 ? 3 : window.innerWidth < 600 ? 2.65 : 1.45) / Math.sqrt(ui.zoom);
}

function viewBox() {
  const w = WORLD.w / ui.zoom, hh = WORLD.h / ui.zoom;
  const x = Math.min(Math.max(ui.cx - w / 2, 0), WORLD.w - w);
  const y = Math.min(Math.max(ui.cy - hh / 2, 0), WORLD.h - hh);
  return [x, y, w, hh];
}

function mapCard() {
  const { pts, home } = mapPoints();
  const vb = viewBox();
  const svg = s("svg", { class: "map-svg", viewBox: vb.join(" "), role: "group", "aria-label": i18n("نقشه‌ی کشورهایی که خروجی‌ها از آن‌ها بیرون می‌روند","Exit locations by country"), preserveAspectRatio: "xMidYMid meet" });
  svg.append(
    s("defs", {},
      s("path", {id:"coast", d:WORLD.land, "fill-rule":"evenodd"}),
      s("pattern", {id:"engraving", width:5, height:5, patternUnits:"userSpaceOnUse"},
        s("path", {d:"M0 5L5 0", stroke:"#623913", "stroke-width":.65, opacity:.48})),
      s("pattern", {id:"meridians", width:WORLD.w/12, height:WORLD.w/12, y:WORLD.lat0*WORLD.w/360, patternUnits:"userSpaceOnUse"},
        s("path", {d:"M0 84V0H84", stroke:"#835e34", fill:"none", opacity:.45}))),
    s("g", {"aria-hidden":"true", "pointer-events":"none"},
      s("rect", {width:WORLD.w, height:WORLD.h, fill:"url(#meridians)"}),
      s("use", {href:"#coast", stroke:"#8a6939", "stroke-width":7, fill:"none", opacity:.16}),
      s("use", {href:"#coast", stroke:"#77522b", "stroke-width":.95, fill:"#c29a60"}),
      s("use", {href:"#coast", fill:"url(#engraving)"}),
      s("image", {href:"mariner.svg", width:WORLD.w, height:WORLD.h})));
  const scale = markerScale();
  // Until someone picks one, show the card of the exit most services use.
  if (ui.selected === undefined && pts.length) {
    ui.selected = [...pts].sort((a, b) => usersOf(b.x.id).length - usersOf(a.x.id).length)[0].x.id;
  }
  for (const p of pts) {
    if (p.cc===home?.cc || p.px===p.anchor.x && p.py===p.anchor.y) continue;
    svg.append(s("line",{x1:p.anchor.x,y1:p.anchor.y,x2:p.px,y2:p.py,stroke:"#68481f","stroke-width":1.5}),
      s("circle",{cx:p.anchor.x,cy:p.anchor.y,r:3,fill:"#68481f"}));
  }
  if (home) {
    for (const p of pts) {
      if (Math.hypot(p.px - home.x, p.py - home.y) < 30) continue;
      const mx = (p.px + home.x) / 2, my = Math.min(p.py, home.y) - Math.abs(p.px - home.x) * 0.25 - 20;
      svg.append(s("path", { class: "arc"+(ui.selected===p.x.id?" selected":""), d: `M${home.x} ${home.y}Q${mx} ${my} ${p.px} ${p.py}` }));
    }
    const g = s("g", { class: "marker home", transform: `translate(${home.x} ${home.y}) scale(${scale})` },
      s("circle", { class: "ring", r: 17 }), s("circle", { class: "disc", r: 14 }),
      s("path", {d:"M-8 8V-8H8V8H4V1Q4-3 0-5Q-4-3-4 1V8Z",fill:"#ffe3a2"}));
    g.append(s("title", {}, i18n("این سرور، ","This server, ") + country(home.cc)));
    svg.append(g);
  }
  for (const p of pts) {
    const n = usersOf(p.x.id).length;
    const l = liveExit(p.x.id);
    const sel = ui.selected === p.x.id;
    const label = [p.x.name,country(p.cc),l.up ? l.trace.ip : i18n("قطع","Offline"),fa(n)+i18n(" سرویس"," services")].join(i18n("، ",", "));
    const logo=gatewayLogo(p.x.kind);
    for(const [key,val] of Object.entries({x:-11,y:-11,width:22,height:22})) logo.setAttribute(key,val);
    const g = s("g", {
      class: "marker" + (sel ? " sel" : "") + (l.up ? "" : " down"), transform: `translate(${p.px} ${p.py}) scale(${scale})`,
      tabindex: "0", role: "button", "aria-label": label, "aria-pressed":String(sel),
      onclick: () => selectExit(p.x.id),
      onkeydown: (ev) => { if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        selectExit(p.x.id);
        $$(".marker[data-id]").find(el=>el.dataset.id===p.x.id)?.focus({preventScroll:true});
      } },
    }, s("title",{},label), s("circle", { class: "ring", r: 17 }), s("circle", { class: "disc", r: 14 }),logo,
      s("circle",{class:"map-state",cx:11,cy:11,r:3.8}));
    g.dataset.id = p.x.id;
    g.dataset.x = p.px;
    g.dataset.y = p.py;
    svg.append(g);
  }

  const wrap = h("div", { class: "map-wrap", id: "map-wrap" }, svg);
  dragMap(wrap, svg);

  return h("section", { class: "card map-card", "aria-labelledby": "map-title" },
    h("div", { class: "card-head" },
      h("h2", { class: "card-title", id: "map-title" }, i18n("نقشه‌ی گذرگاه‌ها","Exit map")),
      h("div", {class:"map-tools"},
        h("button", { class: "round", type: "button", "aria-label": i18n("بزرگ‌نمایی","Zoom in"), onclick: () => zoom(1.6) }, icon("plus")),
        h("button", { class: "round", type: "button", "aria-label": i18n("کوچک‌نمایی","Zoom out"), onclick: () => zoom(1 / 1.6) }, icon("minus")),
        h("button", { class: "round", type: "button", "aria-label": i18n("اندازه‌ی اول","Reset zoom"), title: i18n("اندازه‌ی اول","Reset zoom"), onclick: () => { ui.zoom = 1; ui.cx = 500; ui.cy = 197; render(true); } }, icon("expand")))),
    wrap,
    h("div", { class: "map-legend" },
      h("span", {}, h("i", { class: "home" }), i18n("سرور","Server")),
      h("span", {}, h("i"), i18n("گذرگاه","Exit")),
      h("span", {}, h("i",{class:"down"}), i18n("قطع","Offline")),
      h("span", {}, i18n("برای دیدن IP و سرویس‌ها، نشان گذرگاه را انتخاب کنید.","Select a marker to see its IP and services."))));
}

function zoom(f) {
  ui.zoom = Math.min(5, Math.max(1, ui.zoom * f));
  if (ui.selected) {
    const m = $(`.marker[data-id="${ui.selected}"]`);
    if (m && f > 1) { ui.cx = +m.dataset.x; ui.cy = +m.dataset.y; }
  }
  render(true);
}

function dragMap(wrap, svg) {
  let start = null;
  wrap.addEventListener("pointerdown", (ev) => {
    if (ev.target.closest(".marker, button, .pop") || ui.zoom === 1) return;
    start = { x: ev.clientX, y: ev.clientY, cx: ui.cx, cy: ui.cy };
    wrap.setPointerCapture(ev.pointerId);
    wrap.classList.add("dragging");
  });
  wrap.addEventListener("pointermove", (ev) => {
    if (!start) return;
    const k = 1 / svg.getScreenCTM().a;
    ui.cx = start.cx - (ev.clientX - start.x) * k;
    ui.cy = start.cy - (ev.clientY - start.y) * k;
    const [x, y, w, hh] = viewBox();
    svg.setAttribute("viewBox", `${x} ${y} ${w} ${hh}`);
  });
  const end = () => {
    if (!start) return;
    start = null;
    wrap.classList.remove("dragging");
    const [x, y, w, hh] = viewBox();
    ui.cx = x + w / 2; ui.cy = y + hh / 2;
  };
  wrap.addEventListener("pointerup", end);
  wrap.addEventListener("pointercancel", end);
}

// Keep the selected exit's details outside the chart so the coastline stays visible.
function placePop() {
  const wrap = $("#map-wrap");
  if (!wrap) return;
  $(".pop", wrap.parentElement)?.remove();
  const id = ui.selected;
  const x = id && exitOf(id);
  const m = id && $(`.marker[data-id="${id}"]`, wrap);
  if (!x || !m) return;
  const l = liveExit(id);
  const users = usersOf(id);
  const pop = h("div", { class: "pop", role: "dialog", "aria-label": x.name },
    h("div", { class: "pop-head" }, gatewayLogo(x.kind),
      h("div", { style: "flex:1;min-width:0" }, h("b", {}, x.name), h("small", {}, kindLine(x))),
      h("button", { class: "round small", type: "button", "aria-label": i18n("بستن","Close"), onclick: () => { ui.selected = null; render(true); } }, icon("close"))),
    h("hr", { class: "pop-rule" }),
    h("div", { class: "pop-row" }, h("span", {}, country(l.trace.country)), l.up ? measuredIP(id) : i18n("قطع","Offline")),
    l.up && h("div", { class: "pop-row" }, h("span", { class: "muted" }, i18n("پینگ تا کلادفلر","Latency to Cloudflare")), ltr((l.trace.ms || 0) + " ms")),
    h("div", { class: "pop-row" }, h("span", { class: "muted" }, fa(users.length)+i18n(" سرویس"," services")),
      h("span", {}, users.length ? users.map((u) => u.name).join(i18n("، ",", ")) : i18n("هیچ‌کدام","None"))));
  pop.classList.add("below");
  wrap.parentElement.append(pop);
}

/* ---------- gauge + services ---------- */

function arc(a0, a1, r = 100, cx = 120, cy = 120) {
  const p = (a) => [cx + r * Math.cos(a), cy - r * Math.sin(a)];
  const [x0, y0] = p(a0), [x1, y1] = p(a1);
  return `M${x0.toFixed(2)} ${y0.toFixed(2)}A${r} ${r} 0 0 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
}

function gaugeCard() {
  const on = S.services.filter((x) => x.enabled);
  const fresh=freshSample(S.live.last_run);
  const ok = on.filter((x) => fresh && liveSvc(x.id).state === "ok").length;
  const word = !on.length ? i18n("سرویسی روشن نیست","No services enabled") : !fresh?i18n("نتیجهٔ سرویس‌ها قدیمی یا ناموجود است.","Service results are stale or unavailable."):i18n(`${fa(ok)} از ${fa(on.length)} سرویس در دسترس است`,`${fa(ok)} of ${fa(on.length)} services available`);
  return instrument("availability",i18n("وضعیت دسترسی","Availability"),on.length&&fresh?100*ok/on.length:null,word);
}

function instrument(id,title,value,detail){
  const pct=Number.isFinite(value)?Math.min(100,Math.max(0,Math.round(value))):null;
  const f=pct/100;
  const color=id==="availability"?"#6cd4b0":pct>=90?"#ff8876":pct>=75?"#ffca73":"#6cd4b0";
  const svg = s("svg", {viewBox:"0 0 320 184", "aria-hidden":"true"});
  const dial = s("g", {transform:"translate(160 155)"});
  const brass = `url(#dial-${id})`;
  svg.append(s("defs",{},s("linearGradient",{id:`dial-${id}`,x2:"100%",y2:"35%"},
    ...["#ab7139","#ffdf91","#c28c43","#ffe9ae","#b97c39"].map((color,i)=>
      s("stop",{offset:i/4,"stop-color":color})))),dial);
  for (const [radius,width] of [[146,3],[140,1],[117,1],[88,1],[75,1]]) {
    dial.append(s("path",{d:arc(Math.PI,0,radius,0,0),fill:"none",stroke:"#e2b375","stroke-width":width}));
  }
  let minor="",majorTicks="";
  for (let i=0;i<=60;i++) {
    const major = i%6===0;
    const a=i*Math.PI/60;
    const point=r=>`${(-r*Math.cos(a)).toFixed(2)} ${(-r*Math.sin(a)).toFixed(2)}`;
    const tick=`M${point(137)}L${point(major?119:129)}`;
    if(major){
      majorTicks+=tick;
      dial.append(s("text",{x:-103*Math.cos(a),y:4-103*Math.sin(a),fill:"#ffe3ad","text-anchor":"middle","font-size":13},fa(i/6*10)));
    }else minor+=tick;
  }
  dial.append(s("path",{d:minor,stroke:"#c59c5f"}),s("path",{d:majorTicks,stroke:"#ffda90","stroke-width":2}));
  dial.append(s("path",{d:arc(Math.PI,0,81,0,0),fill:"none",stroke:"#365b58","stroke-width":7}));
  dial.append(s("path",{d:"M-154 8H154",stroke:"#dcad6c","stroke-width":3}));
  if (pct!==null) {
    if (f) dial.append(s("path",{d:arc(Math.PI,Math.PI*(1-f),81,0,0),fill:"none",stroke:color,"stroke-width":7}));
    dial.append(s("path",{d:"M-8 0L0-93 8 0Z M-4-116L0-132 4-116Z",transform:`rotate(${180*f-90})`,fill:brass,stroke:"#523514"}));
  }
  dial.append(
    s("path",{d:"M-55 19V0A55 55 0 0 1 55 0V19Z",fill:"#102f33",stroke:brass,"stroke-width":4}),
    s("path",{d:"M-49 11V0A49 49 0 0 1 49 0V11",fill:"none",stroke:"#a97c41"}));
  return h("section", { class: "card gauge-card", "aria-label":title },
    h("h2", { class: "card-title" },title),
    h("div", { class: "gauge" }, svg,
      h("div", { class: "gauge-num" }, ltr(pct===null?"—":fa(pct)+i18n("٪","%")))),
    h("p", {class:"dial-caption"},detail));
}

function serviceStatus(sv) {
  return !sv.enabled ? "off" : freshSample(S.live.last_run) && liveSvc(sv.id).state === "ok" ? "ok" : "other";
}

function serviceList(services) {
  const list = h("ul", { class: "svc-list", "aria-label":i18n("فهرست سرویس‌ها","Service list") });
  for (const sv of [...services].sort((a, b) => b.enabled - a.enabled)) {
    const live = liveSvc(sv.id);
    const ex = exitOf(live.exit);
    const lx = live.exit ? liveExit(live.exit) : null;
    const st = sv.enabled ? freshSample(S.live.last_run)?live.state || "error":"pending" : "";
    const sub = !sv.enabled ? i18n("خاموش","Off") : !freshSample(S.live.last_run) ? i18n("نتیجه قدیمی یا ناموجود","Result stale or unavailable") : !ex ? i18n("خروجی ندارد","No exit") : (sv.pin ? i18n("ثابت روی ","Pinned to ") : i18n("از ","Via ")) + ex.name;
    const cc = sv.enabled && ex && lx && freshSample(S.live.last_run) && verifiedExit(lx) && lx.trace?.country;
    const status = sv.enabled ? !freshSample(S.live.last_run)?i18n("نتیجه قدیمی یا ناموجود","Result stale or unavailable"):stateWord(sv.id, st) || i18n("در حال بررسی","Checking") : i18n("خاموش","Off");
    const badge = serviceLogo(sv);
    const button = h("button", {
      class: "svc-row" + (sv.enabled ? "" : " off"), "data-service-id":sv.id, type: "button", onclick: () => openService(sv.id),
      "data-status":serviceStatus(sv),
      "aria-label": [sv.name, status, sv.enabled && sub, cc && country(cc), i18n("مدیریت سرویس","Manage service")].filter(Boolean).join(i18n("، ",", ")),
    });
    button.append(badge,
      h("span", {}, h("b", {}, ltr(sv.name)), h("small", {}, sub)),
      h("span", { class: "svc-end" },
        cc ? h("span", { class: "cc" }, cc) : null,
        sv.enabled ? h("span", {}, h("i", { class: "dot " + st, style: "margin-inline-end:4px" }), status) : null));
    list.append(h("li", {}, button));
  }
  return list;
}

function servicesCard() {
  const on = S.services.filter(x => x.enabled);
  const fresh=freshSample(S.live.last_run);
  const ok = on.filter(x => fresh && liveSvc(x.id).state === "ok").length;
  return h("section", { class: "dark-card svc-preview", "aria-labelledby": "svc-title" },
    h("div", { class: "card-head" },
      h("h2", { class: "card-title", id: "svc-title" }, i18n("سرویس‌ها","Services")),
      ltr((fresh?ok:"—") + "/" + on.length, "count"),
      h("a", {href:"#services"}, i18n("مشاهده همه ←","View all \u2192"))),
    serviceList(S.services),
    h("button", { class: "svc-add", type: "button", onclick: () => openService(null) },
      icon("plus"), i18n("افزودن سرویس","Add service")));
}

function serviceMode(sv) {
  return sv.priority?.length ? "priority" : sv.pin ? "pin" : "auto";
}

function serviceEntry(sv, query) {
  const live = liveSvc(sv.id);
  const exit = sv.enabled && exitOf(live.exit);
  const trace = exit && liveExit(exit.id).trace;
  const status = serviceStatus(sv);
  const domains = sv.domains || [];
  const domain = domains.find(d => d.toLowerCase().includes(query)) || domains[0] || "";
  const mode = {priority:i18n("اولویت‌دار","Priority"), pin:i18n("ثابت","Pinned"), auto:i18n("خودکار","Automatic")}[serviceMode(sv)];
  const order = sv.priority || [];
  const name = id => exitOf(id)?.name || id;
  const active = status === "ok";
  const label = active ? i18n("در دسترس","Available") : !sv.enabled ? i18n("خاموش","Off") : !freshSample(S.live.last_run)?i18n("نتیجه قدیمی یا ناموجود","Result stale or unavailable"):stateWord(sv.id,live.state) || i18n("در حال بررسی","Checking");
  const manage = {type:"button","data-service-id":sv.id,onclick:()=>openService(sv.id)};
  return h("li",{class:"service-entry","data-status":status},
    h("button",{...manage,class:"service-identity","data-action":"edit","aria-label":i18n("مدیریت ","Manage ")+sv.name},
      serviceLogo(sv),
      h("span",{},h("b",{dir:"auto"},sv.name),
        h("small",{},ltr(domain),domains.length>1?h("em",{title:fa(domains.length)+i18n(" دامنه"," domains")}, "+"+fa(domains.length-1)):null))),
    h("div",{class:"service-path"},
      h("div",{},h("bdi",{},!sv.enabled ? i18n("مسیر خاموش","Routing off") : !freshSample(S.live.last_run)?i18n("آخرین انتخاب نامعتبر یا قدیمی","Last selection stale or unavailable") : exit ? exit.name : i18n("بدون گذرگاه","No exit")),
        h("small",{},exit && verifiedExit(liveExit(exit.id)) && trace?.country ? country(trace.country) : sv.enabled ? i18n("کشور نامشخص","Unknown region") : i18n("آزمون غیرفعال","Tests disabled")),
        active ? measuredIP(live.exit) : null),
      h("span",{class:"road-line","aria-hidden":"true"}),
      h("span",{class:"service-health"},label)),
    h("button",{type:"button",class:"service-choice","data-service-id":sv.id,"data-action":"order",
      "aria-label":i18n("تنظیم اولویت ","Set priorities for ")+sv.name,title:order.length ? order.map(name).join(" ← ") : i18n("تنظیم اولویت‌ها","Set priorities"),
      onclick:()=>openPriority(sv)},
      h("span",{},icon(sv.pin ? "pin" : "spark"),mode),
      order.length ? h("small",{},order.slice(0,2).map((id,i)=>
        h("bdi",{class:active && live.exit===id?"selected":""},fa(i+1)+" · "+name(id))),
        order.length>2 ? " +"+fa(order.length-2) : null) :
        h("small",{},sv.pin ? name(sv.pin) : i18n("تنظیم اولویت‌ها","Set priorities"))),
    h("div",{class:"service-actions"},
      h("button",{...manage,class:"pill","data-action":"test",onclick:()=>$(".route-work").testService(sv),"aria-label":i18n("آزمایش مسیر ","Test route for ")+sv.name},i18n("آزمایش","Test")),
      h("label",{class:"switch"},h("input",{type:"checkbox",checked:sv.enabled,"data-service-id":sv.id,
        "data-action":"toggle","aria-label":i18n("فعال بودن ","Enable ")+sv.name,
        onchange:async ev=>{
          const input=ev.currentTarget;
          if (!input.checked && !confirm(i18n("مسیر اختصاصی «","Disable routing for \u201c")+sv.name+i18n("» خاموش شود؟ ترافیک آن تابع سایر قوانین خواهد شد.","\u201d? Other rules will apply to its traffic."))) {
            input.checked=true;
            return;
          }
          input.disabled=true;
          try {
            await api("PUT","services/"+sv.id,{enabled:input.checked});
            await refresh(true);
          } catch (e) {
            input.checked=sv.enabled;
            toast(e.message,true);
          } finally { input.disabled=false; }
        }}),h("i"))));
}

function viewServices() {
  const reset = () => { page.dataset.page="1"; refreshServices(page); };
  const filters = h("div", {class:"service-filters", role:"group", "aria-label":i18n("وضعیت سرویس","Service status")});
  for (const [key,label] of [["all",i18n("همه","All")],["ok",i18n("در دسترس","Available")],["other",i18n("نیازمند بررسی","Needs attention")],["off",i18n("خاموش","Off")]]) {
    const choice = h("button", {type:"button","data-filter":key,"aria-pressed":String(key === "all")},label,h("b"));
    choice.onclick = () => {
      for (const btn of filters.children) btn.setAttribute("aria-pressed",String(btn === choice));
      reset();
    };
    filters.append(choice);
  }
  const select = (key,label,options) => h("select",{"aria-label":label,"data-sort":key,onchange:reset},
    Object.entries(options).map(([value,text])=>h("option",{value},text)));
  const turn = step => {
    page.dataset.page=String(Number(page.dataset.page)+step);
    refreshServices(page);
    $(".service-tools",page).scrollIntoView({block:"nearest"});
    $(".service-count",page).focus({preventScroll:true});
  };
  const page = h("section", {class:"services-page","data-page":"1"},
    netRow(netButton(i18n("＋ افزودن سرویس","＋ Add service"),()=>openService(null),true),
      netButton(i18n("مقایسه گذرگاه‌ها","Compare exits"),()=>$(".route-work").compare(true)),
      netNote(i18n("برای ویرایش دامنه‌ها نام سرویس را انتخاب کنید. تغییرات سرویس روی همهٔ ورودی‌های عمومی اعمال می‌شود.","Select a service name to edit domains. Service changes affect all standard inputs."))),
    h("section",{class:"service-register card"},
      h("div",{class:"service-tools field"},
        h("input",{type:"search", placeholder:i18n("جست‌وجوی نام، دامنه یا خروجی…","Search name, domain or exit\u2026"), "aria-label":i18n("جست‌وجوی سرویس","Search services"),oninput:reset}),
        select("mode",i18n("نوع مسیر","Route type"),{all:i18n("همهٔ مسیرها","All routes"),priority:i18n("اولویت‌دار","Priority"),pin:i18n("ثابت","Pinned"),auto:i18n("خودکار","Automatic")}),
        select("sort",i18n("مرتب‌سازی","Sort by"),{enabled:i18n("روشن‌ها در ابتدا","Enabled first"),name:i18n("به ترتیب نام","Name"),custom:i18n("سفارشی‌ها در ابتدا","Custom first"),issues:i18n("نیازمند بررسی در ابتدا","Needs attention first")})),
      h("div",{class:"service-bar"},filters,h("span",{class:"service-count",role:"status",tabindex:"-1"})),
      h("div",{class:"service-results"}),
      h("div",{class:"service-pages"},
        h("button",{class:"pill",type:"button",onclick:()=>turn(-1)},i18n("قبلی","Previous")),
        h("span",{}),h("button",{class:"pill",type:"button",onclick:()=>turn(1)},i18n("بعدی","Next")))));
  refreshServices(page);
  return page;
}

function refreshServices(page = $(".services-page")) {
  const query = $("input",page).value.trim().toLowerCase();
  const filter = $("[data-filter][aria-pressed=true]",page).dataset.filter;
  const mode = $("[data-sort=mode]",page).value;
  const sort = $("[data-sort=sort]",page).value;
  const found = S.services.filter(sv => {
    if (mode!=="all" && mode!==serviceMode(sv)) return false;
    if (!query) return true;
    const ids = [liveSvc(sv.id).exit,sv.pin,...(sv.priority || [])];
    return [sv.name,...sv.domains,...ids.map(id=>exitOf(id)?.name)].some(v=>v?.toLowerCase().includes(query));
  });
  const counts = {all:found.length,ok:0,other:0,off:0};
  for (const sv of found) counts[serviceStatus(sv)]++;
  for (const btn of $$("[data-filter]",page)) $("b",btn).textContent = fa(counts[btn.dataset.filter]);
  const matches = filter === "all" ? found : found.filter(sv => serviceStatus(sv) === filter);
  const weight = sv => sort==="custom" ? Number(!!sv.custom) : sort==="issues" ?
    ({other:2,ok:1,off:0})[serviceStatus(sv)] : Number(sv.enabled);
  matches.sort((a,b)=>sort==="name" ? a.name.localeCompare(b.name,LOCALE) : weight(b)-weight(a));
  const size=10, pages=Math.max(1,Math.ceil(matches.length/size));
  const current=Math.max(1,Math.min(pages,Number(page.dataset.page)));
  page.dataset.page=String(current);
  const start=(current-1)*size;
  const pager=$(".service-pages",page);
  pager.hidden=pages===1;
  pager.firstElementChild.disabled=current===1;
  pager.lastElementChild.disabled=current===pages;
  $("span",pager).textContent=i18n(`صفحهٔ ${fa(current)} از ${fa(pages)}`,`Page ${fa(current)} of ${fa(pages)}`);
  $(".service-count",page).textContent=matches.length ?
    i18n(`${fa(start+1)} تا ${fa(Math.min(start+size,matches.length))} از ${fa(matches.length)} سرویس`,`${fa(start+1)}–${fa(Math.min(start+size,matches.length))} of ${fa(matches.length)} services`) : i18n("بدون نتیجه","No results");
  const visible = matches.slice(start,start+size);
  const results = $(".service-results",page);
  // Keep buttons, keyboard focus and dialog return targets stable during polling.
  const signature = JSON.stringify([query, visible.map(sv=>{
    const live=liveSvc(sv.id);
    const x = liveExit(live.exit);
    return [sv,live.state,live.exit,x.trace?.country,x.up,x.trace?.ip];
  }), S.exits.map(x=>[x.id,x.name])]);
  if (results.rendered === signature) return;
  fill(results,matches.length ?
    h("ul",{class:"service-ledger","aria-label":i18n("مسیر سرویس‌ها","Service routes")},
      visible.map(sv=>serviceEntry(sv,query))) :
    h("div",{class:"empty"},h("p",{},i18n("سرویسی با این مشخصات پیدا نشد.","No matching services.")),
      h("button",{type:"button",class:"pill",onclick:()=>{
        $("input",page).value="";
        $("[data-sort=mode]",page).value="all";
        $("[data-filter=all]",page).click();
        $("input",page).focus();
      }},i18n("پاک کردن فیلترها","Clear filters"))));
  results.rendered = signature;
}

// Name and domains of a service, editable in its sheet; also the form for
// a new one (sv = null).
function serviceEditor(sv) {
  const priority = [];
  const orderLabel = h("summary", {}, i18n("اولویت خروجی‌ها · خودکار","Exit priority \u00b7 Automatic"));
  const f = h("form", { class: "svc-edit" },
    h("label", { class: "field" }, h("span", {}, i18n("اسم","Name")), h("input", { name: "name", required: true, maxlength: 40, value: sv ? sv.name : "", dir: "auto" })),
    h("label", { class: "field" }, h("span", {}, i18n("دامنه‌ها (هر خط یکی؛ زیردامنه‌ها خودشان حساب می‌شوند)","Domains, one per line. Subdomains are included.")),
      h("textarea", { name: "domains", rows: sv ? 5 : 4, dir: "ltr", spellcheck: "false", required: true, placeholder: "example.com\ncdn.example.net" })),
    !sv ? h("details", {class:"new-order"}, orderLabel,
      h("p", {class:"muted"}, i18n("به ترتیب انتخاب کنید. اگر فهرست خالی باشد، همهٔ خروجی‌های روشن مجازند. در غیر این صورت فقط مسیرهای انتخاب‌شده آزمایش و استفاده می‌شوند.","Choose in priority order. An empty list allows all enabled exits. Otherwise only listed exits are tested and used.")),
      orderEditor({}, priority, () => {
        orderLabel.textContent = i18n("اولویت خروجی‌ها · ","Exit priority \u00b7 ") + (priority.length ? fa(priority.length) + i18n(" انتخاب"," selected") : i18n("خودکار","Automatic"));
      })) : null,
    h("p", { class: "form-error", role: "alert" }),
    h("div", { class: "actions" },
      h("button", { class: "pill dark", type: "submit" }, sv ? i18n("ذخیره","Save") : i18n("افزودن سرویس","Add service")),
      sv && sv.custom ? h("button", { class: "pill ghost danger", type: "button", onclick: () => {
        if (!confirm(i18n("سرویس «","Delete service \u201c") + sv.name + i18n("» حذف شود؟","\u201d?"))) return;
        act(null, () => api("DELETE", "services/" + sv.id), i18n("حذف شد","Deleted")).then(() => $("#service-dialog").close());
      } }, i18n("حذف سرویس","Delete service")) : null));
  f.domains.value = sv ? sv.domains.join("\n") : "";
  if(sv?.id==="gemini")f.domains.after(netButton(i18n("افزودن دامنه‌های عمومی گوگل","Add common Google domains"),()=>{
    f.domains.value=[...new Set([...f.domains.value.split("\n"),"google.com","googleapis.com","gstatic.com","googleusercontent.com"])].join("\n");
  }));
  f.addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const err = $(".form-error", f);
    err.textContent = "";
    const body = { name: f.name.value.trim(), domains: f.domains.value.split("\n") };
    if (!sv && priority.length) body.priority = priority;
    const btn = f.querySelector("[type=submit]");
    btn.disabled = true;
    try {
      const r = sv ? await api("PUT", "services/" + sv.id, body) : await api("POST", "services", body);
      toast(sv ? i18n("ذخیره شد","Saved") : i18n("اضافه شد؛ تستش شروع شد","Added. Testing now."));
      await refresh(true);
      poll();
      openService(sv ? sv.id : r.id);
    } catch (e) { err.textContent = e.message; }
    finally { btn.disabled = false; }
  });
  return f;
}

/* ---------- service sheet ---------- */

function openService(id) {
  const body = $("#service-body");
  const d = $("#service-dialog");
  if (id === null) {
    fill(body,
      h("div", { class: "sheet-head" }, h("h2", { id: "service-dialog-title" }, i18n("سرویس تازه","New service")),
        h("button", { class: "round small", type: "button", "data-close": "", "aria-label": i18n("بستن","Close") }, icon("close"))),
      serviceEditor(null));
    if (!d.open) d.showModal();
    $("[name=name]", body).focus();
    return;
  }
  const sv = S.services.find((x) => x.id === id);
  if (!sv) return;
  const live = liveSvc(id);
  const choose = (pin) => act(null, () => api("PUT", "services/" + id, { pin }), pin ? sv.name + i18n(" روی "," pinned to ") + exitOf(pin).name + i18n(" ثابت شد","") : sv.name + i18n(": انتخاب خودکار",": Automatic"))
    .then(() => openService(id));
  const choices = h("div", { class: "choice", role: "group", "aria-label": i18n("خروجی ","Exit ") + sv.name },
    h("button", { type: "button", "aria-pressed": sv.pin || sv.priority?.length ? "false" : "true", onclick: () => choose("") },
      h("span", { class: "thumb" }, icon("spark")),
      h("span", {}, h("b", {}, i18n("خودکار","Automatic")), h("small", {}, i18n("اولین خروجی باز، با اولویت همان کشور","First available exit, preferring the same country"))),
      !sv.pin && !sv.priority?.length && live.exit ? h("span", { class: "chip" }, i18n("الان ","Now ") + (exitOf(live.exit) || {}).name) : h("span")),
    S.exits.filter((x) => x.enabled).map((x) => {
      const r = (liveExit(x.id).results || {})[id];
      return h("button", { type: "button", "aria-pressed": sv.pin === x.id ? "true" : "false", onclick: () => choose(x.id) },
        thumb(x.kind),
        h("span", {}, h("b", {}, x.name), h("small", {}, r ? stateWord(id, r.state) + (r.detail ? i18n("، ",", ") + r.detail : "") : i18n("تست نشده","Not tested"))),
        h("i", { class: "dot " + (r ? r.state : "") }));
    }));
  const tog = h("label", { class: "switch" },
    h("input", { type: "checkbox", checked: sv.enabled, "aria-label": sv.name + i18n(" روشن باشد"," enabled"),
      onchange: (ev) => act(null, () => api("PUT", "services/" + id, { enabled: ev.target.checked })).then(() => openService(id)) }), h("i"));
  fill(body,
    h("div", { class: "sheet-head" }, h("h2", { id: "service-dialog-title" }, ltr(sv.name)),
      h("button", { class: "round small", type: "button", "data-close": "", "aria-label": i18n("بستن","Close") }, icon("close"))),
    h("div", { class: "toggle-row" }, h("span", {}, h("b", {}, i18n("تست و مسیر این سرویس","Test and route this service")),
      h("small", {}, i18n("خاموش که باشد، ترافیکش مثل بقیه‌ی ترافیک می‌رود و تست نمی‌شود.","When disabled, this service skips testing and follows the usual traffic rules."))), tog),
    sv.id === "youtube" ? h("p", { class: "hint" }, i18n("تست YouTube این است که آیا Premium (تنها راه مطمئن بی‌تبلیغ شدن) از کشور آن خروجی فروخته می‌شود. «بدون Premium» یعنی خود یوتیوب کار می‌کند ولی Premium آنجا نیست.","The YouTube test checks whether Premium is sold in the exit country. No Premium means YouTube works but Premium is unavailable.")) : null,
    sv.id === "instagram" ? h("p", { class: "hint" }, i18n("فقط باز شدن اینستاگرام تست می‌شود. موزیک اینستاگرام به کشوری بستگی دارد که اینستاگرام شما را در آن می‌بیند؛ بدون ورود به حساب نمی‌شود دقیق تستش کرد.","Only Instagram access is tested. Music availability depends on the country Instagram detects and requires a signed-in account to verify.")) : null,
    sv.enabled ? h("div", { class: "field" }, h("button", {type:"button", class:"pill dark", onclick:()=>openPriority(sv)},
      sv.priority?.length ? i18n("ویرایش اولویت‌ها (","Edit priorities (") + fa(sv.priority.length) + ")" : i18n("تنظیم اولویت خروجی‌ها","Set exit priorities")),
      h("span", {}, sv.priority?.length ? i18n("انتخاب مسیر ثابت یا خودکار، فهرست اولویت را پاک می‌کند.","Choosing a pinned or automatic route clears the priority list.") : i18n("از کدام خروجی برود","Choose an exit")), choices) : null,
    inspectBox(sv),
    h("h3", { class: "card-title", style: "margin-top:.4rem" }, i18n("اسم و دامنه‌ها","Name and domains")),
    serviceEditor(sv));
  if (!d.open) d.showModal();
}

/* ---------- exit menu ---------- */

function closeMenu() {
  const m = $("#menu");
  if (!m.hidden) { m.hidden = true; m.replaceChildren(); }
}
function exitMenu(btn, x) {
  const m = $("#menu");
  const i = S.exits.findIndex((e) => e.id === x.id);
  const item = (label, fn, cls) => h("button", { type: "button", role: "menuitem", class: cls || "", onclick: () => { closeMenu(); fn(); } }, label);
  fill(m,
    x.kind === "warp" && x.enabled ? item(i18n("گرفتن IP تازه","Get a new IP"), () => act(null, () => api("POST", "exits/" + x.id + "/rotate"), x.name + i18n(": IP تازه گرفته شد",": IP renewed"))) : null,
    item(i18n("ویرایش","Edit"), () => openExit(x)),
    item(x.enabled ? i18n("خاموش کردن","Turn off") : i18n("روشن کردن","Turn on"), () => act(null, () => api("PUT", "exits/" + x.id, { enabled: !x.enabled }))),
    i > 0 ? item(i18n("اولویت بالاتر","Move up"), () => act(null, () => api("POST", "exits/" + x.id + "/move", { dir: -1 }))) : null,
    i < S.exits.length - 1 ? item(i18n("اولویت پایین‌تر","Move down"), () => act(null, () => api("POST", "exits/" + x.id + "/move", { dir: 1 }))) : null,
    h("hr"),
    item(i18n("حذف","Delete"), () => { if (confirm(i18n("خروجی «","Delete exit \u201c") + x.name + i18n("» حذف شود؟","\u201d?"))) act(null, () => api("DELETE", "exits/" + x.id), i18n("حذف شد","Deleted")); }, "danger"));
  m.hidden = false;
  const r = btn.getBoundingClientRect();
  const mw = m.offsetWidth, mh = m.offsetHeight;
  let left = r.left;
  if (left + mw > innerWidth - 8) left = innerWidth - mw - 8;
  let top = r.bottom + 6;
  if (top + mh > innerHeight - 8) top = r.top - mh - 6;
  m.style.left = Math.max(8, left) + "px";
  m.style.top = top + "px";
  m.style.setProperty("--origin", (left === r.left ? "left" : "right") + " top");
  m.querySelector("button").focus();
}
document.addEventListener("click", (ev) => { if (!ev.target.closest("#menu, .more")) closeMenu(); });
document.addEventListener("keydown", (ev) => { if (ev.key === "Escape") closeMenu(); });

/* ============================ tests ============================ */

function openPriority(sv) {
  const dialog = $("#service-dialog"), body = $("#service-body");
  const order = [...(sv.priority || (sv.pin ? [sv.pin] : []))];
  const error = h("p", {role:"alert", class:"bad"});
  const save = h("button", {class:"pill dark", type:"button", onclick:async () => {
    save.disabled = true;
    try {
      await api("PUT", "services/" + sv.id, {priority:order});
      dialog.close();
      await refresh(true);
      const current = liveSvc(sv.id).exit;
      const rank = order.indexOf(current);
      toast(!order.length ? i18n("انتخاب خودکار فعال شد","Automatic routing enabled") : rank < 0 ?
        i18n("اولویت‌ها ذخیره شد؛ هنوز مسیر سالمی پیدا نشده است","Priorities saved. No healthy route yet.") :
        i18n("مسیر فعال: ","Active route: ") + exitOf(current).name + i18n(" · اولویت "," \u00b7 Priority ") + fa(rank + 1));
    } catch (e) { error.textContent = e.message; }
    finally { save.disabled = false; }
  }});
  const list = orderEditor(sv, order, () => {
    save.textContent = order.length ? i18n("ذخیرهٔ اولویت‌ها (","Save priorities (") + fa(order.length) + ")" : i18n("بازگشت به حالت خودکار","Return to automatic");
  });
  fill(body, h("div",{class:"sheet-head"},h("h2",{id:"service-dialog-title"},i18n("اولویت مسیر · ","Route priority \u00b7 "),ltr(sv.name)),
    h("button",{class:"round small",type:"button","data-close":"","aria-label":i18n("بستن","Close")},icon("close"))),
    h("p",{class:"hint"},i18n("خروجی‌ها را به ترتیب انتخاب کنید. با فلش‌ها ترتیب را عوض کنید و برای حذف، دوباره روی نام بزنید.","Choose exits in order. Use arrows to reorder or click a name again to remove it.")),
    h("p",{class:"hint"},i18n("با تغییر اولویت، اتصال‌های باز این سرویس بسته می‌شوند. اتصال بعدی از اولین خروجی سالم می‌گذرد. اگر همه قطع باشند، اتصال مسدود می‌شود.","Changing priorities closes this service\u2019s connections. New connections use the first healthy listed exit and are blocked if none are available.")),
    list, error, save);
  if (!dialog.open) dialog.showModal();
}

function orderEditor(sv, order, changed) {
  const list = h("div", {class:"order-list"});
  let dragging=-1;
  function draw(focusId) {
    const all = [...order.map(exitOf).filter(Boolean), ...S.exits.filter(x => !order.includes(x.id))];
    fill(list, all.map(x => {
      const i = order.indexOf(x.id), picked = i >= 0;
      const live = liveExit(x.id), result = live.results?.[sv.id];
      const status = !x.enabled ? i18n("خاموش","Off") : live.checking ? i18n("در حال تست","Testing") : live.err ||
        (result ? stateWord(sv.id, result.state) : i18n("تست نشده","Not tested"));
      function move(step) {
        [order[i], order[i+step]] = [order[i+step], order[i]];
        draw(x.id);
      }
      return h("div", {class:"order-row" + (picked ? " chosen" : ""),draggable:String(picked),
        ondragstart:e=>{if(picked){dragging=i;e.dataTransfer.setData("text/plain",x.name);}},
        ondragover:e=>{if(picked && dragging>=0)e.preventDefault();},
        ondragend:()=>dragging=-1,
        ondrop:e=>{
          if(!picked || dragging<0)return;
          e.preventDefault();
          const [id]=order.splice(dragging,1);
          order.splice(i,0,id);dragging=-1;draw(id);
        }},
        h("button", {type:"button", "data-order":x.id, "aria-pressed":String(picked),
          onclick:()=>{ if (picked) order.splice(i,1); else order.push(x.id); draw(x.id); }},
          h("b", {}, picked ? fa(i+1) : "+"), h("span", {}, x.name, measuredIP(x.id), h("small", {}, status))),
        picked ? [-1,1].map(step => h("button", {type:"button", class:"round small",
          "aria-label":x.name + (step < 0 ? i18n("، اولویت بالاتر",", move up") : i18n("، اولویت پایین‌تر",", move down")),
          disabled:i+step < 0 || i+step >= order.length, onclick:()=>move(step)}, step < 0 ? "↑" : "↓")) : null);
    }));
    changed();
    if (focusId) $$("[data-order]",list).find(el=>el.dataset.order===focusId)?.focus();
  }
  draw();
  return list;
}

const access = {query:"", filter:"all", page:1, compare:false};
function viewTests() {
  const results = h("div",{class:"access-results"});
  const search = h("input",{type:"search",value:access.query,placeholder:i18n("جست‌وجوی نام یا دامنه…","Search name or domain\u2026"),
    "aria-label":i18n("جست‌وجوی سایت","Search sites"),oninput:ev=>{access.query=ev.target.value; access.page=1; drawAccess();}});
  const filter = h("select",{"aria-label":i18n("فیلتر مسیر","Filter routes"),onchange:ev=>{access.filter=ev.target.value; access.page=1; drawAccess();}},
    Object.entries({all:i18n("همهٔ سایت‌ها","All sites"),priority:i18n("اولویت‌دار","Priority"),pin:i18n("ثابت","Pinned"),auto:i18n("خودکار","Automatic"),down:i18n("قطع","Offline")}).map(
      ([value,label])=>h("option",{value,selected:value===access.filter},label)));
  const compare = h("button",{class:"pill",type:"button","aria-pressed":String(access.compare),onclick:()=>{
    access.compare=!access.compare; access.page=1;
    compare.setAttribute("aria-pressed",String(access.compare));
    compare.textContent=access.compare?i18n("نمای فهرست","List view"):i18n("مقایسهٔ خروجی‌ها","Compare exits");
    drawAccess();
  }},access.compare?i18n("نمای فهرست","List view"):i18n("مقایسهٔ خروجی‌ها","Compare exits"));
  drawAccess(results);
  return h("div",{class:"access-page"},
    netRow(netButton(i18n("بازگشت به سرویس‌ها","Back to services"),()=>$(".route-work").compare(false))),
    h("section",{class:"card test-panel"},h("div",{class:"access-tools field"},search,filter,compare),results));
}

function drawAccess(results = $(".access-results")) {
  const mode = sv => sv.priority?.length ? "priority" : sv.pin ? "pin" : "auto";
  const down = live => live.state === "down" || !live.exit;
  const query = access.query.trim().toLowerCase();
  const matches = S.services.filter(sv => sv.enabled &&
    (access.filter === "all" || access.filter === mode(sv) || (access.filter === "down" && down(liveSvc(sv.id)))) &&
    [sv.name,...sv.domains].some(v=>v.toLowerCase().includes(query)));
  const size = access.compare ? 4 : 10;
  const pages = Math.max(1,Math.ceil(matches.length/size));
  access.page = Math.min(access.page,pages);
  const start = (access.page-1)*size, shown = matches.slice(start,start+size);
  function change(step) {
    access.page+=step;
    drawAccess();
    $(".access-tools").scrollIntoView({block:"nearest"});
    $(".access-summary").focus({preventScroll:true});
  }
  const summary = h("div",{class:"access-summary",tabindex:"-1"},
    h("b",{"aria-live":"polite"},fa(matches.length)+i18n(" سایت"," sites")),
    pages>1 ? h("div",{},h("button",{class:"pill",type:"button",disabled:access.page===1,onclick:()=>change(-1)},i18n("قبلی","Previous")),
      h("span",{},fa(access.page)+i18n(" از "," of ")+fa(pages)),
      h("button",{class:"pill",type:"button",disabled:access.page===pages,onclick:()=>change(1)},i18n("بعدی","Next"))) : null);
  if (!shown.length) return fill(results,summary,h("p",{class:"empty"},i18n("سایتی پیدا نشد. فیلتر را تغییر دهید یا سایت جدید اضافه کنید.","No sites found. Change the filter or add a site.")));
  if (access.compare) return fill(results,summary,comparison(shown));
  fill(results,summary,shown.map(sv=>{
    const live=liveSvc(sv.id), active=exitOf(live.exit), order=sv.priority || [];
    const label={auto:i18n("خودکار","Automatic"),pin:i18n("ثابت","Pinned"),priority:i18n("اولویت‌دار","Priority")}[mode(sv)];
    return h("article",{class:"access-row"},
      h("button",{class:"access-site",type:"button",onclick:()=>openService(sv.id)},
        h("b",{dir:"auto"},sv.name),h("small",{},ltr(sv.domains[0]),sv.domains.length>1?i18n(" و "," and ")+fa(sv.domains.length-1)+i18n(" دامنهٔ دیگر"," more domains"):"")),
      h("div",{class:"access-live"},h("small",{},label),h("span",{},
        h("i",{class:"dot "+(down(live)?"error":"ok")}),down(live)?i18n("قطع","Offline"):active?.name || i18n("در حال بررسی","Checking")),
        down(live) ? null : measuredIP(live.exit)),
      h("div",{class:"access-order"},order.length ? order.slice(0,3).map((id,i)=>
        h("span",{class:live.exit===id?"current":""},h("b",{},fa(i+1)),exitOf(id)?.name || id)) :
        h("small",{},sv.pin?i18n("بدون جایگزین","No backup exit"):i18n("انتخاب بر اساس آزمون دسترسی","Based on availability tests")),
        order.length>3?h("small",{},i18n("و ","and ")+fa(order.length-3)+i18n(" خروجی دیگر"," more exits")):null),
      h("button",{class:"pill",type:"button","aria-label":i18n("اولویت‌ها برای ","Priorities for ")+sv.name,
        onclick:()=>openPriority(sv)},order.length?i18n("ویرایش اولویت‌ها","Edit priorities"):i18n("تنظیم اولویت","Set priority")));
  }));
}

function comparison(services) {
  const t = h("table", { class: "matrix" });
  const hr = h("tr", {}, h("th", { scope: "col" }, h("small", {}, i18n("خروجی","Exit"))));
  for (const sv of services) {
    const live = liveSvc(sv.id);
    const down = live.state === "down" || !live.exit;
    hr.append(h("th", { scope: "col" }, h("button", {class:"access-site",type:"button",onclick:()=>openPriority(sv)}, ltr(sv.name)),
      h("small", { class: down ? "bad" : "" }, down ? i18n("هیچ خروجی‌ای باز نیست","No available exits") : (sv.pin ? i18n("ثابت روی ","Pinned to ") : i18n("از ","Via ")) + (exitOf(live.exit) || {}).name)));
  }
  const body = h("tbody");
  for (const x of S.exits) {
    const l = liveExit(x.id);
    const row = h("tr", {}, h("th", { scope: "row" }, h("div", { class: "row-exit" }, thumb(x.kind),
      h("div", {}, h("b", {}, x.name), h("small", {}, !x.enabled ? i18n("خاموش","Off") : l.err ? l.err : l.trace && l.trace.ip ? [ltr(l.trace.ip), " ", country(l.trace.country)] : i18n("تست نشده","Not tested"))))));
    for (const sv of services) {
      const r = (l.results || {})[sv.id];
      const used = liveSvc(sv.id).exit === x.id;
      const pinned = sv.pin === x.id;
      const rank = (sv.priority || []).indexOf(x.id);
      let st = "none", word = "—";
      if (x.enabled) {
        if (l.checking) { st = "none checking"; word = i18n("در حال تست","Testing"); }
        else if (l.err) { st = "error"; word = STATE_WORD.error; }
        else if (r) { st = r.state; word = stateWord(sv.id, r.state) || r.state; }
        else word = i18n("تست نشده","Not tested");
      }
      if (sv.priority?.length && rank < 0) word = i18n("خارج از فهرست","Outside list");
      if (rank >= 0) word = fa(rank+1) + " · " + word;
      const cls = ["cell", x.enabled && !l.checking ? "" : st, used ? "used" : "", pinned ? "pinned" : "", used && r && r.state !== "ok" ? "notok" : ""].join(" ");
      row.append(h("td", {}, h("button", {
        class: cls, type: "button", disabled: !x.enabled,
        title: sv.priority?.length ? i18n("ویرایش اولویت‌ها","Edit priorities") : r && r.detail ? r.detail : pinned ? i18n("دوباره بزنید تا خودکار شود","Click again for automatic") : i18n("ثابت کردن ","Pin ") + sv.name + i18n(" روی این خروجی"," to this exit"),
        "aria-pressed": pinned ? "true" : "false",
        "aria-label": sv.name + i18n(" از "," of ") + x.name + ": " + word,
        onclick: (ev) => sv.priority?.length ? openPriority(sv) : act(ev.currentTarget, () => api("PUT", "services/" + sv.id, { pin: pinned ? "" : x.id }),
          pinned ? sv.name + i18n(": انتخاب خودکار",": Automatic") : sv.name + i18n(" روی "," pinned to ") + x.name + i18n(" ثابت شد","")),
      }, pinned ? icon("pin") : h("i", { class: "dot " + (r && !l.err ? r.state : l.err ? "error" : "") }),
        h("span", {}, word, used ? h("small", {}, pinned ? i18n("ثابت","Pinned") : r && r.state === "ok" ? i18n("در حال استفاده","In use") : i18n("بهتری پیدا نشد","No better route")) : null))));
    }
    body.append(row);
  }
  t.append(h("thead", {}, hr), body);
  return h("div", {},
    h("section", {},
      h("p",{class:"muted"},i18n("برای تنظیم اولویت، نام سایت را بزنید. برای سایت‌های بدون فهرست، انتخاب خانه مسیر را ثابت می‌کند و انتخاب دوباره آن را به حالت خودکار برمی‌گرداند.","Click a site name to set priorities. Without a list, select a cell to pin an exit or select again for automatic routing.")),
      services.length ? h("div", { class: "matrix-scroll" }, t) : h("p", { class: "empty" }, i18n("هیچ سرویسی روشن نیست. از داشبورد، روی یک سرویس بزنید و روشنش کنید.","No services enabled. Select a service on the dashboard to enable it.")),
      h("div", { class: "legend" },
        h("span", {}, h("i", { class: "dot ok" }), i18n("باز است","Available")),
        h("span", {}, h("i", { class: "dot geo" }), i18n("کشور را قبول نکرد","Region rejected")),
        h("span", {}, h("i", { class: "dot challenge" }), i18n("IP بسته شده (کپچا)","IP challenged (CAPTCHA)")),
        h("span", {}, h("i", { class: "dot error" }), i18n("خود خروجی وصل نشد","Exit unreachable")))));
}

/* ============================ connect ============================ */

function deskTitle(icon,title,...actions){
  return h("header",{class:"desk-title"},
    h("img",{class:"hall-art",src:"dalan.svg#"+(view==="lanes"?"routing":view),alt:""}),
    h("div",{class:"hall-caption"},h("div",{class:"hall-heading"},routeIcon(icon),h("h1",{},title)),...actions));
}

function deskSearch(label,cls){
  return h("input",{class:"desk-search "+cls,type:"search",placeholder:label,"aria-label":label,autocomplete:"off"});
}

function controlPage(title,banner,sections){
  const nav=h("nav",{class:"control-nav","aria-label":title});
  const body=h("div",{class:"control-body"});
  function show(index){
    if(index<0||index>=sections.length)index=0;
    if(nav.isConnected){currentHash="#"+view;history.replaceState({section:index},"",currentHash);}
    sections.forEach(([, ,node],i)=>{
      node.hidden=i!==index;
      nav.children[i].setAttribute("aria-pressed",String(i===index));
    });
    sections[index][2].activate?.();
  }
  sections.forEach(([label,key,node],i)=>{
    nav.append(h("button",{type:"button",onclick:()=>show(i)},routeIcon(key),label));
    body.append(node);
  });
  const initial=location.hash==="#update" ? sections.length-1 : location.hash==="#backup" ? sections.length-2 : location.hash==="#ssl" ? sections.length-3 : history.state?.section||0;
  show(takePanelIndex(sections.length,initial));
  if(view==="settings"){
    const search=deskSearch(i18n("جست‌وجوی تنظیمات","Search settings"),"settings-search");
    const empty=netNote(i18n("بخشی پیدا نشد.","No matching sections."));
    empty.hidden=true;
    function filter(){
      const term=search.value.trim().toLowerCase();
      sections.forEach(([label,,node],i)=>{
        const words=[label,...$$("h2,h3,summary,label>span,.toggle-row b,label:has(>input[type=checkbox])",node).map(el=>el.textContent)];
        nav.children[i].hidden=!words.some(word=>word.toLowerCase().includes(term));
      });
      empty.hidden=!!$("button:not([hidden])",nav);
    }
    search.oninput=filter;
    search.onkeydown=e=>{
      if(e.key==="Enter")$("button:not([hidden])",nav)?.click();
    };
    nav.addEventListener("click",()=>{search.value="";filter();});
    return h("div",{class:"control-page desk desk-settings"},deskTitle("settings",title,banner),
      h("div",{class:"control-layout"},h("div",{class:"settings-index"},search,nav,empty),body));
  }
  if(view==="observe")return h("div",{class:"control-page desk desk-observe"},
    deskTitle("test",title),nav,banner,h("div",{class:"control-layout"},body));
  return h("div",{class:"control-page"},h("header",{class:"routing-heading"},h("h1",{},title),h("a",{href:"#lanes",class:"pill"},i18n("بازگشت به دالان‌ها","Back to lanes"))),
    banner,h("div",{class:"control-layout"},nav,body));
}

function connectionGuide(p){
  const addr="127.0.0.1:"+p.port;
  const auth=p.user?i18n("نام کاربری و رمز پروکسی را وارد کنید.","Enter your proxy username and password."):i18n("نام کاربری و رمز را خالی بگذارید.","Leave username and password blank.");
  const command=`curl --max-time 15 --proxy socks5h://${addr}${p.user?' --proxy-user "USERNAME"':''} -I https://example.com`;
  const steps=(...items)=>h("ol",{class:"guide-steps"},items.map(([text,action])=>h("li",{},h("div",{},text,action))));
  const rule=S.snippet.rule;
  const copyJSON=(title,obj)=>netButton(title,()=>copy(JSON.stringify(obj,null,2)));
  return [
    [i18n("شروع سریع","Quick start"),"paths",netCard(i18n("اتصال برنامه روی همین سرور","Connect an app on this server"),
      steps([i18n("در برنامهٔ مقصد، تنظیمات شبکه یا Proxy را باز کنید و حالت دستی را انتخاب کنید.","Open your app\u2019s proxy settings and choose manual setup.")],
        [i18n("نوع اتصال را روی SOCKS5 بگذارید. اگر برنامه فقط HTTP دارد، همان پورت را برای HTTP وارد کنید.","Select SOCKS5. For HTTP-only apps, use the same port.")],
        [h("span",{},i18n("در قسمت Host بنویسید ","Set Host to "),ltr("127.0.0.1"),i18n(" و در Port عدد "," and Port to "),ltr(p.port),i18n(" را وارد کنید. ",". "),auth)],
        [i18n("برای اجرای قوانین دامنه، در صورت پشتیبانی گزینهٔ «DNS از طریق پروکسی» را روشن کنید. تنظیمات را ذخیره کنید و یک سایت را باز کنید.","Enable proxy DNS if available for domain rules. Save and open a site.")]),
      h("div",{class:"guide-tip"},i18n("روی گوشی یا کامپیوتر دیگر، 127.0.0.1 به همان دستگاه اشاره می‌کند. برای اتصال از راه دور، راهنمای «دستگاه دیگر» را ببینید.","On another device, 127.0.0.1 points to that device. See Another device for remote access.")),
      netNote(i18n("برای UDP از SOCKS5 با مسیر مستقیم، IPv4، IPv6، WARP یا WireGuard استفاده کنید.","UDP requires SOCKS5 with direct routing, IPv4, IPv6, WARP or WireGuard.")))],
    [i18n("Xray و 3x-ui","Xray and 3x-ui"),"layers",h("div",{class:"stack"},netCard(i18n("اتصال Xray روی همین سرور","Connect Xray on this server"),
      netNote(i18n("از تنظیمات فعلی Xray نسخهٔ پشتیبان بگیرید. برای تنظیم دستی مراحل زیر را دنبال کنید یا از ابزار ادغام پایین صفحه استفاده کنید.","Back up Xray first. Follow the steps below or use the merge tool.")),
      steps([i18n("در تنظیمات Xray، بخش Outbounds، یک خروجی جدید بسازید و JSON را وارد کنید. خروجی پیش‌فرض را حفظ کنید.","In Xray Outbounds, add a new outbound and paste the JSON. Keep the default outbound."),
        copyJSON(i18n("کپی خروجی Xray","Copy Xray outbound"),S.snippet.outbound)],
        rule.domain?.length?[i18n("در Routing، قانون را بعد از قوانین حفاظتی و قبل از قوانین عمومی قرار دهید. با تغییر دامنه‌های سرویس‌ها، این قانون را هم به‌روز کنید.","Place the rule after protection rules and before general rules. Update it when service domains change."),copyJSON(i18n("کپی قانون سرویس‌ها","Copy service rule"),rule)]:
        [i18n("ابتدا یک سرویس را روشن کنید و دوباره به این صفحه برگردید تا قانون دامنه ساخته شود.","Enable a service and return here to generate its domain rule.")],
        [i18n("اگر ورودی فقط IP دریافت می‌کند، Sniffing را برای HTTP و TLS فعال کنید. تنظیمات را بررسی و ذخیره کنید، سپس Xray را راه‌اندازی مجدد کنید.","If only IPs reach the inbound, enable HTTP and TLS sniffing. Validate, save and restart Xray.")]),
      p.user&&netNote(i18n("خروجی کپی‌شده شامل رمز پروکسی است. آن را منتشر نکنید.","The copied outbound contains your proxy password. Keep it private."))),networkPanel("merge"))],
    [i18n("دستگاه دیگر","Another device"),"dns",netCard(i18n("اتصال از طریق تونل SSH","Connect via SSH tunnel"),
      netNote(i18n("با دسترسی SSH می‌توانید پروکسی را محلی نگه دارید. این روش به باز کردن پورت پروکسی در اینترنت نیاز ندارد.","SSH lets you keep the proxy local without exposing its port to the internet.")),
      steps([i18n("روی دستگاه خودتان، در ترمینال نام کاربری و نشانی سرور را جایگزین کنید. اگر پورت SSH متفاوت است، گزینهٔ ‎-p‎ و شمارهٔ پورت را اضافه کنید.","Replace the username and server address in your local terminal. Add -p and the port for a custom SSH port."),
        commandBox(`ssh -N -L 127.0.0.1:1080:${addr} USER@SERVER`)],
        [i18n("اثر انگشت سرور را بررسی کنید و وارد شوید. پنجرهٔ ترمینال را تا پایان استفاده باز بگذارید.","Verify the server fingerprint and sign in. Keep the terminal open.")],
        [h("span",{},i18n("در برنامهٔ دستگاه خود، SOCKS5 را روی ","Set SOCKS5 in your app to "),ltr("127.0.0.1:1080"),i18n(" تنظیم کنید. ",". "),auth)]),
      netNote(i18n("اگر ۱۰۸۰ اشغال است، آن را در دستور و برنامه با یک پورت آزاد جایگزین کنید.","If 1080 is busy, use a free port in both the command and the app.")))],
    [i18n("آزمون و رفع خطا","Troubleshooting"),"test",netCard(i18n("بررسی اتصال به پروکسی","Test proxy connectivity"),
      netNote(i18n("این دستور را در ترمینال خود سرور اجرا کنید. پاسخ HTTP نشان می‌دهد که مقصد پاسخ داده است. برای آزمون HTTP به‌جای socks5h بنویسید http.","Run on the server. An HTTP response confirms the destination replied. Replace socks5h with http to test HTTP.")),
      p.user&&netNote(i18n("USERNAME را با نام کاربری پروکسی جایگزین کنید. curl رمز را جداگانه می‌پرسد.","Replace USERNAME with the proxy username. curl prompts for the password.")),
      commandBox(command),
      ...[[i18n("اتصال رد می‌شود","Connection refused"),i18n("نشانی و پورت ذخیره‌شده را بررسی کنید. اگر برنامه داخل کانتینر است، نشانی محلی آن با سرور میزبان فرق دارد.","Check the saved address and port. A container has its own loopback address.")],
        [i18n("خطای ۴۰۷ یا خطای احراز هویت","407 or authentication error"),i18n("نام کاربری و رمز پروکسی را از «دسترسی اصلی» بررسی کنید. رمز ورود به پنل جداست.","Check the proxy credentials under Main access. Panel credentials are separate.")],
        [i18n("سایت از خروجی دیگری باز می‌شود","Site uses another exit"),i18n("در روتینگ، آزمایش مسیر را با دامنه و پورت مقصد اجرا کنید. اولویت سرویس و خروجی ثابت پورت را هم بررسی کنید.","Test the domain and port in Routing. Check service priorities and fixed exits.")],
        [i18n("اتصال زمان می‌برد یا قطع می‌شود","Slow or dropped connection"),i18n("وضعیت گذرگاه‌ها و دفتر وقایع را ببینید. اگر از تونل استفاده می‌کنید، باز بودن نشست SSH را بررسی کنید.","Check exit status and Events. If tunneling, keep the SSH session open.")]]
        .map(([q,a])=>h("details",{class:"net-detail"},h("summary",{},q),netNote(a))))],
  ];
}

function commandBox(text){
  return h("div",{class:"command-box"},h("code",{dir:"ltr"},text),netButton(i18n("کپی دستور","Copy command"),()=>copy(text)));
}

function viewConnect() {
  const p = S.proxy;
  const local=p.listen==="127.0.0.1";
  const addr=(local?p.listen:location.hostname)+":"+p.port;
  const notes = [];
  if (S.host.xui) notes.push(h("p", { class: "note" }, h("i", { class: "dot ok" }), i18n("3x-ui روی این سرور پیدا شد.","3x-ui detected on this server.")));
  if (S.host.neotunnel) notes.push(h("p", { class: "note" }, i18n("نئوتانل روی این سرور است. مسیر سوکت دروازه: ","NeoTunnel detected. DARVAZEH socket: "), ltr("/run/darvazeh/api.sock")));
  if (p.listen !== "127.0.0.1") notes.push(h("p", { class: "note warn" }, i18n("پروکسی از بیرون سرور هم باز است؛ رمزش را محکم نگه دارید.","This proxy is reachable remotely. Use a strong password.")));

  const form = h("form", { class: "form" },
    h("fieldset", { class: "seg" }, h("legend", { class: "sr" }, i18n("چه کسی وصل شود","Access")),
      h("label", {}, h("input", { type: "radio", name: "listen", value: "127.0.0.1", checked: p.listen === "127.0.0.1" }), h("span", {}, i18n("فقط همین سرور","This server only"))),
      h("label", {}, h("input", { type: "radio", name: "listen", value: "0.0.0.0", checked: p.listen !== "127.0.0.1" }), h("span", {}, i18n("از هر جا، با رمز","Anywhere with password")))),
    h("label", { class: "field" }, h("span", {}, i18n("پورت","Port")), h("input", { name: "port", type: "number", min: 1, max: 65535, dir: "ltr", value: p.port, required: true })),
    h("div", { class: "row2" },
      h("label", { class: "field" }, h("span", {}, i18n("نام کاربری","Username")), h("input", { name: "user", dir: "ltr", autocomplete: "off", value: p.user || "" })),
      h("label", { class: "field" }, h("span", {}, i18n("رمز پروکسی","Proxy password")), h("input", { name: "pass", type:"password", dir: "ltr", autocomplete: "new-password", value: p.pass || "" }))),
    h("p",{class:"guide-tip public-warning"},i18n("پروکسی روی همهٔ رابط‌های IPv4 گوش می‌دهد. رمز قوی انتخاب کنید و دسترسی را در فایروال محدود کنید. SOCKS5 و HTTP به‌تنهایی اطلاعات ورود را رمزگذاری نمی‌کنند.","The proxy listens on all IPv4 interfaces. Use a strong password and restrict firewall access. SOCKS5 and HTTP alone do not encrypt credentials.")),
    h("div", {}, h("button", { class: "pill dark", type: "submit" }, i18n("ذخیره‌ی پروکسی","Save proxy"))));
  function access(){
    const external=form.listen.value==="0.0.0.0";
    $(".public-warning",form).hidden=!external;
    form.user.required=external||!!form.pass.value;
    form.pass.required=external||!!form.user.value;
  }
  form.oninput=()=>{form.dataset.dirty="true";access();};
  access();
  form.addEventListener("submit", (ev) => {
    ev.preventDefault();
    if(local && form.listen.value!==p.listen && !confirm(i18n("دسترسی عمومی به پروکسی فعال شود؟","Allow public proxy access?")))return;
    act(form.querySelector("[type=submit]"), () => api("PUT", "proxy", {
      listen: form.listen.value, port: Number(form.port.value), user: form.user.value.trim(), pass: form.pass.value,
    }).then(()=>form.dataset.dirty="false"), i18n("پروکسی ذخیره شد","Proxy saved"));
  });

  const credentials=p.user?`${encodeURIComponent(p.user)}:${encodeURIComponent(p.pass)}@`:"";
  const banner=h("section",{class:"connect-banner"},
    h("div",{},h("span",{},i18n("پروکسی اصلی · ","Main proxy \u00b7 "),local?i18n("فقط همین سرور","This server only"):i18n("عمومی با رمز","Public with password")),
      h("strong",{class:"connect-address",dir:"ltr"},addr),
      netRow(netButton(i18n("کپی نشانی","Copy address"),()=>copy(addr),true),...["socks5","http"].map(proto=>
        netButton(i18n("کپی ","Copy ")+proto.toUpperCase(),()=>copy(`${proto}://${credentials}${addr}`)))),
      p.user&&h("small",{},i18n("لینک‌های SOCKS5 و HTTP شامل رمز هستند.","SOCKS5 and HTTP links contain the password."))),
    h("img",{class:"hall-art",src:"dalan.svg",alt:""}));
  return controlPage(i18n("اتصال به دروازه","Connect to DARVAZEH"),banner,[...connectionGuide(p),
    [i18n("دسترسی اصلی","Main access"),"rules",netCard(i18n("دسترسی به پروکسی اصلی","Main proxy access"),
      netNote(i18n("تغییر پورت یا مشخصات ورود را در برنامه‌های متصل هم اعمال کنید. برای اتصال محلی بدون احراز هویت، هر دو فیلد ورود را خالی بگذارید.","Update connected apps when changing ports or credentials. Leave both fields blank for local access without authentication.")),notes,form)]]);
}

/* ============================ history ============================ */

function viewHistory() {
  const kinds=new Map([["all",i18n("همه","All")],["switch",i18n("تغییر مسیر","Route changes")],
    ["rotate",i18n("تغییر IP","IP changes")],["down",i18n("قطعی","Outages")],
    ["error",i18n("خطا","Errors")],["info",i18n("اطلاع","Info")]]);
  const query=deskSearch(i18n("جست‌وجو در وقایع","Search events"),"event-search");
  const filters=h("div",{class:"event-filters"}),list=h("div",{class:"event-list"});
  const count=h("span",{role:"status"}),resolved=h("div");
  let current="all",signature;
  for(const [kind,label] of kinds){
    filters.append(h("button",{type:"button","data-kind":kind,onclick:()=>{current=kind;draw();}},label,h("b")));
  }
  function draw(){
    const events=S.live.events||[],term=query.value.trim().toLowerCase();
    const matches=events.filter(e=>e.text.toLowerCase().includes(term));
    const kindOf=e=>kinds.has(e.kind)?e.kind:"info";
    for(const button of filters.children){
      const key=button.dataset.kind;
      button.setAttribute("aria-pressed",String(current===key));
      $("b",button).textContent=fa(matches.filter(e=>key==="all"||kindOf(e)===key).length);
    }
    const rows=matches.filter(e=>current==="all"||kindOf(e)===current);
    count.textContent=fa(rows.length)+i18n(" رویداد"," events");
    list.replaceChildren();
    let date;
    for(const e of rows){
      const next=day(e.at),kind=kindOf(e);
      if(date!==next)list.append(h("h2",{},date=next));
      list.append(h("div",{class:"event-row","data-kind":kind},
        h("time",{datetime:e.at},clock(e.at)),h("strong",{},kinds.get(kind)),h("bdi",{dir:"auto"},e.text)));
    }
    if(!rows.length)list.append(h("p",{class:"empty"},events.length?
      i18n("رویدادی با این فیلتر پیدا نشد.","No matching events."):
      i18n("هنوز رویدادی ثبت نشده است. تغییر مسیرها و نشانی‌های تازه اینجا نمایش داده می‌شوند.","No events yet. Route changes and new addresses will appear here.")));
  }
  query.oninput=draw;
  const page=h("div",{class:"desk desk-history"},deskTitle("history",i18n("وقایع‌نامه","Events"),count),
    h("section",{class:"event-book"},h("div",{class:"event-tools"},query,filters),list),resolved);
  page.refreshLive=()=>{
    const next=JSON.stringify([S.live.events,new Date().toDateString(),pastIssues[0]?.end]);
    if(next===signature)return;
    signature=next;
    draw();
    fill(resolved,pastIssues.length?netCard(i18n("مشکلات رفع‌شده در این نشست","Resolved this session"),...pastIssues.map(issueRow)):null);
  };
  page.refreshLive();
  return page;
}

/* ============================ settings ============================ */

function telegramBackups(root,stamp){
  const hours=netInput(0,"24","number");
  Object.assign(hours,{id:"backup-hours",min:"0",max:"720",step:"1",required:true,disabled:true});
  const pass=netInput("","","password"),phrase=netInput("","","password"),repeat=netInput("","","password");
  pass.autocomplete="current-password";
  phrase.autocomplete=repeat.autocomplete="new-password";
  const report=netOutput(),out=netOutput();
  function show(data){
    hours.disabled=false;
    hours.value=data.hours;
    report.textContent=data.hours?[
      i18n("ارسال بعدی: ","Next delivery: ")+stamp(data.next*1000),
      data.sent?i18n("آخرین ارسال: ","Last sent: ")+stamp(data.sent*1000):"",
      data.failed?i18n("آخرین ارسال موفق نبود.","Last delivery failed."):""
    ].filter(Boolean).join(" · "):i18n("ارسال خودکار خاموش است.","Automatic delivery is off.");
    update();
  }
  const keys=netRow(netField(i18n("رمز پشتیبان · حداقل ۱۲ نویسه","Backup passphrase · 12+ characters"),phrase),
    netField(i18n("تکرار رمز پشتیبان","Repeat passphrase"),repeat));
  function update(){keys.hidden=hours.valueAsNumber===0;}
  hours.oninput=update;
  update();
  const box=netCard(i18n("پشتیبان خودکار تلگرام","Automatic Telegram backups"),
    netNote(i18n("فقط به شناسهٔ خصوصی دریافت اعلان ارسال می‌شود. ابتدا همان شناسه را با نقش مدیر جفت کنید. فایل شامل تنظیمات و کلیدهاست؛ رمز جداگانه را خارج از تلگرام نگه دارید. این برنامه پس از راه‌اندازی مجدد ادامه دارد.","Pair the notification chat as an administrator first. Only that private chat receives the encrypted settings and keys. Keep the separate passphrase outside Telegram. The schedule survives restarts.")),
    report,netField(i18n("فاصلهٔ ارسال به ساعت · ۱ تا ۷۲۰، صفر برای توقف","Interval in hours · 1–720, zero to stop"),hours),
    keys,netField(i18n("رمز فعلی پنل","Current panel password"),pass),
    netAction(i18n("ذخیره زمان‌بندی پشتیبان","Save backup schedule"),out,async()=>{
      if(hours.disabled||!hours.reportValidity())throw Error(i18n("فاصله را بررسی کنید.","Check the interval."));
      if(root.dataset.dirty==="true")throw Error(i18n("ابتدا تغییرات مشترک را ذخیره کنید.","Save shared changes first."));
      const n=hours.valueAsNumber;
      if(!pass.value || (n&&(phrase.value.trim().length<12||phrase.value!==repeat.value||phrase.value===pass.value)))
        throw Error(i18n("رمز پنل و دو نسخهٔ یکسان از رمز جداگانهٔ پشتیبان لازم است.","Enter your panel password and a matching, separate backup passphrase."));
      try{
        show(await api("POST","backup-schedule",{hours:n,pass:pass.value,phrase:n?phrase.value:""}));
        box.dataset.dirty="false";
        return i18n("ذخیره شد","Saved");
      }finally{pass.value=phrase.value=repeat.value="";}
    },true),out);
  box.oninput=()=>box.dataset.dirty="true";
  box.reload=()=>api("GET","backup-schedule").then(show).catch(err=>report.textContent=err.message);
  box.reload();
  return box;
}

function routeControls(){
  const root=h("div",{class:"stack",id:"route-controls"});
  let group="health";
  root.section=key=>{
    const wrapper=h("div",{class:"stack"},key==="geo"&&geoPanel());
    wrapper.activate=()=>{group=key;wrapper.prepend(root);root.showGroup?.();};
    return wrapper;
  };
  const size=n=>`${(n/1048576).toFixed(2)} MiB`;
  const stamp=t=>new Date(t).toLocaleString(LANG==="en"?"en-GB":"fa-IR");
  async function load(){
    const status=netOutput();
    try{
      const {controls:c,token_set,routes,history,peers=[]}=await api("GET","controls");
      const toggle=(key,fa,en)=>h("label",{},h("input",{type:"checkbox",checked:c[key],onchange:e=>c[key]=e.target.checked})," ",i18n(fa,en));
      const token=netInput("",token_set?i18n("خالی = حفظ توکن","Blank keeps token"):"123456:…","password");
      const chat=netInput(c.chat,"-100…");
      const language=netSelect([["fa","فارسی"],["en","English"]],c.bot_language||"fa");
      language.id="bot-language";
      const schedule=telegramBackups(root,stamp);
      const recipient=netInput("",i18n("شناسه عددی خصوصی","Private numeric ID"));
      const role=netSelect([["viewer",i18n("فقط مشاهده","View only")],["admin",i18n("مدیر","Administrator")]]);
      const sessions=h("div",{class:"stack"});
      const pairing=netOutput();
      let expiry;
      async function listUsers(){
        try{
          const users=await api("GET","telegram-sessions");
          const guide=pairing.querySelector(".pair-guide");
          if(guide&&users.some(u=>u.chat===guide.dataset.chat&&u.paired)){
            clearTimeout(expiry);
            pairing.textContent=i18n("اتصال برقرار شد. اکنون می‌توانید از دکمه‌های ربات استفاده کنید.","Paired. You can now use the bot buttons.");
          }
          fill(sessions,users.map(u=>netRow(ltr(u.chat),u.role==="viewer"?i18n("مشاهده","Viewer"):i18n("مدیر","Admin"),
            u.paired?i18n("متصل","Paired"):i18n("در انتظار","Pending"),netButton(i18n("لغو دسترسی","Revoke"),async()=>{
              if(!confirm(i18n("دسترسی لغو شود؟ لغو دسترسی مدیر دریافت اعلان، ارسال پشتیبان را نیز متوقف می‌کند.","Revoke access? Revoking the notification owner also stops scheduled backups.")))return;
              try{await api("POST","telegram-revoke",{chat:u.chat});pairing.replaceChildren();await listUsers();if(schedule.dataset.dirty!=="true")schedule.reload();}
              catch(err){pairing.textContent=err.message;}
            },"danger"))));
        }catch(err){sessions.textContent=err.message;}
      }
      const svc=netSelect(S.services.map(x=>[x.id,x.name]));
      const fields=h("div",{class:"stack"});
      const modes=[["",i18n("پیش‌فرض","Default")],["allow",i18n("مجاز روی مسیر سرویس","Allow on service route")],["block",i18n("مسدود","Block")]];
      function selectService(){
        const id=svc.value;
        if(!id)return;
        const rule=c.rules[id]||{};
        const path=netInput(rule.path,"/v1/models"),codes=netInput((rule.expected||[]).join(","),"200,401");
        const udp=netSelect(modes,rule.udp),quic=netSelect(modes,rule.quic);
        function edit(){
          c.rules[id]={path:path.value.trim(),expected:codes.value.trim()?codes.value.split(",").map(Number):[],udp:udp.value,quic:quic.value};
        }
        for(const el of [path,codes,udp,quic])el.oninput=edit;
        fields.replaceChildren(netNote(S.services.find(x=>x.id===id)?.domains?.[0]||""),
          netField(i18n("مسیر آزمون HTTPS","HTTPS probe path"),path),
          netField(i18n("کدهای HTTP قابل قبول","Accepted HTTP statuses"),codes),
          netRow(netField("UDP",udp),netField("QUIC",quic)),
          netNote(i18n("مسیر و کد خالی یعنی آزمون اصلی. تشخیص QUIC به بستهٔ آغازین نسخهٔ ۱ یا ۲ و نام سرویس نیاز دارد.","Leave path and codes blank for built-in checks. QUIC detection needs a v1/v2 Initial header and a service hostname.")));
      }
      svc.onchange=selectService;selectService();
      const limits=S.exits.map(x=>{
        const u=history.usage[x.id]||{day:0,month:0};
        return h("details",{},h("summary",{},x.name),...["day","month"].map(k=>{
          const cap=c.limits[x.id]?.[k]||0;
          const input=netInput(cap/1048576,"0","number");
          input.min=0;input.step="any";input.max=8589934591;input.required=true;
          input.oninput=()=>{(c.limits[x.id]??={})[k]=Math.round(input.valueAsNumber*1048576);};
          const remaining=cap?" · "+i18n("مانده ","Remaining ")+size(Math.max(0,cap-u[k])):"";
          return netField((k==="day"?i18n("روزانه","Daily"):i18n("ماهانه","Monthly"))+" · "+size(u[k])+remaining,input);
        }));
      });
      const botStatus=netOutput();
      const checkBot=async()=>{
        botStatus.textContent=i18n("در حال بررسی تلگرام…","Checking Telegram…");
        try{
          const r=await api("POST","telegram-check",{});
          botStatus.textContent=!r.enabled?i18n("توکن معتبر است؛ مدیریت ربات غیرفعال است.","Token valid; bot administration disabled."):
            r.paired?i18n("توکن معتبر است و مدیر متصل است.","Token valid; owner paired."):i18n("توکن معتبر است؛ برای مدیریت، کد اتصال بگیرید.","Token valid; pair your account to manage the panel.");
        }catch(err){botStatus.textContent=err.message}
      };
      const test=netButton(i18n("آزمون تنظیمات ذخیره‌شده","Test saved settings"),async()=>{
        try{await api("POST","telegram-test",{});status.textContent=i18n("ارسال شد","Sent");}
        catch(err){status.textContent=err.message;}
      });
      const button=h("button",{class:"pill dark",type:"submit"},i18n("ذخیره تغییرات مشترک","Save shared changes"));
      const form=h("form",{class:"stack"},
        netCard(i18n("پایداری مسیر","Route stability"),
          toggle("fast","سوییچ سریع با جایگزین سالم (۲٫۵ ثانیه)","Fast failover with a healthy alternate (2.5 s)"),
          toggle("standby","بررسی خروجی آماده‌به‌کار","Check standby exits"),
          toggle("recovery","بازیابی خودکار WireGuard","Automatic WireGuard recovery"),
          toggle("stable","بازگشت پس از دو موفقیت و ۳۰ ثانیه پایداری","Return after two successes and 30 s of stability")),
        netCard(i18n("سیاست سرویس","Service policy"),netField(i18n("سرویس","Service"),svc),fields),
        netCard(i18n("سقف مصرف هر خروجی (MiB)","Exit limits (MiB)"),
          netNote(i18n("مجموع ارسال و دریافت. صفر یعنی نامحدود. بازنشانی نیمه‌شب UTC هر روز یا روز اول ماه.","Upload plus download. Zero is unlimited. Resets at midnight UTC daily or on the first of the month.")),...limits),
        netCard(i18n("اعلان تلگرام","Telegram alerts"),
          netField(i18n("زبان دکمه‌ها، پیام‌ها و هشدارهای ربات","Bot buttons, messages and alerts"),language),
          toggle("telegram","اعلان قطعی، بازیابی و تغییر IP","Notify on outages, recovery and IP changes"),
          toggle("bot_admin","مدیریت با ربات در گفت‌وگوی خصوصی","Private bot administration"),
          netNote(i18n("توکن و شناسهٔ عددی خود را ذخیره کنید. در گفت‌وگوی خصوصی ربات /start را بزنید و سپس دستور اتصال پنل را ظرف دو دقیقه بفرستید.","Save the bot token and numeric chat ID. Send /start privately, then send the panel pairing command within two minutes.")),
          netField("Bot token",token),netField(i18n("Chat ID دریافت اعلان","Notification chat ID"),chat),toggle("clear_token","پاک کردن توکن","Remove token"),netRow(netButton(i18n("بررسی اتصال ربات","Check bot connection"),checkBot),test),botStatus),
        netCard(i18n("فهرست ایران برای دالان‌ها","Iranian prefixes for lanes"),
          toggle("iran_updates","به‌روزرسانی روزانه از RIPEstat","Update daily from RIPEstat"),
          netButton(i18n("به‌روزرسانی اکنون","Update now"),async()=>{
            try{const r=await api("POST","iran-update",{});status.textContent=`IPv4: ${r.v4} · IPv6: ${r.v6} · ${r.date}`;}
            catch(err){status.textContent=err.message;}
          })),
        netRow(button,status));
      const snapshot=()=>JSON.stringify([
        language.value,chat.value.trim(),!!token.value.trim(),
        $$("input[type=checkbox]",form).map(el=>el.checked),
        S.exits.map(({id})=>["day","month"].map(k=>c.limits[id]?.[k]??0)),
        S.services.map(({id})=>{const r=c.rules[id]||{};return [r.path||"",r.expected||[],r.udp||"",r.quic||""];})
      ]);
      let original=snapshot(),saving=false;
      function syncShared(){
        const dirty=original!==snapshot();
        button.disabled=saving||!dirty;
        root.dataset.dirty=String(dirty);
        status.textContent=dirty?i18n("تغییرات پایداری، تلگرام و بانک ایران با هم ذخیره می‌شوند.","Stability, Telegram and Iran list changes are saved together."):"";
      }
      form.oninput=form.onchange=syncShared;
      syncShared();
      form.onsubmit=async ev=>{
        ev.preventDefault();
        if(saving||original===snapshot())return;
        saving=true;button.disabled=true;
        const editable=$$("input,select,textarea",form).filter(el=>!el.disabled);
        editable.forEach(el=>el.disabled=true);
        try{
          await api("POST","controls",{...c,bot_language:language.value,token:token.value.trim(),chat:chat.value.trim()});
          if(schedule.dataset.dirty!=="true")schedule.reload();
          token.value="";root.dataset.dirty="false";status.textContent=i18n("ذخیره شد","Saved");
          pairing.replaceChildren();
          if(group==="telegram"){listUsers();if(c.telegram)checkBot();}
          c.clear_token=false;
          $$("input[type=checkbox]",form.children[3]).at(-1).checked=false;
          original=snapshot();
        }catch(err){status.textContent=err.message;}
        finally{saving=false;editable.forEach(el=>el.disabled=false);button.disabled=original===snapshot();}
      };
      const metric=x=>x?`${routeName(x.id)} · ${x.ms} ms · ${x.reliability==null?"—":Math.round(100*x.reliability)+"%"} · ${i18n("هزینه","Cost")} ${x.cost} · ${stamp(x.at)}`:"—";
      const report=netCard(i18n("وضعیت مسیرها","Route status"),
        ...peers.map(p=>netNote(`${routeName(p.id)} · ${i18n("آخرین دست‌دهی موفق","Last successful handshake")}: ${p.handshake?stamp(p.handshake*1000):"—"}`)),
        netNote(i18n("هزینهٔ کمتر بهتر است. امتیاز هوشمند تأخیر، پایداری، سرعت و قطعی اخیر را لحاظ می‌کند.","Lower cost is better. Smart scoring considers latency, reliability, speed and recent failures.")),
        ...routes.map(r=>h("details",{},h("summary",{},S.services.find(x=>x.id===r.service)?.name||r.service),
          netNote(metric(r.selected)),netNote(i18n("جایگزین: ","Alternate: ")+metric(r.standby)))));
      const logs=netCard(i18n("تاریخچهٔ قطعی‌ها","Outage history"),
        ...history.incidents.reverse().map(x=>netNote(`${stamp(x.start*1000)} · ${S.services.find(s=>s.id===x.service)?.name||i18n("سرویس نامشخص","Unknown service")} · ${routeName(x.exit)} → ${x.replacement?routeName(x.replacement):"—"} · ${x.reason} · ${x.end?stamp(x.end*1000)+" ("+(x.end-x.start)+" s)":i18n("ادامه دارد","Ongoing")}`)));
      if(!history.incidents.length)logs.append(netNote(i18n("قطعی ثبت نشده است.","No outages recorded.")));
      const members=netCard(i18n("کاربران ربات","Bot users"),
        netNote(i18n("برای فعال شدن دکمه‌های ربات، شناسهٔ عددی حساب تلگرام و نقش کاربر را انتخاب کنید و «دریافت کد اتصال» را بزنید. دریافت اعلان به‌تنهایی دسترسی نمی‌دهد.","To use the bot buttons, enter the Telegram user’s numeric ID, choose a role and select “Pair bot”. Receiving alerts alone does not grant access.")),
         netNote(i18n("حداکثر ۸ کاربر. دسترسی تأییدشده پس از راه‌اندازی مجدد حفظ می‌شود. کد جدید دسترسی قبلی همان کاربر را لغو می‌کند.","Up to 8 users. Pairings survive restarts. A new code revokes the previous pairing for that user.")),
        netRow(netField("Chat ID",recipient),netField(i18n("نقش","Role"),role)),
        netAction(i18n("دریافت کد اتصال","Pair bot"),pairing,async()=>{
          if(root.dataset.dirty==="true")throw Error(i18n("ابتدا تغییرات را ذخیره کنید.","Save changes first."));
          const id=recipient.value.trim();
          if(!/^[1-9]\d*$/.test(id))throw Error(i18n("شناسه خصوصی وارد کنید.","Enter a private chat ID."));
          if(role.value==="admin"&&!confirm(i18n("دسترسی مدیریت مسیرها برای ","Grant route administration to ")+id+"?"))return i18n("لغو شد","Cancelled");
          const deadline=Date.now()+120000;
          const {code}=await api("POST","telegram-pair",{chat:id,role:role.value});
          clearTimeout(expiry);
          const command="/pair "+code;
          const line=h("code",{dir:"ltr"},command);
          const feedback=netOutput();
          const expire=()=>{
            if(pairing.contains(line))pairing.textContent=i18n("مهلت کد تمام شد. اگر هنوز متصل نشده‌اید، کد جدید بگیرید.","Code expired. Request a new one if you haven’t paired yet.");
          };
          const button=netButton(i18n("کپی دستور","Copy command"),async()=>{
            if(Date.now()>=deadline)return expire();
            try{
              await navigator.clipboard.writeText(command);
              feedback.textContent=i18n("کپی شد. حالا دستور را در چت خصوصی ربات بچسبانید و بفرستید.","Copied. Paste and send it in the bot’s private chat.");
            }catch{
              if(!line.isConnected)return;
              window.getSelection()?.selectAllChildren(line);
              feedback.textContent=i18n("کپی خودکار ممکن نشد. دستور انتخاب‌شده را دستی کپی کنید.","Automatic copy failed. Copy the selected command manually.");
            }
          },true);
          const guide=h("div",{class:"pair-guide"},
            h("strong",{},i18n("اتصال حساب تلگرام با شناسهٔ ","Pair Telegram account "),ltr(id)),
            h("p",{},i18n("صاحب این شناسه باید ظرف ۲ دقیقه فقط دستور زیر را در گفت‌وگوی خصوصی ربات بفرستد. شناسه را به پیام اضافه نکنید و کد را در گروه نفرستید.","Within 2 minutes, the account owner must send only the command below in the bot’s private chat. Leave out the chat ID and never share the code in a group.")),
            netRow(line,button),feedback,
            netNote(i18n("پس از پاسخ ربات، «تازه‌سازی کاربران» را بزنید. وضعیت باید از «در انتظار» به «متصل» تغییر کند.","After the bot replies, select “Refresh users”. The status should change from “Pending” to “Paired”.")));
          guide.dataset.chat=id;
          expiry=setTimeout(expire,Math.max(0,deadline-Date.now()));
          listUsers();
          return guide;
        }),pairing,netButton(i18n("تازه‌سازی کاربران","Refresh users"),listUsers),sessions);
      root.replaceChildren(form,members,schedule,report,logs,netButton(i18n("بارگذاری مجدد تنظیمات و گزارش","Reload saved settings and report"),()=>{
        if((root.dataset.dirty!=="true"&&schedule.dataset.dirty!=="true")||confirm(i18n("تغییرات کنار گذاشته شود؟","Discard changes?")))load();
      }));
      root.dataset.dirty="false";
      root.showGroup=()=>{
        ["health","health","health","telegram","geo"].forEach((key,i)=>form.children[i].hidden=key!==group);
        report.hidden=logs.hidden=group!=="health";
        schedule.hidden=members.hidden=group!=="telegram";
        if(!members.hidden)listUsers();
        if(root.dataset.dirty!=="true")status.replaceChildren();
      };
      root.showGroup();
    }catch(err){root.replaceChildren(netNote(err.message),netButton(i18n("تلاش دوباره","Retry"),load));}
  }
  load();
  return root;
}

function backupPanel(){
  const phrase=netInput("","","password"),unlock=netInput("","","password");
  phrase.minLength=12;phrase.id="backup-phrase";unlock.id="restore-phrase";
  const password=h("input",{id:"backup-password",type:"password",dir:"ltr",autocomplete:"current-password",required:true});
  const output=netOutput();
  const download=h("button",{type:"submit",class:"pill dark"},i18n("دانلود فایل پشتیبان","Download backup"));
  const form=h("form",{class:"form"},netField(i18n("رمز فعلی پنل","Current panel password"),password),
    netField(i18n("رمز فایل (اختیاری، حداقل ۱۲ نویسه)","File passphrase (optional, 12+ characters)"),phrase),netRow(download),output);
  form.onsubmit=async ev=>{
    ev.preventDefault();
    if(download.disabled)return;
    download.disabled=true;
    output.textContent=i18n("در حال آماده‌سازی فایل…","Preparing file\u2026");
    try{
      const response=await fetch("api/backup",{method:"POST",credentials:"same-origin",cache:"no-store",
        headers:{"Content-Type":"application/json","X-DARVAZEH":"1"},body:JSON.stringify({pass:password.value,phrase:phrase.value})});
      if(response.status===401)showLogin();
      if(!response.ok)throw Error(serverText((await response.json().catch(()=>({}))).error)||i18n("دریافت فایل ناموفق بود.","Download failed."));
      const name=response.headers.get("content-disposition")?.match(/filename=(darvazeh-config-\d{8}-\d{6}\.json)$/)?.[1];
      if(!name)throw Error(i18n("پاسخ سرور فایل پشتیبان نیست.","Response is not a backup."));
      const url=URL.createObjectURL(await response.blob());
      const link=h("a",{href:url,download:name});
      form.append(link);
      link.click();
      link.remove();
      setTimeout(()=>URL.revokeObjectURL(url),60000);
      output.textContent=i18n("دانلود شروع شد: ","Download started: ")+name;
    }catch(err){output.textContent=err.message;}
    finally{password.value=phrase.value="";download.disabled=false;}
  };
  const file=h("input",{type:"file",id:"restore-file",accept:".json,application/json",required:true});
  const current=h("input",{type:"password",id:"restore-password",dir:"ltr",autocomplete:"current-password",required:true});
  const apply=h("button",{id:"restore-submit",type:"submit",class:"pill dark"},i18n("بازیابی تنظیمات","Restore settings"));
  const result=netOutput();
  const restore=h("form",{class:"form"},filePicker(file,i18n("فایل پشتیبان JSON","JSON backup"),".json"),
    netField(i18n("رمز فعلی پنل","Current panel password"),current),netField(i18n("رمز فایل رمزگذاری‌شده","Encrypted file passphrase"),unlock),netRow(apply),result);
  file.onchange=()=>{result.textContent="";};
  restore.onsubmit=async ev=>{
    ev.preventDefault();
    if(apply.disabled)return;
    const source=file.files[0];
    apply.disabled=file.disabled=current.disabled=true;
    result.textContent="";
    try{
      if(!source||source.size>2*1024*1024)throw Error(i18n("فایل JSON تا ۲ مگابایت انتخاب کنید.","Select a JSON file up to 2 MB."));
      let config;
      try{config=JSON.parse(await source.text());}catch{throw Error(i18n("فایل JSON خوانده نشد.","Cannot read JSON."));}
      const encrypted=config?.format==="DARVAZEH-1";
      if(!encrypted&&(!Array.isArray(config?.exits)||!Array.isArray(config.services)||!config.network?.Main||!config.proxy))
        throw Error(i18n("فایل پشتیبان دروازه معتبر نیست.","Invalid DARVAZEH backup."));
      const summary=encrypted?i18n("پشتیبان رمزگذاری‌شده","Encrypted backup"):i18n(`${fa(config.exits.length)} گذرگاه، ${fa(config.services.length)} سرویس و پورت پروکسی ${fa(config.proxy.port)}`,`${fa(config.exits.length)} exits, ${fa(config.services.length)} services, proxy port ${fa(config.proxy.port)}`);
      if(!confirm(i18n(`${summary}\nتنظیمات فعلی پروکسی و مسیرها جایگزین می‌شوند. بازیابی انجام شود؟`,`${summary}\nReplace current proxy and routing settings with this backup?`)))return;
      result.textContent=i18n("در حال بازیابی…","Restoring\u2026");
      await api("POST","restore",{pass:current.value,phrase:unlock.value,config});
      restore.reset();
      result.textContent=i18n("تنظیمات بازیابی شد.","Settings restored.");
      try{await refresh(false);}catch{result.textContent+=i18n(" برای دیدن تغییرات صفحه را تازه کنید."," Refresh to see changes.");}
    }catch(err){result.textContent=err.message;}
    finally{current.value=unlock.value="";apply.disabled=file.disabled=current.disabled=false;}
  };
  return h("div",{class:"stack"},netCard(i18n("پشتیبان‌گیری از تنظیمات","Back up settings"),
    netNote(i18n("فایل JSON شامل تنظیمات فعلی پنل، پروکسی، گذرگاه‌ها، سرویس‌ها و قوانین مسیر است. گواهی TLS، برنامه و تاریخچهٔ مصرف داخل فایل نیستند.","The JSON includes panel, proxy, exit, service and routing settings. It excludes TLS certificates, the binary and traffic history.")),
    netNote(i18n("بدون رمز فایل، اطلاعات محرمانه به‌صورت خوانا ذخیره می‌شود. رمز فایل قابل بازیابی نیست.","Leaving the file passphrase blank saves secrets in plain text. Lost passphrases cannot be recovered.")),form),
    netCard(i18n("بازیابی از فایل","Restore from file"),netNote(i18n("فقط فایل مورد اعتماد را انتخاب کنید. تنظیمات پروکسی، گذرگاه‌ها، سرویس‌ها، پایش و مسیرها جایگزین می‌شوند. آدرس پنل و اطلاعات ورود فعلی حفظ می‌شوند.","Choose a trusted file only. It replaces proxy, exit, service, monitoring and routing settings. Your current panel URL and login are preserved.")),restore));
}

function panelAddress(){
  const current=S.panel_address;
  const port=h("input",{id:"panel-port",type:"number",dir:"ltr",min:1,max:65535,required:true,value:current.port});
  const path=h("input",{id:"panel-path",dir:"ltr",required:true,maxlength:66,spellcheck:"false",autocomplete:"off",value:current.path});
  const pass=h("input",{id:"address-password",type:"password",dir:"ltr",required:true,autocomplete:"current-password"});
  const preview=h("bdi",{id:"panel-preview",dir:"ltr",style:"overflow-wrap:anywhere"});
  const save=h("button",{id:"address-save",type:"submit",class:"pill dark"},i18n("ذخیرهٔ نشانی پنل","Save panel address"));
  const output=netOutput();
  const address=(n,p)=>{
    const url=new URL(location.origin);
    if(n!==current.port)url.port=String(n);
    url.pathname=`/${p}/`;
    return url.href;
  };
  function update(){
    const n=port.valueAsNumber,p=path.value.trim().replace(/^\/|\/$/g,"");
    const valid=/^[a-zA-Z0-9_-]{4,64}$/.test(p);
    path.setCustomValidity(valid?"":i18n("مسیر باید ۴ تا ۶۴ نویسه و فقط شامل حروف انگلیسی، عدد، خط تیره یا زیرخط باشد.","Use 4\u201364 letters (A\u2013Z), digits, hyphens or underscores."));
    preview.textContent=valid&&port.validity.valid?address(n,p):"—";
    save.disabled=n===current.port&&p===current.path;
    output.textContent=save.disabled?i18n("نشانی فعلی پنل","Current panel address"):i18n("تغییرات ذخیره نشده","Unsaved changes");
    return {port:n,path:p};
  }
  const random=netButton(i18n("ساخت مسیر تصادفی","Generate random path"),()=>{
    path.value=Array.from(crypto.getRandomValues(new Uint8Array(8)),n=>n.toString(16).padStart(2,"0")).join("");
    update();
  });
  const form=h("form",{class:"form"},
    h("div",{class:"row2"},netField(i18n("پورت پنل","Panel port"),port),netField(i18n("مسیر ورود","Login path"),path)),
    netNote(i18n("مسیر: ۴ تا ۶۴ نویسه از حروف انگلیسی، اعداد، خط تیره و زیرخط. قبل از تغییر پورت، دسترسی آن را در فایروال بررسی کنید.","Use 4\u201364 English letters, digits, hyphens or underscores. Check firewall access before changing ports.")),
    netRow(random),netField(i18n("نشانی جدید","New URL"),preview),
    netField(i18n("رمز فعلی پنل برای تأیید","Confirm with current password"),pass),netRow(save),output);
  path.oninput=port.oninput=update;
  update();
  form.onsubmit=async ev=>{
    ev.preventDefault();
    if(save.disabled)return;
    const next=update();
    if(!form.reportValidity()||!confirm(i18n(`نشانی پنل تغییر کند؟ همهٔ نشست‌ها بسته می‌شوند.\n${preview.textContent}`,`Change panel URL and sign out all sessions?\n${preview.textContent}`)))return;
    save.disabled=port.disabled=path.disabled=random.disabled=pass.disabled=true;
    output.textContent=i18n("در حال بررسی و ذخیره…","Checking and saving\u2026");
    try{
      const saved=await api("POST","panel-address",{...next,pass:pass.value});
      addressChanged=true;
      clearTimeout(pollTimer);
      stopReleaseWatch();
      const url=address(saved.port,saved.path);
      const link=h("a",{id:"new-panel-link",href:url,dir:"ltr",style:"overflow-wrap:anywhere"},url);
      fill($("#app"),netCard(i18n("نشانی پنل تغییر کرد","Panel address changed"),h("strong",{role:"status"},i18n("از لینک زیر دوباره وارد شوید.","Sign in again using this link.")),link,
        netRow(netButton(i18n("کپی لینک","Copy link"),()=>copy(url)),netButton(i18n("ورود به پنل","Open panel"),()=>location.replace(url),true))));
      window.scrollTo(0,0);
      link.focus();
    }catch(err){
      output.textContent=err.message;
      save.disabled=port.disabled=path.disabled=random.disabled=pass.disabled=false;
    }finally{pass.value="";}
  };
  return netCard(i18n("نشانی ورود به پنل","Panel address"),form);
}

function viewSettings() {
  const st = S.settings;
  const sw = (name, checked) => h("label", { class: "switch" }, h("input", { type: "checkbox", name, checked, "aria-label": name==="same_country"?i18n("ترجیح کشور قبلی","Prefer previous country"):i18n("تعویض خودکار IP وارپ","Automatic WARP IP rotation") }), h("i"));
  const f = h("form", { class: "form" },
    h("label", { class: "field" }, h("span", {}, i18n("فاصلهٔ آزمون‌ها به دقیقه","Test interval in minutes")), h("input", { name: "check_minutes", type: "number", min: 2, max: 720, dir: "ltr", value: st.check_minutes, required: true }),
      h("small",{},i18n("بین ۲ تا ۷۲۰ دقیقه. فاصلهٔ کوتاه‌تر، خرابی مسیر را زودتر نشان می‌دهد و درخواست‌های بیشتری می‌فرستد.","Set 2\u2013720 minutes. Shorter intervals detect failures faster and make more requests."))),
    h("div", { class: "toggle-row" }, h("span", {}, h("b", {}, i18n("ترجیح کشور قبلی","Prefer previous country")),
      h("small", {}, i18n("در انتخاب خودکار، ابتدا خروجی‌های همان کشور بررسی می‌شوند. اگر مسیر سالمی پیدا نشود، کشور می‌تواند تغییر کند.","Automatic routing tries the same country first, then other countries if needed."))), sw("same_country", st.same_country)),
    h("div", { class: "toggle-row" }, h("span", {}, h("b", {}, i18n("تعویض IP همهٔ وارپ‌ها هنگام مسدودی","Recover blocked IPs on all WARP exits")),
      h("small", {}, i18n("پس از دو پاسخ صریح مسدودی IP از یک سرویس، نشانی تازه فقط در صورت موفقیت همان سرویس جایگزین می‌شود. با خاموش‌کردن این گزینه، کلید هر کارت WARP تعیین‌کننده است.","After two explicit IP blocks from one service, switch only if it works on the new IP. When off, each WARP card controls recovery."))), sw("auto_rotate", st.auto_rotate)),
    h("label", { class: "field" }, h("span", {}, i18n("سقف تلاش خودکار WARP در ساعت · ۱ تا ۳۰","WARP attempts per hour \u00b7 1\u201330")), h("input", { name: "rotate_hourly", type: "number", min: 1, max: 30, required:true, dir: "ltr", value: st.rotate_hourly }),
      h("small",{},i18n("این سقف بین همهٔ گذرگاه‌های WARP مشترک است. تغییر دستی از منوی سه‌نقطه انجام می‌شود.","Shared across WARP exits. Use the three-dot menu for manual changes."))),
    h("label", { class: "field" }, h("span", {}, i18n("مسیر عمومی برای مقصدهای بدون قانون یا سرویس","Default route for unmatched destinations")),
      h("select", { name: "other" }, h("option", { value: "" }, i18n("مسیر عادی خود سرور","Server default")), S.exits.map((x) => h("option", { value: x.id, selected: st.other === x.id }, x.name)))),
    netRow(h("button", { class: "pill dark", type: "submit" }, i18n("ذخیره تنظیمات","Save settings")),
      h("button",{type:"reset",class:"pill"},i18n("بازگردانی","Reset"))));
  f.addEventListener("submit", (ev) => {
    ev.preventDefault();
    act(f.querySelector("[type=submit]"), () => api("PUT", "settings", {
      check_minutes: Number(f.check_minutes.value), same_country: f.same_country.checked, auto_rotate: f.auto_rotate.checked,
      rotate_hourly: Number(f.rotate_hourly.value), other: f.other.value,
    }), i18n("تنظیمات ذخیره شد","Settings saved"));
  });

  const username=h("input",{id:"panel-username",dir:"auto",autocomplete:"username",value:S.user,required:true,maxlength:64});
  const currentPass=h("input",{id:"username-password",type:"password",dir:"ltr",autocomplete:"current-password",required:true});
  const rename=h("button",{type:"submit",class:"pill dark"},i18n("تغییر نام کاربری","Change username"));
  const result=netOutput();
  const account=h("form",{class:"form"},h("div",{class:"row2"},netField(i18n("نام کاربری پنل","Panel username"),username),netField(i18n("رمز فعلی","Current password"),currentPass)),
    netRow(rename),result);
  account.onsubmit=async ev=>{
    ev.preventDefault();
    if(rename.disabled)return;
    rename.disabled=true;
    const user=username.value.trim();
    try{
      await api("POST","username",{user,pass:currentPass.value});
      $("#login-form [name=user]").value=user;
      showLogin();
      toast(i18n("نام کاربری تغییر کرد. با رمز قبلی وارد شوید.","Username changed. Sign in with your existing password."));
    }catch(err){result.textContent=err.message;}
    finally{currentPass.value="";rename.disabled=false;}
  };
  const generate=netButton(i18n("ساخت رمز تصادفی","Generate password"),()=>{
    const password=Array.from(crypto.getRandomValues(new Uint8Array(12)),n=>n.toString(16).padStart(2,"0")).join("");
    pf.new.value=pf.repeat.value=password;
    pf.repeat.setCustomValidity("");
    pf.new.type="text";
    pf.new.dispatchEvent(new Event("input",{bubbles:true}));
    reveal.textContent=i18n("پنهان کردن رمز","Hide password");
    pf.new.select();
  });
  const reveal=netButton(i18n("نمایش رمز تازه","Show new password"),()=>{
    pf.new.type=pf.new.type==="password"?"text":"password";
    reveal.textContent=pf.new.type==="password"?i18n("نمایش رمز تازه","Show new password"):i18n("پنهان کردن رمز","Hide password");
  });
  const pf = h("form", { class: "form" },
    h("label", { class: "field" }, h("span", {}, i18n("رمز فعلی","Current password")), h("input", { name: "old", type: "password", dir: "ltr", autocomplete: "current-password", required: true })),
    h("label", { class: "field" }, h("span", {}, i18n("رمز تازه","New password")), h("input", { name: "new", type: "password", dir: "ltr", autocomplete: "new-password", minlength: 8, required: true })),
    netField(i18n("تکرار رمز تازه","Repeat new password"),h("input",{name:"repeat",type:"password",dir:"ltr",autocomplete:"new-password",required:true})),
    netRow(generate,reveal),
    h("div", {}, h("button", { class: "pill dark", type: "submit" }, i18n("تغییر رمز عبور","Change password"))));
  pf.oninput=()=>pf.repeat.setCustomValidity(pf.repeat.value===pf.new.value?"":i18n("تکرار رمز با رمز تازه یکسان نیست.","Passwords do not match."));
  pf.addEventListener("submit", (ev) => {
    ev.preventDefault();
    act(pf.querySelector("[type=submit]"), async () => {
      await api("PUT", "password", { old: pf.old.value, user: S.user, new: pf.new.value });
      pf.old.value = pf.new.value = pf.repeat.value = "";
    }, i18n("رمز عوض شد","Password changed"));
  });

  const passwordState=netOutput();
  pf.append(passwordState);
  pf.addEventListener("input",()=>passwordState.textContent=pf.new.value||pf.repeat.value?i18n("رمز تازه ذخیره نشده است.","New password not saved."):"");
  username.oninput=()=>result.textContent=username.value.trim()!==S.user?i18n("تغییرات ذخیره نشده","Unsaved changes"):"";
  const saved=netOutput();
  const values=()=>JSON.stringify([...new FormData(f)]);
  const baseline=values();
  f.oninput=()=>saved.textContent=values()===baseline?i18n("تنظیمات ذخیره شده","Settings saved"):i18n("تغییرات ذخیره نشده","Unsaved changes");
  f.onreset=()=>queueMicrotask(f.oninput);
  f.oninput();
  f.append(saved);
  const controls=routeControls();
  return controlPage(i18n("دیوان‌خانه","Settings"),netRow(ltr(`HTTPS ${S.certificate?.https?"✓":"—"}`),ltr(`:${S.panel_address.port}`),i18n("مسیر عمومی: ","Default route: ")+routeName(st.other||"direct")),[
    [i18n("پایش و جابه‌جایی","Monitoring and failover"),"test",netCard(i18n("پایش سلامت مسیرها","Route health checks"),f)],
    [i18n("امنیت پنل","Panel security"),"lock",h("div",{class:"stack security-desk"},panelAddress(),
      netCard(i18n("نام کاربری","Username"),netNote(i18n("بعد از تغییر نام کاربری، با همان رمز دوباره وارد شوید.","After changing your username, sign in again with the same password.")),account),netCard(i18n("رمز عبور","Password"),
      netNote(i18n("رمز تازه باید حداقل ۸ نویسه داشته باشد. با ذخیره، نشست‌های قبلی پایان می‌یابند و باید دوباره وارد شوید. رمز پروکسی تغییر نمی‌کند.","Use at least 8 characters. Saving signs out all sessions. The proxy password stays unchanged.")),pf))],
    [i18n("حفاظت شبکه و DNS","Network protection and DNS"),"dns",networkPanel("settings")],
    [i18n("پایداری و سقف مصرف","Stability and limits"),"layers",controls.section("health")],
    [i18n("تلگرام","Telegram"),"paths",controls.section("telegram")],
    [i18n("بانک ایران و GeoIP","Iran lists and GeoIP"),"dns",controls.section("geo")],
    [i18n("گواهی SSL","SSL certificate"),"cert",certificatePanel()],
    [i18n("پشتیبان‌گیری","Backup"),"backup",backupPanel()],
    [i18n("به‌روزرسانی","Updates"),"update",updatePanel()]
  ]);
}

/* ============================ exit sheet ============================ */

function filePicker(input,title,extension){
  const folder=s("svg",{viewBox:"0 0 24 24","aria-hidden":"true"},
    s("path",{d:"M3 18V5a1 1 0 0 1 1-1h5l3 3h8a1 1 0 0 1 1 1v2M3 19l3-8h16l-3 8H3Z"}));
  const name=h("bdi",{class:"picker-name",dir:"auto",role:"status"});
  const row=h("label",{class:"picker-row"},
    input,h("span",{class:"pill dark"},folder,i18n("انتخاب فایل","Choose file")),
    name,h("bdi",{dir:"ltr",class:"picker-type"},extension));
  input.setAttribute("aria-label",title);
  function update(){
    const selected=input.files[0]?.name;
    name.textContent=selected||i18n("فایلی انتخاب نشده","No file selected");
    name.title=selected||"";
    row.classList.toggle("has-file",!!selected);
  }
  input.addEventListener("change",update);
  update();
  queueMicrotask(()=>input.form?.addEventListener("reset",()=>queueMicrotask(update)));
  return h("div",{class:"file-picker"},h("div",{},title),row);
}

let editing = null;
let exitSaving = false;
const dlg = $("#exit-dialog");
const xf = $("#exit-form");
const wgText=h("textarea",{dir:"ltr",rows:6,autocomplete:"off",spellcheck:"false",maxlength:65536,placeholder:"[Interface]\n…\n[Peer]"});
const wgFile=h("input",{type:"file",accept:".conf"});
const wgSaved=h("small",{id:"wg-saved",role:"status",hidden:true});
const wgReplace=h("button",{type:"button",class:"pill",hidden:true,onclick:()=>wgFile.click()},
  i18n("جایگزینی با فایل جدید","Replace with a new file"));
let wgOriginal="";
const manual=$("#manual-exits .kinds");
const localProviders=["xproton","hideroute"];
const localLabel=h("span",{});
const localPreset=h("select",{name:"local_country",required:true,disabled:true});
xf.hola_region.closest("label").after(h("label",{class:"field","data-for":localProviders.join(" ")},localLabel,localPreset));
const providerLogin=h("input",{dir:"ltr",autocomplete:"off",maxlength:320,autocapitalize:"none",spellcheck:"false"});
const providerPassword=h("input",{type:"password",dir:"ltr",autocomplete:"new-password",maxlength:1024});
const providerOtp=h("input",{dir:"ltr",autocomplete:"one-time-code",inputmode:"numeric",pattern:"[0-9]{6}",maxlength:6});
const providerSignup=h("a",{class:"provider-signup",target:"_blank",rel:"noopener noreferrer"});
const providerTitle=h("label",{for:"provider-login"});
providerLogin.id="provider-login";
const providerFields=h("div",{class:"stack",hidden:true},
  h("div",{class:"field"},h("span",{class:"provider-heading"},providerTitle,providerSignup),providerLogin),
  h("label",{class:"field"},h("span",{},i18n("رمز حساب","Account password")),providerPassword),
  h("label",{class:"field"},h("span",{},i18n("کد یک‌بارمصرف در صورت فعال بودن","One-time code if enabled")),providerOtp));
const reconnect=h("button",{type:"button",class:"pill",hidden:true,onclick:()=>{renewProvider=true;syncKind();providerLogin.focus()}},
  i18n("ورود دوباره","Sign in again"));
const forgetProvider=h("button",{type:"button",class:"pill",hidden:true,onclick:async()=>{
  const kind=localPreset.dataset.kind;
  const session=exitSession;
  try{
    await api("POST",`addons/${kind}/forget`,{});
    S.provider_sessions[kind]=false;
    if(session===exitSession)syncKind();
  }catch(e){if(session===exitSession)$("#exit-error").textContent=e.message}
}},i18n("حذف نشست ذخیره‌شده","Forget saved session"));
localPreset.closest("label").after(reconnect,forgetProvider,providerFields);
let renewProvider=false, preparedProvider="";
function clearProviderLogin(){
  providerLogin.value=providerPassword.value=providerOtp.value="";
}
dlg.addEventListener("close",()=>{if(!dlg.open)clearProviderLogin()});
function providerTarget(kind){
  return editing || (S.exits||[]).find(x=>x.kind===kind&&!x.has_key&&x.enabled&&!liveExit(x.id).up&&x.address===`127.0.0.1:${localPreset.value}`);
}
let suggestedLocalName="";
function updateLocations(kind){
  if(!localProviders.includes(kind))return;
  const changed=localPreset.dataset.kind!==kind;
  const selected=changed?editing?.address?.split(":").pop():localPreset.value;
  localPreset.dataset.kind=kind;
  localLabel.textContent=i18n("کشور "+KIND_WORD[kind],KIND_WORD[kind]+" country");
  const rows=new Map((S.choices[kind]||[]).map(([code,port])=>[port,code]));
  const exits=(S.exits||[]).filter(x=>x.kind===kind);
  if(editing&&!exits.some(x=>x.id===editing.id))exits.push(editing);
  for(const x of exits){
    const port=Number(x.address.split(":").pop());
    if(!rows.has(port))rows.set(port,x.region||"");
  }
  const options=[];
  for(const [port,code] of rows){
    const x=exits.find(x=>x.address===`127.0.0.1:${port}`);
    const live=x?liveExit(x.id):{};
    const state=x?exitLabel(x,live):"";
    const cc=x?.region || (code.startsWith("UK")?"GB":code.slice(0,2));
    const side=code.startsWith("US-E")?i18n(" شرق"," East"):code.startsWith("US-W")?i18n(" غرب"," West"):"";
    const tier=kind==="hideroute"&&code&&port>=41101&&port<=41120?(code.endsWith("-FREE")?i18n(" رایگان"," Free"):" Pro"):"";
    const location=(cc?country(cc):x?.name)+side+tier;
    const replaceable=!editing&&x?.enabled&&!x.has_key&&!live.up;
    options.push(h("option",{value:String(port),"data-cc":cc,"data-location":location,disabled:!!x&&x.id!==editing?.id&&!replaceable},
      [location,cc,state].filter(Boolean).join(" · ")));
  }
  const available=options.filter(o=>!o.disabled);
  if(!available.length)options.unshift(h("option",{value:""},i18n("کشور دیگری موجود نیست","No other country available")));
  if(localPreset.innerHTML!==options.map(o=>o.outerHTML).join(""))fill(localPreset,options);
  localPreset.value=available.find(o=>o.value===selected)?.value??available[0]?.value??"";
}
localPreset.onchange=()=>syncKind();
$("#manual-exits summary").textContent=i18n("اتصال دستی · WireGuard، SSH و پروکسی","Manual · WireGuard, SSH and proxies");
manual.append(h("label",{},h("input",{type:"radio",name:"kind",value:"wireguard"}),
  h("span",{class:"k-art"},art(ART.ssh)),h("b",{},"WireGuard"),h("small",{},".conf")));
$("#kind-field").after(h("div",{"data-for":"wireguard proton",class:"stack"},
  wgSaved,wgReplace,
  filePicker(wgFile,i18n("فایل شخصی WireGuard","Personal WireGuard file"),".conf"),
  h("label",{class:"field"},i18n("متن تنظیمات WireGuard","WireGuard configuration"),wgText),
  h("small",{},i18n("یک Peer، بدون فرمان اجرایی. از DNS داخل تونل استفاده می‌شود. پشتیبان شامل کلید خصوصی است.","One peer, no scripts. DNS uses the tunnel. Backups include the private key.")),
  h("small",{},i18n("برای Proton، سرور را در حساب رسمی خود انتخاب و فایل WireGuard را اینجا وارد کنید. ","For Proton, choose a server in your official account and import its WireGuard file here. "),
    h("a",{href:"https://account.protonvpn.com/downloads",target:"_blank",rel:"noopener noreferrer"},i18n("انتخاب سرور در سایت Proton","Choose a server on Proton")))));
wgFile.onchange=async()=>{
  const file=wgFile.files[0];
  if(!file)return;
  const error=$("#exit-error");
  error.textContent="";
  if(file.size>65536){error.textContent=i18n("حداکثر ۶۴ کیلوبایت","Maximum 64 KiB");return;}
  try{
    const raw=await file.text();
    if(dlg.open&&wgFile.files[0]===file){
      wgText.value=raw;
      if(editing)wgSaved.textContent=i18n("فایل جدید پس از ذخیره جایگزین می‌شود.","Save to replace the current configuration.");
    }
  }catch{error.textContent=i18n("خواندن فایل ناموفق بود","Could not read file");}
};
function loadWireGuard(x){
  const edit=x?.kind==="wireguard"||x?.kind==="proton";
  const session=exitSession;
  wgOriginal=wgText.value=wgFile.value="";
  wgFile.closest(".file-picker").hidden=edit;
  wgSaved.hidden=wgReplace.hidden=!edit;
  wgText.rows=edit?11:6;
  wgText.disabled=wgReplace.disabled=$("#exit-save").disabled=edit;
  if(!edit)return;
  wgSaved.textContent=i18n("در حال خواندن تنظیمات…","Loading configuration…");
  api("GET",`exits/${encodeURIComponent(x.id)}/wireguard`).then(data=>{
    if(!dlg.open||session!==exitSession)return;
    wgOriginal=wgText.value=data.config;
    wgSaved.textContent=i18n("تنظیمات ذخیره‌شده · برای حفظ کلیدهای محرمانه، ******** را تغییر ندهید.","Saved configuration · Leave ******** unchanged to keep your secret keys.");
    wgText.disabled=wgReplace.disabled=false;
    syncExitSave();
  }).catch(()=>{
    if(dlg.open&&session===exitSession)wgSaved.textContent=i18n("خواندن تنظیمات ناموفق بود. فرم را دوباره باز کنید.","Could not load settings. Reopen the form to retry.");
  });
}
dlg.addEventListener("close",()=>{wgOriginal=wgText.value=wgFile.value="";});
for (const el of $$("[data-art]", xf)) el.append(art(ART[el.dataset.art]));

const addons = [
  ["xproton","Proton","Proton VPN"],
  ["hideroute","Hide","hide.me"],
  ["psiphon",i18n("سایفون","Psiphon"),i18n("برنامهٔ Psiphon Labs","Psiphon Labs client")],
  ["opera","Opera",i18n("داخلی، بدون دانلود","Built in, no download")],
  ["hola","Hola",i18n("نسخهٔ غیررسمی hola-proxy","Unofficial hola-proxy")]
];
let installing = "";
let exitSession = 0;

function showAddons(selected) {
  fill($("#addon-list"), addons.map(([kind,name,source])=>{
    const ready = !!S.addons?.[kind] || preparedProvider===kind || !!S.provider_sessions?.[kind];
    const busy = installing === kind;
    const action = kind==="opera" ? i18n("فعال‌سازی","Activate") : i18n("نصب","Install");
    const image = h("span",{class:"k-art","aria-hidden":"true"},art(ART[kind] || ART.opera));
    if (ready) return h("label",{},
      h("input",{type:"radio",name:"kind",value:kind,checked:kind===selected}),
      image,h("b",{},name),h("small",{class:"addon-ready"},S.provider_sessions?.[kind]?i18n("نشست ذخیره شد","Session saved"):!S.addons?.[kind]?i18n("ورود به حساب","Sign in"):kind==="opera"?i18n("فعال","Active"):i18n("نصب شده","Installed")));
    return h("div",{class:"addon-off"},image,h("b",{},name),h("small",{},source),
      h("button",{type:"button",class:"pill","aria-label":action+" "+name,disabled:!!installing,
        onclick:()=>installAddon(kind,name)},busy?i18n("در حال آماده‌سازی…","Preparing\u2026"):action));
  }));
  syncExitSave();
}

async function installAddon(kind,name) {
  if (installing) return;
  const session=exitSession;
  const selected=xf.querySelector("[name=kind]:checked")?.value;
  const message=$("#addon-message");
  installing=kind;
  showAddons(selected);
  message.textContent=kind==="opera"?i18n("در حال فعال‌سازی Opera…","Activating Opera\u2026"):i18n("در حال دریافت و بررسی فایل ","Downloading and checking ")+name+i18n(" روی سرور…"," on server\u2026");
  try {
    const installed=await api("POST","addons/"+kind+(localProviders.includes(kind)?"/prepare":"/install"),{});
    if(installed?.locations){
      S.choices[kind]=installed.locations;
      if(session===exitSession)preparedProvider=kind;
    }else S.addons={...S.addons,[kind]:true};
    if (session===exitSession) message.textContent=installed?.locations?"":name+
      i18n(" آماده است. برای ساخت خروجی، تنظیمات را انتخاب کنید و «افزودن» را بزنید."," is ready. Choose settings and click Add.");
  } catch(e) {
    if (session===exitSession) message.textContent=e.message;
    else toast(e.message,true);
  } finally {
    installing="";
    if (editing) return;
    const current=xf.querySelector("[name=kind]:checked")?.value;
    const selectNew=session===exitSession && (S.addons?.[kind]||preparedProvider===kind) && current===selected;
    showAddons(selectNew?kind:current);
    if (selectNew) {
      syncKind();
      xf.querySelector("[name=kind]:checked")?.focus();
    }
  }
}

function syncKind() {
  const kind = editing?.kind || xf.querySelector("[name=kind]:checked")?.value || "";
  const local=localProviders.includes(kind);
  localPreset.disabled=!local;
  if(local)updateLocations(kind);
  const saved=local&&!!S.provider_sessions?.[kind];
  const credentials=local&&(renewProvider||(!saved&&(!editing?.has_key||editing.address!==`127.0.0.1:${localPreset.value}`)));
  forgetProvider.hidden=!saved;
  reconnect.hidden=!local||credentials;
  providerFields.hidden=!credentials;
  providerLogin.disabled=providerPassword.disabled=!credentials;
  providerLogin.required=providerPassword.required=credentials;
  providerOtp.closest("label").hidden=providerOtp.disabled=!credentials||kind!=="xproton";
  const proton=kind==="xproton";
  providerTitle.textContent=proton?i18n("حساب Proton","Proton account"):i18n("حساب hide.me","hide.me account");
  providerSignup.href=proton?"https://account.protonvpn.com/signup?plan=free":"https://member.hide.me/user/register";
  providerSignup.textContent=i18n("ثبت‌نام در ","Sign up for ")+(proton?"Proton VPN":"hide.me")+" ↗";
  if(!credentials)clearProviderLogin();
  $("#exit-save").textContent=credentials?i18n("ورود و اتصال","Sign in and connect"):editing?i18n("ذخیره","Save"):i18n("افزودن","Add");
  for (const el of $$("[data-for]", xf)) el.hidden = !el.dataset.for.split(" ").includes(kind);
  if (!editing && (!xf.name.value || xf.name.value===suggestedLocalName || autoNames().includes(xf.name.value))) xf.name.value = autoName(kind);
  suggestedLocalName=local?autoName(kind):"";
  showExitNameIssue(exitNameIssue());
}
// A new exit's suggested name, from its kind and region.
function autoName(kind) {
  if(localProviders.includes(kind))return [KIND_WORD[kind],localPreset.selectedOptions[0]?.dataset.location].filter(Boolean).join(" ");
  if(kind==="wireguard"||kind==="proton")return KIND_WORD[kind];
  if (kind === "hola") return "Hola " + country(xf.hola_region.value);
  if (kind === "opera") return "Opera " + OPERA_WORD[xf.opera_region.value];
  if (kind === "psiphon") return xf.psiphon_region.value ? i18n("سایفون ","Psiphon ") + country(xf.psiphon_region.value) : i18n("سایفون","Psiphon");
  return { warp: "WARP", socks5: "SOCKS5", http: "HTTP", direct4: i18n("IPv4 سرور","Server IPv4"), direct6: i18n("IPv6 سرور","Server IPv6"), ssh: "SSH" }[kind] || "";
}
function autoNames() {
  return ["Proton","Hide","WireGuard","WARP", "SOCKS5", "HTTP", i18n("IPv4 سرور","Server IPv4"), i18n("IPv6 سرور","Server IPv6"), "SSH", i18n("سایفون","Psiphon"),
    ...Array.from(xf.hola_region.options, o=>"Hola "+country(o.value)),
    ...Object.values(OPERA_WORD).map((r) => "Opera " + r), ...(S ? S.choices.psiphon : []).filter(Boolean).map((c) => i18n("سایفون ","Psiphon ") + country(c))];
}
function fillCountries() {
  const sel = xf.psiphon_region;
  if (sel.options.length || !S) return;
  for (const cc of "DE NL US GB FR AT AU BE BG BR CA CH CL CO CZ DK ES FI GR HK HR HU ID IE IL IN IS IT JP KR MX NO NZ PL RO RU SE SG SK TR AR".split(" ")) xf.hola_region.append(h("option",{value:cc},country(cc)+" · "+cc));
  for (const cc of S.choices.psiphon) sel.append(h("option", { value: cc }, cc ? country(cc) + "  " + cc : i18n("بهترین کشور (خودش انتخاب می‌کند)","Best region (automatic)")));
}
function openExit(x) {
  exitSession++;
  exitSaving=false;
  editing = x || null;
  renewProvider=false;
  preparedProvider="";
  clearProviderLogin();
  xf.reset();
  delete localPreset.dataset.kind;
  suggestedLocalName="";
  loadWireGuard(x);
  $("#exit-error").textContent = "";
  $("#exit-name-error").textContent="";
  xf.name.removeAttribute("aria-invalid");
  $("#exit-dialog-title").textContent = x ? i18n("ویرایش ","Edit ") + x.name : i18n("افزودن خروجی","Add exit");
  $("#exit-save").textContent = x ? i18n("ذخیره","Save") : i18n("افزودن","Add");
  $("#kind-field").hidden = !!x;
  $("#manual-exits").open=false;
  $("#addon-message").textContent="";
  showAddons(x?.kind);
  fillCountries();
  const input = xf.querySelector(`[name=kind][value="${x ? x.kind : "warp"}"]`);
  if (input) input.checked = true;
  xf.pass.placeholder = xf.license.placeholder = "";
  xf.key.placeholder = "OpenSSH private key";
  if (x) {
    xf.name.value = x.originalName ?? x.name;
    xf.address.value = x.address || "";
    xf.user.value = x.user || "";
    if (x.kind === "opera") xf.opera_region.value = x.region || "EU";
    if (x.kind === "psiphon") xf.psiphon_region.value = x.region || "";
    if (x.kind === "hola") xf.hola_region.value = x.region || "DE";
    if (x.has_pass) xf.pass.placeholder = i18n("بدون تغییر","Unchanged");
    if (x.license) xf.license.placeholder = i18n("بدون تغییر","Unchanged");
    if (x.has_key) xf.key.placeholder = i18n("کلید فعلی می‌ماند؛ برای عوض کردن، کلید تازه را بچسبانید","Leave blank to keep the current key");
  }
  syncKind();
  dlg.showModal();
  dlg.scrollTop=0;
}
const exitNameKey=s=>(s??"").trim().normalize("NFKC").toLowerCase().replace(/[يى]/g,"ی").replace(/ك/g,"ک").replace(/ß/g,"ss").replace(/ς/g,"σ").normalize("NFKC");
function exitNameIssue(){
  const name=xf.name.value;
  if(!name.trim())return i18n("نام گذرگاه نمی‌تواند خالی باشد.","Exit name cannot be empty.");
  const key=exitNameKey(name);
  if(S.exits.some(x=>x.id!==editing?.id && exitNameKey(x.originalName??x.name)===key)){
    if(editing && name===(editing.originalName??editing.name))return "";
    return i18n("این نام قبلاً ثبت شده؛ لطفاً نام متفاوتی انتخاب کنید","This name already exists. Choose a different name.");
  }
  return "";
}
function showExitNameIssue(issue,focus=false){
  $("#exit-name-error").textContent=issue;
  if(issue)xf.name.setAttribute("aria-invalid","true");else xf.name.removeAttribute("aria-invalid");
  syncExitSave();
  if(issue&&focus){xf.name.focus();toast(issue,true)}
}
function syncExitSave(){
  const loading=editing && ["wireguard","proton"].includes(editing.kind) && wgText.disabled;
  $("#exit-save").disabled=exitSaving || !!loading || (!!installing&&!editing) || !!exitNameIssue();
}
xf.name.addEventListener("input",()=>showExitNameIssue(exitNameIssue()));
xf.name.addEventListener("blur",()=>showExitNameIssue(exitNameIssue()));
xf.addEventListener("change", (ev) => {
  if(ev.target.name==="kind"){renewProvider=false;clearProviderLogin()}
  if (["kind", "opera_region", "psiphon_region","hola_region"].includes(ev.target.name)) syncKind();
});
xf.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const nameIssue=exitNameIssue();
  if(nameIssue){showExitNameIssue(nameIssue,true);return}
  const kind = editing?.kind || xf.querySelector("[name=kind]:checked").value;
  const body = { kind, name: xf.name.value.trim() };
  if(localProviders.includes(kind)){
    if(!localPreset.value)return;
    body.address="127.0.0.1:"+localPreset.value;
    body.region=localPreset.selectedOptions[0].dataset.cc;
  }
  if(kind==="wireguard"||kind==="proton"){
    if(wgText.disabled||!wgText.value.trim()){
      $("#exit-error").textContent=i18n("فایل یا متن تنظیمات لازم است.","Choose a file or paste a configuration.");return;
    }
    if(wgText.value.trim()&&wgText.value!==wgOriginal)body.key=wgText.value.trim();
  }
  if (kind === "socks5" || kind === "http" || kind === "ssh") {
    body.address = xf.address.value.trim();
    body.user = xf.user.value.trim();
    if (xf.pass.value || !editing) body.pass = xf.pass.value;
  }
  if (kind === "ssh" && xf.key.value.trim()) body.key = xf.key.value;
  if (kind === "opera") body.region = xf.opera_region.value;
  if (kind === "psiphon") body.region = xf.psiphon_region.value;
  if (kind === "hola") body.region = xf.hola_region.value;
  if (kind === "warp" && (xf.license.value || !editing)) body.license = xf.license.value.trim();
  const btn = $("#exit-save");
  const connect=localProviders.includes(kind)&&(!providerFields.hidden||!editing?.has_key||editing.address!==body.address);
  const session=exitSession;
  const original=btn.textContent;
  let nameConflict=false;
  exitSaving=true;syncExitSave();
  try {
    if(connect){
      if(location.protocol!=="https:")throw Error(i18n("ورود به حساب فقط با HTTPS امکان‌پذیر است.","HTTPS is required to sign in."));
      const target=providerTarget(kind);
      btn.textContent=i18n("در حال اتصال و آزمایش…","Connecting and testing…");
      $("#exit-error").textContent="";
      const auth=providerFields.hidden?{reuse:true}:{login:providerLogin.value.trim(),
        password:providerPassword.value,otp:kind==="xproton"?providerOtp.value:""};
      const payload={...body,id:target?.id||"",...auth};
      let result=await api("POST",`addons/${kind}/install`,payload);
      if(result?.confirm_shared){
        if(session!==exitSession||!dlg.open||!confirm(i18n(
          "گذرگاه دیگری از این سرویس فعال است. اگر حساب فقط یک اتصال را پشتیبانی کند، اتصال قبلی ممکن است قطع شود. ادامه می‌دهید؟",
          "Another exit uses this provider. A single-device account may disconnect the previous exit. Continue?")))return;
        result=await api("POST",`addons/${kind}/install`,{...payload,confirm_shared:true});
      }
      if(!result?.connected)throw Error(i18n("اتصال تأیید نشد","Connection not verified"));
      S.addons[kind]=true;
      (S.provider_sessions??={})[kind]=true;
    }else if (editing) await api("PUT", "exits/" + editing.id, body);
    else await api("POST", "exits", body);
    if(session!==exitSession)return;
    dlg.close();
    toast(connect?i18n("اتصال تأیید و ذخیره شد","Connection verified and saved"):editing ? i18n("ذخیره شد","Saved") : i18n("اضافه شد؛ تستش شروع شد","Added. Testing now."));
    await refresh(true);
    poll();
  } catch (e) {
    if(session===exitSession){
      if(e.message===i18n("این نام قبلاً ثبت شده؛ لطفاً نام متفاوتی انتخاب کنید","This name already exists. Choose a different name.")){
        nameConflict=true;
        showExitNameIssue(e.message,true);
      }else $("#exit-error").textContent = e.message;
    }
  } finally {
    if(session===exitSession){
      if(connect&&!nameConflict)providerPassword.value=providerOtp.value="";
      btn.textContent=original;
      exitSaving=false;syncExitSave();
    }
  }
});

// Close buttons and backdrop clicks for both sheets.
for (const d of $$("dialog")) {
  d.addEventListener("click", (ev) => {
    if (ev.target.closest("[data-close]") || ev.target === d) d.close();
  });
}

/* ============================ start ============================ */

async function start() {
  $("#startup").textContent=i18n("در حال دریافت وضعیت…","Loading status…");
  try { await refresh(true); }
  catch {
    const signedOut=!$("#login").hidden && !$("#login-form").hasAttribute("aria-busy");
    showLogin();
    if(!signedOut)$("#login-error").textContent=i18n("دریافت وضعیت ممکن نشد. اتصال را بررسی و دوباره تلاش کنید.","Could not load status. Check the connection and try again.");
    return;
  }
  $("#startup").hidden=true;
  $("#login").hidden = true;
  $("#app").hidden = false;
  route();
  poll();
}
start();
