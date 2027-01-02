#!/usr/bin/env python3
import json
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CREDITS = ROOT / "credits"
FIELDS = ("name", "by", "purpose", "link", "licence", "text", "apps")
CARGO = {
    "core/Cargo.toml": ("android", "windows"),
    "desktop/link/Cargo.toml": ("windows",),
    "windows/native/engine/Cargo.toml": ("windows",),
    "windows/native/app/Cargo.toml": ("windows",),
}
GRADLE = "android/app/build.gradle.kts"


def cargo_packages(manifest):
    tables = [manifest, *manifest.get("target", {}).values()]
    return {
        name
        for table in tables
        for name in table.get("dependencies", {})
        if not name.startswith("tether-")
    }


def gradle_packages(script):
    return set(re.findall(r'^\s*(?:implementation|api|runtimeOnly)\((?:platform\()?"([^":]+:[^":]+)', script, re.M))


def main():
    groups = json.loads((CREDITS / "credits.json").read_text(encoding="utf-8"))
    credits = [credit for group in groups for credit in group["credits"]]
    licences = {path.stem for path in (CREDITS / "licences").glob("*.txt")}
    problems = []

    for credit in credits:
        name = credit.get("name", "An entry without a name")
        missing = [field for field in FIELDS if not credit.get(field)]
        if missing:
            problems.append(f"{name} has no {', '.join(missing)}")
            continue
        if not credit["link"].startswith("https://"):
            problems.append(f"{name} needs an https link")
        if credit["text"] not in licences:
            problems.append(f"{name} needs credits/licences/{credit['text']}.txt")
        if not set(credit["apps"]) <= {"android", "windows"}:
            problems.append(f"{name} names an app other than android or windows")
    names = [credit.get("name") for credit in credits]
    for name in sorted({name for name in names if name and names.count(name) > 1}):
        problems.append(f"{name} is listed twice")
    for unused in sorted(licences - {credit.get("text") for credit in credits}):
        problems.append(f"credits/licences/{unused}.txt belongs to no entry")

    used = [(GRADLE, "android", package) for package in gradle_packages((ROOT / GRADLE).read_text(encoding="utf-8"))]
    for path, apps in CARGO.items():
        packages = cargo_packages(tomllib.loads((ROOT / path).read_text(encoding="utf-8")))
        used += [(path, app, package) for app in apps for package in packages]
    credited = {
        (app, package)
        for credit in credits
        for app in credit.get("apps", [])
        for package in credit.get("packages", [])
    }
    for path, app, package in sorted(used):
        if (app, package) not in credited:
            problems.append(f"{package} in {path} has no credit for {app}")

    for problem in problems:
        print(f"::error::{problem}")
    if problems:
        sys.exit("Add what is missing to credits/credits.json. AGENTS.md says how.")
    print(f"{len(credits)} credits cover {len({(app, package) for _, app, package in used})} packages")


main()
