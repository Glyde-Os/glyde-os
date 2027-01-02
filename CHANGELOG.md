# What changed in Glyde

Installed Glyde gets these through **Settings → Update**; log out and back in afterwards.
Found a problem? Tell us in [Issues](../../issues).

## 0.1.24 (2 January 2027)
- **Drive through time: three period themes.** Next to Today there are now **1900**, **1910** and **1920**, in Settings > Theme. Each has its own car dashboard, bar, letters and colours: wood and brass for 1900, black lacquer with white dials for 1910, black and gold for 1920. The apps, Glyde Browser and the login screen all follow the theme you pick.
- **A living road and real photos for every period.** Each period has its own drawn road and 5 photos of its time (15 in all). Super+W goes round the period's own road and photos; Today still has all your wallpapers.
- **The bar takes its colours from the photo.** Pick a period photo and the bar, the lamps and the dials take on its colours. The photo itself is never changed.
- **The login screen wears your theme** from the moment the computer starts.
- **The Living Road has a new sun by day:** a striped synthwave sun, yellow above and pink below. The moon stays as it was.
- **Wi-Fi, Bluetooth, docks, notifications, the music keys and keep-awake** now run on the newer version of the library Glyde uses to talk to them (zbus 6). Nothing changes for you; it's a base for what comes next.
- **Safer:** libraries with known security holes were updated, and every change to Glyde is now built and tested on a clean Arch, with every library checked against the list of known security holes.
- Changing the theme no longer flashes the calm lake picture in between.
- The period photos come in their own package, glyde-era-photos, which the update brings by itself.
- **Fixed the same day:** an update published on the afternoon of 2 January stopped Glyde's file chooser, password window and own apps from starting, so attaching a file in the browser (Gmail, Claude and others) did nothing. The update after it fixes this. If you installed that update and no password window appears when you update, open a terminal and run `sudo pacman -Syu` instead, then log out and back in. The 0.1.24 ISO was never affected.

## Glyde Browser update (29 December 2026)
- **The bookmarks row shows whole names.** The tops of letters, and marks like the one in Õ, were cut off; the row is a little taller now, with a bit of room around each bookmark. Ctrl+Shift+B shows or hides the row.
- **Tidier bookmark lists.** The Bookmarks page in the ≡ menu is wider, so names fit; rows have room and icons sit apart from the names; "Recent bookmarks" is a quiet heading. The » list at the end of the bookmarks row and its folders are spaced the same way.
- **A tidier Settings page.** "Account and sync" is gone from the side (Glyde Browser has no Mozilla account). The security card now says plainly that Safe Browsing is off: Glyde Browser doesn't send the sites you visit to Google to be checked. uBlock Origin still blocks scam and malware sites on its lists, but newer ones may not be caught yet.
- **"Clear … every time you close Glyde Browser" now clears your history too.** The box in Settings > Privacy & Security used to clear only cookies, site data and the cache and keep the history, so it looked as if nothing was cleared. It now reads "Clear cookies, site data and history every time you close Glyde Browser". If you had ticked it, your history goes too from the next time you close the browser; untick it to keep everything.
- **Importing a bookmarks file works as you'd expect.** Library > Import and Backup > Import Bookmarks from HTML now puts the file's toolbar bookmarks on the bookmarks bar (and its Other Bookmarks in Other Bookmarks) instead of a folder in the menu, skips bookmarks you already have, so importing again adds no second copy, shows the bookmarks bar, and says how many came in and where.
- **A tidier History menu** in the same style, with its recently closed tabs and windows. The "sync with a Mozilla account" box under it is gone: Glyde has no account.
- Get it from **Settings → Update**, then close Glyde Browser and open it again.

## Glyde Browser update (28 December 2026)
- **The passenger seat is easy to find:** it's in the browser's ≡ menu, with Mirrors, Trip log and AXEL, right under New Private Window. It also has its own button in the top bar, between Mirrors and AXEL. Press it again to go back to one page.
- The Mirrors and AXEL buttons in the top bar sometimes did nothing when clicked: fixed.
- Get it from **Settings → Update**, then close Glyde Browser and open it again.

## 0.1.23 (28 December 2026)
- **Glyde Browser is now Glyde's own build of Firefox:** faster, works on every site, uBlock Origin built in, Glyde's look, trip log, mirrors and AXEL. It wears the theme and colours you pick in Glyde, searches with DuckDuckGo, opens encrypted (https) pages only, blocks trackers, and sends nothing to Mozilla.
- Your shortcuts stay: Ctrl+H the trip log, Ctrl+Shift+A mirrors, Ctrl+J AXEL, Ctrl+Alt+P the passenger seat (two pages side by side).
- **The update brings it by itself** and takes the old browser away. Bookmarks from the old one aren't moved over: in the new browser, import them from another browser (Bookmarks > Manage bookmarks > Import and Backup > Import Data from Another Browser).

## 0.1.22 (24 December 2026)
- **The drive line shows each app's own icon** instead of its first letter: Firefox's fox, the Files folder, and so on. An app without an icon still gets its letter.
- **Glyde Browser has a new icon:** the blue G in a ring, the same as the Glyde OS logo.

## 0.1.21 (24 December 2026)
- **A new logo.** Glyde OS has a new logo, a blue G in a ring, and a banner: "the night drive desktop". The terminal's greeting shows the new logo.
- **Cyan is the starting colour** for new installs, to match the logo. Your own colour stays as you chose it; Settings > Look has all twelve.

## 0.1.20 (24 December 2026)
- **Put any open app on the side you want.** With two apps side by side, the app you choose now comes to the side that has the focus. Click the right side (or press Super + O), then click an app on the dash or press Super and its number: it comes to the right, and the left one stays. Before, a chosen app always took the left side.

