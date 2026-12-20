"""What Glyde's own apps share: the accent, the colours, the dark start-up.

Installed beside them in /usr/local/lib/glyde (tools/install.sh); the apps also find it next to
themselves when run from the repo.
"""
import os
import re

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
gi.require_version("Gdk", "4.0")
from gi.repository import Adw, Gdk, GLib, Gtk  # noqa: E402

# Glyde's colours (compositor/src/cockpit.rs)
GLASS, GLASS2, LINE, TEXT, DIM, FAINT = "#0f0f12", "#15151a", "#23232a", "#e8e4e0", "#a7a09a", "#79736e"
AMBER = "#ffb02e"


def accent_hex():
    """The user's accent, from the colours the Glyde session writes."""
    try:
        with open(os.path.expanduser("~/.config/glyde/gtk4.css")) as f:
            m = re.search(r"--accent-color:\s*(#[0-9a-fA-F]{6})", f.read())
            if m:
                return m.group(1)
    except OSError:
        pass
    return "#ff2a1f"


def _theme():
    """The period theme worn (compositor/src/era.rs), from the first line of the same colours; None today."""
    try:
        with open(os.path.expanduser("~/.config/glyde/gtk4.css")) as f:
            m = re.match(r"/\* glyde-theme: (\S+) (light|dark) (\S+) \| (.*?) \| (.*?) \*/", f.readline())
            return m and {"name": m[1], "light": m[2] == "light", "greys": m[3].split(","), "ui": m[4], "brand": m[5]}
    except OSError:
        return None


THEME = _theme()


def _hex(m):
    """A grey of Glyde's own becomes the theme's: from its paper to its ink. Colours stay."""
    v = [int(m[1][i:i + 2], 16) for i in (0, 2, 4)]
    if max(v) - min(v) >= 33:
        return m[0]
    t = (0.299 * v[0] + 0.587 * v[1] + 0.114 * v[2]) / 255 * 40
    i = min(39, int(t))
    a, b = THEME["greys"][i], THEME["greys"][i + 1]
    mix = [round(int(a[k:k + 2], 16) + (int(b[k:k + 2], 16) - int(a[k:k + 2], 16)) * (t - i)) for k in (0, 2, 4)]
    return "#%02x%02x%02x" % tuple(mix)


def themed(css):
    """A style sheet (or a colour) of Glyde's in the theme worn."""
    if not THEME:
        return css
    css = re.sub(r"#([0-9a-fA-F]{6})(?![0-9a-fA-F])", _hex, css)
    if THEME["light"]:
        # light veils on dark glass become dark ones on paper
        css = re.sub(r"rgba\(255, *255, *255, *([0-9.]+)\)", r"rgba(44, 36, 24, \1)", css)
    return css.replace("Orbitron", '"%s"' % THEME["brand"])


THEME_CSS = {
    "1900": """
window.glyde { border: 1px solid #2c2418; }
.glyde headerbar { border-bottom: 4px double #8c2f1b; min-height: 46px; box-shadow: none; }
.glyde headerbar .title, .brand-small { font-size: 13pt; letter-spacing: 0; color: #8c2f1b; }
""",
    "1910": """
.glyde headerbar, .glyde .main headerbar, .glyde .side headerbar { background: #1f4231; border-bottom: 3px solid #d9b763; min-height: 46px; box-shadow: inset 0 0 0 3px #1f4231, inset 0 0 0 4px #d9b763; }
.glyde headerbar, .glyde headerbar label, .glyde headerbar image, .glyde headerbar button { color: #f5ecd6; }
.glyde headerbar entry, .glyde headerbar entry text, .glyde headerbar entry image { color: #1d1a16; }
.glyde headerbar entry { background: #faf4e4; }
.brand-small { font-size: 13pt; letter-spacing: 0; color: #f5ecd6; }
""",
    "1920": """
.glyde headerbar { border-bottom: 4px double #d9ae5f; min-height: 46px; box-shadow: none; }
.brand-small { font-size: 12pt; letter-spacing: 2px; color: #d9ae5f; }
window.glyde button, window.glyde entry, popover > contents, dialog.alert floating-sheet > sheet { border-radius: 0; }
""",
}


