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


def rgba(spec, alpha=1.0):
    c = Gdk.RGBA()
    c.parse(spec)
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


def start(app, css=""):
    """In do_startup: dark, and Glyde's colours with the accent."""
    app.get_style_manager().set_color_scheme(Adw.ColorScheme.FORCE_DARK)
    a = accent_hex()
    p = Gtk.CssProvider()
    p.load_from_string((BASE_CSS + css).replace("@A@", a))
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), p, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
    return a


def toast(overlay, text):
    overlay.add_toast(Adw.Toast(title=GLib.markup_escape_text(text), timeout=4))
