#!/usr/bin/env python3
"""Install Task at the version and sha256 pinned in versions.env.

    install_task.py DEST_DIR    writes DEST_DIR/task (task.exe on Windows) and, in CI, adds DEST_DIR to GITHUB_PATH
"""

import hashlib
import io
import os
import pathlib
import platform
import sys
import tarfile
import urllib.request
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
OS = {"Linux": "linux", "Darwin": "darwin", "Windows": "windows"}
ARCH = {"x86_64": "amd64", "amd64": "amd64", "aarch64": "arm64", "arm64": "arm64"}


def pins():
    result = {}
    for line in (ROOT / "versions.env").read_text().splitlines():
        if "=" in line and not line.lstrip().startswith("#"):
            key, value = line.split("=", 1)
            result[key.strip()] = value.strip()
    return result


def main():
    dest = pathlib.Path(sys.argv[1])
    os_name = OS.get(platform.system())
    arch = ARCH.get(platform.machine().lower())
    if not os_name or not arch:
        sys.exit(f"unsupported platform {platform.system()}/{platform.machine()}")
    p = pins()
    version = p["TASK_VERSION"].removeprefix("v")
    key = f"TASK_SHA256_{os_name}_{arch}".upper()
    if key not in p:
        sys.exit(f"no {key} in versions.env")
    ext = "zip" if os_name == "windows" else "tar.gz"
    exe = "task.exe" if os_name == "windows" else "task"
    url = (f"https://github.com/go-task/task/releases/download/v{version}/"
           f"task_{os_name}_{arch}.{ext}")
    with urllib.request.urlopen(url) as resp:
        data = resp.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != p[key]:
        sys.exit(f"{url}: sha256 {digest} does not match {key}={p[key]}")
    dest.mkdir(parents=True, exist_ok=True)
    if ext == "zip":
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            (dest / exe).write_bytes(z.read(exe))
    else:
        with tarfile.open(fileobj=io.BytesIO(data)) as t:
            (dest / exe).write_bytes(t.extractfile(t.getmember(exe)).read())
    (dest / exe).chmod(0o755)
    if os.environ.get("GITHUB_PATH"):
        with open(os.environ["GITHUB_PATH"], "a") as f:
            f.write(f"{dest}\n")
    print(f"installed task {version} to {dest}")


if __name__ == "__main__":
    main()
