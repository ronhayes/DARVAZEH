<p align="center"><a href="README.md">فارسی</a> · <strong>English</strong></p>
<p align="center"><img src="assets/static/shahrah.svg" width="680" alt="A caravan passing through the gate at sunrise"></p>

> **Known limitations:** Telegram alert delivery and aggregation are not
> guaranteed during network outages, queue saturation, or restarts. Separate
> recovery-key backups and observed-route reporting are not production-ready.

# DARVAZEH

**One proxy address, a different route for each service.** DARVAZEH runs on your Linux server and checks which exits can reach each site. For example, you can route ChatGPT through WARP, keep IPv6 as its backup and leave other traffic on the server’s usual route.

[English guide](https://ronhayes.github.io/DARVAZEH/en.html#guide) · [Releases](https://github.com/ronhayes/DARVAZEH/releases/latest) · [Issues](https://github.com/ronhayes/DARVAZEH/issues)

## Install

Use Ubuntu or Debian on **Linux amd64** with `systemd` and `sudo`. Review [install.sh](install.sh) before running it.

```bash
curl -fsSL https://raw.githubusercontent.com/ronhayes/DARVAZEH/main/install.sh -o install.sh &&
sudo bash install.sh
```

The installer checks the release binary against SHA256SUMS, starts the service and prints the panel URL, username, initial password and proxy port.

1. Restrict the panel port to your IP in the firewall. The installer shows the server-side SSH IPv4 address or the default route’s source address. If it shows `127.0.0.1` or the server is behind NAT, use the reachable IP and forwarded port. Keep the random path. To override the displayed IP, substitute your IPv4 in `sudo DARVAZEH_PANEL_IP=YOUR_IPV4 bash install.sh`.
2. Verify the self-signed certificate over trusted SSH before accepting it:
   ```bash
   sudo openssl x509 -in /etc/darvazeh/panel.crt -noout -fingerprint -sha256
   ```
3. Change the initial password under Settings → Panel security. Use the language button to switch between English and Persian on builds that include it.
4. Choose a service in Route tests, order its exits and save. Use the **proxy** port from Connect in your application.

## Routes and exits

A fresh install has WARP and the server’s IPv4 and IPv6 exits. Built-in WARP leaves the system default route alone. Other options require explicit setup: Psiphon, Opera, [hola-proxy](https://github.com/snawoot-proxies-forks/hola-proxy), SSH, SOCKS5 and HTTP CONNECT. Enable or install a provider first, then add the exit. Availability depends on the provider.

For [Proton](https://github.com/IzumiRain/xProton) or [Hide](https://github.com/icubaby/HideRoute), choose **Install** in the HTTPS panel, select a country and sign in. Linux with Python 3, tar and gzip is required. DARVAZEH verifies the package SHA256 and saves WireGuard keys after verifying the exit IP and country. It keeps one encrypted session per provider on the server, separate from configuration backups. Passwords and one-time codes are not saved. Additional locations reuse this session subject to account limits. Use **Sign in again** after an upgrade from a version without saved sessions, a panel key change or session expiry. **Forget saved session** removes local login tokens and leaves existing tunnels intact.

| Mode | How it works |
| --- | --- |
| Automatic | Keeps a working route and can prefer the previous country when switching. |
| Pinned | Uses one selected exit. |
| Priority list | Uses the first healthy listed exit and returns to higher priorities after a successful check. Blocks matching connections if none are healthy. |

ChatGPT, Claude, Gemini, Copilot, Perplexity, Grok, YouTube and Instagram have presets. Add other services with their login and API domains. Only traffic sent to the proxy is covered. Use `socks5h` so the proxy receives the hostname.

```bash
curl --max-time 15 -I --proxy socks5h://127.0.0.1:PORT https://example.com
curl --max-time 15 -I --proxy http://127.0.0.1:PORT https://example.com
```

Replace `PORT` with the proxy port. It listens locally by default. For remote access use a private network or an SSH tunnel. SOCKS5 UDP is supported on direct, IPv4, IPv6 and WARP paths.

## Panel guide

- **Dashboard and Events:** check exit IPs, country, latency, service availability and reasons for changes.
- **Live monitoring:** inspect CPU, memory, disk, traffic history and active connections on supported builds.
- **Routing:** choose the incoming port, add `example.com`, TCP, port `443`, target WARP. Compare the draft with the saved route before applying it. Batch tests accept up to 30 destinations. Test the actual site separately.
- **Rule order:** private network protection comes first. A fixed listener skips ordinary rules and can conflict with service priorities. On routed ports the first matching block rule takes effect if it is the first match. Otherwise service priorities and pins precede ordinary manual rules, automatic service routes, categories and the default route.
- **Advanced rules:** filter by domain, regex, IP, CIDR, port range, TCP, UDP or BitTorrent handshake. Import and export JSON, inspect per-rule traffic and configure DNS, GeoIP and GeoSite.
- **Xray / 3x-ui:** back up Xray, add the generated outbound without replacing the default, and put the domain rule after API and protection rules but before general rules. Check HTTP/TLS sniffing if the inbound receives only IPs. Validate and restart Xray. Generated JSON may contain credentials.

### Version 1.2.0

- **Lanes:** assign an inbound port, access policy and quota per lane. Select the port card under Routing. Gaming only blocks destinations outside the allowlist. Iranian routes require a verified Iranian exit.
- **Settings → Telegram:** save a dedicated bot token and private chat ID, enable private administration and select **Check bot connection**. Enter a user’s numeric ID and role, select **Pair bot**, then **Copy command**. The account owner must send the command in the bot’s private chat within two minutes. Approved roles survive restarts. Pair again after changing the token, notification recipient or panel password. Pending changes and pairing codes are never restored.
- **Telegram backups:** pair the private notification recipient as an administrator. Store the separate passphrase outside Telegram. Set the interval to 1–720 hours or zero to disable. Delivery is off by default and survives restarts once enabled. Changing the panel password or username disables the schedule.
- **Security:** change your panel password after upgrading to switch to PBKDF2-SHA256. Existing credentials remain valid until changed. Logout revokes the current server session. Restarting the service requires a new login. Rerun the installer to apply the new systemd restrictions.

### Routes and tunnels

- Automatic and priority routes close a tunnel after eight seconds without an initial reply following the last write. Reconnect from the client. DARVAZEH never replays relayed data. See **Routing → Service routes** for the last response and exit.
- Choose **Add exit → Manual → WireGuard** and import a personal single-peer `.conf`. For Proton, choose a server and download the file in your [official account](https://account.protonvpn.com/downloads). Scripts are rejected. Protect the private key and JSON backups. To restrict a service to a tunnel, put only that exit in its priority list.
- Select **View and edit file** on the WireGuard card. Leave `********` unchanged to keep the stored private and preshared keys. Edit the endpoint, DNS or other fields, or select a replacement file, then save.
- If the peer does not respond, check whether the profile is still valid, verify the endpoint and UDP port, and check for another device using the same key. Request a fresh profile from the provider if needed. Keep the file and private key out of issue reports.
- Domains routed to WireGuard before resolution use in-tunnel DNS. Use `socks5h`, domain rules and a numeric endpoint to avoid external resolution. IP rules may apply after DNS. The optional Quad9 and Cloudflare Security presets change public DNS only when saved.
- In **Settings → SSL certificate**, choose domain or public IP and test ownership first. The service must be able to bind public TCP 80. Install OpenSSL and Certbot (5.4+ with `--ip-address` and `shortlived` support for IP certificates). The administrator can override `/usr/bin/certbot` with an absolute `DARVAZEH_CERTBOT` path. Renewal checks run every six hours during the last three days for IPs or thirty days for domains. If the browser warns, check the address, validity dates and certificate chain before signing in. Back up the data directory separately. JSON backups exclude ACME files.
- Browsers fetch service logos from official hosts without sending the panel URL. Those hosts see the browser IP. Failed requests fall back to initials.

## Administration

| Command | Action |
| --- | --- |
| `sudo darvazeh` | Interactive menu |
| `darvazeh version` | Installed version |
| `sudo darvazeh info` | Panel URL and proxy port |
| `sudo darvazeh status` | JSON status |
| `sudo darvazeh logs` | Follow logs; Ctrl+C exits |
| `sudo darvazeh password` | Generate a password and restart |
| `sudo darvazeh start` / `stop` / `restart` | Control the service |

Back up `/etc/darvazeh` securely before upgrading. Use Settings → Updates or rerun the installer. Keep passwords, private keys, panel URLs and configuration files out of bug reports.

### Build from source

Install Git, `build-essential` and a current stable Rust toolchain with Cargo.

```bash
git clone --depth 1 --branch v1.2.1 https://github.com/ronhayes/DARVAZEH.git &&
cd DARVAZEH &&
DARVAZEH_VERSION=v1.2.1 cargo build --release --locked &&
sudo bash install.sh --binary ./target/release/darvazeh
```

Based on NeoExit 1.1.0 by NeoAurora. [MIT license](LICENSE) · [Data and font licenses](licenses) · [Dependency notices](licenses/THIRD-PARTY-NOTICES.txt) · [Brand notices](assets/static/brands/NOTICE.txt)