def _wear():
    """Every style sheet an app loads goes through the theme; the theme's own comes last."""
    if not THEME or getattr(Gtk.CssProvider, "_glyde", False):
        return
    load = Gtk.CssProvider.load_from_string
    Gtk.CssProvider.load_from_string = lambda self, css: load(self, themed(css))
    Gtk.CssProvider._glyde = True
    scheme = Adw.StyleManager.set_color_scheme
    want = Adw.ColorScheme.FORCE_LIGHT if THEME["light"] else Adw.ColorScheme.FORCE_DARK
    Adw.StyleManager.set_color_scheme = lambda self, _scheme: scheme(self, want)

    def own():
        d = Gdk.Display.get_default()
        if d is None:
            return True
        p = Gtk.CssProvider()
        font = 'window, popover, dialog, tooltip { font-family: "%s", sans-serif; font-size: 12pt; font-feature-settings: "dlig" 0, "liga" 0, "lnum" 1; }' % THEME["ui"]
        load(p, font + THEME_CSS.get(THEME["name"], "").replace("@A@", accent_hex()))
        Gtk.StyleContext.add_provider_for_display(d, p, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION + 1)
        return False
    GLib.idle_add(own)


_wear()


def rgba(spec, alpha=1.0):
    c = Gdk.RGBA()
    c.parse(themed(spec))
    c.alpha *= alpha
    return c


BASE_CSS = """
window.glyde { background: #0b0b0d; }
.glyde headerbar { background: #0f0f12; box-shadow: inset 0 -1px #1c1c22; }
.brand-small { font-family: Orbitron, sans-serif; font-weight: 600; font-size: 9pt; letter-spacing: 4px; color: #a7a09a; }
.caps { font-size: 7.5pt; font-weight: 700; letter-spacing: 2px; color: #79736e; }
.faint { color: #79736e; }
.dim { color: #a7a09a; }
.accent-fg { color: @A@; }
.statusbar { padding: 7px 16px; font-size: 8.5pt; color: #8a837d; background: #0d0d10; border-top: 1px solid #1c1c22; font-feature-settings: "tnum"; }
.lit { box-shadow: inset 0 -2px @A@; }
"""

DIALOG_CSS = """
/* menus (the ⋯ menus, right-click menus, also the browser's page menu) */
popover > contents, popover > arrow { background: #0f0f12; border-color: #23232a; color: #e8e4e0; }
popover > contents { border-radius: 10px; box-shadow: 0 0 0 1px #23232a, 0 14px 36px rgba(0, 0, 0, 0.65); }
popover.menu > contents { padding: 6px; }
popover.menu modelbutton { min-height: 32px; padding: 0 12px; border-radius: 6px; color: #e8e4e0; }
popover.menu modelbutton:hover, popover.menu modelbutton:selected, popover.menu modelbutton:focus-visible {
    background: alpha(@A@, 0.14); box-shadow: inset 2px 0 @A@; outline: none;
}
popover.menu modelbutton:disabled { color: #5c5752; }
popover.menu modelbutton accelerator { color: #79736e; margin-left: 24px; }
popover.menu modelbutton check, popover.menu modelbutton radio { color: @A@; }
popover.menu separator { background: #23232a; margin: 5px 8px; min-height: 1px; }
popover.menu .title { color: #79736e; font-size: 8.5pt; letter-spacing: 1.5px; }

/* question boxes (Adw.AlertDialog) in Glyde's own look: the glass of Settings, its buttons */
dialog.alert floating-sheet > dimming { background: rgba(0, 0, 0, 0.62); }
dialog.alert floating-sheet > sheet {
    background: #0f0f12; color: #e8e4e0; border-radius: 10px;
    box-shadow: inset 0 2px @A@, 0 0 0 1px #23232a, 0 18px 48px rgba(0, 0, 0, 0.7);
}
dialog.alert .message-area { margin: 0; padding: 26px 26px 6px 26px; }
dialog.alert scrolledwindow.body-scrolled-window, dialog.alert scrolledwindow.body-scrolled-window > viewport { margin: 0; padding: 0; }
dialog.alert .heading-bin label { font-size: 15pt; font-weight: 400; color: #e8e4e0; margin-bottom: 4px; }
dialog.alert .message-area > label.body { font-size: 10.5pt; color: #a7a09a; }
dialog.alert .message-area label, dialog.alert .heading-bin { padding-left: 0; padding-right: 0; margin-left: 0; margin-right: 0; }
dialog.alert .response-area { padding: 14px 26px 22px 26px; border-spacing: 10px; }
dialog.alert .response-area button {
    min-height: 34px; padding: 0 18px; border-radius: 8px; font-weight: 400;
    background: #15151a; color: #a7a09a; box-shadow: inset 0 0 0 1px #23232a;
}
dialog.alert .response-area button:hover { background: #1c1c22; color: #e8e4e0; }
dialog.alert .response-area button:focus-visible { outline: none; box-shadow: inset 0 0 0 2px @A@; }
dialog.alert .response-area button.suggested-action {
    background: alpha(@A@, 0.14); color: #e8e4e0; box-shadow: inset 0 0 0 2px @A@;
}
dialog.alert .response-area button.destructive-action {
    background: rgba(255, 64, 48, 0.10); color: #ff7a6e; box-shadow: inset 0 0 0 1px rgba(255, 90, 78, 0.55);
}
dialog.alert .response-area button.destructive-action:hover { background: rgba(255, 64, 48, 0.18); color: #ffb0a8; }
dialog.alert entry { min-height: 34px; background: #15151a; border-radius: 8px; box-shadow: inset 0 0 0 1px #23232a; outline: none; }
dialog.alert entry > text { background: none; box-shadow: none; }
dialog.alert .message-area > .child { margin-left: 0; margin-right: 0; padding-left: 0; padding-right: 0; }
dialog.alert entry:focus-within { box-shadow: inset 0 0 0 2px @A@; }
"""


