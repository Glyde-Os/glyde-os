"""Glyde Browser: tests for the parts that keep people safe. No network, no keyring, no window.

    python3 -m unittest discover -s apps/glyde-browser/tests
"""
import hashlib
import json
import importlib.machinery
import importlib.util
import os
import shutil
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
_loader = importlib.machinery.SourceFileLoader("glyde_browser", os.path.join(HERE, "..", "glyde-browser"))
_spec = importlib.util.spec_from_loader("glyde_browser", _loader)
gb = importlib.util.module_from_spec(_spec)
_loader.exec_module(gb)


class PasswordSites(unittest.TestCase):
    def test_origin(self):
        self.assertEqual(gb.pw_origin("https://Example.com:443/login?x"), "https://example.com")
        self.assertEqual(gb.pw_origin("https://example.com:8443/"), "https://example.com:8443")
        self.assertEqual(gb.pw_origin("https://good.com@evil.com/"), "https://evil.com")

    def test_never_on_open_internet_http(self):
        self.assertEqual(gb.pw_origin("http://example.com/"), "")
        self.assertEqual(gb.pw_origin("http://192.168.1.10:8096/"), "http://192.168.1.10:8096")
        for bad in ("about:blank", "file:///etc/passwd", "javascript:alert(1)", "https://x:99999/", ""):
            self.assertEqual(gb.pw_origin(bad), "", bad)

    def test_same_site_is_strict(self):
        self.assertTrue(gb.same_site("https://www.bank.fi", "https://bank.fi"))
        self.assertFalse(gb.same_site("https://bank.fi", "https://login.bank.fi"))
        self.assertFalse(gb.same_site("https://bank.fi", "https://bank.fi.evil.com"))
        self.assertFalse(gb.same_site("https://bank.fi", "http://bank.fi"))
        self.assertFalse(gb.same_site("", ""))

    def test_strong_password(self):
        seen = {gb.strong_password() for _ in range(50)}
        self.assertEqual(len(seen), 50)
        for p in seen:
            self.assertEqual(len(p), 20)
            self.assertTrue(any(c.isdigit() for c in p) and any(c.isupper() for c in p) and any(c.islower() for c in p))

    def test_csv_import(self):
        logins, bad = gb.csv_logins('name,url,username,password\nA,https://a.com/x,me,"p,1"\nB,android://x@a/,u,p\n'
                                    'C,http://plain.com/,u,p\n')
        self.assertEqual(logins, [("https://a.com", "me", "p,1"), ("https://plain.com", "u", "p")])
        self.assertEqual(bad, 1)
        self.assertEqual(gb.csv_logins("foo,bar\n1,2\n"), (None, 0))


@unittest.skipUnless(shutil.which("gpg"), "needs gpg")
class Backups(unittest.TestCase):
    logins = [("https://a.com", "me", 'p@ss,"ä\n'), ("https://b.com", "", "x")]

    def test_round_trip_and_wrong_passphrase(self):
        blob = gb.backup_seal(self.logins, "correct horse battery")
        self.assertTrue(blob)
        self.assertNotIn(b"a.com", blob)
        self.assertNotIn(b"p@ss", blob)
        self.assertEqual(gb.backup_open(blob, "correct horse battery"), self.logins)
        self.assertIsNone(gb.backup_open(blob, "wrong passphrase"))

    def test_tampering_fails(self):
        blob = bytearray(gb.backup_seal(self.logins, "correct horse battery"))
        blob[-30] ^= 1
        self.assertIsNone(gb.backup_open(bytes(blob), "correct horse battery"))


class DangerousSites(unittest.TestCase):
    def setUp(self):
        hosts, paths = {}, {}
        gb.danger_parse("p", "! comment\nevil-bank.xyz\nsites.example/phish/page\n||bit.ly/abc^$all\n", hosts, paths)
        gb.danger_parse("m", "# hosts\n0.0.0.0 malware.top\n", hosts, paths)
        gb.danger_parse("b", "||scam.net^\n||vlc.de^$doc\n||cdn.com/x.js$script\nexample.com##.ad\n||ok.com^$domain=a.com\n",
                        hosts, paths)
        self.a = type("A", (), {"danger_of": gb.App.danger_of})()
        self.a.danger, self.a.danger_ok = {"hosts": hosts, "paths": paths}, set()
        gb.PREFS["safe_sites"] = True

    def test_lists_read_right(self):
        self.assertEqual(set(self.a.danger["hosts"]), {"evil-bank.xyz", "malware.top", "scam.net", "vlc.de"})

    def test_found(self):
        f = self.a.danger_of
        self.assertEqual(f("https://evil-bank.xyz/"), "p")
        self.assertEqual(f("https://login.evil-bank.xyz/x"), "p")
        self.assertEqual(f("http://malware.top/a.exe"), "m")
        self.assertEqual(f("https://vlc.de/download"), "b")
        self.assertEqual(f("https://sites.example/phish/page?x=1"), "p")
        self.assertEqual(f("https://bit.ly/ABC"), "p")

    def test_not_found(self):
        f = self.a.danger_of
        for uri in ("https://evil-bank.xyz.fine.com/", "https://sites.example/", "https://sites.example/phish/pages",
                    "https://bit.ly/abcd", "https://cdn.com/x.js", "https://ok.com/", "http://192.168.1.1/", "glyde://start",
                    "not a url"):
            self.assertIsNone(f(uri), uri)

    def test_opened_anyway_and_switched_off(self):
        self.a.danger_ok.add("scam.net")
        self.assertIsNone(self.a.danger_of("https://scam.net/"))
        gb.PREFS["safe_sites"] = False
        self.assertIsNone(self.a.danger_of("https://malware.top/"))
        gb.PREFS["safe_sites"] = True


