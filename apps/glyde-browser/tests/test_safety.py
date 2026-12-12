"""Glyde Browser: tests for the parts that keep people safe. No network, no keyring, no window.

    python3 -m unittest discover -s apps/glyde-browser/tests
"""
import hashlib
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


class Lan(unittest.TestCase):
    def test_home_network(self):
        for h in ("localhost", "192.168.101.124", "10.0.0.1", "nas.local", "router.lan", "::1"):
            self.assertTrue(gb.is_lan(h), h)
        for h in ("example.com", "8.8.8.8", "192.169.0.1", "172.32.0.1", "localhost.evil.com"):
            self.assertFalse(gb.is_lan(h), h)


if __name__ == "__main__":
    unittest.main()
