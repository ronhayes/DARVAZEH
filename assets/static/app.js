"use strict";

/* ============================ helpers ============================ */

const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const fa = (n) => Number(n).toLocaleString("fa-IR");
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
  if (!iso || iso.startsWith("0001")) return "هنوز تست نشده";
  const sec = Math.max(0, (Date.now() - new Date(iso)) / 1000);
  if (sec < 50) return "همین الان";
  if (sec < 3600) return fa(Math.round(sec / 60)) + " دقیقه پیش";
  if (sec < 86400) return fa(Math.round(sec / 3600)) + " ساعت پیش";
  return fa(Math.round(sec / 86400)) + " روز پیش";
}
function clock(iso) {
  const d = new Date(iso);
  return d.toLocaleTimeString("fa-IR", { hour: "2-digit", minute: "2-digit" });
}
function day(iso) {
  const d = new Date(iso), now = new Date();
  if (d.toDateString() === now.toDateString()) return "امروز";
  const y = new Date(now - 864e5);
  if (d.toDateString() === y.toDateString()) return "دیروز";
  return d.toLocaleDateString("fa-IR", { month: "long", day: "numeric" });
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
  if (r.status === 401 && path !== "login") { showLogin(); throw new Error(data.error || "وارد نشده‌اید"); }
  if (!r.ok) throw new Error(data.error || r.statusText);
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
  try { await navigator.clipboard.writeText(text); toast("کپی شد"); }
  catch { prompt("کپی کنید:", text); }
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

const serviceBrands = new Set(["chatgpt","claude","gemini","copilot","perplexity","grok","youtube","instagram"]);
function serviceLogo(sv){
  const badge=h("span",{class:"svc-avatar service-brand","aria-hidden":"true"});
  const fallback=()=>badge.textContent=[...sv.name].slice(0,2).join("").toUpperCase();
  if(serviceBrands.has(sv.id)){
    badge.append(h("img",{src:`brands/${sv.id}.svg`,width:30,height:30,alt:"",onerror:fallback}));
  }else if(/^(?:my\s*)?ip(?:\s*check)?$/i.test(sv.name.trim())){
    badge.append(routeIcon("dns"),h("bdi",{class:"ip-mark"},"IP"));
  }else fallback();
  return badge;
}
// What a "geo" answer means differs for YouTube: Premium isn't sold there.
const stateWord = (svcId, st) => svcId === "youtube" && st === "geo" ? "بدون Premium" : STATE_WORD[st];

/* ============================ state ============================ */

let S = null;
let pollTimer;
let view = "dashboard";
const ui = { selected: undefined, zoom: 1, cx: 500, cy: 197, mapExpanded: false };

const STATE_WORD = { ok: "باز", geo: "کشور بسته", challenge: "کپچا", error: "وصل نشد", down: "بسته" };
const KIND_WORD = { warp: "WARP", socks5: "SOCKS5", http: "HTTP", direct4: "IPv4", direct6: "IPv6", psiphon: "سایفون", opera: "Opera", ssh: "SSH" };
KIND_WORD.hola = "Hola";
const OPERA_WORD = { EU: "اروپا", AS: "آسیا", AM: "آمریکا" };
// What the small line under an exit's name says about its kind.
const kindLine = (x) => KIND_WORD[x.kind] + (x.plus ? "+" : "") +
  (x.kind === "opera" ? "، " + OPERA_WORD[x.region] : ["psiphon","hola"].includes(x.kind) ? "، " + (x.region ? country(x.region) : "بهترین کشور") : "");

const liveExit = (id) => (S.live.exits || []).find((x) => x.id === id) || { results: {}, trace: {} };
const liveSvc = (id) => (S.live.services || []).find((x) => x.id === id) || {};
const exitOf = (id) => S.exits.find((x) => x.id === id);
const country = (cc) => (COUNTRIES[cc] || [0, 0, cc || "نامشخص"])[2];
const usersOf = (exitId) => S.services.filter((sv) => sv.enabled && liveSvc(sv.id).exit === exitId);

async function refresh(force) {
  S = await api("GET", "state");
  render(force);
  checkReleaseNotice();
}

function poll() {
  clearTimeout(pollTimer);
  const busy = S && (S.live.running || (S.live.exits || []).some((x) => x.checking));
  pollTimer = setTimeout(async () => {
    if (!document.hidden) { try { await refresh(false); } catch {} }
    poll();
  }, busy ? 2000 : 6000);
}

/* ============================ theme, login ============================ */

try { const t = localStorage.getItem("darvazeh-theme"); if (t) document.documentElement.dataset.theme = t; } catch {}
$("#theme").addEventListener("click", () => {
  const cur = document.documentElement.dataset.theme;
  const dark = cur ? cur === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
  document.documentElement.dataset.theme = dark ? "light" : "dark";
  try { localStorage.setItem("darvazeh-theme", dark ? "light" : "dark"); } catch {}
});

function showLogin() {
  stopReleaseWatch();
  $("#app").hidden = true;
  $("#login").hidden = false;
  clearTimeout(pollTimer);
  $("#login-form [name=user]").focus();
}
$("#login-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  $("#login-error").textContent = "";
  try {
    await api("POST", "login", { user: f.user.value, pass: f.pass.value });
    f.pass.value = "";
    start();
  } catch (e) { $("#login-error").textContent = e.message; }
});
$("#logout").addEventListener("click", async () => { await api("POST", "logout").catch(() => {}); showLogin(); });
$("#check-now").addEventListener("click", (ev) => act(ev.currentTarget, () => api("POST", "check"), "تست همه‌ی خروجی‌ها شروع شد").then(poll));

/* ============================ router ============================ */

const VIEWS = ["dashboard", "services", "tests", "connect", "routing", "history", "settings"];
function route() {
  const v = location.hash==="#update" ? "settings" : location.hash.slice(1);
  if(view==="routing" && v!=="routing" && $(".routing-desk [data-dirty=true]") &&
    !confirm("صفحهٔ روتینگ را بدون ذخیرهٔ تغییرات ترک می‌کنید؟")){
    history.replaceState(null,"","#routing");
    return;
  }
  view = VIEWS.includes(v) ? v : "dashboard";
  $("#check-now").hidden = view==="settings" || view==="connect";
  $$(".tabs a").forEach((a) => (a.dataset.view === view ? a.setAttribute("aria-current", "page") : a.removeAttribute("aria-current")));
  if (S) render(true);
  window.scrollTo({ top: 0 });
}
window.addEventListener("hashchange", route);

// Views with forms are drawn once; the rest redraw on every poll.
function render(force) {
  if (!S) return;
  const v = $("#view");
  const hasForm = view === "connect" || view === "settings" || view === "routing";
  if ((!force && hasForm) || (view==="routing" && $(".routing-desk",v))) { updateLive(); return; }
  closeMenu();
  const fn = { dashboard: viewDashboard, services: viewServices, tests: viewTests, connect: viewConnect, routing:viewRouting, history: viewHistory, settings: viewSettings }[view];
  const previous = $(".svc-list", v);
  const matrixOffset = $(".matrix-scroll",v)?.scrollLeft;
  const offset = previous?.scrollTop || 0;
  const focused = document.activeElement.dataset.serviceId;
  const action = document.activeElement.dataset.action;
  if (view === "tests" && $(".access-page", v)) {
    if (force || !$(".access-results", v).contains(document.activeElement)) drawAccess();
  } else if (view === "services" && $(".services-page", v)) {
    refreshServices();
  } else {
    v.replaceChildren(fn());
  }
  const list = $(".svc-list", v);
  if (list && offset) list.scrollTop = offset;
  if (view === "tests" && matrixOffset && $(".matrix-scroll",v)) $(".matrix-scroll",v).scrollLeft = matrixOffset;
  if (focused) $$("[data-service-id]", v).find(el => el.dataset.serviceId === focused && el.dataset.action === action)?.focus({preventScroll:true});
  $("#check-now").disabled = S.live.running;
  if (view === "dashboard") placePop();
}
function updateLive() {
  $("#check-now").disabled = S.live.running;
  $(".route-work")?.refreshLive?.();
}

function head(title, sub, ...tools) {
  return h("header", { class: "chapter", "data-chapter": view },
    view === "services" ? h("img",{class:"chapter-art",src:"bridge.svg",alt:""}) :
    s("svg", {class:"chapter-art", viewBox:"0 0 460 180", "aria-hidden":"true"},
      s("use", {href:"miniatures.svg#" + (view === "routing" ? "tests" : view)})),
    h("div", {class:"chapter-copy"}, h("h1", {}, title), h("p", {}, sub),
      tools.length ? h("div", { class: "head-tools" }, tools) : null));
}

/* ============================ dashboard ============================ */

