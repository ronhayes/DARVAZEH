<p align="center"><strong>فارسی</strong> · <a href="README.en.md">English</a></p>
<p align="center">
  <a href="https://ronhayes.github.io/DARVAZEH/"><img src="assets/static/shahrah.svg" width="680" alt="دروازه و کاروان در مسیر طلوع"></a>
</p>

<h1 align="center">دروازه · DARVAZEH</h1>

<p align="center" dir="rtl">
  <strong>یک پروکسی برای برنامه‌هایتان، یک مسیر جدا برای هر سرویس.</strong><br>
  مدیریت خروجی‌های سرور، آزمون دسترسی و جابه‌جایی خودکار مسیرها در یک پنل فارسی
</p>

<p align="center">
  <a href="https://github.com/ronhayes/DARVAZEH/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/ronhayes/DARVAZEH?style=flat-square&amp;label=Release&amp;labelColor=10383a&amp;color=eac17d"></a>
  <img alt="Rust" src="https://img.shields.io/badge/Built_with-Rust-eac17d?style=flat-square&amp;labelColor=10383a">
  <img alt="Linux amd64" src="https://img.shields.io/badge/Linux-amd64-eac17d?style=flat-square&amp;labelColor=10383a">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/License-MIT-eac17d?style=flat-square&amp;labelColor=10383a"></a>
</p>

<p align="center" dir="rtl">
  <a href="https://ronhayes.github.io/DARVAZEH/"><b>سایت رسمی</b></a>　·　
  <a href="https://ronhayes.github.io/DARVAZEH/#guide"><b>راهنمای فارسی</b></a>　·　
  <a href="https://github.com/ronhayes/DARVAZEH/releases/latest"><b>دانلود</b></a>　·　
  <a href="https://github.com/ronhayes/DARVAZEH/issues"><b>گزارش مشکل</b></a>
</p>

<div dir="rtl">

## اگر فقط یک سایت باز نمی‌شود، مسیر همان سایت را عوض کنید

فرض کنید ChatGPT با IP سرور باز نمی‌شود، اما بقیهٔ سایت‌ها مشکلی ندارند. در **دروازه** می‌توانید WARP را انتخاب اول ChatGPT بگذارید، IPv6 را برای مسیر جایگزین نگه دارید و بقیهٔ ترافیک را مستقیم بفرستید.

برنامه‌ها همچنان به همان نشانی **SOCKS5 یا HTTP** وصل می‌شوند. دروازه دسترسی هر سرویس را جداگانه بررسی می‌کند و در صورت قطعی، سراغ مسیر بعدی در فهرست شما می‌رود.