def _left(dialog):
    """Glyde writes from the left: the heading and the text of a question box too."""
    def walk(w):
        if isinstance(w, Gtk.Label) and w.get_ancestor(Gtk.Button) is None:
            w.set_halign(Gtk.Align.FILL)
            w.set_hexpand(True)
            w.set_xalign(0)
            w.set_justify(Gtk.Justification.LEFT)
        elif w.has_css_class("message-area"):
            w.set_halign(Gtk.Align.FILL)
        elif w.has_css_class("child") and w.get_parent() is not None and w.get_parent().has_css_class("message-area"):
            # what an app put in the box (a name to type): as wide as the text above it
            w.set_halign(Gtk.Align.FILL)
            c = w.get_first_child()
            if c is not None:
                c.set_halign(Gtk.Align.FILL)
                c.set_hexpand(True)
        if w.has_css_class("heading-bin"):
            # its box centres the heading: as wide as the box, it starts at the left edge
            def fit(bin_, _clock):
                if bin_.get_width() <= 0:
                    return True
                c = bin_.get_first_child()
                while c:
                    c.set_size_request(bin_.get_width(), -1)
                    c = c.get_next_sibling()
                return False
            w.add_tick_callback(fit)
        c = w.get_first_child()
        while c:
            walk(c)
            c = c.get_next_sibling()
    walk(dialog)
    return False


def _glyde_dialogs():
    """Every Adw.AlertDialog an app shows gets Glyde's look (CSS above) and left-aligned text."""
    if getattr(Adw.AlertDialog, "_glyde", False):
        return
    present, choose = Adw.AlertDialog.present, Adw.AlertDialog.choose

    # (after it is shown: libadwaita centres them itself while setting up)
    def present_left(self, *a):
        r = present(self, *a)
        _left(self)
        GLib.idle_add(_left, self)
        return r

    def choose_left(self, *a):
        r = choose(self, *a)
        _left(self)
        GLib.idle_add(_left, self)
        return r

    Adw.AlertDialog.present, Adw.AlertDialog.choose, Adw.AlertDialog._glyde = present_left, choose_left, True


def start(app, css=""):
    """In do_startup: dark, and Glyde's colours with the accent."""
    app.get_style_manager().set_color_scheme(Adw.ColorScheme.FORCE_DARK)
    a = accent_hex()
    p = Gtk.CssProvider()
    p.load_from_string((BASE_CSS + css).replace("@A@", a))
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), p, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
    dialogs(a)
    return a


def dialogs(accent):
    """Question boxes (Adw.AlertDialog) in Glyde's look; start() does this, other apps call it."""
    p = Gtk.CssProvider()
    p.load_from_string(DIALOG_CSS.replace("@A@", accent))
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), p, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
    _glyde_dialogs()


def toast(overlay, text):
    overlay.add_toast(Adw.Toast(title=GLib.markup_escape_text(text), timeout=4))
