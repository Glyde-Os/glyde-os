#!/usr/bin/env bash
# Glyde's dock handling (compositor/src/docks.rs) against a stand-in for boltd, on a bus of its own:
# the real system bus and any real dock are never touched.   tools/test-docks.sh
set -euo pipefail
SRC="$(cd "$(dirname "$0")/.." && pwd)"
W=$(mktemp -d); trap 'kill $(cat "$W/pid" 2>/dev/null) 2>/dev/null; rm -rf "$W"' EXIT
mkdir -p "$W/services"
printf '[D-BUS Service]\nName=org.freedesktop.bolt\nExec=/usr/bin/python3 -I %s\n' "$SRC/tools/fake-bolt.py" > "$W/services/org.freedesktop.bolt.service"
cat > "$W/bus.conf" <<EOF
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:path=$W/bus</listen><servicedir>$W/services</servicedir>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>
EOF
# (set before the bus starts: the stand-in it starts must find this bus, not the real one)
export FAKE_BOLT_PLUG="$W/plug" FAKE_BOLT_LOG="$W/log" DBUS_SYSTEM_BUS_ADDRESS="unix:path=$W/bus"
dbus-daemon --config-file="$W/bus.conf" --print-pid > "$W/pid" &
sleep 0.5
cd "$SRC/compositor"
cargo test --release -q docks::tests::with_fake_bolt -- --ignored --nocapture
echo "-- what the stand-in was asked:"; cat "$W/log"
