#!/usr/bin/env python3
"""A stand-in for boltd (org.freedesktop.bolt), for tools/test-docks.sh: one dock waiting to be let
in at the start, a second one plugged when the file $FAKE_BOLT_PLUG appears."""
import os

from gi.repository import Gio, GLib

XML = """<node>
<interface name="org.freedesktop.bolt1.Manager">
  <method name="ListDevices"><arg type="ao" direction="out"/></method>
  <method name="EnrollDevice"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/>
    <arg type="o" direction="out"/></method>
  <signal name="DeviceAdded"><arg type="o"/></signal>
</interface>
<interface name="org.freedesktop.bolt1.Device">
  <method name="Authorize"><arg type="s" direction="in"/></method>
  <property name="Uid" type="s" access="read"/><property name="Name" type="s" access="read"/>
  <property name="Vendor" type="s" access="read"/><property name="Type" type="s" access="read"/>
  <property name="Status" type="s" access="read"/><property name="Stored" type="b" access="read"/>
</interface>
</node>"""
node = Gio.DBusNodeInfo.new_for_xml(XML)
MGR, DEV = node.interfaces
devices = {}  # path -> props
plug = os.environ.get("FAKE_BOLT_PLUG", "")
log = open(os.environ.get("FAKE_BOLT_LOG", "/dev/null"), "a", buffering=1)
conn = None


def add(n, uid, vendor, name, kind="peripheral"):
    path = f"/org/freedesktop/bolt/devices/{n}"
    devices[path] = {"Uid": uid, "Name": name, "Vendor": vendor, "Type": kind, "Status": "connected", "Stored": False}
    conn.register_object(path, DEV, on_dev, on_prop, None)
    return path


def on_mgr(c, sender, path, iface, method, params, inv):
    if method == "ListDevices":
        inv.return_value(GLib.Variant("(ao)", (list(devices),)))
    elif method == "EnrollDevice":
        uid, policy, flags = params.unpack()
        log.write(f"enroll {uid} {policy}\n")
        for p, d in devices.items():
            if d["Uid"] == uid:
                d.update(Status="authorized", Stored=True)
                inv.return_value(GLib.Variant("(o)", (p,)))
                return
        inv.return_dbus_error("org.freedesktop.bolt.Error", "no such device")


def on_dev(c, sender, path, iface, method, params, inv):
    log.write(f"authorize {devices[path]['Uid']}\n")
    devices[path]["Status"] = "authorized"
    inv.return_value(None)


def on_prop(c, sender, path, iface, name):
    v = devices[path][name]
    return GLib.Variant("b" if isinstance(v, bool) else "s", v)


def watch_plug():
    if plug and os.path.exists(plug):
        os.remove(plug)
        p = add(2, "uid-lenovo", "Lenovo", "Lenovo ThinkPad Dock")
        conn.emit_signal(None, "/org/freedesktop/bolt", "org.freedesktop.bolt1.Manager", "DeviceAdded", GLib.Variant("(o)", (p,)))
    return True


def got_bus(c, name):
    global conn
    conn = c
    c.register_object("/org/freedesktop/bolt", MGR, on_mgr, None, None)
    add(0, "uid-host", "Intel", "Host controller", "host")  # (the laptop itself: never touched)
    add(1, "uid-dell", "Dell", "WD19TB")
    GLib.timeout_add(100, watch_plug)


Gio.bus_own_name(Gio.BusType.SYSTEM, "org.freedesktop.bolt", Gio.BusNameOwnerFlags.NONE, got_bus, None, lambda *a: loop.quit())
loop = GLib.MainLoop()
loop.run()
