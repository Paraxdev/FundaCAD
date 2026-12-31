"""Takes the pictures in the manual again from pictures.toml, see README.md.

python manual/tools/capture/capture.py --app crates/fundacad-app/target/debug/fundacad-app.exe --only history-steps
"""
import argparse
import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
MANIFEST = HERE / "pictures.toml"
SETTINGS = HERE / "settings.json"
WINDOW = (1600, 1000)
WAIT_MS = 8000
# A step that sends the pointer would depend on where a button stands in that build.
NOT_STEPS = ("click:", "rclick:", "drag:", "wheel:", "hover:", "move:", "orbit:", "down:", "up:")


def pictures(path: Path = MANIFEST) -> list[dict]:
    with open(path, "rb") as f:
        return tomllib.load(f)["picture"]


def name_of(entry: dict) -> str:
    return Path(entry["file"]).stem


def picked(entries: list[dict], only: str) -> list[dict]:
    if not only:
        return entries
    names = [n.strip() for n in only.split(",") if n.strip()]
    unknown = sorted(set(names) - {name_of(e) for e in entries})
    if unknown:
        raise SystemExit(f"no such picture: {', '.join(unknown)}")
    return [e for e in entries if name_of(e) in names]


def full(path: str) -> str:
    """The app starts in a folder of its own, where a path from here leads nowhere."""
    return str(Path(path).resolve()) if path and Path(path).is_file() else path


def environment(entry: dict, folder: Path, shot: Path, engine: str) -> dict[str, str]:
    width, height = entry.get("window", WINDOW)
    env = {
        **os.environ,
        "FUNDA_CONFIG_DIR": str(folder),
        "FUNDA_LOG_DIR": str(folder),
        "FUNDA_INSTANCE_KEY": f"capture-{os.getpid()}-{name_of(entry)}",
        "FUNDA_SHOT": str(shot),
        "FUNDA_SHOT_AFTER_MS": str(entry.get("wait", WAIT_MS)),
        "FUNDA_SHOT_RUN": ";".join(entry.get("steps", [])),
        "FUNDA_SHOT_SIZE": f"{width}x{height}",
        "FUNDA_THEME": entry.get("theme", "fundacad"),
    }
    if engine:
        env["FUNDACAD_ENGINE_EXE"] = engine
    return env


def settings(entry: dict) -> dict:
    return {**json.loads(SETTINGS.read_text("utf-8")), **entry.get("settings", {})}


def cut(shot: Path, entry: dict, target: Path, whole: bool = False) -> tuple[int, int]:
    from PIL import Image

    with Image.open(shot) as opened:
        picture = opened.convert("RGB")
    if (crop := entry.get("crop")) and not whole:
        x, y, width, height = crop
        if x + width > picture.width or y + height > picture.height:
            raise ValueError(f"the crop {crop} leaves the {picture.width} x {picture.height} window")
        picture = picture.crop((x, y, x + width, y + height))
    target.parent.mkdir(parents=True, exist_ok=True)
    if target.suffix == ".jpg":
        picture.save(target, quality=88, optimize=True, progressive=True)
    else:
        picture.save(target, optimize=True)
    return picture.size


def take(entry: dict, args: argparse.Namespace, target: Path) -> tuple[int, int]:
    with tempfile.TemporaryDirectory(prefix="fundacad-capture-", ignore_cleanup_errors=True) as temp:
        folder, shot = Path(temp) / "settings", Path(temp) / "shot.png"
        folder.mkdir()
        (folder / "settings.json").write_text(json.dumps(settings(entry)), "utf-8")
        command = [*shlex.split(args.starter), args.app]
        if document := entry.get("document"):
            # Opened from a copy, so the title bar shows its name and nothing is written beside the original.
            copy = Path(temp) / entry.get("title", Path(document).name)
            shutil.copyfile(REPO / document, copy)
            command.append(str(copy))
        env = environment(entry, folder, shot, args.engine)
        subprocess.run(command, env=env, cwd=temp, timeout=300, check=True, stdout=subprocess.DEVNULL)
        if not shot.exists():
            raise RuntimeError("the app closed without a picture, is it a build with the shot feature?")
        return cut(shot, entry, target, args.whole)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Takes the pictures in the manual again.")
    ap.add_argument("--app", default=os.environ.get("FUNDACAD_CAPTURE_APP", ""), help="a build with --features shot")
    ap.add_argument("--engine", default=os.environ.get("FUNDACAD_ENGINE_EXE", ""), help="the engine beside it by default")
    ap.add_argument("--starter", default=os.environ.get("FUNDACAD_CAPTURE_STARTER", ""), help="a program that starts the app")
    ap.add_argument("--only", default="", help="names of pictures, split by commas")
    ap.add_argument("--out", type=Path, help="write here and leave the pictures of the manual alone")
    ap.add_argument("--whole", action="store_true", help="with --out, keep the whole window to find a crop in")
    ap.add_argument("--list", action="store_true", help="only name the pictures")
    args = ap.parse_args(argv)
    entries = picked(pictures(), args.only)
    if args.list:
        for entry in entries:
            print(f"{name_of(entry):32} {', '.join(entry['uses'])}")
        return 0
    if args.whole and not args.out:
        ap.error("--whole needs --out")
    if not args.app:
        ap.error("--app names no build")
    args.app, args.engine = full(args.app), full(args.engine)
    failed = 0
    for entry in entries:
        target = args.out / Path(entry["file"]).name if args.out else REPO / entry["file"]
        try:
            width, height = take(entry, args, target)
            print(f"{name_of(entry)}: {width} x {height}, {target.stat().st_size // 1024} KB", flush=True)
        except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as e:
            failed += 1
            print(f"{name_of(entry)}: FAILED, {e}", file=sys.stderr, flush=True)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
