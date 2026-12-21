#!/usr/bin/env bash
# DARVAZEH installer for Ubuntu / Debian.
#
#   sudo bash install.sh --binary ./darvazeh
#
# Options (after "bash -s --" when piping):
#   --version vX.Y.Z  install a specific release (default: latest)
#   --binary PATH     install from a binary you already downloaded
#   --uninstall       remove DARVAZEH and its settings
#
# Running it again upgrades DARVAZEH and keeps the settings and password.
set -euo pipefail

REPO="${DARVAZEH_REPO:-ronhayes/DARVAZEH}"
VERSION="latest" BINARY="" UNINSTALL=0

while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="$2"; shift ;;
    --binary) BINARY="$2"; shift ;;
    --uninstall) UNINSTALL=1 ;;
    -h|--help) sed -n '2,12p' "$0" 2>/dev/null || true; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

c_ok=$'\033[38;5;78m' c_dim=$'\033[2m' c_acc=$'\033[38;5;36m' c_err=$'\033[38;5;203m' c_0=$'\033[0m'
step() { printf '%s›%s %s\n' "$c_acc" "$c_0" "$*"; }
ok()   { printf '%s✓%s %s\n' "$c_ok" "$c_0" "$*"; }
die()  { printf '%s✗ %s%s\n' "$c_err" "$*" "$c_0" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "run as root: sudo bash install.sh --binary ./darvazeh"
[ "$(uname -s)" = "Linux" ] || die "DARVAZEH runs on Linux"

if [ "$UNINSTALL" = 1 ]; then
  systemctl disable --now darvazeh 2>/dev/null || true
  rm -f /etc/systemd/system/darvazeh.service /usr/local/bin/darvazeh
  rm -rf /etc/darvazeh /run/darvazeh
  systemctl daemon-reload
  ok "DARVAZEH removed"
  exit 0
fi

case "$(uname -m)" in
  x86_64|amd64) ARCH=amd64 ;;
  aarch64|arm64) ARCH=arm64 ;;
  *) die "unsupported CPU $(uname -m) (amd64 and arm64 only)" ;;
esac
NAME="darvazeh-linux-$ARCH"
[[ "$REPO" =~ ^[A-Za-z0-9_-]+/[A-Za-z0-9_-][A-Za-z0-9_.-]*$ ]] || die "invalid repository"
umask 077
TMP=$(mktemp -d)
STAGE=""
trap 'rm -rf "$TMP"; if [ -n "$STAGE" ]; then rm -f "$STAGE"; fi' EXIT

printf '\n%s◆ DARVAZEH%s %sinstaller%s\n\n' "$c_acc" "$c_0" "$c_dim" "$c_0"

if [ -n "$BINARY" ]; then
  step "using local binary $BINARY"
  cp "$BINARY" "$TMP/$NAME"
else
  if [ "$VERSION" = "latest" ]; then
    BASE="https://github.com/$REPO/releases/latest/download"
  else
    BASE="https://github.com/$REPO/releases/download/$VERSION"
  fi
  command -v curl >/dev/null || { apt-get update -qq && apt-get install -y -qq curl >/dev/null; }
  step "downloading $NAME ($VERSION)"
  curl -fL --retry 2 --connect-timeout 15 --progress-bar "$BASE/$NAME" -o "$TMP/$NAME" || die "download failed: $BASE/$NAME"
  if curl -fsSL "$BASE/SHA256SUMS" -o "$TMP/SHA256SUMS" 2>/dev/null; then
    (cd "$TMP" && grep -E "^[a-f0-9]{64}  $NAME\$" SHA256SUMS | sha256sum -c --quiet -) || die "checksum mismatch"
    ok "checksum verified"
  else
    die "release checksums unavailable"
  fi
fi

STAGE=$(mktemp /usr/local/bin/.darvazeh.XXXXXXXX)
install -m 0755 "$TMP/$NAME" "$STAGE"
INSTALLED_VERSION=$("$STAGE" version) || die "cannot execute the downloaded binary"
mv -f "$STAGE" /usr/local/bin/darvazeh
STAGE=""
ok "installed $INSTALLED_VERSION"

FIRST=0
if [ ! -f /etc/darvazeh/config.json ]; then
  FIRST=1
  /usr/local/bin/darvazeh init > "$TMP/login.txt"
fi

cat > /etc/systemd/system/darvazeh.service <<'EOF'
[Unit]
Description=DARVAZEH | دروازه — مدیریت مستقل مسیر خروجی و ترافیک شبکه
After=network-online.target
Wants=network-online.target

[Service]
EnvironmentFile=-/etc/darvazeh/release.env
ExecStart=/usr/local/bin/darvazeh run
Restart=always
RestartSec=3
UMask=0077
NoNewPrivileges=yes
LimitCORE=0
ProtectKernelModules=yes
ProtectKernelTunables=yes
ProtectControlGroups=yes
RestrictRealtime=yes
LockPersonality=yes
LimitNOFILE=1048576
RuntimeDirectory=darvazeh
RuntimeDirectoryMode=0755

[Install]
WantedBy=multi-user.target
EOF
chmod 0644 /etc/systemd/system/darvazeh.service
if [ ! -f /etc/darvazeh/release.env ] || [ -n "${DARVAZEH_REPO:-}" ]; then
  printf 'DARVAZEH_REPO=%s\n' "$REPO" > /etc/darvazeh/release.env
fi
systemctl daemon-reload
systemctl enable darvazeh >/dev/null 2>&1
systemctl restart darvazeh
systemctl is-active --quiet darvazeh || die "service did not start; check journalctl -u darvazeh"
ok "service running"

# Older releases always print loopback. Rewrite only the HTTPS panel URL,
# preserving the configured proxy listener and all credential lines.
panel_ipv4() {
  local candidate ssh_ip
  read -r _ _ ssh_ip _ <<< "${SSH_CONNECTION:-}"
  for candidate in "${DARVAZEH_PANEL_IP:-}" "$ssh_ip" \
    "$(ip -4 route get 192.0.2.1 2>/dev/null | awk '{for(i=1;i<NF;i++) if($i=="src"){print $(i+1);exit}}' || true)"; do
    [[ $candidate =~ ^([1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})$ ]] || continue
    (( BASH_REMATCH[1] < 224 && BASH_REMATCH[1] != 127 && BASH_REMATCH[2] < 256 &&
       BASH_REMATCH[3] < 256 && BASH_REMATCH[4] < 256 )) || continue
    [[ $candidate != 169.254.* ]] || continue
    printf '%s' "$candidate"
    return
  done
  printf '127.0.0.1'
}

if [ "$FIRST" = 0 ]; then
  /usr/local/bin/darvazeh info > "$TMP/login.txt"
fi
{
  IFS= read -r url
  if [[ $url == https://127.0.0.1:* ]]; then
    url="https://$(panel_ipv4):${url#https://127.0.0.1:}"
  fi
  printf '%s\n' "$url"
  cat
} < "$TMP/login.txt"
if [[ $url == https://127.0.0.1:* ]]; then
  printf 'Server IPv4 unavailable. Replace 127.0.0.1 with the server address for remote access.\n'
fi
if [ "$FIRST" = 1 ]; then
  printf 'The HTTPS certificate is self-signed. Behind NAT, use your public IP and forwarded panel port.\n'
  printf '%sThe password is shown only now. Forgot it? Run: darvazeh password%s\n\n' "$c_dim" "$c_0"
else
  printf '%sSettings and password kept.%s\n\n' "$c_dim" "$c_0"
fi
exit 0
