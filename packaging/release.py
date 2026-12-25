#!/usr/bin/env python3
"""Release helpers used by .github/workflows/release.yml.

Standard library only, so it runs unchanged on the Linux, macOS and Windows runners.
"""

import argparse
import base64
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
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = "svgmark"
REPO_URL = "https://github.com/8gears/svgmark"
# The `svgmark` project of the 8gears registry: images, release archives and crates.
REGISTRY = "8gears.container-registry.com"
PROJECT = "svgmark"
IMAGE = f"{REGISTRY}/{PROJECT}/{BIN}"
DIST_REPO = f"{PROJECT}/dist"
CARGO_INDEX = f"https://{REGISTRY}/pkg/cargo/{PROJECT}/"
CRATES_IO_INDEX = "https://index.crates.io/"
# Has to equal the audience of the registry's trusted issuer `github`, scheme included.
OIDC_AUDIENCE = f"https://{REGISTRY}"
IMAGE_TARGETS = {"amd64": "x86_64-unknown-linux-musl", "arm64": "aarch64-unknown-linux-musl"}
# Order matters: svgmark depends on svgmark-core, which must be in the registry first.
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
        "Excalifont-LICENSE.txt": ROOT / "crates/svgbob/fonts/Excalifont-LICENSE.txt",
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
    text = "\n".join(line for line in template if not line.startswith("#")) + "\n"
    text = text.replace("@VERSION@", version)
    for target in FORMULA_TARGETS:
        name = archive_name(version, target)
        if name not in digests:
            sys.exit(f"{name} missing from {args.sums}")
        # push-binaries stores each archive as a blob, so its checksum is its address
        url = (f"{args.url_base}/{name}" if args.url_base
               else f"https://{REGISTRY}/v2/{DIST_REPO}/blobs/sha256:{digests[name]}")
        text = text.replace(f"@URL_{target}@", url)
        text = text.replace(f"@SHA256_{target}@", digests[name])
    leftover = re.findall(r"@[A-Za-z0-9_-]+@", text)
    if leftover:
        sys.exit(f"unrendered placeholders: {leftover}")
    pathlib.Path(args.out).write_text(text)
    print(f"wrote {args.out}")


def push_binaries(args):
    version = args.version.removeprefix("v")
    d = pathlib.Path(args.dir)
    # Everything SHA256SUMS lists, or `sha256sum -c` fails on a complete download.
    names = [line.split()[1] for line in (d / "SHA256SUMS").read_text().splitlines()]
    missing = [n for n in names if not (d / n).is_file()]
    if missing or not any(n.endswith((".tar.gz", ".zip")) for n in names):
        sys.exit(f"missing in {d}: {', '.join(missing) or 'archives'}")
    types = {".gz": "application/gzip", ".zip": "application/zip", ".json": "application/spdx+json"}
    files = [f"{n}:{types[pathlib.Path(n).suffix]}" for n in names] + ["SHA256SUMS:text/plain"]
    # Run inside the directory: oras records the path it is given as the file name.
    subprocess.run(["oras", "push", f"{REGISTRY}/{DIST_REPO}:{version},latest",
                    "--artifact-type", "application/vnd.svgmark.release.v1",
                    "--annotation", f"org.opencontainers.image.source={REPO_URL}",
                    "--annotation", f"org.opencontainers.image.version={version}",
                    *files], check=True, cwd=d)


def push_image(args):
    version = args.version.removeprefix("v")
    with tempfile.TemporaryDirectory() as tmp:
        for arch, target in IMAGE_TARGETS.items():
            name = archive_name(version, target)
            with tarfile.open(pathlib.Path(args.dir) / name) as t:
                member = t.getmember(f"{name.removesuffix('.tar.gz')}/{BIN}")
                member.name = f"{BIN}-{arch}"
                t.extract(member, tmp, filter="data")
        cmd = ["docker", "buildx", "build", "--build-context", f"build={tmp}",
               "--platform", args.platform,
               "--label", f"org.opencontainers.image.source={REPO_URL}",
               "--label", f"org.opencontainers.image.version={version}",
               "--tag", f"{IMAGE}:{version}", "--tag", f"{IMAGE}:latest",
               "--load" if args.load else "--push", str(ROOT)]
        print("+", " ".join(cmd), flush=True)
        subprocess.run(cmd, check=True)


def index_entry(index, name, version):
    """The sparse index entry of one version, or None if it is not published."""
    req = urllib.request.Request(f"{index}{name[:2]}/{name[2:4]}/{name}",
                                 headers={"User-Agent": f"{BIN}-release ({REPO_URL})"})
    try:
        with urllib.request.urlopen(req) as resp:
            entries = [json.loads(line) for line in resp.read().splitlines() if line]
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        raise
    return next((e for e in entries if e["vers"] == version), None)


def check_index_entry(entry):
    # An unset target or registry must be null. Cargo reads "" as a platform that never
    # matches and as an invalid registry URL, so the crate uploads but cannot be installed.
    broken = [d["name"] for d in entry["deps"] if d.get("target") == "" or d.get("registry") == ""]
    if broken:
        sys.exit(f"{entry['name']} {entry['vers']}: the registry index has an empty target or "
                 f"registry for {', '.join(broken)}; cargo cannot resolve it. "
                 "Upgrade the registry, then re-run this job.")