class Warnings(unittest.TestCase):
    def test_page_text_is_escaped(self):
        page = gb.error_page("T", "<script>x</script>", "https://a.com/#<img src=x onerror=alert(1)>")
        self.assertNotIn("<script>x", page)
        self.assertNotIn("<img src=x", page)

    def test_buttons_carry_no_address(self):
        page = gb.error_page("T", "t", "https://evil.com/", ("Back", "do:back"), ("Go", "do:go"))
        self.assertIn('{&quot;k&quot;: &quot;warn&quot;, &quot;a&quot;: &quot;go&quot;}', page)

    def test_theme_leaves_the_address_alone(self):
        gb.PREFS["theme"] = "midnight"
        page = gb.error_page("T", "t", "https://a.com/#0b0b0d")
        self.assertIn("#0b0b0d</code>", page)
        gb.PREFS["theme"] = "night"


class Extensions(unittest.TestCase):
    def meta(self, text):
        return gb.parse_meta("// ==UserScript==\n" + text + "// ==/UserScript==\n", "script")

    def test_same_reach_needs_no_question(self):
        a = self.meta("// @name x\n// @match https://a.com/*\n// @grant none\n")
        self.assertEqual(gb.reach_grew(a, a), [])

    def test_more_reach_is_asked(self):
        a = self.meta("// @name x\n// @match https://a.com/*\n// @grant none\n")
        b = self.meta("// @name x\n// @match https://a.com/*\n// @match https://*/*\n// @grant GM_xmlhttpRequest\n"
                      "// @connect *\n// @require https://cdn.example/lib.js\n")
        self.assertEqual(gb.reach_grew(a, b), ["runs on more sites", "asks for more powers", "can contact more servers",
                                               "brings in other code"])

    def test_gallery_is_pinned_and_self_contained(self):
        for g in gb.GALLERY:
            self.assertRegex(g["sha256"], r"^[0-9a-f]{64}$", g["name"])
            self.assertTrue(g["url"].startswith("https://"), g["name"])
            self.assertIn(g["kind"], ("script", "style"))


