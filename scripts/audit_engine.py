#!/usr/bin/env python3
"""Audit the engine's locked Python packages for known vulnerabilities.

Runs pip-audit on every engine lock (scripts/engine-locks), accepting only the advisories
listed in scripts/engine-locks/audit-ignore.txt. Each entry names the exact package
version it covers; an entry that no lock still pins fails the audit, so accepted
advisories leave with the upgrade that fixes them instead of lingering.

Usage: python3 scripts/audit_engine.py   (needs uv)
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

LOCKS = Path(__file__).resolve().parent / "engine-locks"
IGNORE = LOCKS / "audit-ignore.txt"
PIP_AUDIT = "pip-audit==2.10.1"
PIN = re.compile(r"^([A-Za-z0-9._-]+)==([^\s\\;]+)", re.M)


def normalize(name: str) -> str:
    return re.sub(r"[-_.]+", "-", name).lower()


def accepted(text: str) -> list[tuple[str, str, str, str]]:
    """(advisory id, package, version, reason) for each entry of the ignore list."""
    entries = []
    for number, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split(maxsplit=2)
        if len(parts) < 3 or "==" not in parts[1]:
            raise ValueError(
                f"{IGNORE.name}:{number}: expected '<id> <package>==<version> <reason>'")
        package, version = parts[1].split("==", 1)
        entries.append((parts[0], normalize(package), version, parts[2]))
    return entries


def locks() -> list[Path]:
    return sorted(path for path in LOCKS.glob("*.txt") if path != IGNORE)


def stale(entries: list[tuple[str, str, str, str]], texts: list[str]) -> list[str]:
    """Entries whose exact package version no lock pins any more."""
    pinned = {(normalize(name), version)
              for text in texts for name, version in PIN.findall(text)}
    return [f"{vid} ({package}=={version})" for vid, package, version, _ in entries
            if (package, version) not in pinned]


def main() -> int:
    files = locks()
    try:
        entries = accepted(IGNORE.read_text(encoding="utf-8"))
    except ValueError as error:
        print(error, file=sys.stderr)
        return 1
    left = stale(entries, [f.read_text(encoding="utf-8") for f in files])
    if left:
        print("No lock pins these accepted versions any more; remove them from "
              f"{IGNORE.name}: {', '.join(left)}", file=sys.stderr)
        return 1
    for vid, package, version, reason in entries:
        print(f"Accepted: {vid} in {package} {version}: {reason}")
    ignores = [arg for vid, *_ in entries for arg in ("--ignore-vuln", vid)]
    failed = False
    for lock in files:
        print(f"== {lock.relative_to(LOCKS.parent.parent)}", flush=True)
        run = subprocess.run(["uvx", PIP_AUDIT, "-r", str(lock), "--no-deps", "--disable-pip",
                              "--progress-spinner", "off", *ignores])
        failed |= run.returncode != 0
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
