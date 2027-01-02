"""Runs installer.nsi's file type and thumbnail macros over a made up registry and folder: python packaging/fc2/windows/test_installer.py"""

import os
import re
import shlex
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SOFTWARE = "Software\\Classes\\"
OURS = "FundaCAD2Experimental.funda"
V1 = "FundaCAD document"
THUMBS = "fundacad-thumbs.dll"


class Registry:
    """HKCU and HKLM under Software\\Classes, one dict of values per key path, names case blind as Windows has them."""

    def __init__(self):
        self.hives = {"HKCU": {}, "HKLM": {}}

    def key(self, hive, path):
        return self.hives[hive].get(path.lower())

    def read(self, hive, path, name):
        if hive == "HKCR":
            mine = (self.key("HKCU", path) or {}).get(name.lower())
            return mine if mine is not None else self.read("HKLM", path, name)
        return (self.key(hive, path) or {}).get(name.lower())

    def write(self, hive, path, name, value):
        parts = path.lower().split("\\")
        # Every Windows has CLSID itself, so it is not kept.
        for n in range(1 + (parts[0] == "clsid"), len(parts) + 1):
            key = self.hives[hive].setdefault("\\".join(parts[:n]), {})
        key[name.lower()] = value

    def delete_value(self, hive, path, name):
        (self.key(hive, path) or {}).pop(name.lower(), None)

    def under(self, hive, path):
        path = path.lower()
        return [k for k in self.hives[hive] if k == path or k.startswith(path + "\\")]

    def delete_key(self, hive, path, if_empty=False):
        if if_empty and (self.key(hive, path) or set(self.under(hive, path)) - {path.lower()}):
            return
        for k in self.under(hive, path):
            del self.hives[hive][k]

    def has_class(self, name):
        return any(self.under(h, name) for h in self.hives)


def macros():
    with open(os.path.join(HERE, "installer.nsi"), encoding="utf-8") as fh:
        text = fh.read()
    found = re.findall(r"^!macro (\w+)([^\n]*)\n(.*?)^!macroend", text, re.M | re.S)
    calls = [shlex.split(c, posix=True) for c in re.findall(r'^  !insertmacro ((?:(?:UN)?(?:ASSOCIATE|THUMBNAIL)|REPLACE)(?:_\w+)?\b.*)$', text, re.M)]
    defines = dict(re.findall(r'^!define (THUMBS_\w+) "([^"]*)"', text, re.M))
    return {n: (params.split(), body.splitlines()) for n, params, body in found}, calls, defines


MACROS, CALLS, DEFINES = macros()


class Folder:
    """The install folder. A program in use can be renamed, but not written over or deleted."""

    def __init__(self):
        self.files, self.in_use = {}, set()

    def delete(self, name):
        if self.files.get(name) not in self.in_use:
            self.files.pop(name, None)

    def rename(self, name, to):
        if name in self.files and to not in self.files:
            self.files[to] = self.files.pop(name)

    def write(self, name, content):
        if self.files.get(name) not in self.in_use:
            self.files[name] = content
            return True
        return False


