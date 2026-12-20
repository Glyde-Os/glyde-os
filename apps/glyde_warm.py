"""One Glyde app process, warm and waiting.

Most of an app's start is the same for all of them: Python, GTK, the styles, the first drawing.
This does that part ahead of time and waits without a window. glyde-open gives it an app to be; it
becomes that app (its own process, as always), and a fresh one is warmed up for the next.

  python3 glyde_warm.py [SECONDS TO WAIT FIRST]      the session starts it
"""
import fcntl
import os
import socket
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.realpath(__file__))
APPS = ("glyde-files", "glyde-notes", "glyde-music", "glyde-pictures", "glyde-store")
# what GTK has already read when the job comes: if one differs, the app must start by itself
FIXED = ("WAYLAND_DISPLAY", "DISPLAY", "HOME", "LANG", "LANGUAGE", "XDG_CONFIG_HOME", "XDG_CONFIG_DIRS", "XDG_DATA_HOME",
         "XDG_DATA_DIRS", "XDG_CACHE_HOME", "XDG_CURRENT_DESKTOP", "DBUS_SESSION_BUS_ADDRESS")
FIXED_KINDS = (b"LC_", b"GTK_", b"GDK_", b"GSK_", b"GIO_", b"ADW_", b"LD_", b"PYTHON", b"GST_", b"G_", b"MESA_", b"VK_")
BORN_ENV = dict(os.environb)


def fixed(env):
    return {k: v for k, v in env.items() if k.decode("ascii", "replace") in FIXED or k.startswith(FIXED_KINDS)}


def app_file(name):
    for d in (HERE, f"{HERE}/apps"):
        p = f"{d}/{name}/{name}"
        if os.path.isfile(p):
            return p
    return None


def stamp(paths):
    """Changed since? (the colours, or a newer Glyde)"""
    out = []
    for p in paths:
        try:
            s = os.stat(p)
            out.append((s.st_mtime_ns, s.st_size, s.st_ino))
        except OSError:
            out.append(None)
    return out


def next_one(wait):
    """The next warm process, with the surroundings this one was born with."""
    subprocess.run(["setsid", "--fork", sys.executable, os.path.realpath(__file__), str(wait)], env=BORN_ENV, cwd="/",
                   stdin=subprocess.DEVNULL, check=False)


def read_job(c):
    c.settimeout(1.0)
    data = b""
    while chunk := c.recv(65536):
        data += chunk
        if len(data) > 4 << 20:
            raise ValueError("too long")
    app, cwd, n, *rest = data.split(b"\0")
    n = int(n)
    env = dict(e.split(b"=", 1) for e in rest[:n])
    return os.fsdecode(app), cwd, env, [os.fsdecode(a) for a in rest[n:]]


def big_enough():
    """A waiting app costs memory: not on a small PC."""
    with open("/proc/meminfo") as f:
        return int(f.readline().split()[1]) >= 3_500_000


def main():
    run, screen = os.environ.get("XDG_RUNTIME_DIR"), os.environ.get("WAYLAND_DISPLAY")
    if not run or not screen or not big_enough():
        return
    time.sleep(float(sys.argv[1]) if len(sys.argv) > 1 else 0)
    path = f"{run}/glyde-warm-{os.path.basename(screen)}"
    # only one at a time
    lock = os.open(path + ".lock", os.O_RDWR | os.O_CREAT | os.O_CLOEXEC, 0o600)
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        return

    config = os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config")
    files = {n: p for n in APPS if (p := app_file(n))}
    watched = [os.path.expanduser("~/.config/glyde/gtk4.css"), f"{config}/gtk-4.0/gtk.css", f"{config}/gtk-4.0/settings.ini",
               f"{HERE}/glyde_ui.py", os.path.realpath(__file__), *files.values()]
    before = stamp(watched)

    sys.path.insert(0, HERE)
    import gi
    import glyde_ui  # noqa: F401
    for ns, v in (("Gsk", "4.0"), ("Graphene", "1.0"), ("GdkPixbuf", "2.0"), ("Pango", "1.0"), ("GtkSource", "5"),
                  ("Gst", "1.0"), ("GstPbutils", "1.0")):
        try:
            gi.require_version(ns, v)
            __import__("gi.repository", fromlist=[ns]).__getattr__(ns)
        except (ImportError, ValueError, AttributeError):
            pass    # the app that needs it says so itself
    from gi.repository import Adw, Gio, GLib, GObject, Gtk, Pango  # noqa: F401
    Adw.init()
    Adw.StyleManager.get_default().set_color_scheme(Adw.ColorScheme.FORCE_DARK)
    # a window that is never shown: the graphics and the fonts get ready
    w = Gtk.Window()
    w.set_child(Gtk.Label(label="Glyde"))
    w.realize()
    w.measure(Gtk.Orientation.HORIZONTAL, -1)
    w.destroy()
    code = {}
    for n, p in files.items():
        with open(p, encoding="utf-8") as f:
            code[p] = compile(f.read(), p, "exec")

    if os.path.lexists(path):
        os.unlink(path)     # left by one that died: we hold the lock
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(path)
    srv.listen(4)
    born = fixed(BORN_ENV)
    loop, job = GLib.MainLoop(), []

    def came(*_a):
        try:
            c, _ = srv.accept()
        except OSError:
            return True
        with c:
            try:
                app, cwd, env, args = read_job(c)
            except (OSError, ValueError):
                return True
            if app not in code or fixed(env) != born:
                return True     # not for us: it starts by itself, we keep waiting
            os.unlink(path)
            if stamp(watched) == before:
                try:
                    c.sendall(b"y")
                    job.extend([app, cwd, env, args])
                except OSError:
                    pass
        loop.quit()
        return False

    # (the loop also notices when the session ends: GTK then ends this process)
    GLib.io_add_watch(srv.fileno(), GLib.PRIORITY_DEFAULT, GLib.IOCondition.IN, came)
    loop.run()
    srv.close()
    os.close(lock)
    next_one(3 if job else 0)
    if not job:
        return

    app, cwd, env, args = job
    name = os.path.basename(app)
    os.environb.clear()
    os.environb.update(env)
    try:
        os.chdir(cwd)
    except OSError:
        os.chdir("/")
    GLib.set_prgname(name)
    with open("/proc/self/comm", "w") as f:
        f.write(name)
    sys.argv = [app, *args]
    me = sys.modules["__main__"].__dict__
    prog, start = code[app], {"__name__": "__main__", "__file__": app, "__builtins__": __builtins__}
    me.clear()
    me.update(start)
    exec(prog, me)


if __name__ == "__main__":
    main()