def oidc_token():
    """A short-lived GitHub token that the registry maps to its federated robot account."""
    url, bearer = (os.environ.get(f"ACTIONS_ID_TOKEN_REQUEST_{k}") for k in ("URL", "TOKEN"))
    if not (url and bearer):
        sys.exit("no OIDC token available: run in a GitHub Actions job with `id-token: write`")
    req = urllib.request.Request(f"{url}&audience={urllib.parse.quote(OIDC_AUDIENCE, safe='')}",
                                 headers={"Authorization": f"Bearer {bearer}"})
    with urllib.request.urlopen(req) as resp:
        token = json.load(resp)["value"]
    print(f"::add-mask::{token}", flush=True)
    return token


def registry_login(args):
    # The registry ignores the user name and picks the robot account from the token's claims.
    subprocess.run(["docker", "login", REGISTRY, "--username", "jwt", "--password-stdin"],
                   input=oidc_token(), text=True, check=True)


def registry_token():
    # Requested per upload, because packaging can outlast the token. Cargo sends it verbatim as
    # the Authorization header, so the scheme is part of it.
    basic = base64.b64encode(f"jwt:{oidc_token()}".encode()).decode()
    print(f"::add-mask::{basic}", flush=True)
    return f"Basic {basic}"


def cargo_publish(root, registry, index, token_var, get_token):
    # Packaging runs the build scripts of every dependency, so keep the credentials out of its
    # environment. That stops accidental leaks; it does not isolate a hostile build script,
    # which runs as the same user.
    clean = {k: v for k, v in os.environ.items()
             if not k.startswith("ACTIONS_ID_TOKEN_") and k != token_var}
    clean["CARGO_REGISTRIES_SVGMARK_INDEX"] = f"sparse+{index}"
    for name, crate_dir in CRATES:
        version = crate_version(crate_dir)
        entry = index_entry(index, name, version)
        if entry:
            print(f"{name} {version} already published, skipping")
        else:
            for step in ["package"], ["publish", "--no-verify"]:
                env = {**clean, token_var: get_token()} if step[0] == "publish" else clean
                cmd = ["cargo", *step, "--locked", "--registry", registry, "-p", name]
                print("+", " ".join(cmd), flush=True)
                subprocess.run(cmd, check=True, cwd=root, env=env)
            for _ in range(12):
                entry = index_entry(index, name, version)
                if entry:
                    break
                time.sleep(5)
            else:
                sys.exit(f"{name} {version} was uploaded but is not in the index")
        check_index_entry(entry)


def publish_crates(args):
    cargo_publish(ROOT, "svgmark", args.index, "CARGO_REGISTRIES_SVGMARK_TOKEN", registry_token)


def crates_io_tree(dest):
    """Export HEAD with manifests for crates.io, which rejects dependencies on other registries."""
    archive = subprocess.run(["git", "archive", "HEAD"], cwd=ROOT, check=True, stdout=subprocess.PIPE)
    subprocess.run(["tar", "-x", "-C", str(dest)], input=archive.stdout, check=True)
    for _, crate_dir in CRATES:
        manifest = dest / crate_dir / "Cargo.toml"
        text = manifest.read_text().replace('publish = ["svgmark"]', 'publish = ["crates-io"]')
        manifest.write_text(text.replace(f', registry-index = "sparse+{CARGO_INDEX}"', ""))


def publish_crates_io(args):
    token = os.environ.get("CARGO_REGISTRY_TOKEN") or sys.exit("CARGO_REGISTRY_TOKEN is not set")
    with tempfile.TemporaryDirectory() as tmp:
        crates_io_tree(pathlib.Path(tmp))
        cargo_publish(tmp, "crates-io", CRATES_IO_INDEX, "CARGO_REGISTRY_TOKEN", lambda: token)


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

    s = sub.add_parser("registry-login", help="docker login with the job's OIDC token")
    s.set_defaults(func=registry_login)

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

    s = sub.add_parser("push-binaries", help="push the archives to the registry with oras")
    s.add_argument("version")
    s.add_argument("dir")
    s.set_defaults(func=push_binaries)

    s = sub.add_parser("push-image", help="build the image from the Linux archives and push it")
    s.add_argument("version")
    s.add_argument("dir")
    s.add_argument("--platform", default=",".join(f"linux/{a}" for a in IMAGE_TARGETS))
    s.add_argument("--load", action="store_true", help="load into the local Docker, do not push; needs a single --platform")
    s.set_defaults(func=push_image)

    s = sub.add_parser("publish-crates", help="cargo publish every crate not yet in the registry")
    s.add_argument("--index", default=CARGO_INDEX, help="sparse index URL, for a local test; "
                   "change registry-index in crates/svgbob_cli/Cargo.toml to match")
    s.set_defaults(func=publish_crates)

    s = sub.add_parser("publish-crates-io", help="the same for crates.io, with CARGO_REGISTRY_TOKEN")
    s.set_defaults(func=publish_crates_io)

    s = sub.add_parser("update-tap", help="commit and push the formula into a tap checkout")
    s.add_argument("tap_dir")
    s.add_argument("formula")
    s.add_argument("version")
    s.set_defaults(func=update_tap)

    args = p.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
