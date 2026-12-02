#!/usr/bin/env python3
"""Release helpers used by .github/workflows/release.yml.

Standard library only, so it runs unchanged on the Linux, macOS and Windows runners.
"""

import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.error
import urllib.request
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = "svgmark"
REPO_URL = "https://github.com/container-registry/svgmark"
# Order matters: svgmark depends on svgmark-core, which must be on crates.io first.
CRATES = [("svgmark-core", "crates/svgbob"), ("svgmark", "crates/svgbob_cli")]
FORMULA_TARGETS = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "aarch64-unknown-linux-musl",
    "x86_64-unknown-linux-musl",
]


def crate_version(crate_dir):
    with open(ROOT / crate_dir / "Cargo.toml", "rb") as f:
        return tomllib.load(f)["package"]["version"]


def check_version(args):
    want = args.tag.removeprefix("v")
    for name, crate_dir in CRATES:
        have = crate_version(crate_dir)
        if have != want:
            sys.exit(f"tag {args.tag} does not match {name} version {have}")
    print(f"tag {args.tag} matches crate versions")


def archive_name(version, target):
    ext = "zip" if "windows" in target else "tar.gz"
    return f"{BIN}-v{version}-{target}.{ext}"


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def package(args):
    version = crate_version(CRATES[1][1])
    exe = BIN + (".exe" if "windows" in args.target else "")
    built = ROOT / "target" / args.target / "release" / exe
    out = pathlib.Path(args.out_dir)
    out.mkdir(parents=True, exist_ok=True)
    name = archive_name(version, args.target)
    top = name.removesuffix(".zip").removesuffix(".tar.gz")
    files = {
        exe: built,
        "LICENSE": ROOT / "LICENSE",
        "README.md": ROOT / "README.md",
        # the binary embeds Excalifont, whose OFL must travel with it
        "Excalifont-LICENSE.txt": ROOT / "crates/svgbob_cli/fonts/Excalifont-LICENSE.txt",
    }
    path = out / name
    if name.endswith(".zip"):
        with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
            for arc, src in files.items():
                z.write(src, f"{top}/{arc}")
    else:
        with tarfile.open(path, "w:gz") as t:
            for arc, src in files.items():
                info = t.gettarinfo(str(src), f"{top}/{arc}")
                info.uid = info.gid = 0
                info.uname = info.gname = ""
                with open(src, "rb") as f:
                    t.addfile(info, f)
    (out / f"{name}.sha256").write_text(f"{sha256(path)}  {name}\n")
    print(path)


def sums(args):
    d = pathlib.Path(args.dir)
    lines = [f"{sha256(p)}  {p.name}" for p in sorted(d.iterdir())
             if p.is_file() and not p.name.endswith(".sha256") and p.name != "SHA256SUMS"]
    (d / "SHA256SUMS").write_text("\n".join(lines) + "\n")
    print("\n".join(lines))


def sbom(args):
    """Write <archive>.spdx.json for every archive, from the binary inside it.

    The binaries are built with cargo-auditable, which embeds the resolved dependency
    list; syft reads it back. That describes what was shipped, not what the checkout
    could have built.
    """
    d = pathlib.Path(args.dir)
    archives = sorted(p for p in d.iterdir() if p.name.endswith((".tar.gz", ".zip")))
    if not archives:
        sys.exit(f"no archives in {d}")
    for archive in archives:
        with tempfile.TemporaryDirectory() as tmp:
            if archive.name.endswith(".zip"):
                with zipfile.ZipFile(archive) as z:
                    z.extractall(tmp)
            else:
                with tarfile.open(archive) as t:
                    t.extractall(tmp, filter="data")
            binary = next(p for p in pathlib.Path(tmp).rglob("*")
                          if p.name in (BIN, BIN + ".exe"))
            out = d / f"{archive.name}.spdx.json"
            subprocess.run([args.syft, "scan", f"file:{binary}", "-q",
                            "--source-name", archive.name, "-o", f"spdx-json={out}"], check=True)
            packages = len(json.loads(out.read_text()).get("packages", []))
            # One package means syft found only the file itself: the binary was not
            # built with cargo-auditable and the SBOM would be empty.
            if packages < 2:
                sys.exit(f"{out.name}: no dependencies found; build with `cargo auditable build`")
            print(f"{out} ({packages} packages)")


