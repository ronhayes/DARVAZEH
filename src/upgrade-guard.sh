#!/bin/bash
# Runs in a separate transient systemd unit so it survives a failed restart.
set -euo pipefail
umask 077
cd /etc/darvazeh/recovery
tag=$1
stage=$2
bin=/usr/local/bin/darvazeh
[[ $stage =~ ^/usr/local/bin/\.darvazeh-[a-zA-Z0-9]+$ && -x $stage ]]
[[ -x previous && -s config.json ]]
mark() {
    printf '%s %s\n' "$tag" "$1" > status.new
    mv -f status.new status
}
healthy() {
    local wanted=$1 count=0 pid="" current response
    for _ in {1..15}; do
        current=$(systemctl show darvazeh.service -p MainPID --value) || current=0
        if [[ $current != 0 && -n $current ]] &&
           response=$(curl -q --noproxy '*' -fsS --max-time 1 --unix-socket /run/darvazeh/api.sock http://localhost/v1/status 2>/dev/null) &&
           [[ $response == *"\"version\":\"$wanted\""* ]]; then
            if [[ $pid != "$current" ]]; then count=0; pid=$current; fi
            count=$((count+1))
            if ((count >= 4)); then return 0; fi
        else
            count=0
        fi
        sleep 1
    done
    return 1
}
restore() {
    trap - ERR
    mark restoring || true
    systemctl stop darvazeh.service || true
    local tmp
    tmp=$(mktemp /usr/local/bin/.restore.XXXXXXXX)
    install -m 0755 previous "$tmp"
    mv -f "$tmp" "$bin"
    for f in config.json panel.crt panel.key release.env; do
        if [[ -f $f ]]; then
            install -m 0600 "$f" "../.$f.restore"
            mv -f "../.$f.restore" "../$f"
        fi
    done
    systemctl reset-failed darvazeh.service || true
    if systemctl start darvazeh.service && healthy "$(./previous version)"; then
        mark restored
    else
        mark failed
        exit 1
    fi
}
mark checking
trap 'restore; exit 1' ERR
mv -f "$stage" "$bin"
systemctl restart darvazeh.service
healthy "$tag"
trap - ERR
mark ready