**[در شبیه‌ساز، WARP را خاموش کنید و تغییر مسیر را ببینید ←](https://ronhayes.github.io/DARVAZEH/#features)**

## نصب سریع

روی سرور **Ubuntu یا Debian** با معماری **amd64**، سرویس `systemd` و دسترسی `sudo` اجرا کنید. پیش از اجرا می‌توانید [نصب‌کننده](install.sh) را بررسی کنید.

</div>

```bash
curl -fsSL https://raw.githubusercontent.com/ronhayes/DARVAZEH/main/install.sh -o install.sh &&
sudo bash install.sh
```

<div dir="rtl">

نصب‌کننده فایل اجرایی را از GitHub Releases می‌گیرد و SHA256 آن را بررسی می‌کند. در پایان، نشانی پنل، نام کاربری، رمز اولیه و پورت پروکسی در ترمینال نمایش داده می‌شوند.

1. **وارد پنل شوید.** در نشانی HTTPS، فقط `127.0.0.1` را با IP سرور جایگزین کنید. شمارهٔ پورت و مسیر تصادفی انتهای نشانی را نگه دارید.
2. **دسترسی را امن کنید.** پورت مدیریت را در فایروال به IP خودتان محدود کنید. گواهی اولیه خودامضاست؛ [اثر انگشت گواهی را بررسی کنید](https://ronhayes.github.io/DARVAZEH/#first) و سپس رمز اولیه را تغییر دهید.
3. **اولین مسیر را بسازید.** در «آزمون مسیرها» نام سرویس را انتخاب کنید، خروجی‌ها را به ترتیب دلخواه بچینید و ذخیره کنید.
4. **برنامه را وصل کنید.** از بخش «اتصال» نشانی پروکسی را بردارید. پورت پروکسی با پورت ورود به پنل فرق دارد.

**نصب تازه فقط سه گذرگاه دارد:** WARP، IPv4 و IPv6. پورت پروکسی در حالت پیش‌فرض فقط روی خود سرور در دسترس است. برای استفاده روی دستگاهی دیگر [راهنمای تونل SSH](https://ronhayes.github.io/DARVAZEH/#connect) را ببینید.

## یک نگاه به پنل «دیوان شاهی»

| بخش | چه کاری انجام می‌دهید؟ |
|:---|:---|
| **دروازه‌خانه** | روی نقشه، نشان هر گذرگاه را انتخاب کنید و کشور، آخرین IP اندازه‌گیری‌شده، پینگ و سرویس‌های آن را ببینید. |
| **سرویس‌ها** | سایت دلخواه اضافه کنید، دامنه‌های ورود و API را کنار هم قرار دهید و پاسخ واقعی سایت را بررسی کنید. |
| **آزمون مسیرها** | نتیجهٔ دسترسی هر سایت را روی خروجی‌های مختلف مقایسه کنید؛ محدودیت کشور، کپچا و خطای اتصال جدا نمایش داده می‌شوند. |
| **اتصال** | چند پروکسی با پورت، رمز و مسیر مستقل بسازید یا خروجی و قانون آمادهٔ Xray را کپی کنید. |
| **روتینگ** | قوانین را مرتب کنید، اثر پیش‌نویس را پیش از ذخیره ببینید و مصرف هر قانون را بررسی کنید. |
| **دفتر وقایع** | زمان و دلیل تغییر مسیر، قطعی گذرگاه یا تعویض IP را دنبال کنید. |
| **تنظیمات** | فاصلهٔ آزمون‌ها، ترجیح کشور قبلی، تعویض خودکار WARP، امنیت پنل و به‌روزرسانی را تنظیم کنید. |

## هر سرویس، مسیر خودش

</div>

<p align="center">
  <img src="assets/static/brands/chatgpt.svg" width="32" alt="ChatGPT">　
  <img src="assets/static/brands/claude.svg" width="32" alt="Claude">　
  <img src="assets/static/brands/gemini.svg" width="32" alt="Gemini">　
  <img src="assets/static/brands/copilot.svg" width="32" alt="Copilot">　
  <img src="assets/static/brands/perplexity.svg" width="32" alt="Perplexity">　
  <img src="assets/static/brands/grok.svg" width="32" alt="Grok">　
  <img src="assets/static/brands/youtube.svg" width="32" alt="YouTube">　
  <img src="assets/static/brands/instagram.svg" width="32" alt="Instagram">
</p>

<div dir="rtl">

برای ChatGPT، Claude، Gemini، Copilot، Perplexity، Grok، YouTube و Instagram تعریف آماده وجود دارد. برای سایت‌های دیگر، «افزودن سرویس» را بزنید و دامنه‌ها را وارد کنید.

| روش انتخاب | رفتار دروازه |
|:---|:---|
| **خودکار** | تا وقتی مسیر فعلی جواب می‌دهد آن را نگه می‌دارد. هنگام جابه‌جایی می‌تواند کشور قبلی را در اولویت بگذارد. |
| **ثابت** | سرویس فقط از یک گذرگاه عبور می‌کند. اگر آن گذرگاه قطع شود، اتصال رد می‌شود. |
| **اولویت‌بندی** | اولین گذرگاه سالم از فهرست شما انتخاب می‌شود. پس از بازیابی و آزمون موفق، مسیر با اولویت بالاتر برمی‌گردد. |

اگر همهٔ خروجی‌های فهرست اولویت قطع شوند، دروازه اتصال را مسدود می‌کند تا ترافیک از مسیر دیگری خارج نشود. تغییر انتخاب می‌تواند اتصال‌های باز همان سرویس را ببندد تا برنامه با مسیر تازه وصل شود.

## گذرگاه‌ها

| نوع | روش راه‌اندازی |
|:---|:---|
| **WARP** | داخلی؛ بدون ساخت رابط شبکه یا تغییر مسیر پیش‌فرض سیستم |
| **IPv4 و IPv6** | مستقیم از آدرس‌های سرور؛ هر خانوادهٔ IP به‌صورت مستقل |
| **سایفون** | نصب اختیاری کلاینت Psiphon Labs روی Linux amd64 و انتخاب کشور |
| **Opera** | فعال‌سازی داخلی بدون دانلود برنامهٔ جانبی؛ اروپا، آسیا یا آمریکا |
| **Hola** | نصب اختیاری ابزار غیررسمی [hola-proxy](https://github.com/snawoot-proxies-forks/hola-proxy) و انتخاب کشور |
| **SSH** | اتصال به سرور شخصی با نام کاربری و رمز یا کلید خصوصی |
| **SOCKS5 و HTTP** | اتصال به پروکسی بالادستی با نشانی، پورت و در صورت نیاز اطلاعات ورود |

در «گشایش گذرگاه»، ابتدا افزونهٔ دلخواه را نصب یا فعال کنید. سپس نام و منطقه را انتخاب کنید و «افزودن» را بزنید. نصب افزونه به‌تنهایی مسیر جدیدی نمی‌سازد. دسترسی به سرویس‌های جانبی تابع وضعیت و شرایط ارائه‌دهنده است.

## روتینگ؛ قبل از ذخیره، نتیجه را ببینید

برای نمونه، اگر می‌خواهید فقط ترافیک وب امن یک دامنه از WARP بگذرد:

1. پورت ورودی را انتخاب کنید و در «قوانین مسیر» یک قانون تازه بسازید.
2. دامنه را `example.com`، شبکه را `TCP`، پورت را `443` و خروجی را `WARP` قرار دهید.
3. در «آزمایش مسیر»، همان مقصد را وارد کنید. مسیر فعلی و پیشنهادی، دلیل انتخاب و IP مقصد را مقایسه کنید.
4. اگر نتیجه درست بود، «اعمال تغییرات» را بزنید. برای بررسی چند سایت، آزمایش گروهی تا **۳۰ مقصد** را می‌پذیرد.

پیش‌نمایش تصمیم مسیریابی را با DNS ذخیره‌شده نشان می‌دهد. برای اطمینان از پاسخ خود سایت، اتصال واقعی را هم آزمایش کنید.

<details>
<summary><b>ترتیب اجرای قوانین و امکانات پیشرفته</b></summary>

- حفاظت شبکهٔ داخلی ابتدا بررسی می‌شود. پورت ثابت قوانین عادی را اجرا نمی‌کند؛ تعارض آن با اولویت سرویس می‌تواند به مسدود شدن اتصال منجر شود.
- روی پورت مسیریابی‌شده، اولین قانون منطبق ملاک است. اگر مسدودکننده باشد، اتصال رد می‌شود. در غیر این صورت، اولویت یا انتخاب ثابت سرویس بر قانون عادی مقدم است.
- سپس قانون دستی عادی، مسیر خودکار سرویس، دستهٔ منطبق و مسیر پیش‌فرض بررسی می‌شوند.
- دامنه، عبارت منظم، IP، محدودهٔ CIDR، بازهٔ پورت، TCP، UDP و دست‌دهی BitTorrent را می‌توان در قوانین به کار برد.
- قوانین را جست‌وجو، تکثیر، جابه‌جا یا گروهی مدیریت کنید. ورود و خروج JSON برای قوانین دستی هر پورت در دسترس است.
- DNS ایران و DNS عمومی را جدا تنظیم کنید. فهرست‌های GeoIP و GeoSite برای مسیریابی جغرافیایی و استفاده در Xray در دسترس‌اند.
- آمار هر قانون، تعداد اتصال‌ها و حجم عبوری از زمان شروع برنامه را نشان می‌دهد.

[راهنمای کامل روتینگ](https://ronhayes.github.io/DARVAZEH/#routing) · [DNS و جغرافیا](https://ronhayes.github.io/DARVAZEH/#dns)

</details>

## اتصال به برنامه‌ها

برای بررسی روی خود سرور، `PORT` را با پورت پروکسی نمایش‌داده‌شده در پنل عوض کنید:

</div>

```bash
curl --max-time 15 -I --proxy socks5h://127.0.0.1:PORT https://example.com
curl --max-time 15 -I --proxy http://127.0.0.1:PORT https://example.com
```

<div dir="rtl">

با `socks5h` نام دامنه به دروازه می‌رسد و قوانین دامنه قابل اجرا هستند. انتقال UDP از طریق SOCKS5 فقط روی مسیر مستقیم، IPv4، IPv6 و WARP پشتیبانی می‌شود.

<details>
<summary><b>اتصال به 3x-ui و Xray</b></summary>

1. از تنظیمات فعلی Xray پشتیبان بگیرید. در پنل دروازه «اتصال ← Xray و 3x-ui» را باز کنید.
2. خروجی آماده را در `outbounds` اضافه کنید و خروجی پیش‌فرض را در جای خود نگه دارید.
3. قانون دامنه‌ها را در `routing.rules` بعد از قوانین حفاظتی و API و پیش از قوانین عمومی قرار دهید.
4. اگر ورودی فقط IP دریافت می‌کند، تنظیم Sniffing برای HTTP و TLS را بررسی کنید.
5. تنظیمات را اعتبارسنجی و ذخیره کنید و Xray را دوباره راه‌اندازی کنید.

ابزار «ادغام تنظیمات Xray» هم می‌تواند JSON کامل را در مرورگر پنل پردازش کند. خروجی ممکن است شامل رمز پروکسی باشد؛ آن را عمومی نکنید.

[راهنمای مرحله‌به‌مرحله](https://ronhayes.github.io/DARVAZEH/#xray)

</details>

## مدیریت و نگهداری

| دستور | کاربرد |
|:---|:---|
| `sudo darvazeh` | منوی تعاملی |
| `darvazeh version` | نمایش نسخه |
| `sudo darvazeh info` | نشانی پنل و پورت پروکسی |
| `sudo darvazeh status` | وضعیت سرویس‌ها و گذرگاه‌ها |
| `sudo darvazeh logs` | گزارش زنده؛ خروج با Ctrl+C |
| `sudo darvazeh password` | ساخت رمز تازه و راه‌اندازی مجدد |
| `sudo darvazeh restart` | راه‌اندازی مجدد سرویس |
| `sudo darvazeh stop` | توقف سرویس |
| `sudo darvazeh start` | شروع سرویس |

برای ارتقا، از «تنظیمات ← به‌روزرسانی» استفاده کنید یا دستور نصب را دوباره اجرا کنید. تنظیمات موجود حفظ می‌شوند. پیش از ارتقا از `/etc/darvazeh` پشتیبان بگیرید؛ این پوشه حاوی اطلاعات محرمانه است.

### ساخت نسخهٔ ۱.۱.۰ از سورس

به Git، بستهٔ `build-essential`، ابزار Cargo و نسخهٔ پایدار و به‌روز Rust نیاز دارید.

</div>

```bash
git clone --depth 1 --branch v1.1.2 https://github.com/ronhayes/DARVAZEH.git &&
cd DARVAZEH &&
DARVAZEH_VERSION=v1.1.2 cargo build --release --locked &&
sudo bash install.sh --binary ./target/release/darvazeh
```

<div dir="rtl">

**راهنمای بیشتر:** [امنیت پنل](https://ronhayes.github.io/DARVAZEH/#settings) · [پشتیبان‌گیری و بازیابی](https://ronhayes.github.io/DARVAZEH/#upgrade) · [رفع خطا](https://ronhayes.github.io/DARVAZEH/#faq) · [حذف کامل](https://ronhayes.github.io/DARVAZEH/#remove)

برای [گزارش مشکل](https://github.com/ronhayes/DARVAZEH/issues)، نسخه، معماری سرور و مراحل بازتولید را بنویسید. رمز، کلید خصوصی، نشانی اختصاصی پنل و فایل تنظیمات را از گزارش حذف کنید.

</div>

<p align="center"><img src="assets/static/ornament.svg" width="54" alt=""></p>
<p align="center" dir="rtl"><sub>بر پایهٔ NeoExit 1.1.0 از NeoAurora با <a href="LICENSE">مجوز MIT</a> · <a href="licenses">مجوز داده‌ها و قلم‌ها</a> · <a href="assets/static/brands/NOTICE.txt">نشان‌های تجاری</a></sub></p>
