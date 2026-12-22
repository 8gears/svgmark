# Security Policy

## Reporting a vulnerability

**Do not open a public issue, discussion or pull request for a security problem.**

Report it through a
[private security advisory](https://github.com/8gears/svgmark/security/advisories/new).
That keeps the report, the discussion, the fix and the eventual CVE in one place.

Include what you have: the affected version or commit, the input that triggers the problem,
reproduction steps, and the impact you believe it has. A partial report is better than none.

## What happens next

| Stage | Target |
|-------|--------|
| Acknowledgement that a person has the report | 3 working days |
| Assessment: valid, severity, affected versions | 10 working days |
| Fix or documented mitigation | driven by severity, tracked in the advisory |
| Public advisory and release | coordinated with the reporter |

Severity is expressed in CVSS v3.1. If a report is rejected you get the reasoning.

## Coordinated disclosure

- Default embargo is **90 days** from acknowledgement, or until a fix ships, whichever comes first.
- We request a CVE and publish a GitHub Security Advisory when the fix is released.
- Reporters are credited unless they ask not to be.
- If a vulnerability is actively exploited we may shorten the embargo, and tell you when we do.

We will not pursue legal action against anyone who researches and reports in good faith under this
policy and does not access, modify or exfiltrate other people's data. There is no bug bounty.

## Supported versions

| Version | Supported |
|---------|-----------|
| Latest minor release | Yes |
| Older | No |

## Scope

svgmark turns untrusted text into SVG, and the output is often embedded in web pages. In scope:

- input that makes `svgmark-core` or the CLI panic, hang or use unbounded memory or time
- output that injects markup or script into the SVG: text, color tags and the legend's raw CSS
  must not escape their element
- the HTTP service, `svgmark --service` (`crates/svgbob_cli/src/service`)
- the build and release pipeline and the published artifacts (binaries, container image, crates,
  Homebrew formula)

Out of scope: vulnerabilities in dependencies with no exploitable path through svgmark (report those
upstream; `cargo deny` tracks RustSec advisories), and issues that need an already-compromised host.

Problems that svgbob shares, in code svgmark did not change, are also reported to
[svgbob](https://github.com/ivanceras/svgbob), and the fix is tracked here.

## What each release carries

- Archives for every platform with `SHA256SUMS`.
- An SPDX SBOM per archive, read from the dependency list cargo-auditable embeds in the binary.
- GitHub build provenance attestations for the archives and SBOMs.
- The same archives, SBOMs and `SHA256SUMS` on `8gears.container-registry.com/svgmark/dist`, which Homebrew installs from,
  and an image with the Linux binaries from those archives.

Verify a download:

```bash
gh attestation verify svgmark-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz --repo 8gears/svgmark
sha256sum -c SHA256SUMS --ignore-missing
```
