#!/usr/bin/env bash
# The login screen follows the driver's theme: pkexec tools/install-greeter-look.sh   (--undo takes it away)
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run as root (pkexec $0)" >&2; exit 1; }
SRC="$(cd "$(dirname "$0")" && pwd)"
U=/etc/systemd/system
if [ "${1:-}" = --undo ]; then
    systemctl disable --now glyde-greeter-look.path glyde-greeter-look.service 2>/dev/null || true
    rm -f $U/glyde-greeter-look.service $U/glyde-greeter-look.path /usr/local/bin/glyde-greeter-look
    [ -f /etc/glyde/greeter/glyde/glyde.conf.before-look ] && mv /etc/glyde/greeter/glyde/glyde.conf.before-look /etc/glyde/greeter/glyde/glyde.conf
    systemctl daemon-reload; echo "login screen look: taken away"; exit 0
fi
[ -f /etc/glyde/greeter/glyde/glyde.conf.before-look ] || cp /etc/glyde/greeter/glyde/glyde.conf /etc/glyde/greeter/glyde/glyde.conf.before-look
install -m 755 "$SRC/glyde-greeter-look" /usr/local/bin/glyde-greeter-look
cat > $U/glyde-greeter-look.service <<'E'
[Unit]
Description=Glyde: the login screen wears the driver's theme
Before=greetd.service
# (Glyde saves its settings several times in a row: never give up on it)
StartLimitIntervalSec=0

[Service]
Type=oneshot
# a picture chosen writes the file more than once: copy only when it has settled
ExecStartPre=/bin/sleep 2
ExecStart=/usr/local/bin/glyde-greeter-look

[Install]
WantedBy=multi-user.target
E
{ echo "[Unit]"; echo "Description=Glyde: a driver's theme changed"; echo; echo "[Path]"; echo "TriggerLimitIntervalSec=0"
  for h in /home/*/; do echo "PathChanged=${h}.config/glyde/glyde.conf"; done
  echo; echo "[Install]"; echo "WantedBy=multi-user.target"; } > $U/glyde-greeter-look.path
systemctl daemon-reload
systemctl reset-failed glyde-greeter-look.service glyde-greeter-look.path 2>/dev/null || true
systemctl enable glyde-greeter-look.service glyde-greeter-look.path
systemctl start glyde-greeter-look.service glyde-greeter-look.path
echo "login screen look: on"; grep -E '^(theme|theme_road|theme_photo|photo_)' /etc/glyde/greeter/glyde/glyde.conf