def read_sums(path):
    result = {}
    for line in pathlib.Path(path).read_text().splitlines():
        digest, name = line.split()
        result[name] = digest
    return result


def formula(args):
    version = args.version.removeprefix("v")
    digests = read_sums(args.sums)
    template = (ROOT / "packaging/homebrew/svgmark.rb").read_text().splitlines()
    text = "\n".join(line for line in template if not line.startswith("# ")) + "\n"
    text = text.replace("@URL_BASE@", args.url_base or f"{REPO_URL}/releases/download/v{version}")
    text = text.replace("@VERSION@", version)
    for target in FORMULA_TARGETS:
        name = archive_name(version, target)
        if name not in digests:
            sys.exit(f"{name} missing from {args.sums}")
        text = text.replace(f"@SHA256_{target}@", digests[name])
    leftover = re.findall(r"@[A-Za-z0-9_-]+@", text)
    if leftover:
        sys.exit(f"unrendered placeholders: {leftover}")
    pathlib.Path(args.out).write_text(text)
    print(f"wrote {args.out}")


def published(name, version):
    req = urllib.request.Request(
        f"https://crates.io/api/v1/crates/{name}/{version}",
        headers={"User-Agent": f"{BIN}-release ({REPO_URL})"})
    try:
        with urllib.request.urlopen(req) as resp:
            return json.load(resp).get("version") is not None
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return False
        raise


def publish_crates(args):
    if not os.environ.get("CARGO_REGISTRY_TOKEN"):
        print("CARGO_REGISTRY_TOKEN not set, skipping crates.io publish")
        return
    for name, crate_dir in CRATES:
        version = crate_version(crate_dir)
        if published(name, version):
            print(f"{name} {version} already on crates.io, skipping")
            continue
        cmd = ["cargo", "publish", "--locked", "-p", name]
        if args.dry_run:
            cmd.append("--dry-run")
        print("+", " ".join(cmd), flush=True)
        subprocess.run(cmd, check=True, cwd=ROOT)


def update_tap(args):
    tap = pathlib.Path(args.tap_dir)
    dest = tap / "Formula" / f"{BIN}.rb"
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(args.formula, dest)
    git = ["git", "-C", str(tap)]
    subprocess.run(git + ["add", str(dest.relative_to(tap))], check=True)
    if subprocess.run(git + ["diff", "--cached", "--quiet"]).returncode == 0:
        print("formula unchanged")
        return
    subprocess.run(git + ["-c", "user.name=github-actions[bot]",
                          "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com",
                          "commit", "-m", f"{BIN} {args.version}"], check=True)
    subprocess.run(git + ["push"], check=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(required=True)

    s = sub.add_parser("check-version", help="fail unless the tag matches the crate versions")
    s.add_argument("tag")
    s.set_defaults(func=check_version)

    s = sub.add_parser("package", help="archive a built binary with a .sha256 file")
    s.add_argument("target")
    s.add_argument("--out-dir", default="dist")
    s.set_defaults(func=package)

    s = sub.add_parser("sums", help="write SHA256SUMS for every archive in a directory")
    s.add_argument("dir")
    s.set_defaults(func=sums)

    s = sub.add_parser("sbom", help="write an SPDX SBOM next to every archive, using syft")
    s.add_argument("dir")
    s.add_argument("--syft", default="syft")
    s.set_defaults(func=sbom)

    s = sub.add_parser("formula", help="render the Homebrew formula from SHA256SUMS")
    s.add_argument("version")
    s.add_argument("sums")
    s.add_argument("out")
    s.add_argument("--url-base", help="override the download URL prefix, e.g. file:///tmp/dist")
    s.set_defaults(func=formula)

    s = sub.add_parser("publish-crates", help="cargo publish every crate not yet on crates.io")
    s.add_argument("--dry-run", action="store_true")
    s.set_defaults(func=publish_crates)

    s = sub.add_parser("update-tap", help="commit and push the formula into a tap checkout")
    s.add_argument("tap_dir")
    s.add_argument("formula")
    s.add_argument("version")
    s.set_defaults(func=update_tap)

    args = p.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