function summaryLine() {
  if (S.live.running) return "در حال تست همه‌ی خروجی‌ها…";
  const on = S.services.filter((x) => x.enabled);
  const bad = on.filter((x) => liveSvc(x.id).state !== "ok");
  if (!on.length) return "هیچ سرویسی روشن نیست.";
  return (bad.length ? bad.map((x) => x.name).join("، ") + " مشکل دارد. " : "همه‌ی سرویس‌ها باز هستند. ") + "آخرین تست " + ago(S.live.last_run) + ".";
}

function viewDashboard() {
  const host = S.host.hostname || "این سرور";
  const open = S.exits.filter(x => x.enabled && liveExit(x.id).up).length;
  const services = S.services.filter(x => x.enabled);
  const reachable = services.filter(x => liveSvc(x.id).state === "ok").length;
  const state = S.live.running ? "pending" : reachable && reachable === services.length ? "ok" : "warn";
  return h("div", {class:"citadel ancient royal"},
    h("header", {class:"road-hero"},
      h("div", {class:"road-copy"},
        h("div", {class:"road-sign"}, "شاه‌راه دروازه"),
        h("h1", {}, "دروازه‌ای به ارتباط آزاد"),
        h("p", {}, "مدیریت مستقل مسیر خروجی و ترافیک شبکه"),
        h("div", {class:"court-actions"},
          h("button", {class:"pill", type:"button", onclick:()=>openExit(null)}, icon("plus"), "افزودن گذرگاه"),
          h("button", {class:"pill", type:"button", onclick:()=>location.hash="#connect"}, "اتصال به 3x-ui"))),
      h("img", {src:"shahrah.svg", alt:"", class:"road-art"})),
    h("div", {class:"road-report"},
      h("div", {class:"report-host", "data-status":state}, ltr(host), h("small", {}, summaryLine())),
      h("a", {href:"#tests"}, h("b", {}, fa(open)+" از "+fa(S.exits.length)), "گذرگاه باز"),
      h("a", {href:"#tests"}, h("b", {}, fa(reachable)+" از "+fa(services.length)), "سرویس در دسترس")),
    h("section", {class:"passage-hall"}, h("div", {class:"section-inscription"}, h("span", {}, "۰۱"), h("h2", {}, "گذرگاه‌ها"), h("small", {}, "برای نمایش مسیر روی نقشه، گذرگاه را انتخاب کنید.")), exitRow()),
    h("div", {class:"road-atlas"}, h("section", {}, h("div", {class:"section-inscription"}, h("span", {}, "۰۲"), h("h2", {}, "اطلس راه‌ها")), mapCard()), h("aside", {}, h("div", {class:"section-inscription"}, h("span", {}, "۰۳"), h("h2", {}, "دیده‌بانی")), gaugeCard(), servicesCard())));
}

function exitMeta(x) {
  const live = liveExit(x.id);
  if (!x.enabled) return [h("span", {}, "خاموش")];
  if (live.checking) return [h("span", {}, "در حال تست…")];
  if (live.err) return [h("span", { class: live.err.startsWith("در حال") ? "" : "bad" }, live.err)];
  if (!live.trace || !live.trace.ip) return [h("span", {}, "هنوز تست نشده")];
  const n = usersOf(x.id).length;
  return [h("span", {}, country(live.trace.country)), h("span", {}, ltr(live.trace.ms + " ms")), n ? h("span", {}, fa(n) + " سرویس") : null];
}

function measuredIP(id) {
  if (!id || !exitOf(id)?.enabled) return null;
  const live = liveExit(id);
  if (!live.up || !live.trace?.ip) return null;
  return h("bdi", {class:"measured-ip",dir:"ltr",
    title:"IP خروجی در آخرین آزمون موفق؛ ممکن است با هر اتصال تغییر کند"}, live.trace.ip);
}

function exitRow() {
  const row = h("div", { class: "exits", role: "list", "aria-label": "خروجی‌ها" });
  for (const x of S.exits) {
    const card = h("div", {
      class: "card exit-card" + (x.enabled ? "" : " off"), "data-state": !x.enabled ? "off" : liveExit(x.id).checking ? "pending" : liveExit(x.id).up ? "up" : "unknown", role: "listitem", tabindex: "0",
      "aria-pressed": ui.selected === x.id ? "true" : "false",
      onclick: (ev) => { if (!ev.target.closest(".more")) selectExit(x.id); },
      ondblclick: (ev) => { if (!ev.target.closest(".more")) openExit(x); },
      title: "دو بار بزنید تا ویرایش شود",
      onkeydown: (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); selectExit(x.id); } },
    },
      h("div", {class:"gate-stage", "aria-hidden":"true"}, h("div", {class:"gate-opening"}, h("i", {class:"gate-leaf right"}), h("i", {class:"gate-leaf left"}), h("span", {class:"gate-beam"}), h("span", {class:"gate-road"}))),
      h("div", {class:"gate-status"}, !x.enabled ? "غیرفعال" : liveExit(x.id).checking ? "در حال بررسی" : liveExit(x.id).up ? "گذرگاه باز" : liveExit(x.id).err ? "اتصال ناموفق" : "در انتظار تست"),
      thumb(x.kind),
      h("div", { class:"gate-info" },
        h("div", { class: "name" }, x.name, x.plus ? h("span", { class: "chip" }, "+") : null),
        measuredIP(x.id),
        h("div", { class: "sub" }, exitMeta(x))),
      h("button", { class: "round small more", type: "button", "aria-label": "کارهای " + x.name, "aria-haspopup": "menu",
        onclick: (ev) => { ev.stopPropagation(); exitMenu(ev.currentTarget, x); } }, icon("dots")));
    row.append(card);
  }
  row.append(h("button", { class: "card exit-card add-card", type: "button", onclick: () => openExit(null) },
    h("span", { class: "thumb" }, icon("plus")), h("span", {}, "گشایش گذرگاه")));
  return row;
}

function selectExit(id) {
  ui.selected = ui.selected === id ? null : id;
  render(true);
}

/* ---------- map ---------- */