## 0.1.19 (23 December 2026)
- **Choose the power mode from the battery.** Click the battery on the dash: power saver (the battery lasts longest), balanced, or performance (fastest). The one that's on is marked, and the battery's level is shown above. No password is asked.
- On a PC without a battery, type *power mode* (or *power saver*, *performance*) in the drive line for the same list.
- Only the modes the PC has are offered: some PCs and virtual machines have no performance mode.

## 0.1.18 (22 December 2026)
- **Glyde Browser shows pages much sooner.** On nettiauto.com a list of cars appears in about 0.7 seconds instead of 3, and a car's page in 0.8 instead of 1.5. Blocking ads and cookie banners used to add about 28,000 hiding rules to every page and every frame in it; now only the rules a page can actually use are added, as it loads. Ads and cookie banners stay hidden just as before.
- Pictures further down a page start loading earlier, so fewer empty boxes while you scroll.
- The first start after updating keeps the old ad lists until the new ones are made, so no ads slip through in between.

## 0.1.17 (20 December 2026)
- Changing the wallpaper no longer leaves the screen black for a moment: the old picture stays until the new one is ready.
- Small pictures and app icons are drawn right at other sizes (125%, 150%, 200%); some looked striped.
- Your own shortcuts are easier: type `bind t notes` in the line, and Super+T opens Notes. The app's plain name is enough.
- In the line, `open notes` opens Notes.
- The line's guesses from the Store ask for Enter twice, so one Enter too many doesn't install an app.
- Settings → Keys shows the arrow keys as words, not empty boxes.

## 0.1.16 (20 December 2026)
- **Settings → Update works again.** In 0.1.14 and 0.1.15 the update window closed at once and nothing was installed (unless yay or paru was there). If you have one of those, update once by hand: open a terminal (Super+Enter) and type `sudo pacman -Syu`. After that the button works.

## 0.1.15 (20 December 2026)
From a comment on Reddit, about the slow start in our video:
- Glyde Files, Notes, Music, Pictures and the Store open faster: on our laptop in about 0.3 seconds, instead of 1.1 to 1.4. Glyde keeps one app process ready and waiting; it uses about 40 MB of memory, and PCs with less than about 3.5 GB don't do it.
- Opening several apps at the very same time, only the first is faster. The browser starts as before.

## 0.1.14, with a new ISO (18 December 2026)
From trying Glyde as a new user would:
- The live USB no longer fills up within minutes. AXEL's voice (300 MB) was downloaded there by itself, and then the browser and other apps could not start. The live system also has more room now.
- AXEL's voice is downloaded only after you choose an AI for him, never by itself.
- The first login no longer opens the AI settings. A welcome says how to start apps; AXEL is set up in Settings › AXEL when you want him.
- The installer's last step says to take the USB stick out after pressing Restart, not before (before, the restart hung).
- The installer guesses your time zone, instead of UTC.
- "Starting …" stays on the bar until the app's window comes.
- The terminal's server and client no longer show in the app list.
- The update asks for the password plainly, without the "usual lecture" (new installs).

## 0.1.13 (16 December 2026)
- Glyde Files: click a file to see its size, type and date along the bottom. Right-click → Properties (or Alt+Enter) shows the rest, and counts how big a folder is.

## 0.1.12 (15 December 2026)
- Side by side: drag the line between two apps with the mouse or a finger, or press Super+Shift+Left / Right. Double-click puts it back. Glyde remembers where you left it.
- Settings → About → Report a problem: opens a form on GitHub with your Glyde version and PC details filled in. Nothing is sent until you press Create there.
- The wallpaper list shows only wallpapers: yours from Pictures/Wallpapers and Glyde's own. It used to show everything lying in Pictures.
- Glyde Files, Music and Browser are no longer cut off in a narrow space.
- Glyde Browser: a private window no longer says "Nothing saved" when one password is saved for the site.

## 0.1.11 (15 December 2026)
From a user's report:
- Documents open straight from Glyde Files in apps from Flathub. LibreOffice said "does not exist" before.
- Side by side, the split moves so both apps fit. Before, one could be cut off.
- Screenshots are easier to find: Print, Alt+Print, Super+Shift+S, or type "screenshot" on the drive line. They are saved in Pictures/Screenshots and copied to the clipboard.
- "update", "display", "keys" and "about" typed on the drive line open the right Settings page.
- Glyde Browser shows which Glyde it came with.

## 0.1.10 (14 December 2026)
- Glyde Browser: busy pages update twice as fast.

## 0.1.9 (14 December 2026), new ISO
- USB sticks and external hard drives show up in Glyde Files on every Glyde, live and installed. The programs that find them were missing.
- The "updates waiting" notice stays in the messages (Super+M) until you update.

## 0.1.8 (13 December 2026), new ISO
- Thunderbolt and USB-C docks that wait for permission are switched on while the screen is unlocked, and remembered.

## 0.1.7 (13 December 2026)
- Glyde Browser: an Add-ons store, with four add-ons built in.

## 0.1.6 (12 December 2026)
- The weather on the dash: town, temperature and sky.
- Glyde Browser: warnings before dangerous sites, themes, and a gallery of checked extensions.

## 0.1.5 (12 December 2026)
- USB sticks in Glyde Files, with a "Remove safely" button.

## 0.1.4 (11 December 2026), new ISO
- No more 25 second wait for apps after you log in.

## 0.1.3 (10 December 2026)
- Glyde Browser: saved passwords, encrypted, and a close button on every tab.

## 0.1.2 (9 December 2026)
- Menus, dialogs and the Open and Save windows in Glyde's own look.

## 0.1.1 (7 December 2026)
- Sharp 2K and 4K screens, 100 to 200 %.

## 0.1 (December 2026)
- The first public release.
