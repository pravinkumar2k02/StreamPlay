"""Draws the logo with Edge and writes the window icon and the .exe icon into app/assets.

Run from anywhere: python tools/make-icons.py (needs Pillow and Microsoft Edge).
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SIZE = 1024


def find_edge():
    for variable in ("ProgramFiles(x86)", "ProgramFiles"):
        base = os.environ.get(variable)
        if base:
            path = Path(base) / "Microsoft" / "Edge" / "Application" / "msedge.exe"
            if path.is_file():
                return path
    sys.exit("Microsoft Edge was not found")


def main():
    logo = ROOT / "branding" / "streamplay-logo.svg"
    assets = ROOT / "app" / "assets"
    assets.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        shot = Path(scratch) / "logo.png"
        subprocess.run(
            [
                str(find_edge()),
                "--headless=new",
                "--disable-gpu",
                "--hide-scrollbars",
                f"--user-data-dir={Path(scratch) / 'profile'}",
                "--default-background-color=00000000",
                f"--window-size={SIZE},{SIZE}",
                f"--screenshot={shot}",
                logo.as_uri(),
            ],
            check=True,
            capture_output=True,
            timeout=60,
        )
        image = Image.open(shot).convert("RGBA")
        image.load()
    image.resize((256, 256), Image.LANCZOS).save(assets / "icon-256.png")
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    image.save(assets / "streamplay.ico", sizes=[(s, s) for s in sizes])
    corner = image.getpixel((2, 2))[3]
    print(f"written to {assets} (corner alpha {corner}, expected 0)")


if __name__ == "__main__":
    main()
