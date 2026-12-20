"use strict";
const all = selector => [...document.querySelectorAll(selector)];
const logos = {
  ChatGPT:"chatgpt.com/cdn/assets/startup-v2/optimized/assets/favicon-48x48.7d42b2e65f.png",
  Claude:"claude.ai/favicon.ico",
  Gemini:"www.gstatic.com/lamda/images/gemini_sparkle_4g_512_lt_f94943af3be039176192d.png",
  Copilot:"copilot.microsoft.com/favicon.ico",
  Perplexity:"www.perplexity.ai/favicon.ico",
  Grok:"grok.com/favicon.ico",
  YouTube:"www.youtube.com/favicon.ico",
  Instagram:"static.cdninstagram.com/rsrc.php/yr/r/rzWiSjZRxk5.webp"
};
for(const badge of all("[data-logo]")){
  const name=badge.dataset.logo;
  badge.title=name;
  badge.setAttribute("role","img");
  badge.setAttribute("aria-label",name);
  const img=new Image(36,36);
  img.alt="";
  img.loading="lazy";
  img.referrerPolicy="no-referrer";
  img.onerror=()=>img.remove();
  badge.append(img);
  img.src="https://"+logos[name];
}
const english = document.documentElement.lang === "en";
const text = (fa,en) => english ? en : fa;
const language = document.querySelector("#language");
try {
  if (english) localStorage.setItem("darvazeh-site-lang","en");
  else if (localStorage.getItem("darvazeh-site-lang")==="en") location.replace("en.html"+location.hash);
} catch {}
language.onclick = event => {
  event.preventDefault();
  try { localStorage.setItem("darvazeh-site-lang",english?"fa":"en"); } catch {}
  location.assign(language.href+location.hash);
};
const theme = document.querySelector("#theme");
let dark = matchMedia("(prefers-color-scheme: dark)").matches;
try { dark = (localStorage.getItem("theme") || (dark ? "dark" : "light")) === "dark"; } catch {}
function setTheme() {
  document.documentElement.classList.toggle("dark", dark);
  theme.setAttribute("aria-pressed", String(dark));
  theme.title = dark ? text("حالت روشن","Light mode") : text("حالت تیره","Dark mode");
}
setTheme();
theme.onclick = () => {
  dark = !dark;
  setTheme();
  try { localStorage.setItem("theme", dark ? "dark" : "light"); } catch {}
};

for (const pre of all("pre")) {
  const shell = document.createElement("div");
  const bar = document.createElement("div");
  const copy = document.createElement("button");
  const copyLabel=text("کپی دستور","Copy command");
  copy.textContent = copyLabel;
  shell.className = "terminal";
  bar.append("Bash", copy);
  pre.replaceWith(shell);
  shell.append(bar, pre);
  let timer;
  copy.onclick = async () => {
    try {
      await navigator.clipboard.writeText(pre.textContent);
      copy.textContent = text("کپی شد ✓","Copied ✓");
    } catch {
      const selection = getSelection();
      selection.selectAllChildren(pre);
      copy.textContent = text("متن را کپی کنید","Copy selected text");
    }
    clearTimeout(timer);
    timer = setTimeout(() => copy.textContent = copyLabel, 2400);
  };
}
const methods = all(".method");
const buttons = all(".methods button");
function choose(index) {
  buttons.forEach((button,i) => {
    button.setAttribute("aria-pressed", String(i === index));
    methods[i].hidden = i !== index;
  });
}
buttons.forEach((button,i) => button.onclick = () => choose(i));
choose(0);