class Machine:
    def __init__(self, reg, silent, folder=None, version="new"):
        self.reg, self.silent, self.vars = reg, silent, {"INSTDIR": "C:\\Apps\\FundaCAD 2"}
        self.folder, self.version, self.view, self.overwrite = folder or Folder(), version, "lastused", "on"

    def words(self, line, params):
        for k, v in params.items():
            line = line.replace("${%s}" % k, v)
        # NSIS quotes with ", ' or `, and a backslash is an ordinary character.
        return [m[0] or m[1] or m[2] for m in re.findall(r'"([^"]*)"|\'([^\']*)\'|([^\s"\']+)', line)]

    def value(self, word):
        return re.sub(r"\$(R\d|INSTDIR)", lambda m: self.vars.get(m[1], ""), word)

    def test(self, words):
        if words == ["${Silent}"]:
            return self.silent
        a, op, b = words
        same = self.value(a).lower() == self.value(b).lower()
        return {"==": same, "!=": not same}[op]

    def run(self, name, args):
        params, body = MACROS[name]
        assert len(params) == len(args), name
        params = {"NAME": "FundaCAD 2 Experimental", "EXE": "fundacad-app.exe", **DEFINES, **dict(zip(params, args))}
        blocks = []
        for line in body:
            line = line.strip()
            if not line or line.startswith(";"):
                continue
            words = self.words(line, params)
            op, rest = words[0], words[1:]
            live = all(blocks)
            if op == "${If}":
                blocks.append(live and self.test(rest))
            elif op == "${OrIf}":
                blocks[-1] = blocks[-1] or (all(blocks[:-1]) and self.test(rest))
            elif op == "${Else}":
                blocks[-1] = not blocks[-1]
            elif op == "${EndIf}":
                blocks.pop()
            elif live:
                self.step(op, rest)
        assert not blocks and (self.view, self.overwrite) == ("lastused", "on"), name

    def step(self, op, rest):
        def sub(path):
            path = path[len(SOFTWARE):] if path.startswith(SOFTWARE) else path
            assert not path.startswith("CLSID") or self.view == "64", "Explorer never reads what a 32 bit program writes"
            return path

        name_of = lambda word: self.value(word).rpartition("\\")[2]
        if op == "!insertmacro":
            self.run(rest[0], [self.value(w) for w in rest[1:]])
        elif op == "StrCpy":
            self.vars[rest[0][1:]] = self.value(rest[1])
        elif op == "SetRegView":
            self.view = rest[0]
        elif op == "SetOverwrite":
            self.overwrite = rest[0]
        elif op == "Delete":
            self.folder.delete(name_of(rest[0]))
        elif op == "Rename":
            self.folder.rename(name_of(rest[0]), name_of(rest[1]))
        elif op == "File":
            assert self.folder.write(name_of(rest[0]), self.version) or self.overwrite == "try", "the setup would stop"
        elif op == "ReadRegStr":
            var, hive, path, *name = rest
            self.vars[var[1:]] = self.reg.read(hive, sub(path), (name or [""])[0]) or ""
        elif op == "WriteRegStr":
            hive, path, name, value = rest
            self.reg.write(hive, sub(path), name, self.value(value))
        elif op == "DeleteRegValue":
            self.reg.delete_value(rest[0], sub(rest[1]), (rest[2:] or [""])[0])
        elif op == "DeleteRegKey":
            if_empty = rest[0] == "/ifempty"
            hive, path = rest[-2:]
            self.reg.delete_key(hive, sub(path), if_empty)
        elif op == "System::Call" and "RegOpenKeyExW" in rest[0]:
            assert "p 0x80000000, w R0," in rest[0]
            self.vars["R9"] = "0" if self.reg.has_class(self.vars["R0"]) else "2"
        elif op == "System::Call" and "RegCloseKey" in rest[0]:
            pass
        else:
            raise AssertionError(f"test_installer.py does not know {op} {rest}")


