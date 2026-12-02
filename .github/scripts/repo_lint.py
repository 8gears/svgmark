#!/usr/bin/env python3
"""Repository consistency checks, shared by Taskfile.yml, lefthook.yml and CI.

    repo_lint.py lint                 parse tracked YAML/JSON, action pins, pull_request_target,
                                      crate versions
    repo_lint.py commits [--base REF] conventional commit subject and DCO sign-off per commit
    repo_lint.py commit-msg FILE      the same two checks on one message file (commit-msg hook)
    repo_lint.py dco-pr               DCO check on `gh api .../pulls/N/commits` JSON from stdin
"""

import argparse
import json
import pathlib
import re
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[2]
# Same types as pr-title.yml and the changelog sections in .release-please/config.json.
CONVENTIONAL = re.compile(
    r"^(feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert)(\([^)]+\))?!?: .+")
SIGNOFF = re.compile(r"^Signed-off-by: .+ <[^<>@\s]+@[^<>\s]+>\s*$")
PIN = re.compile(r"@[0-9a-f]{40}\s+#\s*v\d")
USES = re.compile(r"^\s*(?:-\s+)?uses:\s*(\S+)")
CRATES = {"svgmark-core": "crates/svgbob/Cargo.toml", "svgmark": "crates/svgbob_cli/Cargo.toml"}


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True,
                          text=True).stdout


def tracked(*patterns):
    # Tracked files only: a gitignored scratch file must not fail the lint.
    return [ROOT / p for p in git("ls-files", "-z", "--", *patterns).split("\0") if p]


def check_parse():
    import yaml  # imported here so the commit checks run without PyYAML
    errors = []
    for path in tracked("*.yml", "*.yaml"):
        try:
            list(yaml.safe_load_all(path.read_text()))
        except yaml.YAMLError as e:
            errors.append(f"{path.relative_to(ROOT)}: {e}")
    for path in tracked("*.json"):
        try:
            json.loads(path.read_text())
        except json.JSONDecodeError as e:
            errors.append(f"{path.relative_to(ROOT)}: {e}")
    return errors


def check_workflows():
    errors = []
    for path in tracked(".github/workflows/*.yml", ".github/actions/*/action.yml"):
        rel = path.relative_to(ROOT)
        text = path.read_text()
        for n, line in enumerate(text.splitlines(), 1):
            m = USES.match(line)
            if not m or m.group(1).startswith("./"):
                continue
            ref = m.group(1)
            if ref.startswith("docker://"):
                if not re.search(r"@sha256:[0-9a-f]{64}$", ref):
                    errors.append(f"{rel}:{n}: container not pinned by digest: {ref}")
            elif not PIN.search(line):
                errors.append(f"{rel}:{n}: not pinned to a full SHA with a '# vX.Y.Z' comment: {ref}")
        # A pull_request_target job runs with a writable token; checking out the pull
        # request there runs fork code with that token.
        checkout = any((m := USES.match(l)) and m.group(1).startswith("actions/checkout@")
                       for l in text.splitlines())
        if re.search(r"^\s+pull_request_target:", text, re.M) and checkout:
            errors.append(f"{rel}: pull_request_target workflow must not use actions/checkout")
        if re.search(r"(cargo|go|pipx?) install [^|;&\n]*@(latest|main|master)", text):
            errors.append(f"{rel}: unpinned tool install")
    return errors


def check_versions():
    versions = {}
    for name, manifest in CRATES.items():
        with open(ROOT / manifest, "rb") as f:
            versions[name] = tomllib.load(f)["package"]["version"]
    errors = []
    if len(set(versions.values())) != 1:
        errors.append(f"crate versions differ: {versions}")
    with open(ROOT / CRATES["svgmark"], "rb") as f:
        dep = tomllib.load(f)["dependencies"]["svgmark-core"]
    if dep.get("version") != versions["svgmark-core"]:
        errors.append(f"svgmark depends on svgmark-core {dep.get('version')}, "
                      f"crate is {versions['svgmark-core']}")
    return errors


def signed_off(message):
    # Final paragraph only: a sign-off quoted from an upstream body is not this committer's.
    paragraphs = re.split(r"\n\s*\n", "\n".join(
        l for l in message.splitlines() if not l.startswith("#")).strip())
    return any(SIGNOFF.match(l) for l in paragraphs[-1].splitlines())


def message_errors(label, message):
    errors = []
    subject = message.strip().splitlines()[0] if message.strip() else ""
    if not CONVENTIONAL.match(subject):
        errors.append(f"{label}: subject is not a conventional commit: {subject!r} "
                      "(e.g. 'fix(cli): reject empty input')")
    if not signed_off(message):
        errors.append(f"{label}: missing 'Signed-off-by: Name <email>' trailer (git commit -s)")
    return errors


def report(errors):
    for e in errors:
        print(f"ERROR: {e}", file=sys.stderr)
    return 1 if errors else 0


def cmd_lint(_):
    errors = check_parse() + check_workflows() + check_versions()
    if not errors:
        print("repo-lint: ok")
    return report(errors)


def cmd_commits(args):
    try:
        git("rev-parse", "--verify", "--quiet", f"{args.base}^{{commit}}")
    except subprocess.CalledProcessError:
        return report([f"base ref {args.base!r} not found; fetch it or pass --base"])
    errors = []
    for sha in git("rev-list", "--no-merges", f"{args.base}..HEAD").split():
        errors += message_errors(sha[:12], git("log", "-1", "--format=%B", sha))
    if not errors:
        print(f"commits since {args.base}: ok")
    return report(errors)


def cmd_commit_msg(args):
    return report(message_errors("commit", pathlib.Path(args.file).read_text()))


def cmd_dco_pr(_):
    # gh api --paginate prints one JSON array per page, back to back.
    commits = []
    decoder, text, pos = json.JSONDecoder(), sys.stdin.read(), 0
    while pos < len(text.rstrip()):
        page, pos = decoder.raw_decode(text, pos)
        commits += page
        while pos < len(text) and text[pos].isspace():
            pos += 1
    errors = []
    for c in commits:
        # Same exemptions as the dco2 app: merge commits, and authors GitHub itself
        # resolves to a bot account (a git user.name ending in [bot] does not count).
        if len(c["parents"]) > 1 or (c.get("author") or {}).get("type") == "Bot":
            continue
        if not signed_off(c["commit"]["message"]):
            errors.append(f"{c['sha'][:12]} {c['commit']['message'].splitlines()[0]}: "
                          "missing sign-off. Fix with: git rebase --signoff origin/master")
    print(f"checked {len(commits)} commits")
    return report(errors)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = p.add_subparsers(required=True)
    sub.add_parser("lint").set_defaults(func=cmd_lint)
    s = sub.add_parser("commits")
    s.add_argument("--base", default="origin/master")
    s.set_defaults(func=cmd_commits)
    s = sub.add_parser("commit-msg")
    s.add_argument("file")
    s.set_defaults(func=cmd_commit_msg)
    sub.add_parser("dco-pr").set_defaults(func=cmd_dco_pr)
    args = p.parse_args()
    sys.exit(args.func(args))


if __name__ == "__main__":
    main()
