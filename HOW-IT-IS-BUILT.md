# How Glyde is built

Glyde OS is a young project. It's built by one developer working with an AI assistant (Anthropic's Claude), and every
commit says so. That's a fair reason to ask what you can trust it with, so this page says which parts are Glyde's own
code, which proven parts do the sensitive work, and how all of it is checked.

## The short version

Glyde draws the desktop. It doesn't check your passwords, store your secrets, sign its own updates on GitHub or
replace the parts of Linux that keep you safe. Those jobs go to long-standing, widely used programs.

## Glyde's own code

Written for Glyde, in Rust and Python, all in this repository:

- **Glyde Desktop**, the compositor: windows, the dash, the gears, the drive line, mirrors, the passenger seat, the
  Living Road, the themes, notifications and Settings.
- **The look of the login screen.** It only draws the password box: the password itself goes to greetd (below).
- **Its own apps:** Files, Notes, Pictures, Music, and the Store's window (the Store installs through Flatpak and pacman).
- **The installer** on the ISO.
- **AXEL's connection** to the AI you choose. The AI itself is someone else's: your own Claude, Gemini or ChatGPT
  account, or a local model through Ollama. AXEL is off until you choose one.

## Proven parts that do the sensitive work

| What | Done by |
|---|---|
| Checking your password at login | [greetd](https://sr.ht/~kennylevinsen/greetd/) and Linux PAM, the same checks every Linux login uses |
| The screen lock | [hyprlock](https://github.com/hyprwm/hyprlock), through the standard Wayland lock protocol. If it ever crashes, the screen stays locked. |
| "An app wants to make changes" password prompts | polkit and its GNOME agent |
| Saved app passwords and keys | GNOME Keyring |
| The web browser | Glyde Browser is Glyde's build of **Mozilla Firefox**, with uBlock Origin. Saved passwords use Firefox's own password manager. |
| Updates | pacman, Arch Linux's package manager. Arch's packages are signed by Arch. Glyde's packages are signed with Glyde's own key, on the developer's PC, never on GitHub. |
| Apps from the Store | Flatpak, from Flathub, which runs apps in a sandbox |
| Disk encryption (an option in the installer) | LUKS, through cryptsetup |
| Firewall | ufw, on from the first start: nothing comes in unasked |
| Wi-Fi, Bluetooth, sound | NetworkManager, BlueZ, PipeWire |

Everything else under the desktop is plain Arch Linux.

## How it's checked

- **On every push**, GitHub builds Glyde from scratch on a clean Arch Linux, runs its tests and checks every script.
  [See the checks](https://github.com/Glyde-Os/glyde-os/actions).
- **On every push and every Monday**, every library Glyde's code uses is checked against the
  [RustSec](https://rustsec.org) list of known security holes. When one is found, it's updated.
- **Before each new ISO**, it's installed fresh in a virtual PC and on real laptops, and used as a new user would.
- **What Glyde sends where**, and how to report a problem privately: [SECURITY.md](SECURITY.md).

## Help make it better

The code is all here, under the GPL. If you know Rust, Wayland or Linux security, a review is very welcome: open an
[Issue](../../issues) for anything you find, or a [Discussion](../../discussions) to talk about it. For a security
problem, please follow [SECURITY.md](SECURITY.md) and report it privately first.