class InstallerTests(unittest.TestCase):
    def setUp(self):
        self.reg, self.folder = Registry(), Folder()

    def install(self, silent=False, version="new"):
        for name, *args in CALLS:
            if not name.startswith("UN"):
                Machine(self.reg, silent, self.folder, version).run(name, args)

    def uninstall(self):
        for name, *args in CALLS:
            if name.startswith("UN"):
                Machine(self.reg, True).run(name, args)

    def owner(self, ext="funda"):
        return self.reg.read("HKCU", "." + ext, "")

    def backup(self):
        return self.reg.read("HKCU", ".funda", OURS + "_backup")

    def command(self, cls=OURS):
        return self.reg.read("HKCU", cls + "\\shell\\open\\command", "")

    def add_class(self, name, hive="HKCU"):
        self.reg.write(hive, name + "\\shell\\open\\command", "", "x.exe")

    def v1_installs(self):
        self.reg.write("HKCU", ".funda", V1 + "_backup", self.owner() or "")
        self.reg.write("HKCU", ".funda", "", V1)
        self.add_class(V1)

    def v1_uninstalls(self):
        self.reg.write("HKCU", ".funda", "", self.reg.read("HKCU", ".funda", V1 + "_backup"))
        self.reg.delete_key("HKCU", V1)

    def test_a_first_install_by_hand_takes_the_files_and_gives_them_back(self):
        self.v1_installs()
        before = {k: dict(v) for k, v in self.reg.hives["HKCU"].items()}
        self.install()
        self.assertEqual((self.owner(), self.backup()), (OURS, V1))
        self.assertEqual(self.command(), '"C:\\Apps\\FundaCAD 2\\fundacad-app.exe" "%1"')
        self.uninstall()
        self.assertEqual(self.reg.hives["HKCU"], before)

    def test_a_silent_update_leaves_another_owner_alone_and_refreshes_its_own_command(self):
        self.install()
        self.v1_installs()
        self.reg.write("HKCU", OURS + "\\shell\\open\\command", "", "old.exe")
        self.install(silent=True)
        self.assertEqual(self.owner(), V1)
        self.assertIn("fundacad-app.exe", self.command())
        self.assertEqual(self.owner("fundacad"), "FundaCAD2Experimental.fundacad")
        self.uninstall()
        self.assertEqual(self.owner(), V1)
        self.assertFalse(self.reg.has_class(OURS))

    def test_a_silent_update_leaves_an_owner_the_whole_pc_has(self):
        self.reg.write("HKLM", ".funda", "", V1)
        self.add_class(V1, "HKLM")
        self.install(silent=True)
        self.assertIsNone(self.owner())
        self.reg.write("HKCU", ".funda", "", V1)
        self.install(silent=True)
        self.assertEqual(self.owner(), V1)

    def test_a_silent_update_takes_files_from_nobody_and_from_a_dead_class(self):
        for owner in (None, "", V1):
            self.reg = Registry()
            if owner is not None:
                self.reg.write("HKCU", ".funda", "", owner)
            self.install(silent=True)
            self.assertEqual((self.owner(), self.backup()), (OURS, ""), owner)
            self.uninstall()
            self.assertEqual(self.reg.hives["HKCU"], {}, owner)

    def test_a_silent_update_brings_the_files_back_after_fundacad_1_is_removed(self):
        self.v1_installs()
        self.v1_installs()
        self.install()
        self.v1_uninstalls()
        self.assertEqual(self.owner(), V1)
        self.assertFalse(self.reg.has_class(V1))
        self.install(silent=True)
        self.assertEqual(self.owner(), OURS)
        self.uninstall()
        self.assertIsNone(self.owner())

    def test_updating_keeps_the_owner_remembered_before(self):
        self.v1_installs()
        self.install()
        self.install(silent=True)
        self.install()
        self.assertEqual((self.owner(), self.backup()), (OURS, V1))

    def test_a_saved_owner_that_is_itself_or_gone_is_never_written_back(self):
        for saved in (OURS, OURS.upper(), "Gone.Class", ""):
            self.reg = Registry()
            self.install()
            self.reg.write("HKCU", ".funda", OURS + "_backup", saved)
            self.uninstall()
            self.assertEqual(self.reg.hives["HKCU"], {}, saved)

    def thumbnailer(self, ext, hive="HKCU"):
        return self.reg.read(hive, f".{ext}\\{DEFINES['THUMBS_KEY']}", "")

    def test_documents_get_their_picture_from_the_dll_until_the_uninstall(self):
        self.install()
        self.install(silent=True)
        ours = DEFINES["THUMBS_CLASS"]
        self.assertEqual([self.thumbnailer(e) for e in ("funda", "fundacad", "fundab", "fplugin")], [ours] * 3 + [None])
        server = f"CLSID\\{ours}\\InprocServer32"
        self.assertEqual(self.reg.read("HKCU", server, ""), "C:\\Apps\\FundaCAD 2\\" + THUMBS)
        self.assertEqual(self.reg.read("HKCU", server, "ThreadingModel"), "Apartment")
        self.uninstall()
        self.assertEqual(self.reg.hives["HKCU"], {})
        with open(os.path.join(HERE, "../../../crates/fundacad-thumbs/src/lib.rs"), encoding="utf-8") as fh:
            built = re.search(r"CLASS: GUID = GUID::from_u128\(0x(\w+)\)", fh.read())[1]
        self.assertEqual(built.replace("_", ""), ours.strip("{}").replace("-", "").lower())

    def test_the_picture_handler_of_another_program_stays(self):
        for hive in ("HKCU", "HKLM"):
            self.reg = Registry()
            self.reg.write(hive, f".funda\\{DEFINES['THUMBS_KEY']}", "", "{other}")
            self.reg.write(hive, ".fundab\\ShellEx\\{menu}", "", "{menu}")
            before = {k: dict(v) for k, v in self.reg.hives["HKCU"].items()}
            self.install()
            self.assertEqual(self.thumbnailer("funda", "HKCR"), "{other}")
            self.assertEqual(self.thumbnailer("fundab"), DEFINES["THUMBS_CLASS"])
            self.uninstall()
            self.assertEqual(self.reg.hives["HKCU"], before, hive)

    def test_an_update_replaces_the_dll_explorer_has_open(self):
        old = THUMBS + ".old"
        self.install(version="1")
        self.install(version="2")
        self.assertEqual(self.folder.files, {THUMBS: "2"})
        self.folder.in_use = {"2"}
        self.install(version="3")
        self.assertEqual(self.folder.files, {THUMBS: "3", old: "2"})
        self.folder.in_use = {"2", "3"}
        self.install(version="4")
        self.assertEqual(self.folder.files, {THUMBS: "3", old: "2"})
        self.folder.in_use = set()
        self.install(version="5")
        self.assertEqual(self.folder.files, {THUMBS: "5"})


if __name__ == "__main__":
    unittest.main()
