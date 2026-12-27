#!/usr/bin/env python3
"""Diff-scoped quality floor guard enforcing CONSTRAINTS.md rules.

Exit codes:
  0  clean
  1  one or more floor violations found
  2  guard could not execute (git failure, invalid repo)
"""

from __future__ import annotations

import argparse
import datetime as dt
import pathlib
import re
import subprocess
import sys

SUPPRESSION_RE = re.compile(
    r"#\[\s*allow\s*\(\s*(?:dead_code|clippy::|unused|warnings)\b"
)
UNFINISHED_RE = re.compile(
    r"\btodo!\s*\(|\bunimplemented!\s*\(|//\s*TODO\b"
)
IGNORE_RE = re.compile(r"#\[\s*ignore\b")
BANNED_TERM_RE = re.compile(
    r"\bbloom\b|\bsesl9\b|authentic\s+one\s+ui"
    r"|one\s*ui[\s-]*(?:style|like|clone|inspired|look)"
    r"|samsung[\s-]*(?:style|like|clone|flasher)"
    r"|xiaomi\s+countdown",
    re.IGNORECASE,
)
ASSERT_RE = re.compile(r"\b(?:assert|assert_eq|assert_ne)!\s*\(")
NUMBER_RE = re.compile(r"\d+(?:\.\d+)?")
DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
HUNK_RE = re.compile(r"^@@ -(\d+)(?:,\d+)? \+(\d+)")
EXCEPTION_ROW_RE = re.compile(r"^\|\s*[A-Za-z0-9_-]+\s*\|")


def bail(msg: str) -> None:
    print(f"check_floor: {msg}", file=sys.stderr)
    sys.exit(2)


def run_git(
    args: list[str],
    cwd: pathlib.Path,
    allow_diff_exit: bool = False,
) -> str | None:
    try:
        proc = subprocess.run(
            ["git", *args],
            cwd=cwd,
            text=True,
            encoding="utf-8",
            errors="replace",
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=False,
        )
    except OSError as exc:
        bail(f"failed to run git: {exc}")
    if proc.returncode == 0:
        return proc.stdout
    if allow_diff_exit and proc.returncode == 1:
        return proc.stdout
    return None


def load_active_exceptions(root: pathlib.Path) -> list[tuple[str, str]]:
    constraints = root / "CONSTRAINTS.md"
    if not constraints.is_file():
        return []
    today = dt.date.today()
    in_exc = False
    active: list[tuple[str, str]] = []
    for raw in constraints.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line.startswith("## "):
            in_exc = line.lower() == "## exceptions"
            continue
        if not in_exc or not line.startswith("|"):
            continue
        cols = [c.strip() for c in line.strip("|").split("|")]
        if len(cols) < 6 or cols[0].lower() == "id" or set(cols[0]) <= {"-", " "}:
            continue
        if not DATE_RE.match(cols[5]):
            continue
        if dt.date.fromisoformat(cols[5]) >= today:
            active.append((cols[1].lower(), cols[2].strip("`")))
    return active


def is_exempt(rel_path: str, rule: str, exceptions: list[tuple[str, str]]) -> bool:
    norm = rel_path.replace("\\", "/")
    rule_low = rule.lower()
    for exc_rule, exc_path in exceptions:
        if exc_path and (norm == exc_path or norm.startswith(exc_path.rstrip("*"))):
            if rule_low in exc_rule or exc_rule in ("floor", "all"):
                return True
    return False


def is_code_target(rel_path: str) -> bool:
    norm = rel_path.replace("\\", "/")
    if norm == "Cargo.toml":
        return True
    if norm.startswith("crates/") and (norm.endswith(".rs") or norm.endswith("Cargo.toml")):
        return True
    return False


def is_test_path(rel_path: str) -> bool:
    norm = rel_path.replace("\\", "/")
    return (
        "/tests/" in norm
        or norm.startswith("tests/")
        or norm.endswith("_test.rs")
        or norm.endswith("/tests.rs")
    )


def strip_git_prefix(raw_path: str) -> str:
    cleaned = raw_path.strip().rstrip("\t")
    if cleaned.startswith(("a/", "b/")):
        return cleaned[2:]
    return cleaned