// Local vector marks also work when the panel has no external asset access.
const gatewayMarks = {
  opera: '<path fill="#db163b" fill-rule="evenodd" d="M24 2a21 22 0 1 0 0 44 21 22 0 1 0 0-44M23 8a10 16 0 1 1 0 32 10 16 0 1 1 0-32"/><path fill="#9f1539" d="M24 8c14-9 28 20 12 34-4 3-9 4-14 4 14-6 16-34 2-38"/>',
  psiphon: '<circle cx="24" cy="24" r="22" fill="#bf2430"/><path fill="#fff" fill-rule="evenodd" d="M13 39V9h13a10 10 0 0 1 0 21h-6v9zm7-15h6a4.5 4.5 0 0 0 0-9h-6z"/>',
  warp: '<path fill="#f68316" d="M3 33a8 8 0 0 1 8-11A14 14 0 0 1 39 24L34 35H4z"/><path fill="#ffb146" d="M35 35l5-11q8 1 7 11z"/><path stroke="#fff" stroke-width="2.6" stroke-linecap="round" d="M4 31h21l5-5h12"/>',
  hola: '<path fill="#ec6419" d="M23 1q19 10 13 22l6-6c10 26-16 35-30 24Q-1 31 9 15l3 8Q22 16 23 1"/><ellipse cx="24" cy="31" rx="14" ry="11" fill="#ffdd78"/><path d="M17 27v4m14-4v4m-11 4q4 4 8 0" stroke="#542810" stroke-width="3" stroke-linecap="round"/>',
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
    if (!x.enabled || !l.trace || !l.trace.country) continue;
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
  const svg = s("svg", { class: "map-svg", viewBox: vb.join(" "), role: "group", "aria-label": "نقشه‌ی کشورهایی که خروجی‌ها از آن‌ها بیرون می‌روند", preserveAspectRatio: "xMidYMid meet" });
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
    g.append(s("title", {}, "این سرور، " + country(home.cc)));
    svg.append(g);
  }
  for (const p of pts) {
    const n = usersOf(p.x.id).length;
    const l = liveExit(p.x.id);
    const sel = ui.selected === p.x.id;
    const label = [p.x.name,country(p.cc),l.up ? l.trace.ip : "قطع",fa(n)+" سرویس"].join("، ");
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
      h("h2", { class: "card-title", id: "map-title" }, "نقشه‌ی گذرگاه‌ها"),
      h("div", {class:"map-tools"},
        h("button", { class: "round", type: "button", "aria-label": "بزرگ‌نمایی", onclick: () => zoom(1.6) }, icon("plus")),
        h("button", { class: "round", type: "button", "aria-label": "کوچک‌نمایی", onclick: () => zoom(1 / 1.6) }, icon("minus")),
        h("button", { class: "round", type: "button", "aria-label": "اندازه‌ی اول", title: "اندازه‌ی اول", onclick: () => { ui.zoom = 1; ui.cx = 500; ui.cy = 197; render(true); } }, icon("expand")))),
    wrap,
    h("div", { class: "map-legend" },
      h("span", {}, h("i", { class: "home" }), "سرور"),
      h("span", {}, h("i"), "گذرگاه"),
      h("span", {}, h("i",{class:"down"}), "قطع"),
      h("span", {}, "برای دیدن IP و سرویس‌ها، نشان گذرگاه را انتخاب کنید.")));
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
      h("button", { class: "round small", type: "button", "aria-label": "بستن", onclick: () => { ui.selected = null; render(true); } }, icon("close"))),
    h("hr", { class: "pop-rule" }),
    h("div", { class: "pop-row" }, h("span", {}, country(l.trace.country)), l.up ? measuredIP(id) : "قطع"),
    l.up && h("div", { class: "pop-row" }, h("span", { class: "muted" }, "پینگ تا کلادفلر"), ltr((l.trace.ms || 0) + " ms")),
    h("div", { class: "pop-row" }, h("span", { class: "muted" }, fa(users.length)+" سرویس"),
      h("span", {}, users.length ? users.map((u) => u.name).join("، ") : "هیچ‌کدام")));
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
  const ok = on.filter((x) => liveSvc(x.id).state === "ok").length;
  const f = on.length ? ok / on.length : 0;
  const svg = s("svg", {viewBox:"0 0 320 184", "aria-hidden":"true"});
  const dial = s("g", {transform:"translate(160 155)"});
  const brass = "url(#dial-brass)";
  svg.append(s("defs",{},s("linearGradient",{id:"dial-brass",x2:"100%",y2:"35%"},
    ...["#ab7139","#ffdf91","#c28c43","#ffe9ae","#b97c39"].map((color,i)=>
      s("stop",{offset:i/4,"stop-color":color})))),dial);
  for (const [radius,width] of [[146,3],[140,1],[117,1],[88,1],[75,1]]) {
    dial.append(s("path",{d:arc(Math.PI,0,radius,0,0),fill:"none",stroke:"#e2b375","stroke-width":width}));
  }
  for (let i=0;i<=60;i++) {
    const major = i%6===0;
    const tick = s("g",{transform:`rotate(${3*i-90})`},
      s("path",{d:`M0-137V-${major?119:129}`,stroke:major?"#ffda90":"#c59c5f","stroke-width":major?2:1}));
    if (major) tick.append(s("text",{y:-99,fill:"#ffe3ad","text-anchor":"middle","font-size":13,
      transform:`rotate(${90-3*i} 0 -103)`},fa(i/6*10)));
    dial.append(tick);
  }
  dial.append(s("path",{d:arc(Math.PI,0,81,0,0),fill:"none",stroke:"#365b58","stroke-width":7}));
  dial.append(s("path",{d:"M-154 8H154",stroke:"#dcad6c","stroke-width":3}));
  if (on.length) {
    if (f) dial.append(s("path",{d:arc(Math.PI,Math.PI*(1-f),81,0,0),fill:"none",stroke:"#6cd4b0","stroke-width":7}));
    dial.append(s("path",{d:"M-8 0L0-93 8 0Z M-4-116L0-132 4-116Z",transform:`rotate(${180*f-90})`,fill:brass,stroke:"#523514"}));
  }
  dial.append(
    s("path",{d:"M-55 19V0A55 55 0 0 1 55 0V19Z",fill:"#102f33",stroke:brass,"stroke-width":4}),
    s("path",{d:"M-49 11V0A49 49 0 0 1 49 0V11",fill:"none",stroke:"#a97c41"}));
  const word = !on.length ? "سرویسی روشن نیست" : `${fa(ok)} از ${fa(on.length)} سرویس در دسترس است`;
  return h("section", { class: "card gauge-card", "aria-label": "وضعیت دسترسی" },
    h("h2", { class: "card-title" }, "وضعیت دسترسی"),
    h("div", { class: "gauge" }, svg,
      h("div", { class: "gauge-num" }, ltr(on.length ? fa(Math.round(f*100))+"٪" : "—"))),
    h("p", {class:"dial-caption"},word));
}

function serviceStatus(sv) {
  return !sv.enabled ? "off" : liveSvc(sv.id).state === "ok" ? "ok" : "other";
}

