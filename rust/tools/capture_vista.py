#!/usr/bin/env python3
"""Capture one Tidewake vista with HUD hidden and a pinned camera.

The game binary is launched under Xvfb. F1 hides the play HUD and held item.
The centre reticle is not covered by F1, so a small inpaint removes it.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_BIN = Path("/tmp/tidewake-capture/rust/target/release/tidewake")


def write_settings(data_root: Path, view: int, far: int, fov: int) -> None:
    data_root.mkdir(parents=True, exist_ok=True)
    skies = data_root / "skies"
    skies.mkdir(parents=True, exist_ok=True)
    (data_root / "settings.json").write_text(
        "\n".join(
            [
                f"view_distance={view}",
                f"far_distance={far}",
                "sensitivity=100",
                "invert_y=0",
                "music=0",
                "sounds=0",
                "ui_scale=100",
                "fps_limit=0",
                "fullscreen=0",
                "vsync=0",
                "clouds=1",
                "head_bob=0",
                "motes=1",
                "creatures=1",
                "dusk_critters=1",
                f"fov={fov}",
                "",
            ]
        )
    )


def write_sky(skies: Path, seed: int) -> str:
    name = f"vista-{seed}"
    save = {
        "version": "2.1",
        "name": name,
        "seed": seed,
        "tutorial": False,
        "x": 0.0,
        "y": 80.0,
        "z": 0.0,
        "yaw": 0.4,
        "pitch": -0.15,
        "health": 20.0,
        "food": 20.0,
        "hotbar": [{"id": 0, "count": 0, "uses": 0} for _ in range(9)],
        "bag": [{"id": 0, "count": 0, "uses": 0} for _ in range(27)],
        "selected": 0,
        "regen_t": 0.0,
        "edits": [],
        "kilns": [],
        "chests": [],
        "dreamer": True,
    }
    (skies / f"{name}.json").write_text(json.dumps(save, indent=2))
    return name


def wait_for(path: Path, timeout: float) -> bool:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if path.exists() and path.stat().st_size > 32:
            return True
        time.sleep(0.25)
    return False


def hide_reticle(png: Path) -> None:
    # F1 hides the HUD, but the centre hex reticle is still drawn. Cover it
    # with a nearby sky/world patch so gallery shots stay clean.
    subprocess.check_call(
        [
            "convert",
            str(png),
            "(",
            "+clone",
            "-gravity",
            "center",
            "-crop",
            "44x44+56+0",
            "+repage",
            ")",
            "-gravity",
            "center",
            "-compose",
            "over",
            "-composite",
            str(png),
        ]
    )


def capture(args: argparse.Namespace) -> Path:
    binary = Path(args.binary)
    if not binary.exists():
        raise SystemExit(f"missing binary {binary}")
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    work = Path(args.work)
    if work.exists():
        shutil.rmtree(work)
    write_settings(work, args.view, args.far, args.fov)
    skies = work / "skies"
    write_sky(skies, args.seed)

    env = os.environ.copy()
    for key in list(env):
        if key.startswith("TIDEWAKE_"):
            env.pop(key)
    env.update(
        {
            "XDG_RUNTIME_DIR": env.get("XDG_RUNTIME_DIR", "/tmp/xdg-runtime"),
            "VK_ICD_FILENAMES": "/usr/share/vulkan/icd.d/lvp_icd.json",
            "WGPU_BACKEND": "vulkan",
            "TIDEWAKE_DATA": str(skies),
            "TIDEWAKE_SCREEN": "skies",
            "TIDEWAKE_CAM": f"{args.x},{args.y},{args.z},{args.yaw},{args.pitch}",
            "TIDEWAKE_TIME": str(args.time),
            "RUST_LOG": "info",
            "PYTHONUNBUFFERED": "1",
        }
    )
    Path(env["XDG_RUNTIME_DIR"]).mkdir(parents=True, exist_ok=True)

    display = args.display
    xvfb = None
    if display is None:
        display_num = 90 + (os.getpid() % 40)
        display = f":{display_num}"
        xvfb = subprocess.Popen(
            ["Xvfb", display, "-screen", "0", f"{args.width}x{args.height}x24", "-ac"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        time.sleep(0.4)
    env["DISPLAY"] = display

    log_path = work / "game.log"
    with log_path.open("w") as log:
        proc = subprocess.Popen(
            ["stdbuf", "-oL", "-eL", str(binary)],
            cwd=str(work),
            env=env,
            stdout=log,
            stderr=subprocess.STDOUT,
        )
    try:
        # Load the prepared sky, hide the HUD, then let the shot fire on the last frame.
        deadline = time.time() + 25
        window = ""
        while time.time() < deadline and not window:
            found = subprocess.run(
                ["xdotool", "search", "--name", "Tidewake"],
                env=env,
                capture_output=True,
                text=True,
            )
            window = found.stdout.strip().splitlines()[0] if found.stdout.strip() else ""
            time.sleep(0.2)
        if not window:
            raise RuntimeError("Tidewake window did not appear")
        subprocess.run(["xdotool", "windowfocus", window], env=env, check=False)
        # Enter is a skies-screen button, not a global hotkey. Click it at the
        # default 1280x720 layout before resizing the window.
        subprocess.check_call(["xdotool", "mousemove", "--window", window, "351", "597", "click", "1"], env=env)

        ready_deadline = time.time() + args.ready_timeout
        ready = False
        while time.time() < ready_deadline:
            text = log_path.read_text(errors="ignore")
            if "sky ready, walking" in text:
                ready = True
                break
            if proc.poll() is not None:
                break
            time.sleep(0.3)
        if not ready:
            raise RuntimeError(f"sky did not become ready; log:\n{log_path.read_text(errors='ignore')[-2000:]}")
        time.sleep(0.4)
        subprocess.check_call(["xdotool", "windowsize", window, str(args.width), str(args.height)], env=env)
        time.sleep(0.6)
        subprocess.check_call(["xdotool", "key", "--window", window, "F1"], env=env)
        time.sleep(args.settle)
        snaps = skies / "snapshots"
        before = set(snaps.glob("*.png")) if snaps.exists() else set()
        subprocess.check_call(["xdotool", "key", "--window", window, "F2"], env=env)
        shot_deadline = time.time() + 20
        png = None
        while time.time() < shot_deadline:
            now = set(snaps.glob("*.png")) if snaps.exists() else set()
            fresh = sorted(now - before)
            if fresh:
                png = fresh[-1]
                break
            time.sleep(0.25)
        if png is None:
            raise RuntimeError(f"F2 snapshot missing; log:\n{log_path.read_text(errors='ignore')[-2000:]}")
        saved = work / "shot.png"
        shutil.copy2(png, saved)
        png = saved
    finally:
        if proc.poll() is None:
            proc.kill()
        if xvfb is not None:
            xvfb.terminate()
            try:
                xvfb.wait(timeout=3)
            except subprocess.TimeoutExpired:
                xvfb.kill()

    hide_reticle(png)
    jpg = out if out.suffix.lower() in {".jpg", ".jpeg"} else out.with_suffix(".jpg")
    subprocess.check_call(
        [
            "convert",
            str(png),
            "-resize",
            f"{args.out_width}x{args.out_height}",
            "-quality",
            str(args.quality),
            "-sampling-factor",
            "4:2:0",
            str(jpg),
        ]
    )
    meta = {
        "seed": args.seed,
        "x": args.x,
        "y": args.y,
        "z": args.z,
        "yaw": args.yaw,
        "pitch": args.pitch,
        "time": args.time,
        "view": args.view,
        "far": args.far,
        "fov": args.fov,
        "capture": [args.width, args.height],
        "settle": args.settle,
        "output": str(jpg),
    }
    jpg.with_suffix(".json").write_text(json.dumps(meta, indent=2))
    return jpg


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--binary", default=str(DEFAULT_BIN))
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--x", type=float, required=True)
    p.add_argument("--y", type=float, required=True)
    p.add_argument("--z", type=float, required=True)
    p.add_argument("--yaw", type=float, required=True)
    p.add_argument("--pitch", type=float, required=True)
    p.add_argument("--time", type=float, default=40.0)
    p.add_argument("--view", type=int, default=45)
    p.add_argument("--far", type=int, default=45)
    p.add_argument("--fov", type=int, default=88)
    p.add_argument("--width", type=int, default=2560)
    p.add_argument("--height", type=int, default=1440)
    p.add_argument("--out-width", type=int, default=1920)
    p.add_argument("--out-height", type=int, default=1080)
    p.add_argument("--quality", type=int, default=85)
    p.add_argument("--settle", type=float, default=90)
    p.add_argument("--ready-timeout", type=float, default=90)
    p.add_argument("--work", default="/tmp/tw-vista")
    p.add_argument("--out", required=True)
    p.add_argument("--display", default=None)
    args = p.parse_args()
    jpg = capture(args)
    print(jpg)


if __name__ == "__main__":
    main()