class Addons(unittest.TestCase):
    def setUp(self):
        self.saved = gb.PREFS.get("addons")

    def tearDown(self):
        gb.PREFS["addons"] = self.saved

    def test_clean_link(self):
        c = gb.clean_link
        self.assertEqual(c("https://a.com/x?utm_source=n&id=5&fbclid=Z#top"), "https://a.com/x?id=5#top")
        self.assertEqual(c("https://a.com/x?utm_source=n&gclid=1"), "https://a.com/x")
        self.assertEqual(c("https://a.com/x?id=5&q=utm_source"), "https://a.com/x?id=5&q=utm_source")
        self.assertEqual(c("https://youtu.be/abc?si=XYZ&t=30"), "https://youtu.be/abc?t=30")
        self.assertEqual(c("https://shop.com/p?si=large"), "https://shop.com/p?si=large")  # si means something there
        for same in ("https://a.com/", "https://a.com/?a=1&b=2", "file:///x?utm_source=1", "glyde://start?utm_x=1"):
            self.assertEqual(c(same), same)

    def test_old_reddit(self):
        o = gb.old_reddit
        self.assertEqual(o("https://www.reddit.com/r/linux/comments/1/x/"), "https://old.reddit.com/r/linux/comments/1/x/")
        self.assertEqual(o("https://reddit.com/r/linux?sort=new"), "https://old.reddit.com/r/linux?sort=new")
        for same in ("https://www.reddit.com/media?url=x", "https://www.reddit.com/r/x/s/AbC", "https://old.reddit.com/r/x",
                     "https://www.reddit.com.evil.com/r/x", "http://www.reddit.com/r/x", "https://www.redditmedia.com/x"):
            self.assertEqual(o(same), same)

    def test_reddit_wall(self):
        w = "https://old.reddit.com/login/?reason=lor2&dest=https%3A%2F%2Fold.reddit.com%2Fr%2Flinux%2F"
        self.assertTrue(gb.REDDIT_WALL.match(w))
        self.assertEqual(gb.reddit_wall_back(w), "https://www.reddit.com/r/linux/")
        self.assertEqual(gb.reddit_wall_back("https://old.reddit.com/login/?reason=lor2&dest=https%3A%2F%2Fevil.com%2F"),
                         "https://www.reddit.com/")
        self.assertFalse(gb.REDDIT_WALL.match("https://old.reddit.com/login/"))
        gb.ADDON_STATE["reddit_out"] = True
        try:
            self.assertEqual(gb.old_reddit("https://www.reddit.com/r/x"), "https://www.reddit.com/r/x")
        finally:
            gb.ADDON_STATE["reddit_out"] = False

    def test_rewrite_only_what_is_on(self):
        u = "https://www.youtube.com/shorts/dQw4w9WgXcQ?utm_source=x"
        gb.PREFS["addons"] = []
        self.assertEqual(gb.addon_rewrite(u), u)
        gb.PREFS["addons"] = ["calm-youtube", "clean-links"]
        self.assertEqual(gb.addon_rewrite(u), "https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        gb.PREFS["addons"] = ["old-reddit"]
        self.assertEqual(gb.addon_rewrite("https://www.reddit.com/?utm_source=x"), "https://old.reddit.com/?utm_source=x")
        r = "https://www.reddit.com/r/x"
        gb.PREFS["addons"] = ["old-reddit", "clean-links"]
        self.assertEqual(gb.addon_rewrite(gb.addon_rewrite(r)), gb.addon_rewrite(r))  # settles: no loop

    def test_reader_builds_its_own_copy(self):
        js = gb.READER_JS
        self.assertNotIn("innerHTML", js)  # page HTML is never parsed into the reader
        self.assertNotIn("cloneNode", js)
        self.assertIn("mode: 'closed'", js)
        for tag in ("SCRIPT", "IFRAME", "FORM", "OBJECT", "EMBED"):
            self.assertIn(f"'{tag}'", js)


class Speed(unittest.TestCase):
    def test_cheap_selectors_stay_in_the_style_sheet(self):
        for sel in (".ad", "#banner", ".a .b", "div.ad > span.x", "#adframe:not(frameset)", "a.sponsor"):
            self.assertTrue(gb.cheap_selector(sel), sel)
        for sel in ("[data-ad-cls]", 'a[href^="https://x/"] > img', "AD-SLOT", ".ad > [data-x]"):
            self.assertFalse(gb.cheap_selector(sel), sel)

    def test_costly_hiding_is_checked_not_styled(self):
        text = "##.ad\n##[data-ad-cls]\n~keep.com##[data-ad-x]\n@@||off.com^$generichide\n##.a,.b\n~keep.com##div#top.x\n"
        rules, index = gb.cosmetic_build([text])
        sels = [r["action"]["selector"] for r in json.loads(rules) if r["action"]["type"] == "css-display-none"]
        self.assertEqual(sels, [".a,.b"])  # no single class or id to wait for: WebKit's sheet, as before
        self.assertEqual(index["gen"], {".ad": [".ad"], "#top": ["div#top.x"]})
        self.assertEqual(gb.gen_hides(index, "news.example.com"), (False, []))
        self.assertEqual(gb.gen_hides(index, "www.keep.com"), (False, ["div#top.x"]))
        self.assertEqual(gb.gen_hides(index, "off.com"), (True, []))
        self.assertEqual(sorted(gb.late_hides(index, "news.example.com")), ["[data-ad-cls]", "[data-ad-x]"])
        self.assertEqual(gb.late_hides(index, "www.keep.com"), ["[data-ad-cls]"])
        self.assertEqual(gb.late_hides(index, "off.com"), [])


    def test_selector_keys(self):
        cases = {".ad-banner": ".ad-banner", "div#top.ad": "#top", ".a .b > .c:not(.d e)": ".c", "[id^=ad] .sp": ".sp",
                 "#ad_1:has(> .z)": "#ad_1", "div[class^=x]": None, ".a,.b": None, "#x\\:y": None, "AD-SLOT": None}
        for sel, key in cases.items():
            self.assertEqual(gb.selector_key(sel), key, sel)

    def test_page_and_browser_file_keys_alike(self):
        # GEN_HIDE's look() must find each key in the string gen_bucket filed it in
        self.assertIn("Math.imul(h, 31) + k.charCodeAt(i)) | 0", gb.GEN_HIDE)
        self.assertIn("RAW[h & 255]", gb.GEN_HIDE)
        h = 0
        for c in ".sponsored-post":
            h = (h * 31 + ord(c)) % 2**32
        self.assertEqual(gb.gen_bucket(".sponsored-post"), h & 255)


class Lan(unittest.TestCase):
    def test_home_network(self):
        for h in ("localhost", "192.168.101.124", "10.0.0.1", "nas.local", "router.lan", "::1"):
            self.assertTrue(gb.is_lan(h), h)
        for h in ("example.com", "8.8.8.8", "192.169.0.1", "172.32.0.1", "localhost.evil.com"):
            self.assertFalse(gb.is_lan(h), h)


if __name__ == "__main__":
    unittest.main()