def scan_all_files_as_added(root: pathlib.Path) -> list[tuple[str, int, str]]:
    """Fallback used when the repository has no commits or merge-base yet."""
    tracked = run_git(["ls-files"], root)
    untracked = run_git(["ls-files", "--others", "--exclude-standard"], root)
    if tracked is None or untracked is None:
        bail("could not enumerate repository files")
    rel_paths = sorted({p for p in (tracked + "\n" + untracked).splitlines() if p.strip()})
    added: list[tuple[str, int, str]] = []
    for rel in rel_paths:
        if not is_code_target(rel):
            continue
        full = root / rel
        if not full.is_file():
            continue
        text = full.read_text(encoding="utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), start=1):
            added.append((rel, lineno, line))
    return added


def parse_diff(
    diff_text: str,
) -> tuple[list[tuple[str, int, str]], list[tuple[str, int, str]], list[str]]:
    """Return (added, removed, deleted_files) without exposing line contents in reports."""
    added: list[tuple[str, int, str]] = []
    removed: list[tuple[str, int, str]] = []
    deleted: list[str] = []
    cur_file = ""
    old_file = ""
    in_header = False
    old_line = 0
    new_line = 0
    for line in diff_text.splitlines():
        if line.startswith("diff "):
            in_header = True
        elif line.startswith("@@"):
            in_header = False
            m = HUNK_RE.match(line)
            if m:
                old_line = int(m.group(1))
                new_line = int(m.group(2))
        elif in_header:
            if line.startswith("--- "):
                old_file = strip_git_prefix(line[4:])
            elif line.startswith("+++ "):
                new_file = strip_git_prefix(line[4:])
                cur_file = old_file if new_file == "/dev/null" else new_file
                if new_file == "/dev/null":
                    deleted.append(cur_file)
        elif line.startswith("+"):
            added.append((cur_file, new_line, line[1:]))
            new_line += 1
        elif line.startswith("-"):
            removed.append((old_file, old_line, line[1:]))
            old_line += 1
        elif line.startswith(" "):
            old_line += 1
            new_line += 1
    return added, removed, deleted


def check_constraints_weakened(
    removed: list[tuple[str, int, str]],
    added: list[tuple[str, int, str]],
) -> list[tuple[str, str]]:
    """Detect removed floor bullets, lowered thresholds, or newly added exception rows."""
    findings: list[tuple[str, str]] = []
    removed_constraints = [(ln, txt) for f, ln, txt in removed if f == "CONSTRAINTS.md"]
    added_constraints = [(ln, txt) for f, ln, txt in added if f == "CONSTRAINTS.md"]

    added_bullets = [txt.strip() for _, txt in added_constraints if txt.lstrip().startswith("- ")]
    added_nums_by_key: dict[str, list[float]] = {}
    added_rows_by_key: dict[str, list[str]] = {}
    for ln, txt in added_constraints:
        if EXCEPTION_ROW_RE.match(txt.strip()) and "| id |" not in txt.lower():
            findings.append(("constraints-new-exception", f"CONSTRAINTS.md:{ln}"))
        if txt.lstrip().startswith("|"):
            cols = [c.strip() for c in txt.strip().strip("|").split("|")]
            key = cols[0].lower()
            added_rows_by_key[key] = cols
            nums = [float(n) for n in NUMBER_RE.findall(txt)]
            if nums:
                added_nums_by_key[key] = nums

    for ln, txt in removed_constraints:
        stripped = txt.strip()
        if stripped.startswith("- "):
            prefix = stripped.split(":", 1)[0]
            if not any(b.startswith(prefix) for b in added_bullets):
                findings.append(("constraints-floor-removed", f"CONSTRAINTS.md:{ln}"))
        elif stripped.startswith("|") and "| id |" not in stripped.lower():
            old_cols = [c.strip() for c in stripped.strip("|").split("|")]
            key = old_cols[0].lower()
            new_cols = added_rows_by_key.get(key)
            if (
                len(old_cols) >= 3
                and old_cols[1].lower().startswith("tbd")
                and new_cols is not None
                and len(new_cols) >= 3
                and new_cols[2] == old_cols[2]
            ):
                continue
            old_nums = [float(n) for n in NUMBER_RE.findall(stripped)]
            if not old_nums:
                continue
            new_nums = added_nums_by_key.get(key)
            if new_nums is None or any(n > o for n, o in zip(new_nums, old_nums)):
                findings.append(("constraints-threshold-weakened", f"CONSTRAINTS.md:{ln}"))
    return findings


def check_commit_messages(
    root: pathlib.Path,
    merge_base: str | None,
) -> list[tuple[str, str]]:
    """Reject commit messages containing banned legacy or imitation terms."""
    head_sha = run_git(["rev-parse", "HEAD"], root)
    if not head_sha:
        return []
    head_sha = head_sha.strip()
    if merge_base and merge_base != "HEAD" and merge_base != head_sha:
        log_args = ["log", "--format=%h%x1f%B%x1e", f"{merge_base}..HEAD"]
    else:
        log_args = ["log", "-1", "--format=%h%x1f%B%x1e", "HEAD"]
    raw_log = run_git(log_args, root)
    if not raw_log:
        return []
    findings: list[tuple[str, str]] = []
    for entry in raw_log.split("\x1e"):
        if "\x1f" not in entry:
            continue
        short_sha, message = entry.split("\x1f", 1)
        if BANNED_TERM_RE.search(message):
            findings.append(("banned-term-commit", f"commit:{short_sha.strip()}"))
    return findings


def main() -> int:
    parser = argparse.ArgumentParser(description="Check Asgard quality floor.")
    parser.add_argument("--base", default="origin/main", help="Git ref to diff against")
    args = parser.parse_args()

    cwd = pathlib.Path(__file__).resolve().parent.parent
    top = run_git(["rev-parse", "--show-toplevel"], cwd)
    if not top:
        bail("not inside a git work tree")
    root = pathlib.Path(top.strip())
    exceptions = load_active_exceptions(root)

    added: list[tuple[str, int, str]] = []
    removed: list[tuple[str, int, str]] = []
    deleted: list[str] = []

    has_head = run_git(["rev-parse", "--verify", "HEAD"], root) is not None
    merge_base = None
    if has_head:
        mb = run_git(["merge-base", args.base, "HEAD"], root)
        if mb:
            merge_base = mb.strip()
        elif args.base == "origin/main":
            # Single-branch local repos without origin/main diff against HEAD.
            merge_base = "HEAD"

    if not has_head or not merge_base:
        mode = "full-scan"
        added = scan_all_files_as_added(root)
    else:
        mode = f"diff:{merge_base[:7]}"
        tracked_diff = run_git(["diff", "--unified=0", merge_base, "--"], root)
        if tracked_diff is None:
            bail(f"could not diff against {merge_base}")
        untracked_out = run_git(["ls-files", "--others", "--exclude-standard"], root)
        if untracked_out is None:
            bail("could not list untracked files")
        parts = [tracked_diff]
        for rel in untracked_out.splitlines():
            if not rel.strip():
                continue
            d = run_git(
                ["diff", "--no-index", "--unified=0", "--", "/dev/null", rel],
                root,
                allow_diff_exit=True,
            )
            if d is None:
                bail(f"could not diff untracked file {rel}")
            parts.append(d)
        added, removed, deleted = parse_diff("\n".join(parts))

    # Report only (rule, file:line) — never echo matched source text.
    findings: list[tuple[str, str]] = []

    for rel, lineno, text in added:
        if not is_code_target(rel):
            continue
        loc = f"{rel}:{lineno}"
        if SUPPRESSION_RE.search(text) and not is_exempt(rel, "silenced-checker", exceptions):
            findings.append(("silenced-checker", loc))
        if UNFINISHED_RE.search(text) and not is_exempt(rel, "unfinished-work", exceptions):
            findings.append(("unfinished-work", loc))
        if IGNORE_RE.search(text) and not is_exempt(rel, "test-made-easier", exceptions):
            findings.append(("test-made-easier", loc))
        if BANNED_TERM_RE.search(text) and not is_exempt(rel, "banned-term", exceptions):
            findings.append(("banned-term", loc))

    for rel in deleted:
        if is_test_path(rel):
            findings.append(("test-deleted", f"{rel} (deleted)"))

    for rel, lineno, text in removed:
        if is_test_path(rel) and rel not in deleted and ASSERT_RE.search(text):
            findings.append(("assertion-removed", f"{rel}:{lineno} (removed)"))

    if removed or any(f == "CONSTRAINTS.md" for f, _, _ in added):
        findings.extend(check_constraints_weakened(removed, added))

    if has_head:
        findings.extend(check_commit_messages(root, merge_base))

    print(f"check_floor ({mode}): {len(findings)} finding(s)")
    for rule, where in findings:
        print(f"FAIL  {rule}: {where}")

    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