// Keep the tested examples usable even when GitHub's API is unavailable.
async function refreshVersion(){
  const response = await fetch("https://api.github.com/repos/ronhayes/DARVAZEH/releases/latest", {
    referrerPolicy:"no-referrer", credentials:"omit"
  });
  if (!response.ok) return;
  const {tag_name:tag, assets} = await response.json();
  if (!/^v\d+\.\d+\.\d+$/.test(tag) ||
      !["darvazeh-linux-amd64","SHA256SUMS"].every(name => assets?.some(asset => asset.name === name))) return;
  const badge = document.querySelector(".version");
  badge.href = "https://github.com/ronhayes/DARVAZEH/releases/tag/" + tag;
  badge.querySelector("bdi").textContent = tag;
  document.querySelector("#binary").textContent = text("دریافت فایل اجرایی ","Download binary ") + tag;
  for (const method of methods.slice(1)) {
    const command = method.querySelector("pre");
    command.textContent = command.textContent.replace(/v\d+\.\d+\.\d+/g, tag);
  }
}
refreshVersion().catch(() => {});

const exits = all("[data-exit]");
const output = document.querySelector("output");
for (const button of exits) button.onclick = () => {
  const enable = button.getAttribute("aria-pressed") !== "true";
  button.setAttribute("aria-pressed",String(enable));
  button.querySelector("small").textContent = enable ? text("روشن","On") : text("خاموش","Off");
  const active = exits.find(item => item.getAttribute("aria-pressed") === "true");
  output.textContent = active ? text("مسیر انتخابی: ","Selected exit: ") + active.dataset.exit : text("اتصال مسدود شد؛ خروجی سالمی در فهرست نیست.","Blocked: no listed exit is available.");
  output.classList.toggle("blocked",!active);
};

const input = document.querySelector("#search");
const links = all("aside a");
const topics = links.map(link => document.querySelector(link.hash));
const normalize = text => text.toLowerCase().replace(/ي/g,"ی").replace(/ك/g,"ک")
  .replace(/[۰-۹]/g,d => "۰۱۲۳۴۵۶۷۸۹".indexOf(d)).replace(/[\s\u200c\u064b-\u065f]/g,"");
const texts = topics.map(topic => normalize(topic.textContent));
function filter() {
  const terms = input.value.trim().split(/\s+/).map(normalize).filter(Boolean);
  let count = 0;
  topics.forEach((topic,i) => {
    const found = terms.every(term => texts[i].includes(term));
    topic.hidden = links[i].hidden = !found;
    if (found) count++;
    for (const detail of topic.querySelectorAll("details")) {
      detail.open = terms.length > 0 && terms.every(t => normalize(detail.textContent).includes(t));
    }
  });
  document.querySelector("aside").hidden = count === 0;
  document.querySelector("#results").textContent = !terms.length ? "" : count ?
    text(`${count.toLocaleString("fa-IR")} بخش پیدا شد`,`${count} matching sections`) : text("نتیجه‌ای پیدا نشد. عبارت کوتاه‌تری بنویسید یا جست‌وجو را پاک کنید.","No matches. Try a shorter search or clear the field.");
  highlight();
}
input.oninput = filter;
document.addEventListener("keydown", event => {
  if (event.key === "/" && event.target !== input && !event.ctrlKey && !event.metaKey) {
    event.preventDefault();
    input.focus();
  }
  if (event.key === "Escape" && event.target === input) {
    input.value = "";
    filter();
  }
});
function highlight(){
  const current = topics.filter(topic => !topic.hidden && topic.getBoundingClientRect().top <= 100).pop();
  links.forEach((link,i) => {
    if (topics[i] === current) link.setAttribute("aria-current","location");
    else link.removeAttribute("aria-current");
  });
}
function reveal(){
  if (input.value && links.some(link => link.hash === location.hash && link.hidden)) {
    input.value = "";
    filter();
    document.getElementById(location.hash.slice(1))?.scrollIntoView();
  }
}
for (const link of all('a[href^="#"]')) link.addEventListener("click",() => {
  if (input.value && !link.closest("aside")) {
    input.value = "";
    filter();
  }
});
window.addEventListener("hashchange",reveal);
window.addEventListener("scroll",highlight,{passive:true});
highlight();
