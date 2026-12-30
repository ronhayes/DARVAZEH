"use strict";

const LANG = (() => {
  try { return localStorage.getItem("darvazeh-lang")==="en" ? "en" : "fa"; }
  catch { return "fa"; }
})();
const i18n = (fa,en) => LANG==="en" ? en : fa;
const LOCALE = i18n("fa-IR","en-US");
document.documentElement.lang=LANG;
document.documentElement.dir=i18n("rtl","ltr");
const languageSwitch=history.state?.switchTo===LANG;
let restoredPanel=languageSwitch ? history.state.panel : null;
if(languageSwitch) history.replaceState({...history.state,switchTo:null},"");

function takePanelIndex(count,fallback){
  const index=restoredPanel;
  restoredPanel=null;
  return Number.isInteger(index) && index>=0 && index<count ? index : fallback;
}

const messages = new Map(Object.entries({
  "اتصال مدیر، فاصلهٔ ارسال و رمز پشتیبان را بررسی کنید":"Check administrator pairing, interval and backup passphrase",
  "ابتدا ارسال خودکار پشتیبان را متوقف کنید":"Stop automatic backups first",
  "پیشخوان":"Dashboard","مسیریابی":"Routing","پایش":"Monitor","رویدادها":"Events",
  "راه‌نامه":"Routing","دیده‌بان":"Monitor","وقایع‌نامه":"Events","دیوان‌خانه":"Settings",
  "محدودیت دالان":"Lane restriction","مقصد غیرمجاز بازی":"Destination blocked by gaming policy",
  "مسیر ایران":"Iran route","مسیر جهانی":"World route","فهرست مجاز":"Allowlist","خارج از فهرست مجاز":"Not on the allowlist",
  "ابتدا مدیریت ربات را ذخیره کنید":"Enable bot administration and save first",
  "شناسه خصوصی یا نقش نامعتبر است":"Invalid private chat ID or role","حداکثر ۸ کاربر":"Up to 8 users",
  "دامنه، IP، DNS یا گذرگاه دالان نامعتبر است":"Check the lane domain, IP, DNS and exit settings",
  "دروازه |":"","دروازه":"DARVAZEH","دروازه‌ای به ارتباط آزاد":"Your gateway to the web",
  "مدیریت مستقل مسیر خروجی و ترافیک شبکه":"Manage outbound routes and network traffic",
  "نام کاربری":"Username","رمز":"Password","ورود به دروازه":"Sign in","بخش‌ها":"Sections",
  "DARVAZEH، داشبورد":"DARVAZEH dashboard","دروازه‌خانه":"Dashboard","پایش زنده":"Live monitor",
  "سرویس‌ها":"Services","آزمون مسیرها":"Route tests","اتصال":"Connect","دالان‌ها":"Lanes","روتینگ":"Routing",
  "دفتر وقایع":"Events","تنظیمات":"Settings","آزمون فوری":"Test now","روشن یا تیره":"Toggle theme",
  "خروج از پنل":"Sign out","خروج":"Sign out","اطلاعیهٔ به‌روزرسانی":"Update notification",
  "مشاهده به‌روزرسانی":"View update","راهنما":"Guide","گزارش مشکل":"Report issue",
  "افزودن خروجی":"Add exit","بستن":"Close","نوع خروجی":"Exit type","خروجی‌های پایه":"Built-in exits",
  "حساب رایگان کلادفلر":"Free Cloudflare account","IPv4 سرور":"Server IPv4","IPv6 سرور":"Server IPv6",
  "آدرس خود سرور":"Server address","جدا از IPv4":"Independent of IPv4","افزونه‌های اختیاری":"Optional add-ons",
  "اتصال دستی · SSH، SOCKS5 و HTTP":"Manual setup · SSH, SOCKS5 and HTTP","سرور دیگر خودتان":"Your other server",
  "هر پروکسی دیگر":"Upstream proxy","پروکسی با CONNECT":"Proxy with CONNECT","اسم":"Name","منطقه":"Region",
  "اروپا":"Europe","آسیا":"Asia","آمریکا":"Americas","کشور خروجی":"Exit country","کشور Hola":"Hola country",
  "پس از افزودن خروجی، اتصال سایفون ممکن است یکی دو دقیقه طول بکشد.":"Psiphon may take a minute or two to connect.",
  "پروکسی‌های رایگان مرورگر Opera. رسمی نیستند و ممکن است روزی از کار بیفتند؛ آن وقت بقیه‌ی خروجی‌ها کار را ادامه می‌دهند.":"Free, unofficial Opera proxies may stop working. Other exits will continue to operate.",
  "آدرس":"Address","کلید خصوصی (اختیاری، به‌جای رمز)":"Private key (optional, replaces password)",
  "چیزی روی آن سرور نصب نمی‌شود؛ مثل «ssh -D» از آن بیرون می‌رود. کلید سرور بار اول ذخیره می‌شود و بعد از آن باید یکی بماند.":"Works like ssh -D without installing anything on the server. The host key is saved on first use and must match on later connections.",
  "کلید WARP+ (اختیاری)":"WARP+ key (optional)","افزودن":"Add","انصراف":"Cancel",
  "تبلیغات":"Ads","ایران":"Iran","سرویس‌های محدودشده":"Restricted services","بازی":"Games",
  "پخش ویدیو":"Video streaming","پیام‌رسان‌ها":"Messaging","برنامه‌نویسی":"Development","بزرگسالان":"Adult",
  "در حال راه‌اندازی…":"Starting…","وصل نشد":"Connection failed","خاموش":"Off","ثابت روی این خروجی":"Pinned to this exit",
  "همهٔ مسیرهای مجاز قطع‌اند":"All allowed routes are down","هیچ خروجی مجازی در دسترس نیست":"No allowed exit available",
  "انتخاب خودکار":"Automatic selection","هیچ خروجی‌ای قبول نشد":"No exit passed the test","اولین خروجی سالم":"First healthy exit",
  "سالم، در همان کشور قبلی":"Healthy exit in the previous country","انتخاب هوشمند با توجه به تأخیر، پایداری و سرعت":"Selected by latency, reliability and speed",
  "مسیر ثابت پورت با اولویت سرویس سازگار نیست":"Fixed port conflicts with service priorities","مسیر ثابت":"Fixed route",
  "مسیر پیش‌فرض":"Default route","حفاظت شبکه داخلی":"Private network protection",
  "سیستم":"System","عمومی":"Public","اولویت جدول دسترسی":"Service priority","مسیر ثابت جدول دسترسی":"Pinned service route",
  "مسیر هوشمند سرویس":"Smart service route","پروکسی پیدا نشد":"Proxy not found","الگوی خالی":"Empty pattern",
  "نام، شناسه یا پورت تکراری یا نامعتبر است":"Duplicate or invalid name, ID or port",
  "نشانی یا اطلاعات ورود پروکسی معتبر نیست":"Invalid proxy address or credentials",
  "خروجی انتخابی در روتینگ وجود ندارد":"Selected route exit not found","خروجی دسته وجود ندارد":"Category exit not found",
  "مقصد، پورت یا شبکه معتبر نیست":"Invalid destination, port or network","نوع IP با گذرگاه سازگار نیست":"Incompatible IP family",
  "بررسی مرورگر؛ محتوای سرویس دیده نشد":"Browser challenge; service content unavailable","صفحهٔ برنامه شناسایی نشد":"Application page not detected",
  "نام کاربری یا رمز درست نیست":"Incorrect username or password","وارد نشده‌اید":"Sign in required",
  "تلاش‌های ناموفق زیاد بود؛ ۱۵ دقیقه‌ی دیگر دوباره امتحان کنید":"Too many failed attempts. Try again in 15 minutes.",
  "رمز فعلی درست نیست":"Incorrect current password","رمز تازه حداقل ۸ حرف باشد":"Use at least 8 characters.",
  "نام کاربری تازه‌ای وارد کنید یا صفحه را تازه کنید.":"Enter a new username or refresh the page.",
  "نام کاربری باید ۱ تا ۶۴ نویسه و شامل حروف، عدد یا . _ - @ + باشد.":"Use 1–64 letters, digits or . _ - @ +",
  "مسیر باید ۴ تا ۶۴ نویسه باشد؛ فقط حروف انگلیسی، عدد، خط تیره و زیرخط مجاز است.":"Use 4–64 English letters, digits, hyphens or underscores.",
  "پورت یا مسیر جدید را وارد کنید.":"Enter a new port or path.","پورت معتبر وارد کنید.":"Enter a valid port.",
  "درخواست نامعتبر":"Invalid request","وضعیت نامعتبر":"Invalid state","دامنه نامعتبر":"Invalid domain",
  "پیش‌نویس مسیر معتبر نیست":"Invalid draft route","مقصد نامعتبر":"Invalid destination","زمان بررسی مسیر تمام شد":"Route check timed out",
  "نام و دامنه را وارد کنید":"Enter a name and domain","دست‌کم یک دامنه لازم است":"Enter at least one domain",
  "حداکثر ۳۰۰ دامنه":"Maximum 300 domains","فهرست اولویت معتبر نیست":"Invalid priority list",
  "سرویس پیش‌فرض حذف نمی‌شود":"Built-in services cannot be removed","نوع خروجی را انتخاب کنید":"Select an exit type",
  "مسیر ثابت و فهرست اولویت را هم‌زمان انتخاب نکنید":"Choose a fixed route or a priority list.",
  "فایل پشتیبان ناقص یا ناسازگار است.":"Incomplete or incompatible backup.","ساخت فایل پشتیبان ناموفق بود":"Could not create backup",
  "بازیابی انجام نشد؛ وضعیت سرور را بررسی کنید.":"Restore failed. Check server status.",
  "گذرگاه‌ها، مسیرها یا پورت‌های فایل معتبر نیستند.":"Invalid exits, routes or ports in this backup.",
  "پورت‌های فایل در دسترس نیستند. تنظیمات قبلی حفظ شد.":"Backup ports unavailable. Previous settings retained.",
  "تنظیمات تغییر کرده است، صفحه را تازه کنید.":"Settings changed. Refresh the page.",
  "تنظیمات تغییر کرده است؛ دوباره تلاش کنید.":"Settings changed. Try again.",
  "تنظیمات هم‌زمان تغییر کرد؛ دوباره تلاش کنید.":"Concurrent settings change. Try again.",
  "این سرور IPv6 ندارد":"IPv6 unavailable on this server","جواب نداد (timeout)":"Timed out","اتصال رد شد":"Connection refused",
  "پاسخی به برقراری تونل WireGuard نرسید":"No WireGuard handshake response",
  "سرور WARP به درخواست اتصال پاسخ نداد":"WARP did not respond to the connection request",
  "سرور Hide به درخواست اتصال پاسخ نداد":"Hide did not respond to the connection request",
  "سرور Proton به درخواست اتصال پاسخ نداد":"Proton did not respond to the connection request",
  "DNS داخل تونل پاسخ نداد":"In-tunnel DNS did not respond",
  "اتصال برقرار نشد":"Connection failed","مقصد داخلی مجاز نیست":"Private destination blocked","DNS بدون پاسخ":"No DNS response",
  "گذرگاه متصل نیست":"Exit disconnected","آزمون دیگری در حال اجراست":"Another test is running",
  "گذرگاه پیدا نشد":"Exit not found","گذرگاه در دسترس نیست":"Exit unavailable","مسیر مسدود است":"Route blocked",
  "تعویض IP در حال انجام است.":"IP change in progress.","سقف تعویض IP در ساعت پر شده است.":"Hourly IP change limit reached.",
  "مسیر تازه پاسخ نداد؛ حساب قبلی حفظ شد.":"New route timed out. Previous account retained.",
  "نشانی متفاوتی دریافت نشد؛ حساب قبلی حفظ شد.":"IP unchanged. Previous account retained.",
  "حساب تازه WARP+ نیست؛ حساب قبلی حفظ شد.":"New account lacks WARP+. Previous account retained.",
  "سرویس با IP تازه هم در دسترس نبود؛ حساب قبلی حفظ شد.":"Service unavailable on new IP. Previous account retained.",
  "گذرگاه WARP فعال نیست یا تنظیمات تغییر کرده است.":"WARP is disabled or settings changed.",
  "ابتدا افزونهٔ این خروجی را نصب یا فعال کنید":"Install or activate the add-on first.",
  "مسیر نصب 3x-ui روی سرور پیدا نشد":"3x-ui installation not found","نصب در حال انجام است":"Installation in progress",
  "کنترل SHA256 ناموفق بود":"SHA256 verification failed","خطای کنترل SHA256":"SHA256 verification failed",
  "نسخهٔ تازه پایدار نبود؛ برنامه و تنظیمات قبلی بازیابی شدند.":"New version unstable. Previous application and settings restored.",
  "بازیابی تأیید نشد؛ وضعیت سرویس را در سرور بررسی کنید.":"Restore unconfirmed. Check service status.",
  "مسیر بهتری پیدا شد":"a better route was found","آن خروجی حذف شد":"the exit was removed","خود خروجی وصل نشد":"the exit failed to connect",
  "کشورش را قبول نکرد":"the region was blocked","IP آن کپچا گرفت":"the IP triggered a CAPTCHA","تست به خطا خورد":"the test failed","خاموش شد":"it was disabled",
  "دستی":"manual","خودکار":"automatic","بازیابی خودکار":"automatic recovery"
}));

