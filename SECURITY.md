# Security and privacy

Glyde OS is young software made by one person. It hasn't been audited. Here is what it does, so
you can judge it yourself, and how to tell us when something is wrong.

## Reporting a problem

Please report security problems privately: on GitHub, open **Security > Report a vulnerability**
in this repository. Don't put the details in a public issue. You'll get an answer as soon as
possible, and the fix goes out as a signed update.

## What leaves your computer

Glyde has no telemetry, no analytics and no accounts of its own. It contacts the internet only
for these things:

| What | Where | When |
|---|---|---|
| Updates | glyde-os.github.io (Glyde's packages), your Arch Linux mirrors | Once a day, or when you press "Look now". Settings > Update turns the daily look off. |
| Weather on the road | open-meteo.com | Only if you enter a place. Empty by default. |
| Calendar signs | The calendar address you give | Only if you add one. |
| Glyde Store | Flathub | When you open the Store or install an app. |
| AXEL | The AI you choose: Claude, Gemini or ChatGPT | Only after you choose one, and only what you ask him. "Local AI" and "No AI" send nothing. |
| AXEL's voice | huggingface.co | Once, if you set the voice up. Listening and speaking then run on your PC. |
| Glyde Browser | The sites you visit; ad and tracker block lists | Block lists are refreshed in the background, about once a week. |

## What protects you

- **Signed updates.** Glyde's packages and its package list are signed with the Glyde key
  (`ABD664D75333D0E46E074BBF632371EF53382847`, in `packaging/keys/`). pacman refuses anything
  that isn't signed by it. The key has a password and isn't stored anywhere public.
- **Arch Linux underneath.** Everything else comes from Arch Linux's own signed packages.
- **Disk encryption.** The installer can encrypt the whole disk.
- **The lock screen** uses the standard Wayland lock (ext-session-lock): if the lock program
  crashes, the screen stays locked.
- **AXEL can't change your computer.** The AI only answers. With Claude he may search the web,
  read web pages and list files. With ChatGPT (Codex) he runs in a read-only sandbox. With Gemini
  he runs without permission to run commands.
- **Sandboxed apps are kept apart.** Apps from the Glyde Store run in Flatpak's sandbox. Glyde
  recognises them (wp_security_context) and doesn't let them take pictures of the screen, read
  the clipboard in the background, or lock the screen.
- **Glyde Browser** blocks ads and trackers by default.

## What to know

- Apps you install outside the Store (with pacman or from the AUR) aren't sandboxed. As on any
  Linux desktop, they can do what your account can do. Install only what you trust.
- Much of Glyde was written with an AI assistant (Claude Code). The code is open: read it,
  and tell us what you find.
