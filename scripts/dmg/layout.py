"""Tạo assets/dmg/DS_Store: Finder đọc tệp này để biết cửa sổ .dmg to bằng nào, biểu tượng nằm đâu, nền là ảnh nào.

    uv run --with dmgbuild==2.0.0 scripts/dmg/layout.py

Chỉ chạy lại khi đổi cỡ cửa sổ hay chỗ đặt biểu tượng (phải khớp với scripts/dmg/background.swift), rồi commit tệp ra.
scripts/package-macos.sh dùng tệp có sẵn nên đóng gói không cần Python. Tên ổ đĩa phải luôn là "Gõ Rush", vì đường dẫn tới
ảnh nền ghi theo tên đó.
"""

import shutil
import subprocess
import tempfile
import unicodedata
from pathlib import Path

import dmgbuild

here = Path(__file__).resolve().parents[2] / "assets/dmg"
# Dạng HFS+ lưu tên tệp
guide = unicodedata.normalize("NFD", "Hướng dẫn.txt")
with tempfile.TemporaryDirectory() as folder:
    app, dmg, mount = Path(folder, "GoRush.app"), Path(folder, "a.dmg"), Path(folder, "mount")
    app.mkdir()
    mount.mkdir()
    Path(folder, guide).touch()
    dmgbuild.build_dmg(
        str(dmg),
        "Gõ Rush",
        settings={
            "files": [str(app), str(Path(folder, guide))],
            "symlinks": {"Applications": "/Applications"},
            "background": str(here / "background.tiff"),
            # Cao hơn ảnh nền 28 điểm: phần đó là thanh tiêu đề
            "window_rect": ((200, 160), (680, 528)),
            "icon_locations": {"GoRush.app": (118, 138), "Applications": (358, 138), guide: (566, 138)},
            "icon_size": 104,
            "text_size": 13,
            "default_view": "icon-view",
            "show_status_bar": False,
            "show_tab_view": False,
            "show_toolbar": False,
            "show_pathbar": False,
            "show_sidebar": False,
        },
    )
    subprocess.run(["hdiutil", "attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint", mount, dmg], check=True)
    try:
        print("trong ổ:", sorted(path.name for path in mount.iterdir()))
        shutil.copyfile(mount / ".DS_Store", here / "DS_Store")
    finally:
        subprocess.run(["hdiutil", "detach", "-quiet", mount], check=True)