function serverText(text){
  if(text==="This name already exists. Choose a different name.")return i18n("این نام قبلاً ثبت شده؛ لطفاً نام متفاوتی انتخاب کنید",text);
  if(text==="Exit name cannot be empty.")return i18n("نام گذرگاه نمی‌تواند خالی باشد.","Exit name cannot be empty.");
  if(LANG==="fa"&&typeof text==="string"&&text.startsWith("Telegram")){
    return ({
      "Telegram: invalid or revoked bot token":"تلگرام توکن را رد کرد. توکن جدید BotFather را ذخیره کنید.",
      "Telegram: check chat ID and send /start first":"شناسهٔ گفت‌وگو را بررسی کنید و در ربات /start بزنید.",
      "Telegram: bot blocked or chat inaccessible":"ربات مسدود است یا به این گفت‌وگو دسترسی ندارد.",
      "Telegram: webhook or another poller is active":"وب‌هوک یا دریافت‌کنندهٔ دیگری برای این ربات فعال است.",
      "Telegram: rate limit reached":"تلگرام تعداد درخواست‌ها را محدود کرده است.",
      "Telegram unreachable":"ارتباط سرور با تلگرام برقرار نشد.",
      "Telegram delivery failed":"ارسال پیام تلگرام ناموفق بود."
    })[text]||text;
  }
  if(LANG!=="en" || !text || !/[آ-ی]/.test(text))return text;
  if(messages.has(text))return messages.get(text);
  if(text.endsWith(" · این خروجی UDP ندارد"))return serverText(text.split(" · این خروجی UDP ندارد")[0])+" · UDP unsupported";
  return text.replace(/^اولویت (\d+)$/,"Priority $1")
    .replace(/^پورت نامعتبر:/,"Invalid port:").replace(/^استثنای نامعتبر:/,"Invalid exception:")
    .replace(/^(IP|DNS) نامعتبر:/,"Invalid $1:").replace(/^الگو پشتیبانی نمی‌شود:/,"Unsupported pattern:")
    .replace(/^قانون (\d+): نام، شبکه یا خروجی معتبر نیست$/,"Rule $1: invalid name, network or exit")
    .replace(/^دامنه‌ی «(.+)» درست نیست$/,"Invalid domain: $1")
    .replace(/^ابتدا این خروجی را از فهرست اولویت (.+) بردارید$/,"Remove this exit from the priority list for $1 first.")
    .replace(/^ابتدا افزونهٔ (.+) را نصب کنید\.$/,"Install the $1 add-on first.")
    .replace(/^محدودیت منطقه‌ای:/,"Region restriction:").replace(/^پورت باز نشد:/,"Cannot open port:")
    .replace(/^آزمون سرعت:/,"Speed test:").replace(/^پاسخ نامعتبر آزمون سرعت · HTTP /,"Invalid speed test response · HTTP ")
    .replace(/^(.+) از (.+) به (.+) رفت، چون (.+)$/,(_,name,from,to,why)=>`${name} switched from ${serverText(from)} to ${serverText(to)} because ${serverText(why)}`)
    .replace(/: IP تازه (\S+) \(([^)]+)\)/,(_,ip,why)=>`: New IP ${ip} (${serverText(why)})`)
    .replace("، IP قبلی ",", previous IP ").replace(": هیچ خروجی‌ای جواب نمی‌دهد",": No exit responding")
    .replace(": حساب WARP ساخته شد",": WARP account created").replace(": ساخت حساب WARP نشد:",": WARP account creation failed:")
    .replace(/: (بازیابی|تعویض) خودکار انجام نشد؛ (.+)$/,(_,kind,err)=>`: Automatic ${kind==="بازیابی"?"recovery":"rotation"} failed: ${serverText(err)}`);
}

