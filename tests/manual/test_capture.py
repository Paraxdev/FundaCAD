"""The manual's pictures: their entries, their documents, the pages that show them and the tool that takes them.

    python3 tests/manual/test_capture.py

No FundaCAD and no Pillow: a stand-in takes the picture.
"""

import contextlib
import io
import re
import struct
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

REPO = Path(__file__).resolve().parents[2]
DOCS = REPO / "manual" / "docs"
TOOL = REPO / "manual" / "tools" / "capture"
sys.path.insert(0, str(TOOL))

import capture  # noqa: E402

# Shown by the website's front page only, see SHOTS in manual/tools/build_home.py.
FRONT_PAGE = {"social-gearbox.jpg", "export-3mf-fc2.jpg", "parameters-fc2.jpg"}
# Drawn or taken by hand, so there is no entry for them.
# material-layers.jpg is two pictures of a_sheet_of_materials_on_the_object (studio_ball_tests.rs) side by side.
WITHOUT_ENTRY = FRONT_PAGE | {"ui-overview.png", "material-layers.jpg"}
KEYS = {"file", "document", "title", "window", "steps", "wait", "settings", "theme", "crop", "alt", "uses"}


def picture_size(path: Path) -> tuple[int, int]:
    data = path.read_bytes()
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        return struct.unpack(">II", data[16:24])
    i = 2
    while i < len(data):
        marker, length = data[i + 1], struct.unpack(">H", data[i + 2:i + 4])[0]
        if marker in (0xC0, 0xC1, 0xC2):
            height, width = struct.unpack(">HH", data[i + 5:i + 9])
            return width, height
        i += 2 + length
    raise ValueError(f"no size in {path}")


def shown(page: Path) -> list[tuple[str, str]]:
    """(file name, alt) of every picture on a page."""
    return [(Path(src).name, alt) for alt, src in re.findall(r"!\[([^\]]*)\]\(([^)\s]+)", page.read_text("utf-8"))]


class Entries(unittest.TestCase):
    entries = capture.pictures()

    def test_every_entry_has_known_keys_and_a_name_of_its_own(self):
        self.assertEqual({k for e in self.entries for k in e} - KEYS, set())
        names = [capture.name_of(e) for e in self.entries]
        self.assertEqual(sorted(n for n in set(names) if names.count(n) > 1), [])

    def test_no_step_sends_the_pointer(self):
        steps = [(capture.name_of(e), s) for e in self.entries for s in e.get("steps", [])]
        self.assertEqual([s for s in steps if s[1].startswith(capture.NOT_STEPS)], [])

    def test_every_document_exists_and_every_one_here_is_used(self):
        used = {e["document"] for e in self.entries if "document" in e}
        self.assertEqual([d for d in sorted(used) if not (REPO / d).is_file()], [])
        here = {p.relative_to(REPO).as_posix() for p in (TOOL / "documents").iterdir()}
        self.assertEqual(sorted(here - used), [])

    def test_every_crop_is_inside_its_window_and_the_size_of_its_file(self):
        wrong = []
        for e in self.entries:
            (width, height), (x, y, w, h) = e.get("window", capture.WINDOW), e["crop"]
            if x < 0 or y < 0 or x + w > width or y + h > height or picture_size(REPO / e["file"]) != (w, h):
                wrong.append(capture.name_of(e))
        self.assertEqual(wrong, [])

    def test_every_page_in_uses_shows_the_picture_with_its_alt(self):
        wrong = [
            (use, e["file"])
            for e in self.entries
            for use in e["uses"]
            if (Path(e["file"]).name, e["alt"]) not in shown(DOCS / f"{use}.md")
        ]
        self.assertEqual(wrong, [])

    def test_every_picture_of_the_manual_has_an_entry_and_a_page(self):
        files = {p.name for p in (DOCS / "img").iterdir()}
        listed = {Path(e["file"]).name for e in self.entries}
        self.assertEqual(files - WITHOUT_ENTRY, listed)
        on_pages = {name for page in DOCS.rglob("*.md") for name, _ in shown(page)}
        self.assertEqual(files - on_pages - FRONT_PAGE, set())


class Run(unittest.TestCase):
    """A run in a folder of its own, where a stand-in for the app writes the picture."""

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.entry = {"file": "img/a.png", "document": "a.funda", "steps": ["fit", "wait:5"], "uses": [], "wait": 9}
        (self.folder / "a.funda").write_text("{}", "utf-8")
        self.started = []
        self.writes = True

        def run(command, env, **_):
            self.started.append((command, env))
            if self.writes:
                Path(env["FUNDA_SHOT"]).write_bytes(b"shot")

        def cut(shot, entry, target, whole):
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(shot.read_bytes())
            return (1, 1)

        for patch in (
            mock.patch.object(capture, "REPO", self.folder),
            mock.patch.object(capture, "pictures", lambda: [self.entry]),
            mock.patch.object(capture, "cut", cut),
            mock.patch.object(capture.subprocess, "run", run),
        ):
            patch.start()
            self.addCleanup(patch.stop)

    def main(self, *argv):
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
            return capture.main(["--app", "fundacad", "--starter", "", "--engine", "", *argv]), printed.getvalue()

    def test_the_app_gets_a_copy_of_the_document_the_steps_and_settings_of_its_own(self):
        code, _ = self.main()
        command, env = self.started[0]
        self.assertEqual((code, command[0], Path(command[1]).name), (0, "fundacad", "a.funda"))
        self.assertNotEqual(Path(command[1]).parent, self.folder)
        self.assertEqual((env["FUNDA_SHOT_RUN"], env["FUNDA_SHOT_AFTER_MS"]), ("fit;wait:5", "9"))
        self.assertEqual(env["FUNDA_SHOT_SIZE"], "1600x1000")
        self.assertEqual((self.folder / "img" / "a.png").read_bytes(), b"shot")

    def test_a_build_and_an_engine_named_from_here_are_found_from_the_folder_the_app_starts_in(self):
        for name in ("app.exe", "engine.exe"):
            (self.folder / name).write_bytes(b"")
        with contextlib.chdir(self.folder):
            self.main("--app", "app.exe", "--engine", "engine.exe")
        command, env = self.started[0]
        self.assertEqual(Path(command[0]), (self.folder / "app.exe").resolve())
        self.assertEqual(Path(env["FUNDACAD_ENGINE_EXE"]), (self.folder / "engine.exe").resolve())

    def test_out_leaves_the_pictures_of_the_manual_alone(self):
        code, _ = self.main("--out", str(self.folder / "out"))
        self.assertEqual((code, (self.folder / "img").exists()), (0, False))
        self.assertTrue((self.folder / "out" / "a.png").exists())

    def test_an_app_that_closes_without_a_picture_fails_the_run(self):
        self.writes = False
        code, printed = self.main()
        self.assertEqual(code, 1)
        self.assertIn("a: FAILED", printed)

    def test_a_name_without_an_entry_is_refused(self):
        with self.assertRaises(SystemExit):
            self.main("--only", "a,b")


if __name__ == "__main__":
    unittest.main()
