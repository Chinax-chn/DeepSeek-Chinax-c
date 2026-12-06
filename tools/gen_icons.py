# 还原 base64 图标并生成全部 PNG 尺寸。
# 用法：python tools/gen_icons.py   （工作目录任意，需要 Pillow）

import base64
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
ICONS = HERE.parent / "src-tauri" / "icons"


def main() -> None:
    ICO = ICONS / "icon.ico"
    if not ICO.exists():
        b64 = (ICONS / "icon.ico.b64").read_text().strip()
        ICO.write_bytes(base64.b64decode(b64))
        print(f"restored {ICO.name}")

    img = Image.open(ICO)
    largest = max(getattr(img, "ico_sizes", [(img.width, img.height)]))
    img.size = largest  # select the largest frame inside the ico
    master = img.convert("RGBA")

    for name, size in [("32x32.png", (32, 32)), ("128x128.png", (128, 128)), ("128x128@2x.png", (256, 256))]:
        master.resize(size, Image.LANCZOS).save(ICONS / name)
        print(f"generated {name}")

    # icon.png is referenced by the web layer if ever needed; keep it in sync.
    master.save(ICONS / "icon.png")
    print("generated icon.png")


if __name__ == "__main__":
    main()