function localizeShell(){
  document.querySelector("#check-now").setAttribute("aria-label",i18n("آزمون فوری","Test now"));
  // Only translate the initial markup, before any server or user data is rendered.
  if(LANG==="en"){
    document.title="DARVAZEH | Administration";
    const walker=document.createTreeWalker(document.body,NodeFilter.SHOW_TEXT);
    while(walker.nextNode()){
      const node=walker.currentNode, key=node.data.trim();
      if(messages.has(key))node.data=node.data.replace(key,messages.get(key));
    }
    for(const attr of ["aria-label","title"]){
      for(const el of document.querySelectorAll(`[${attr}]`))el.setAttribute(attr,serverText(el.getAttribute(attr)));
    }
  }
  for(const button of document.querySelectorAll("#lang,#login-lang")){
    button.textContent=i18n("EN","FA");
    button.title=i18n("English","فارسی");
    button.setAttribute("aria-label",button.title);
    button.onclick=()=>{
      if(document.querySelector("#view [data-dirty=true]") &&
        !confirm(i18n("تغییرات ذخیره‌نشده از دست می‌رود. ادامه می‌دهید؟","Discard unsaved changes?")))return;
      const switchTo=i18n("en","fa");
      try { localStorage.setItem("darvazeh-lang",switchTo); }
      catch { alert(i18n("ذخیرهٔ زبان در مرورگر ممکن نیست.","Browser storage is unavailable.")); return; }
      const nav=document.querySelector("#app:not([hidden]) :is(.control-nav,.route-nav)");
      const panel=nav ? [...nav.children].findIndex(el=>el.getAttribute("aria-pressed")==="true") : null;
      history.replaceState({...history.state,switchTo,panel},"");
      document.querySelectorAll("#view [data-dirty=true]").forEach(el=>el.dataset.dirty="false");
      location.reload();
    };
  }
}