function serviceList(services) {
  const list = h("ul", { class: "svc-list", "aria-label":"فهرست سرویس‌ها" });
  for (const sv of [...services].sort((a, b) => b.enabled - a.enabled)) {
    const live = liveSvc(sv.id);
    const ex = exitOf(live.exit);
    const lx = live.exit ? liveExit(live.exit) : null;
    const st = sv.enabled ? live.state || "error" : "";
    const sub = !sv.enabled ? "خاموش" : !ex ? "خروجی ندارد" : (sv.pin ? "ثابت روی " : "از ") + ex.name;
    const cc = sv.enabled && ex && lx?.trace?.country;
    const status = sv.enabled ? stateWord(sv.id, st) || "در حال بررسی" : "خاموش";
    const badge = serviceLogo(sv);
    const button = h("button", {
      class: "svc-row" + (sv.enabled ? "" : " off"), "data-service-id":sv.id, type: "button", onclick: () => openService(sv.id),
      "data-status":serviceStatus(sv),
      "aria-label": [sv.name, status, sv.enabled && sub, cc && country(cc), "مدیریت سرویس"].filter(Boolean).join("، "),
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
  const ok = on.filter(x => liveSvc(x.id).state === "ok").length;
  return h("section", { class: "dark-card svc-preview", "aria-labelledby": "svc-title" },
    h("div", { class: "card-head" },
      h("h2", { class: "card-title", id: "svc-title" }, "سرویس‌ها"),
      ltr(ok + "/" + on.length, "count"),
      h("a", {href:"#services"}, "مشاهده همه ←")),
    serviceList(S.services),
    h("button", { class: "svc-add", type: "button", onclick: () => openService(null) },
      icon("plus"), "افزودن سرویس"));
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
  const mode = {priority:"اولویت‌دار", pin:"ثابت", auto:"خودکار"}[serviceMode(sv)];
  const order = sv.priority || [];
  const name = id => exitOf(id)?.name || id;
  const active = status === "ok";
  const label = active ? "در دسترس" : !sv.enabled ? "خاموش" : stateWord(sv.id,live.state) || "در حال بررسی";
  const manage = {type:"button","data-service-id":sv.id,onclick:()=>openService(sv.id)};
  return h("li",{class:"service-entry","data-status":status},
    h("button",{...manage,class:"service-identity","data-action":"edit","aria-label":"مدیریت "+sv.name},
      serviceLogo(sv),
      h("span",{},h("b",{dir:"auto"},sv.name),
        h("small",{},ltr(domain),domains.length>1?h("em",{title:fa(domains.length)+" دامنه"}, "+"+fa(domains.length-1)):null))),
    h("div",{class:"service-path"},
      h("div",{},h("bdi",{},exit ? exit.name : sv.enabled ? "بدون گذرگاه" : "مسیر خاموش"),
        h("small",{},exit && trace?.country ? country(trace.country) : sv.enabled ? "کشور نامشخص" : "آزمون غیرفعال"),
        active ? measuredIP(live.exit) : null),
      h("span",{class:"road-line","aria-hidden":"true"}),
      h("span",{class:"service-health"},label)),
    h("button",{type:"button",class:"service-choice","data-service-id":sv.id,"data-action":"order",
      "aria-label":"تنظیم اولویت "+sv.name,title:order.length ? order.map(name).join(" ← ") : "تنظیم اولویت‌ها",
      onclick:()=>openPriority(sv)},
      h("span",{},icon(sv.pin ? "pin" : "spark"),mode),
      order.length ? h("small",{},order.slice(0,2).map((id,i)=>
        h("bdi",{class:active && live.exit===id?"selected":""},fa(i+1)+"‌· "+name(id))),
        order.length>2 ? " +"+fa(order.length-2) : null) :
        h("small",{},sv.pin ? name(sv.pin) : "تنظیم اولویت‌ها")),
    h("div",{class:"service-actions"},
      h("button",{...manage,class:"pill","data-action":"settings","aria-label":"ویرایش "+sv.name},"ویرایش"),
      h("label",{class:"switch"},h("input",{type:"checkbox",checked:sv.enabled,"data-service-id":sv.id,
        "data-action":"toggle","aria-label":"فعال بودن "+sv.name,
        onchange:async ev=>{
          const input=ev.currentTarget;
          if (!input.checked && !confirm("مسیر اختصاصی «"+sv.name+"» خاموش شود؟ ترافیک آن تابع سایر قوانین خواهد شد.")) {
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
  const filters = h("div", {class:"service-filters", role:"group", "aria-label":"وضعیت سرویس"});
  for (const [key,label] of [["all","همه"],["ok","در دسترس"],["other","نیازمند بررسی"],["off","خاموش"]]) {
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
    head("مسیر سرویس‌ها", "مسیر هر سرویس را بررسی کنید و دامنه‌ها و اولویت خروجی‌ها را تغییر دهید.",
      h("button", {class:"pill", type:"button", onclick:()=>openService(null)}, icon("plus"), "افزودن سرویس"),
      h("button", {class:"pill", type:"button", onclick:()=>location.hash="#tests"}, "جدول دسترسی")),
    h("section",{class:"service-register card"},
      h("div",{class:"service-tools field"},
        h("input",{type:"search", placeholder:"جست‌وجوی نام، دامنه یا خروجی…", "aria-label":"جست‌وجوی سرویس",oninput:reset}),
        select("mode","نوع مسیر",{all:"همهٔ مسیرها",priority:"اولویت‌دار",pin:"ثابت",auto:"خودکار"}),
        select("sort","مرتب‌سازی",{enabled:"روشن‌ها در ابتدا",name:"به ترتیب نام",custom:"سفارشی‌ها در ابتدا",issues:"نیازمند بررسی در ابتدا"})),
      h("div",{class:"service-bar"},filters,h("span",{class:"service-count",role:"status",tabindex:"-1"})),
      h("div",{class:"service-results"}),
      h("div",{class:"service-pages"},
        h("button",{class:"pill",type:"button",onclick:()=>turn(-1)},"قبلی"),
        h("span",{}),h("button",{class:"pill",type:"button",onclick:()=>turn(1)},"بعدی"))));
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
  matches.sort((a,b)=>sort==="name" ? a.name.localeCompare(b.name,"fa") : weight(b)-weight(a));
  const size=10, pages=Math.max(1,Math.ceil(matches.length/size));
  const current=Math.max(1,Math.min(pages,Number(page.dataset.page)));
  page.dataset.page=String(current);
  const start=(current-1)*size;
  const pager=$(".service-pages",page);
  pager.hidden=pages===1;
  pager.firstElementChild.disabled=current===1;
  pager.lastElementChild.disabled=current===pages;
  $("span",pager).textContent=`صفحهٔ ${fa(current)} از ${fa(pages)}`;
  $(".service-count",page).textContent=matches.length ?
    `${fa(start+1)} تا ${fa(Math.min(start+size,matches.length))} از ${fa(matches.length)} سرویس` : "بدون نتیجه";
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
    h("ul",{class:"service-ledger","aria-label":"مسیر سرویس‌ها"},
      visible.map(sv=>serviceEntry(sv,query))) :
    h("div",{class:"empty"},h("p",{},"سرویسی با این مشخصات پیدا نشد."),
      h("button",{type:"button",class:"pill",onclick:()=>{
        $("input",page).value="";
        $("[data-sort=mode]",page).value="all";
        $("[data-filter=all]",page).click();
        $("input",page).focus();
      }},"پاک کردن فیلترها")));
  results.rendered = signature;
}

// Name and domains of a service, editable in its sheet; also the form for
// a new one (sv = null).
function serviceEditor(sv) {
  const priority = [];
  const orderLabel = h("summary", {}, "اولویت خروجی‌ها · خودکار");
  const f = h("form", { class: "svc-edit" },
    h("label", { class: "field" }, h("span", {}, "اسم"), h("input", { name: "name", required: true, maxlength: 40, value: sv ? sv.name : "", dir: "auto" })),
    h("label", { class: "field" }, h("span", {}, "دامنه‌ها (هر خط یکی؛ زیردامنه‌ها خودشان حساب می‌شوند)"),
      h("textarea", { name: "domains", rows: sv ? 5 : 4, dir: "ltr", spellcheck: "false", required: true, placeholder: "example.com\ncdn.example.net" })),
    !sv ? h("details", {class:"new-order"}, orderLabel,
      h("p", {class:"muted"}, "به ترتیب انتخاب کنید. اگر فهرست خالی باشد، همهٔ خروجی‌های روشن مجازند. در غیر این صورت فقط مسیرهای انتخاب‌شده آزمایش و استفاده می‌شوند."),
      orderEditor({}, priority, () => {
        orderLabel.textContent = "اولویت خروجی‌ها · " + (priority.length ? fa(priority.length) + " انتخاب" : "خودکار");
      })) : null,
    h("p", { class: "form-error", role: "alert" }),
    h("div", { class: "actions" },
      h("button", { class: "pill dark", type: "submit" }, sv ? "ذخیره" : "افزودن سرویس"),
      sv && sv.custom ? h("button", { class: "pill ghost danger", type: "button", onclick: () => {
        if (!confirm("سرویس «" + sv.name + "» حذف شود؟")) return;
        act(null, () => api("DELETE", "services/" + sv.id), "حذف شد").then(() => $("#service-dialog").close());
      } }, "حذف سرویس") : null));
  f.domains.value = sv ? sv.domains.join("\n") : "";
  if(sv?.id==="gemini")f.domains.after(netButton("افزودن دامنه‌های عمومی گوگل",()=>{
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
      toast(sv ? "ذخیره شد" : "اضافه شد؛ تستش شروع شد");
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
      h("div", { class: "sheet-head" }, h("h2", { id: "service-dialog-title" }, "سرویس تازه"),
        h("button", { class: "round small", type: "button", "data-close": "", "aria-label": "بستن" }, icon("close"))),
      serviceEditor(null));
    if (!d.open) d.showModal();
    $("[name=name]", body).focus();
    return;
  }
  const sv = S.services.find((x) => x.id === id);
  if (!sv) return;
  const live = liveSvc(id);
  const choose = (pin) => act(null, () => api("PUT", "services/" + id, { pin }), pin ? sv.name + " روی " + exitOf(pin).name + " ثابت شد" : sv.name + ": انتخاب خودکار")
    .then(() => openService(id));
  const choices = h("div", { class: "choice", role: "group", "aria-label": "خروجی " + sv.name },
    h("button", { type: "button", "aria-pressed": sv.pin || sv.priority?.length ? "false" : "true", onclick: () => choose("") },
      h("span", { class: "thumb" }, icon("spark")),
      h("span", {}, h("b", {}, "خودکار"), h("small", {}, "اولین خروجی باز، با اولویت همان کشور")),
      !sv.pin && !sv.priority?.length && live.exit ? h("span", { class: "chip" }, "الان " + (exitOf(live.exit) || {}).name) : h("span")),
    S.exits.filter((x) => x.enabled).map((x) => {
      const r = (liveExit(x.id).results || {})[id];
      return h("button", { type: "button", "aria-pressed": sv.pin === x.id ? "true" : "false", onclick: () => choose(x.id) },
        thumb(x.kind),
        h("span", {}, h("b", {}, x.name), h("small", {}, r ? stateWord(id, r.state) + (r.detail ? "، " + r.detail : "") : "تست نشده")),
        h("i", { class: "dot " + (r ? r.state : "") }));
    }));
  const tog = h("label", { class: "switch" },
    h("input", { type: "checkbox", checked: sv.enabled, "aria-label": sv.name + " روشن باشد",
      onchange: (ev) => act(null, () => api("PUT", "services/" + id, { enabled: ev.target.checked })).then(() => openService(id)) }), h("i"));
  fill(body,
    h("div", { class: "sheet-head" }, h("h2", { id: "service-dialog-title" }, ltr(sv.name)),
      h("button", { class: "round small", type: "button", "data-close": "", "aria-label": "بستن" }, icon("close"))),
    h("div", { class: "toggle-row" }, h("span", {}, h("b", {}, "تست و مسیر این سرویس"),
      h("small", {}, "خاموش که باشد، ترافیکش مثل بقیه‌ی ترافیک می‌رود و تست نمی‌شود.")), tog),
    sv.id === "youtube" ? h("p", { class: "hint" }, "تست YouTube این است که آیا Premium (تنها راه مطمئن بی‌تبلیغ شدن) از کشور آن خروجی فروخته می‌شود. «بدون Premium» یعنی خود یوتیوب کار می‌کند ولی Premium آنجا نیست.") : null,
    sv.id === "instagram" ? h("p", { class: "hint" }, "فقط باز شدن اینستاگرام تست می‌شود. موزیک اینستاگرام به کشوری بستگی دارد که اینستاگرام شما را در آن می‌بیند؛ بدون ورود به حساب نمی‌شود دقیق تستش کرد.") : null,
    sv.enabled ? h("div", { class: "field" }, h("button", {type:"button", class:"pill dark", onclick:()=>openPriority(sv)},
      sv.priority?.length ? "ویرایش اولویت‌ها (" + fa(sv.priority.length) + ")" : "تنظیم اولویت خروجی‌ها"),
      h("span", {}, sv.priority?.length ? "انتخاب مسیر ثابت یا خودکار، فهرست اولویت را پاک می‌کند." : "از کدام خروجی برود"), choices) : null,
    inspectBox(sv),
    h("h3", { class: "card-title", style: "margin-top:.4rem" }, "اسم و دامنه‌ها"),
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
    x.kind === "warp" && x.enabled ? item("گرفتن IP تازه", () => act(null, () => api("POST", "exits/" + x.id + "/rotate"), x.name + ": IP تازه گرفته شد")) : null,
    item("ویرایش", () => openExit(x)),
    item(x.enabled ? "خاموش کردن" : "روشن کردن", () => act(null, () => api("PUT", "exits/" + x.id, { enabled: !x.enabled }))),
    i > 0 ? item("اولویت بالاتر", () => act(null, () => api("POST", "exits/" + x.id + "/move", { dir: -1 }))) : null,
    i < S.exits.length - 1 ? item("اولویت پایین‌تر", () => act(null, () => api("POST", "exits/" + x.id + "/move", { dir: 1 }))) : null,
    h("hr"),
    item("حذف", () => { if (confirm("خروجی «" + x.name + "» حذف شود؟")) act(null, () => api("DELETE", "exits/" + x.id), "حذف شد"); }, "danger"));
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
      toast(!order.length ? "انتخاب خودکار فعال شد" : rank < 0 ?
        "اولویت‌ها ذخیره شد؛ هنوز مسیر سالمی پیدا نشده است" :
        "مسیر فعال: " + exitOf(current).name + " · اولویت " + fa(rank + 1));
    } catch (e) { error.textContent = e.message; }
    finally { save.disabled = false; }
  }});
  const list = orderEditor(sv, order, () => {
    save.textContent = order.length ? "ذخیرهٔ اولویت‌ها (" + fa(order.length) + ")" : "بازگشت به حالت خودکار";
  });
  fill(body, h("div",{class:"sheet-head"},h("h2",{id:"service-dialog-title"},"اولویت مسیر · ",ltr(sv.name)),
    h("button",{class:"round small",type:"button","data-close":"","aria-label":"بستن"},icon("close"))),
    h("p",{class:"hint"},"خروجی‌ها را به ترتیب انتخاب کنید. با فلش‌ها ترتیب را عوض کنید و برای حذف، دوباره روی نام بزنید."),
    h("p",{class:"hint"},"با تغییر اولویت، اتصال‌های باز این سرویس بسته می‌شوند. اتصال بعدی از اولین خروجی سالم می‌گذرد. اگر همه قطع باشند، اتصال مسدود می‌شود."),
    list, error, save);
  if (!dialog.open) dialog.showModal();
}

function orderEditor(sv, order, changed) {
  const list = h("div", {class:"order-list"});
  function draw(focusId) {
    const all = [...order.map(exitOf).filter(Boolean), ...S.exits.filter(x => !order.includes(x.id))];
    fill(list, all.map(x => {
      const i = order.indexOf(x.id), picked = i >= 0;
      const live = liveExit(x.id), result = live.results?.[sv.id];
      const status = !x.enabled ? "خاموش" : live.checking ? "در حال تست" : live.err ||
        (result ? stateWord(sv.id, result.state) : "تست نشده");
      function move(step) {
        [order[i], order[i+step]] = [order[i+step], order[i]];
        draw(x.id);
      }
      return h("div", {class:"order-row" + (picked ? " chosen" : "")},
        h("button", {type:"button", "data-order":x.id, "aria-pressed":String(picked),
          onclick:()=>{ if (picked) order.splice(i,1); else order.push(x.id); draw(x.id); }},
          h("b", {}, picked ? fa(i+1) : "+"), h("span", {}, x.name, measuredIP(x.id), h("small", {}, status))),
        picked ? [-1,1].map(step => h("button", {type:"button", class:"round small",
          "aria-label":x.name + (step < 0 ? "، اولویت بالاتر" : "، اولویت پایین‌تر"),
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
  const search = h("input",{type:"search",value:access.query,placeholder:"جست‌وجوی نام یا دامنه…",
    "aria-label":"جست‌وجوی سایت",oninput:ev=>{access.query=ev.target.value; access.page=1; drawAccess();}});
  const filter = h("select",{"aria-label":"فیلتر مسیر",onchange:ev=>{access.filter=ev.target.value; access.page=1; drawAccess();}},
    Object.entries({all:"همهٔ سایت‌ها",priority:"اولویت‌دار",pin:"ثابت",auto:"خودکار",down:"قطع"}).map(
      ([value,label])=>h("option",{value,selected:value===access.filter},label)));
  const compare = h("button",{class:"pill",type:"button","aria-pressed":String(access.compare),onclick:()=>{
    access.compare=!access.compare; access.page=1;
    compare.setAttribute("aria-pressed",String(access.compare));
    compare.textContent=access.compare?"نمای فهرست":"مقایسهٔ خروجی‌ها";
    drawAccess();
  }},access.compare?"نمای فهرست":"مقایسهٔ خروجی‌ها");
  drawAccess(results);
  return h("div",{class:"access-page"},
    head("جدول دسترسی","مسیر فعال هر سایت را ببینید و خروجی‌های جایگزین را به ترتیب بچینید.",
      h("button",{class:"pill",type:"button",onclick:()=>openService(null)},"افزودن سایت"),
      h("button",{class:"pill",type:"button",onclick:()=>location.hash="#services"},"مدیریت سرویس‌ها")),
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
    h("b",{"aria-live":"polite"},fa(matches.length)+" سایت"),
    pages>1 ? h("div",{},h("button",{class:"pill",type:"button",disabled:access.page===1,onclick:()=>change(-1)},"قبلی"),
      h("span",{},fa(access.page)+" از "+fa(pages)),
      h("button",{class:"pill",type:"button",disabled:access.page===pages,onclick:()=>change(1)},"بعدی")) : null);
  if (!shown.length) return fill(results,summary,h("p",{class:"empty"},"سایتی پیدا نشد. فیلتر را تغییر دهید یا سایت جدید اضافه کنید."));
  if (access.compare) return fill(results,summary,comparison(shown));
  fill(results,summary,shown.map(sv=>{
    const live=liveSvc(sv.id), active=exitOf(live.exit), order=sv.priority || [];
    const label={auto:"خودکار",pin:"ثابت",priority:"اولویت‌دار"}[mode(sv)];
    return h("article",{class:"access-row"},
      h("button",{class:"access-site",type:"button",onclick:()=>openService(sv.id)},
        h("b",{dir:"auto"},sv.name),h("small",{},ltr(sv.domains[0]),sv.domains.length>1?" و "+fa(sv.domains.length-1)+" دامنهٔ دیگر":"")),
      h("div",{class:"access-live"},h("small",{},label),h("span",{},
        h("i",{class:"dot "+(down(live)?"error":"ok")}),down(live)?"قطع":active?.name || "در حال بررسی"),
        down(live) ? null : measuredIP(live.exit)),
      h("div",{class:"access-order"},order.length ? order.slice(0,3).map((id,i)=>
        h("span",{class:live.exit===id?"current":""},h("b",{},fa(i+1)),exitOf(id)?.name || id)) :
        h("small",{},sv.pin?"بدون جایگزین":"انتخاب بر اساس آزمون دسترسی"),
        order.length>3?h("small",{},"و "+fa(order.length-3)+" خروجی دیگر"):null),
      h("button",{class:"pill",type:"button","aria-label":"اولویت‌ها برای "+sv.name,
        onclick:()=>openPriority(sv)},order.length?"ویرایش اولویت‌ها":"تنظیم اولویت"));
  }));
}

function comparison(services) {
  const t = h("table", { class: "matrix" });
  const hr = h("tr", {}, h("th", { scope: "col" }, h("small", {}, "خروجی")));
  for (const sv of services) {
    const live = liveSvc(sv.id);
    const down = live.state === "down" || !live.exit;
    hr.append(h("th", { scope: "col" }, h("button", {class:"access-site",type:"button",onclick:()=>openPriority(sv)}, ltr(sv.name)),
      h("small", { class: down ? "bad" : "" }, down ? "هیچ خروجی‌ای باز نیست" : (sv.pin ? "ثابت روی " : "از ") + (exitOf(live.exit) || {}).name)));
  }
  const body = h("tbody");
  for (const x of S.exits) {
    const l = liveExit(x.id);
    const row = h("tr", {}, h("th", { scope: "row" }, h("div", { class: "row-exit" }, thumb(x.kind),
      h("div", {}, h("b", {}, x.name), h("small", {}, !x.enabled ? "خاموش" : l.err ? l.err : l.trace && l.trace.ip ? [ltr(l.trace.ip), " ", country(l.trace.country)] : "تست نشده")))));
    for (const sv of services) {
      const r = (l.results || {})[sv.id];
      const used = liveSvc(sv.id).exit === x.id;
      const pinned = sv.pin === x.id;
      const rank = (sv.priority || []).indexOf(x.id);
      let st = "none", word = "—";
      if (x.enabled) {
        if (l.checking) { st = "none checking"; word = "در حال تست"; }
        else if (l.err) { st = "error"; word = STATE_WORD.error; }
        else if (r) { st = r.state; word = stateWord(sv.id, r.state) || r.state; }
        else word = "تست نشده";
      }
      if (sv.priority?.length && rank < 0) word = "خارج از فهرست";
      if (rank >= 0) word = fa(rank+1) + " · " + word;
      const cls = ["cell", x.enabled && !l.checking ? "" : st, used ? "used" : "", pinned ? "pinned" : "", used && r && r.state !== "ok" ? "notok" : ""].join(" ");
      row.append(h("td", {}, h("button", {
        class: cls, type: "button", disabled: !x.enabled,
        title: sv.priority?.length ? "ویرایش اولویت‌ها" : r && r.detail ? r.detail : pinned ? "دوباره بزنید تا خودکار شود" : "ثابت کردن " + sv.name + " روی این خروجی",
        "aria-pressed": pinned ? "true" : "false",
        "aria-label": sv.name + " از " + x.name + ": " + word,
        onclick: (ev) => sv.priority?.length ? openPriority(sv) : act(ev.currentTarget, () => api("PUT", "services/" + sv.id, { pin: pinned ? "" : x.id }),
          pinned ? sv.name + ": انتخاب خودکار" : sv.name + " روی " + x.name + " ثابت شد"),
      }, pinned ? icon("pin") : h("i", { class: "dot " + (r && !l.err ? r.state : l.err ? "error" : "") }),
        h("span", {}, word, used ? h("small", {}, pinned ? "ثابت" : r && r.state === "ok" ? "در حال استفاده" : "بهتری پیدا نشد") : null))));
    }
    body.append(row);
  }
  t.append(h("thead", {}, hr), body);
  return h("div", {},
    h("section", {},
      h("p",{class:"muted"},"برای تنظیم اولویت، نام سایت را بزنید. برای سایت‌های بدون فهرست، انتخاب خانه مسیر را ثابت می‌کند و انتخاب دوباره آن را به حالت خودکار برمی‌گرداند."),
      services.length ? h("div", { class: "matrix-scroll" }, t) : h("p", { class: "empty" }, "هیچ سرویسی روشن نیست. از داشبورد، روی یک سرویس بزنید و روشنش کنید."),
      h("div", { class: "legend" },
        h("span", {}, h("i", { class: "dot ok" }), "باز است"),
        h("span", {}, h("i", { class: "dot geo" }), "کشور را قبول نکرد"),
        h("span", {}, h("i", { class: "dot challenge" }), "IP بسته شده (کپچا)"),
        h("span", {}, h("i", { class: "dot error" }), "خود خروجی وصل نشد"))));
}

/* ============================ connect ============================ */

function controlPage(title,banner,sections){
  const nav=h("nav",{class:"control-nav","aria-label":title});
  const body=h("div",{class:"control-body"});
  function show(index){
    sections.forEach(([, ,node],i)=>{
      node.hidden=i!==index;
      nav.children[i].setAttribute("aria-pressed",String(i===index));
    });
  }
  sections.forEach(([label,key,node],i)=>{
    nav.append(h("button",{type:"button",onclick:()=>show(i)},routeIcon(key),label));
    body.append(node);
  });
  show(location.hash==="#update" ? sections.length-1 : 0);
  return h("div",{class:"control-page"},h("header",{class:"routing-heading"},h("h1",{},title)),
    banner,h("div",{class:"control-layout"},nav,body));
}

function connectionGuide(p){
  const addr="127.0.0.1:"+p.port;
  const auth=p.user?"نام کاربری و رمز پروکسی را وارد کنید.":"نام کاربری و رمز را خالی بگذارید.";
  const command=`curl --max-time 15 --proxy socks5h://${addr}${p.user?' --proxy-user "USERNAME"':''} -I https://example.com`;
  const steps=(...items)=>h("ol",{class:"guide-steps"},items.map(([text,action])=>h("li",{},h("div",{},text,action))));
  const rule=S.snippet.rule;
  const copyJSON=(title,obj)=>netButton(title,()=>copy(JSON.stringify(obj,null,2)));
  return [
    ["شروع سریع","paths",netCard("اتصال برنامه روی همین سرور",
      steps(["در برنامهٔ مقصد، تنظیمات شبکه یا Proxy را باز کنید و حالت دستی را انتخاب کنید."],
        ["نوع اتصال را روی SOCKS5 بگذارید. اگر برنامه فقط HTTP دارد، همان پورت را برای HTTP وارد کنید."],
        [h("span",{},"در قسمت Host بنویسید ",ltr("127.0.0.1")," و در Port عدد ",ltr(p.port)," را وارد کنید. ",auth)],
        ["برای اجرای قوانین دامنه، در صورت پشتیبانی گزینهٔ «DNS از طریق پروکسی» را روشن کنید. تنظیمات را ذخیره کنید و یک سایت را باز کنید."]),
      h("div",{class:"guide-tip"},"روی گوشی یا کامپیوتر دیگر، 127.0.0.1 به همان دستگاه اشاره می‌کند. برای اتصال از راه دور، راهنمای «دستگاه دیگر» را ببینید."),
      netNote("انتقال UDP فقط از طریق SOCKS5 و با خروجی مستقیم، IPv4، IPv6 یا WARP پشتیبانی می‌شود."))],
    ["Xray و 3x-ui","layers",h("div",{class:"stack"},netCard("اتصال Xray روی همین سرور",
      netNote("از تنظیمات فعلی Xray نسخهٔ پشتیبان بگیرید. برای تنظیم دستی مراحل زیر را دنبال کنید یا از ابزار ادغام پایین صفحه استفاده کنید."),
      steps(["در تنظیمات Xray، بخش Outbounds، یک خروجی جدید بسازید و JSON را وارد کنید. خروجی پیش‌فرض را حفظ کنید.",
        copyJSON("کپی خروجی Xray",S.snippet.outbound)],
        rule.domain?.length?["در Routing، قانون را بعد از قوانین حفاظتی و قبل از قوانین عمومی قرار دهید. با تغییر دامنه‌های سرویس‌ها، این قانون را هم به‌روز کنید.",copyJSON("کپی قانون سرویس‌ها",rule)]:
        ["ابتدا یک سرویس را روشن کنید و دوباره به این صفحه برگردید تا قانون دامنه ساخته شود."],
        ["اگر ورودی فقط IP دریافت می‌کند، Sniffing را برای HTTP و TLS فعال کنید. تنظیمات را بررسی و ذخیره کنید، سپس Xray را راه‌اندازی مجدد کنید."]),
      p.user&&netNote("خروجی کپی‌شده شامل رمز پروکسی است. آن را منتشر نکنید.")),networkPanel("merge"))],
    ["دستگاه دیگر","dns",netCard("اتصال از طریق تونل SSH",
      netNote("با دسترسی SSH می‌توانید پروکسی را محلی نگه دارید. این روش به باز کردن پورت پروکسی در اینترنت نیاز ندارد."),
      steps(["روی دستگاه خودتان، در ترمینال نام کاربری و نشانی سرور را جایگزین کنید. اگر پورت SSH متفاوت است، گزینهٔ ‎-p‎ و شمارهٔ پورت را اضافه کنید.",
        commandBox(`ssh -N -L 127.0.0.1:1080:${addr} USER@SERVER`)],
        ["اثر انگشت سرور را بررسی کنید و وارد شوید. پنجرهٔ ترمینال را تا پایان استفاده باز بگذارید."],
        [h("span",{},"در برنامهٔ دستگاه خود، SOCKS5 را روی ",ltr("127.0.0.1:1080")," تنظیم کنید. ",auth)]),
      netNote("اگر ۱۰۸۰ اشغال است، آن را در دستور و برنامه با یک پورت آزاد جایگزین کنید."))],
    ["آزمون و رفع خطا","test",netCard("بررسی اتصال به پروکسی",
      netNote("این دستور را در ترمینال خود سرور اجرا کنید. پاسخ HTTP نشان می‌دهد که مقصد پاسخ داده است. برای آزمون HTTP به‌جای socks5h بنویسید http."),
      p.user&&netNote("USERNAME را با نام کاربری پروکسی جایگزین کنید. curl رمز را جداگانه می‌پرسد."),
      commandBox(command),
      ...[["اتصال رد می‌شود","نشانی و پورت ذخیره‌شده را بررسی کنید. اگر برنامه داخل کانتینر است، نشانی محلی آن با سرور میزبان فرق دارد."],
        ["خطای ۴۰۷ یا خطای احراز هویت","نام کاربری و رمز پروکسی را از «دسترسی اصلی» بررسی کنید. رمز ورود به پنل جداست."],
        ["سایت از خروجی دیگری باز می‌شود","در روتینگ، آزمایش مسیر را با دامنه و پورت مقصد اجرا کنید. اولویت سرویس و خروجی ثابت پورت را هم بررسی کنید."],
        ["اتصال زمان می‌برد یا قطع می‌شود","وضعیت گذرگاه‌ها و دفتر وقایع را ببینید. اگر از تونل استفاده می‌کنید، باز بودن نشست SSH را بررسی کنید."]]
        .map(([q,a])=>h("details",{class:"net-detail"},h("summary",{},q),netNote(a))))],
  ];
}

function commandBox(text){
  return h("div",{class:"command-box"},h("code",{dir:"ltr"},text),netButton("کپی دستور",()=>copy(text)));
}

function viewConnect() {
  const p = S.proxy;
  const local=p.listen==="127.0.0.1";
  const addr=(local?p.listen:location.hostname)+":"+p.port;
  const notes = [];
  if (S.host.xui) notes.push(h("p", { class: "note" }, h("i", { class: "dot ok" }), "3x-ui روی این سرور پیدا شد."));
  if (S.host.neotunnel) notes.push(h("p", { class: "note" }, "نئوتانل روی این سرور است. مسیر سوکت دروازه: ", ltr("/run/darvazeh/api.sock")));
  if (p.listen !== "127.0.0.1") notes.push(h("p", { class: "note warn" }, "پروکسی از بیرون سرور هم باز است؛ رمزش را محکم نگه دارید."));

  const form = h("form", { class: "form" },
    h("fieldset", { class: "seg" }, h("legend", { class: "sr" }, "چه کسی وصل شود"),
      h("label", {}, h("input", { type: "radio", name: "listen", value: "127.0.0.1", checked: p.listen === "127.0.0.1" }), h("span", {}, "فقط همین سرور")),
      h("label", {}, h("input", { type: "radio", name: "listen", value: "0.0.0.0", checked: p.listen !== "127.0.0.1" }), h("span", {}, "از هر جا، با رمز"))),
    h("label", { class: "field" }, h("span", {}, "پورت"), h("input", { name: "port", type: "number", min: 1, max: 65535, dir: "ltr", value: p.port, required: true })),
    h("div", { class: "row2" },
      h("label", { class: "field" }, h("span", {}, "نام کاربری"), h("input", { name: "user", dir: "ltr", autocomplete: "off", value: p.user || "" })),
      h("label", { class: "field" }, h("span", {}, "رمز پروکسی"), h("input", { name: "pass", type:"password", dir: "ltr", autocomplete: "new-password", value: p.pass || "" }))),
    h("p",{class:"guide-tip public-warning"},"پروکسی روی همهٔ رابط‌های IPv4 گوش می‌دهد. رمز قوی انتخاب کنید و دسترسی را در فایروال محدود کنید. SOCKS5 و HTTP به‌تنهایی اطلاعات ورود را رمزگذاری نمی‌کنند."),
    h("div", {}, h("button", { class: "pill dark", type: "submit" }, "ذخیره‌ی پروکسی")));
  function access(){
    const external=form.listen.value==="0.0.0.0";
    $(".public-warning",form).hidden=!external;
    form.user.required=external||!!form.pass.value;
    form.pass.required=external||!!form.user.value;
  }
  form.oninput=access;
  access();
  form.addEventListener("submit", (ev) => {
    ev.preventDefault();
    if(local && form.listen.value!==p.listen && !confirm("دسترسی عمومی به پروکسی فعال شود؟"))return;
    act(form.querySelector("[type=submit]"), () => api("PUT", "proxy", {
      listen: form.listen.value, port: Number(form.port.value), user: form.user.value.trim(), pass: form.pass.value,
    }), "پروکسی ذخیره شد");
  });

  const credentials=p.user?`${encodeURIComponent(p.user)}:${encodeURIComponent(p.pass)}@`:"";
  const banner=h("section",{class:"connect-banner"},
    h("div",{},h("span",{},"پروکسی اصلی · ",local?"فقط همین سرور":"عمومی با رمز"),
      h("strong",{class:"connect-address",dir:"ltr"},addr),
      netRow(netButton("کپی نشانی",()=>copy(addr),true),...["socks5","http"].map(proto=>
        netButton("کپی "+proto.toUpperCase(),()=>copy(`${proto}://${credentials}${addr}`)))),
      p.user&&h("small",{},"لینک‌های SOCKS5 و HTTP شامل رمز هستند.")),
    s("svg",{viewBox:"0 0 460 180","aria-hidden":"true"},s("use",{href:"miniatures.svg#connect"})));
  return controlPage("اتصال به دروازه",banner,[...connectionGuide(p),
    ["دسترسی اصلی","rules",netCard("دسترسی به پروکسی اصلی",
      netNote("تغییر پورت یا مشخصات ورود را در برنامه‌های متصل هم اعمال کنید. برای اتصال محلی بدون احراز هویت، هر دو فیلد ورود را خالی بگذارید."),notes,form)],
    ["مدیریت پورت‌ها","stats",networkPanel("connect")]]);
}

/* ============================ history ============================ */

function viewHistory() {
  const evs = S.live.events || [];
  const ol = h("ol", { class: "timeline" });
  let lastDay = "";
  for (const e of evs) {
    const d = day(e.at);
    ol.append(h("li", { class: e.kind === "switch" ? "switch-ev" : e.kind },
      h("time", { datetime: e.at }, clock(e.at)),
      h("span", { class: "tl-mark" }, h("i")),
      h("div", { class: "tl-body" }, e.text, d !== lastDay ? h("small", {}, d) : null)));
    lastDay = d;
  }
  return h("div", {},
    head("دفتر وقایع", "تغییر مسیرها، نشانی‌های تازه و خطاهای شبکه به ترتیب زمان."),
    h("section", { class: "card chronicle" },
      h("h2", {class:"card-title"}, "رویدادهای شبکه",h("span",{class:"event-count"},fa(evs.length)+" رویداد")),
      evs.length ? ol : h("p", { class: "empty" }, "هنوز رویدادی ثبت نشده است. تغییر مسیرها و نشانی‌های تازه اینجا نمایش داده می‌شوند.")));
}

/* ============================ settings ============================ */

function viewSettings() {
  const st = S.settings;
  const sw = (name, checked) => h("label", { class: "switch" }, h("input", { type: "checkbox", name, checked, "aria-label": name==="same_country"?"ترجیح کشور قبلی":"تعویض خودکار IP وارپ" }), h("i"));
  const f = h("form", { class: "form" },
    h("label", { class: "field" }, h("span", {}, "فاصلهٔ آزمون‌ها به دقیقه"), h("input", { name: "check_minutes", type: "number", min: 2, max: 720, dir: "ltr", value: st.check_minutes, required: true }),
      h("small",{},"بین ۲ تا ۷۲۰ دقیقه. فاصلهٔ کوتاه‌تر، خرابی مسیر را زودتر نشان می‌دهد و درخواست‌های بیشتری می‌فرستد.")),
    h("div", { class: "toggle-row" }, h("span", {}, h("b", {}, "ترجیح کشور قبلی"),
      h("small", {}, "در انتخاب خودکار، ابتدا خروجی‌های همان کشور بررسی می‌شوند. اگر مسیر سالمی پیدا نشود، کشور می‌تواند تغییر کند.")), sw("same_country", st.same_country)),
    h("div", { class: "toggle-row" }, h("span", {}, h("b", {}, "IP تازه‌ی خودکار برای WARP"),
      h("small", {}, "اگر هیچ خروجی‌ای برای یک سرویس جواب ندهد، WARP حساب تازه و IP تازه می‌گیرد.")), sw("auto_rotate", st.auto_rotate)),
    h("label", { class: "field" }, h("span", {}, "حداکثر تعویض در ساعت · ۱ تا ۳۰"), h("input", { name: "rotate_hourly", type: "number", min: 1, max: 30, required:true, dir: "ltr", value: st.rotate_hourly })),
    h("label", { class: "field" }, h("span", {}, "مسیر عمومی برای مقصدهای بدون قانون یا سرویس"),
      h("select", { name: "other" }, h("option", { value: "" }, "مسیر عادی خود سرور"), S.exits.map((x) => h("option", { value: x.id, selected: st.other === x.id }, x.name)))),
    netRow(h("button", { class: "pill dark", type: "submit" }, "ذخیره تنظیمات"),
      h("button",{type:"reset",class:"pill"},"بازگردانی")));
  const showLimit=()=>f.rotate_hourly.closest("label").hidden=!f.auto_rotate.checked;
  f.auto_rotate.onchange=showLimit;
  f.onreset=()=>queueMicrotask(showLimit);
  showLimit();
  f.addEventListener("submit", (ev) => {
    ev.preventDefault();
    act(f.querySelector("[type=submit]"), () => api("PUT", "settings", {
      check_minutes: Number(f.check_minutes.value), same_country: f.same_country.checked, auto_rotate: f.auto_rotate.checked,
      rotate_hourly: Number(f.rotate_hourly.value), other: f.other.value,
    }), "تنظیمات ذخیره شد");
  });

  const pf = h("form", { class: "form" },
    h("label", { class: "field" }, h("span", {}, "نام کاربری"), h("input", { name: "user", dir: "ltr", autocomplete: "username", value: S.user, required: true })),
    h("label", { class: "field" }, h("span", {}, "رمز فعلی"), h("input", { name: "old", type: "password", dir: "ltr", autocomplete: "current-password", required: true })),
    h("label", { class: "field" }, h("span", {}, "رمز تازه"), h("input", { name: "new", type: "password", dir: "ltr", autocomplete: "new-password", minlength: 8, required: true })),
    netField("تکرار رمز تازه",h("input",{name:"repeat",type:"password",dir:"ltr",autocomplete:"new-password",required:true})),
    h("div", {}, h("button", { class: "pill dark", type: "submit" }, "تغییر اطلاعات ورود")));
  pf.oninput=()=>pf.repeat.setCustomValidity(pf.repeat.value===pf.new.value?"":"تکرار رمز با رمز تازه یکسان نیست.");
  pf.addEventListener("submit", (ev) => {
    ev.preventDefault();
    act(pf.querySelector("[type=submit]"), async () => {
      await api("PUT", "password", { old: pf.old.value, user: pf.user.value, new: pf.new.value });
      pf.old.value = pf.new.value = pf.repeat.value = "";
    }, "رمز عوض شد");
  });

  return controlPage("تنظیمات دروازه",null,[
    ["پایش و جابه‌جایی","test",netCard("پایش سلامت مسیرها",f)],
    ["امنیت پنل","rules",netCard("اطلاعات ورود به پنل",
      netNote("رمز تازه باید حداقل ۸ نویسه داشته باشد. با ذخیره، نشست‌های قبلی پایان می‌یابند و باید دوباره وارد شوید. رمز پروکسی تغییر نمی‌کند."),pf)],
    ["حفاظت شبکه","dns",networkPanel("settings")],
    ["به‌روزرسانی","layers",updatePanel()]
  ]);
}

/* ============================ exit sheet ============================ */

let editing = null;
const dlg = $("#exit-dialog");
const xf = $("#exit-form");
for (const el of $$("[data-art]", xf)) el.append(art(ART[el.dataset.art]));

const addons = [
  ["psiphon","سایفون","برنامهٔ Psiphon Labs"],
  ["opera","Opera","داخلی، بدون دانلود"],
  ["hola","Hola","نسخهٔ غیررسمی hola-proxy"]
];
let installing = "";
let exitSession = 0;

function showAddons(selected) {
  fill($("#addon-list"), addons.map(([kind,name,source])=>{
    const ready = !!S.addons?.[kind];
    const busy = installing === kind;
    const action = kind==="opera" ? "فعال‌سازی" : "نصب";
    const image = h("span",{class:"k-art","aria-hidden":"true"},art(ART[kind] || ART.opera));
    if (ready) return h("label",{},
      h("input",{type:"radio",name:"kind",value:kind,checked:kind===selected}),
      image,h("b",{},name),h("small",{class:"addon-ready"},kind==="opera"?"فعال":"نصب شده"));
    return h("div",{class:"addon-off"},image,h("b",{},name),h("small",{},source),
      h("button",{type:"button",class:"pill","aria-label":action+" "+name,disabled:!!installing,
        onclick:()=>installAddon(kind,name)},busy?"در حال آماده‌سازی…":action));
  }));
  $("#exit-save").disabled=!!installing && !editing;
}

async function installAddon(kind,name) {
  if (installing) return;
  const session=exitSession;
  const selected=xf.querySelector("[name=kind]:checked")?.value;
  const message=$("#addon-message");
  installing=kind;
  showAddons(selected);
  message.textContent=kind==="opera"?"در حال فعال‌سازی Opera…":"در حال دریافت و بررسی فایل "+name+" روی سرور…";
  try {
    await api("POST","addons/"+kind+"/install",{});
    S.addons={...S.addons,[kind]:true};
    if (session===exitSession) message.textContent=name+" آماده است. برای ساخت خروجی، تنظیمات را انتخاب کنید و «افزودن» را بزنید.";
  } catch(e) {
    if (session===exitSession) message.textContent=e.message;
    else toast(e.message,true);
  } finally {
    installing="";
    if (editing) return;
    const current=xf.querySelector("[name=kind]:checked")?.value;
    const selectNew=session===exitSession && S.addons?.[kind] && current===selected;
    showAddons(selectNew?kind:current);
    if (selectNew) {
      syncKind();
      xf.querySelector("[name=kind]:checked")?.focus();
    }
  }
}

function syncKind() {
  const kind = editing?.kind || xf.querySelector("[name=kind]:checked")?.value || "";
  for (const el of $$("[data-for]", xf)) el.hidden = !el.dataset.for.split(" ").includes(kind);
  if (!editing && (!xf.name.value || autoNames().includes(xf.name.value))) xf.name.value = autoName(kind);
}
// A new exit's suggested name, from its kind and region.
function autoName(kind) {
  if (kind === "hola") return "Hola " + country(xf.hola_region.value);
  if (kind === "opera") return "Opera " + OPERA_WORD[xf.opera_region.value];
  if (kind === "psiphon") return xf.psiphon_region.value ? "سایفون " + country(xf.psiphon_region.value) : "سایفون";
  return { warp: "WARP", socks5: "SOCKS5", http: "HTTP", direct4: "IPv4 سرور", direct6: "IPv6 سرور", ssh: "SSH" }[kind] || "";
}
function autoNames() {
  return ["WARP", "SOCKS5", "HTTP", "IPv4 سرور", "IPv6 سرور", "SSH", "سایفون",
    ...Array.from(xf.hola_region.options, o=>"Hola "+country(o.value)),
    ...Object.values(OPERA_WORD).map((r) => "Opera " + r), ...(S ? S.choices.psiphon : []).filter(Boolean).map((c) => "سایفون " + country(c))];
}
function fillCountries() {
  const sel = xf.psiphon_region;
  if (sel.options.length || !S) return;
  for (const cc of "DE NL US GB FR AT AU BE BG BR CA CH CL CO CZ DK ES FI GR HK HR HU ID IE IL IN IS IT JP KR MX NO NZ PL RO RU SE SG SK TR AR".split(" ")) xf.hola_region.append(h("option",{value:cc},country(cc)+" · "+cc));
  for (const cc of S.choices.psiphon) sel.append(h("option", { value: cc }, cc ? country(cc) + "  " + cc : "بهترین کشور (خودش انتخاب می‌کند)"));
}
function openExit(x) {
  exitSession++;
  editing = x || null;
  xf.reset();
  $("#exit-error").textContent = "";
  $("#exit-dialog-title").textContent = x ? "ویرایش " + x.name : "افزودن خروجی";
  $("#exit-save").textContent = x ? "ذخیره" : "افزودن";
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
    xf.name.value = x.name;
    xf.address.value = x.address || "";
    xf.user.value = x.user || "";
    if (x.kind === "opera") xf.opera_region.value = x.region || "EU";
    if (x.kind === "psiphon") xf.psiphon_region.value = x.region || "";
    if (x.kind === "hola") xf.hola_region.value = x.region || "DE";
    if (x.has_pass) xf.pass.placeholder = "بدون تغییر";
    if (x.license) xf.license.placeholder = "بدون تغییر";
    if (x.has_key) xf.key.placeholder = "کلید فعلی می‌ماند؛ برای عوض کردن، کلید تازه را بچسبانید";
  }
  syncKind();
  dlg.showModal();
  dlg.scrollTop=0;
}
xf.addEventListener("change", (ev) => { if (["kind", "opera_region", "psiphon_region","hola_region"].includes(ev.target.name)) syncKind(); });
xf.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const kind = editing?.kind || xf.querySelector("[name=kind]:checked").value;
  const body = { kind, name: xf.name.value.trim() };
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
  btn.disabled = true;
  try {
    if (editing) await api("PUT", "exits/" + editing.id, body);
    else await api("POST", "exits", body);
    dlg.close();
    toast(editing ? "ذخیره شد" : "اضافه شد؛ تستش شروع شد");
    await refresh(true);
    poll();
  } catch (e) {
    $("#exit-error").textContent = e.message;
  } finally {
    btn.disabled = false;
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
  try { await refresh(true); }
  catch { showLogin(); return; }
  $("#login").hidden = true;
  $("#app").hidden = false;
  route();
  poll();
}
start();
