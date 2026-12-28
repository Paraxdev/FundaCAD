"""The fundacad.dev home pages (manual/tools/build_home.py) and how build_versions.py puts them at the root.

    python3 tests/manual/test_home.py
"""

import re
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "manual" / "tools"))

import build_home as bh  # noqa: E402
import build_versions as bv  # noqa: E402

SITE = "https://fundacad.dev/"


def post(folder: Path, name: str, text: str) -> Path:
    path = folder / name
    path.write_text(text, encoding="utf-8")
    return path


class Posts(unittest.TestCase):
    def setUp(self):
        self.dir = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_a_post_reads_its_front_matter_and_renders_markdown(self):
        p = bh.parse_post(post(self.dir, "2026-11-26-hello.md", "---\ntitle: Hello\ndate: 2026-11-26\nsummary: Hi.\n---\nSome *text*.\n"))
        self.assertEqual((p.slug, p.title, p.summary), ("hello", "Hello", "Hi."))
        self.assertIn("<em>text</em>", p.body)

    def test_a_post_without_a_summary_fails(self):
        with self.assertRaises(ValueError):
            bh.parse_post(post(self.dir, "2026-11-26-hello.md", "---\ntitle: Hello\ndate: 2026-11-26\n---\nText\n"))

    def test_a_date_that_differs_from_the_name_fails(self):
        with self.assertRaises(ValueError):
            bh.parse_post(post(self.dir, "2026-11-26-hello.md", "---\ntitle: Hello\ndate: 2026-11-25\nsummary: Hi.\n---\nText\n"))

    def test_posts_are_newest_first(self):
        post(self.dir, "2026-01-02-old.md", "---\ntitle: Old\ndate: 2026-01-02\nsummary: a\n---\nx\n")
        post(self.dir, "2026-03-04-new.md", "---\ntitle: New\ndate: 2026-03-04\nsummary: b\n---\nx\n")
        self.assertEqual([p.slug for p in bh.load_posts(self.dir)], ["new", "old"])


