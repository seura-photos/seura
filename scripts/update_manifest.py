#!/usr/bin/env python3
"""Write the website's update manifests for a published release (SET-4).

    python3 scripts/update_manifest.py v0.6.1 <folder of the website repository>

Seura reads `updates/latest.json` (releases) or `updates/beta.json` (releases
and pre-releases) on the website. A release is written to both, a pre-release
only to `beta.json`. Run it once the release is published, then open the
website pull request: users are offered the version when that's merged.

    python3 scripts/update_manifest.py --check <version> <.sig file>...

only checks that signatures are for that version and by the key Seura is built
to trust: the Tauri CLI merely warns about another key, and every copy of Seura
would refuse the update. The release workflow runs it.

Needs the GitHub CLI. It refuses a draft, a release without a signed package
for every platform, and a version no newer than the one already offered.
"""

import base64
import json
import re
import subprocess
import sys
from pathlib import Path

REPOSITORY = "seura-photos/seura"
# The updater's name for each platform, and how its package's name ends.
CONFIG = Path(__file__).parent.parent / "src-tauri" / "tauri.conf.json"
PACKAGES = {"windows-x86_64": "-setup.exe", "darwin-aarch64": ".app.tar.gz"}


def main():
    if len(sys.argv) > 3 and sys.argv[1] == "--check":
        for path in sys.argv[3:]:
            check_signature(path, Path(path).read_text(encoding="utf-8"), sys.argv[2])
            print(f"{path}: signed for {sys.argv[2]} by the key Seura trusts")
        return
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    tag, website = sys.argv[1], Path(sys.argv[2])
    if not (website / "CNAME").is_file() and not (website / "updates").is_dir():
        sys.exit(f"{website} doesn't look like the website's repository")
    release = json.loads(
        gh("release", "view", tag, "--json", "tagName,isDraft,isPrerelease,publishedAt,assets")
    )
    if release["isDraft"]:
        sys.exit(f"{tag} is still a draft: publish it first")
    manifest = make_manifest(release, signature_of(tag))
    pre_release = release["isPrerelease"] or is_pre_release(manifest["version"])
    for name in ["beta.json"] if pre_release else ["beta.json", "latest.json"]:
        write(website / "updates" / name, manifest)


def make_manifest(release, signature):
    """The manifest for `release`, with `signature(name)` reading a .sig file."""
    names = {asset["name"]: asset["url"] for asset in release["assets"]}
    version = release["tagName"].removeprefix("v")
    platforms = {}
    for platform, ending in PACKAGES.items():
        found = [name for name in names if name.endswith(ending)]
        if len(found) != 1 or f"{found[0]}.sig" not in names:
            sys.exit(f"{platform}: expected one *{ending} with its .sig, found {found}")
        signed = signature(f"{found[0]}.sig").strip()
        check_signature(f"{found[0]}.sig", signed, version)
        platforms[platform] = {"signature": signed, "url": names[found[0]]}
    return {
        "version": version,
        "pub_date": release["publishedAt"],
        "platforms": platforms,
    }


def check_signature(name, signature, version):
    trusted = json.loads(CONFIG.read_text(encoding="utf-8"))["plugins"]["updater"]["pubkey"]
    if key_of(signature) != key_of(trusted):
        sys.exit(f"{name}: not signed with the key Seura trusts")
    comment = base64.b64decode(signature).decode().splitlines()[2]
    if f"version:{version}" not in comment.split("\t"):
        sys.exit(f"{name}: not signed for version {version}: {comment}")


def key_of(minisign):
    """The id of the key in a minisign public key or signature: two bytes for
    the algorithm, then eight for the key."""
    return base64.b64decode(base64.b64decode(minisign).decode().splitlines()[1])[2:10]


def write(path, manifest):
    if path.exists():
        offered = json.loads(path.read_text(encoding="utf-8"))["version"]
        if order(manifest["version"]) <= order(offered):
            sys.exit(f"{path} already offers {offered}")
    path.parent.mkdir(exist_ok=True)
    text = json.dumps(manifest, indent=2) + "\n"
    path.write_text(text, encoding="utf-8", newline="\n")
    print(f"Wrote {path}: {manifest['version']}")


def is_pre_release(version):
    return version.startswith("0.") or "-" in version


def order(version):
    """A key that sorts versions, with 1.0.0-beta.2 before 1.0.0."""
    match = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?", version)
    if not match:
        sys.exit(f"{version} isn't a version like 0.6.1")
    *numbers, suffix = match.groups()
    parts = [(0, int(p), "") if p.isdigit() else (1, 0, p) for p in (suffix or "").split(".")]
    return ([int(n) for n in numbers], suffix is None, parts)


def signature_of(tag):
    return lambda name: gh("release", "download", tag, "--pattern", name, "--output", "-")


def gh(*arguments):
    command = ["gh", *arguments, "--repo", REPOSITORY]
    done = subprocess.run(command, capture_output=True, encoding="utf-8")
    if done.returncode:
        sys.exit(done.stderr.strip())
    return done.stdout


if __name__ == "__main__":
    main()