class Build(unittest.TestCase):
    def test_the_real_pages_build_with_a_feed_and_the_shared_header(self):
        out = Path(self.enterContext(tempfile.TemporaryDirectory()))
        paths = bh.build(out, SITE)
        self.assertEqual(paths[:3], ["", "download/", "news/"])
        for path in paths:
            page = (out / path / "index.html").read_text(encoding="utf-8")
            self.assertIn('data-md-component="palette"', page)
            self.assertIn('class="fc-site-nav"', page)
        feed = ET.parse(out / "news" / "feed.xml").getroot()
        entries = feed.findall("{http://www.w3.org/2005/Atom}entry")
        self.assertEqual(len(entries), len(paths) - len(bh.PAGES))
        for entry in entries:
            link = entry.find("{http://www.w3.org/2005/Atom}link").get("href")
            content = entry.find("{http://www.w3.org/2005/Atom}content")
            self.assertEqual(content.get("{http://www.w3.org/XML/1998/namespace}base"), link)
        for name in ("site.css", "home.css", "home.js", "hero-fc2.jpg"):
            self.assertTrue((out / "static" / name).is_file(), name)

    def test_a_comparison_names_both_versions_and_reads_without_javascript(self):
        out = Path(self.enterContext(tempfile.TemporaryDirectory()))
        paths = bh.build(out, SITE)
        found = 0
        for path in paths:
            page = (out / path / "index.html").read_text(encoding="utf-8")
            for figure in re.findall(r'<figure class="fc-compare.*?</figure>', page, re.S):
                found += 1
                self.assertEqual(re.findall(r'<p class="fc-compare-label">(.*?)</p>', figure), ["FundaCAD 1", "FundaCAD 2"])
                pictures = [dict(re.findall(r'(\w+)="([^"]*)"', tag)) for tag in re.findall(r"<img [^>]*>", figure)]
                self.assertEqual(len(pictures), 2)
                self.assertEqual(*[(p["width"], p["height"]) for p in pictures])
                for picture in pictures:
                    self.assertTrue(picture["alt"])
                    self.assertTrue((out / path / picture["src"]).is_file(), picture["src"])
                self.assertNotIn("<input", figure)
        self.assertGreaterEqual(found, 2)
        self.assertIn('"fc-compare-label"', (out / "news" / "feed.xml").read_text(encoding="utf-8").replace("&quot;", '"'))
        script = (out / "static" / "home.js").read_text(encoding="utf-8")
        self.assertIn('range.type = "range"', script)
        self.assertIn('"aria-label"', script)

    def test_the_download_page_keeps_the_candidate_card_hidden_until_one_is_out(self):
        page = bh.download_page()
        self.assertIn("data-fc-candidate hidden>", page)
        self.assertIn('<p class="fc-badge">Release candidate</p>', page)

    def test_privacy_stays_linked_without_a_signing_policy_or_credit(self):
        out = Path(self.enterContext(tempfile.TemporaryDirectory()))
        paths = bh.build(out, SITE)
        self.assertIn("privacy/", paths)
        self.assertFalse((out / "code-signing" / "index.html").exists())
        self.assertNotIn("code-signing/", (out / "sitemap-home.xml").read_text(encoding="utf-8"))
        for path in paths:
            page = (out / path / "index.html").read_text(encoding="utf-8")
            self.assertIn(">Privacy policy</a>", page, path)
            self.assertNotIn("code-signing/", page, path)
            self.assertNotIn("signpath", page.lower(), path)

    def test_the_development_build_is_folded_away(self):
        page = bh.download_page()
        fold = page[page.index("<details"):page.index("</details>")]
        self.assertIn(f'data-fc-tag="{bh.FC2_TAG}"', fold)
        self.assertNotIn(bh.FC2_TAG, page[:page.index("<details")])
        self.assertNotIn(bh.FC1_TAG, fold)

    def test_the_android_app_is_offered_with_the_development_build(self):
        page = bh.download_page()
        fold = page[page.index("<details"):page.index("</details>")]
        self.assertIn("Android", fold)
        self.assertNotIn("Android", page.replace(fold, ""))
        script = (bh.HOME / "home.js").read_text(encoding="utf-8")
        self.assertIn('os: "android"', script)

    def test_the_root_holds_the_landing_in_place_of_the_redirect(self):
        out = Path(self.enterContext(tempfile.TemporaryDirectory()))
        (out / "beta").mkdir()
        urls = "".join(f"<url><loc>{SITE}beta/{p}</loc></url>" for p in ("", "start/install/"))
        (out / "beta" / "sitemap.xml").write_text(
            f'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{urls}</urlset>', encoding="utf-8")
        (out / "beta" / "404.html").write_text("<html><head></head><body></body></html>", encoding="utf-8")
        bv.write_root(out, SITE, ["beta"], "beta", home=lambda folder: bh.build(folder, SITE))
        root = (out / "index.html").read_text(encoding="utf-8")
        self.assertNotIn("location.replace", root)
        self.assertIn("fc-hero", root)
        self.assertIn("location.replace", (out / "start" / "install" / "index.html").read_text(encoding="utf-8"))
        self.assertIn(f"{SITE}sitemap-home.xml", (out / "sitemap.xml").read_text(encoding="utf-8"))

    def test_a_manual_page_in_a_home_folder_fails(self):
        out = Path(self.enterContext(tempfile.TemporaryDirectory()))
        (out / "beta").mkdir()
        (out / "beta" / "sitemap.xml").write_text(
            f'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"><url><loc>{SITE}beta/news/</loc></url></urlset>',
            encoding="utf-8")
        with self.assertRaises(ValueError):
            bv.write_root(out, SITE, ["beta"], "beta")


if __name__ == "__main__":
    unittest.main()
