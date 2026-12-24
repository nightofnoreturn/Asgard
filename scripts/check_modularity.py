#!/usr/bin/env python3
"""Enforce file modularity, function length, and crate boundary rules."""

from __future__ import annotations

import datetime as dt
import pathlib
import re
import sys
from typing import Iterable

FILE_SOFT_LIMIT = 350
FILE_HARD_LIMIT = 500
FN_SOFT_LIMIT = 80
FN_HARD_LIMIT = 120

CORE_FORBIDDEN_CRATES = re.compile(
    r"\b(?:egui|eframe|egui_twoui|egui-twoui|rfd|image)\b"
)
FN_DECL_RE = re.compile(
    r"^\s*(?:pub(?:\s*\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(?:const\s+)?(?:extern\s+\"[^\"]*\"\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)\b"
)
CFG_TEST_RE = re.compile(r"#\[\s*cfg\s*\(\s*test\s*\)\s*\]")
DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def repo_root() -> pathlib.Path:
    return pathlib.Path(__file__).resolve().parent.parent


def load_active_exceptions(root: pathlib.Path) -> list[tuple[str, str]]:
    """Return active (rule_lower, path_glob_fragment) pairs from CONSTRAINTS.md."""
    constraints_path = root / "CONSTRAINTS.md"
    if not constraints_path.is_file():
        return []
    today = dt.date.today()
    in_exceptions = False
    active: list[tuple[str, str]] = []
    for raw_line in constraints_path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if line.startswith("## "):
            in_exceptions = line.lower() == "## exceptions"
            continue
        if not in_exceptions or not line.startswith("|"):
            continue
        cols = [c.strip() for c in line.strip("|").split("|")]
        if len(cols) < 6 or cols[0].lower() == "id" or set(cols[0]) <= {"-", " "}:
            continue
        expires_raw = cols[5]
        if not DATE_RE.match(expires_raw):
            continue
        expires = dt.date.fromisoformat(expires_raw)
        if expires >= today:
            active.append((cols[1].lower(), cols[2].strip("`")))
    return active


def is_exempt(rel_path: str, rule_name: str, exceptions: list[tuple[str, str]]) -> bool:
    norm = rel_path.replace("\\", "/")
    rule_low = rule_name.lower()
    for exc_rule, exc_path in exceptions:
        if exc_path and (norm == exc_path or norm.startswith(exc_path.rstrip("*"))):
            if rule_low in exc_rule or "modularity" in exc_rule or "all" == exc_rule:
                return True
    return False


def strip_comments_and_strings(source: str) -> str:
    """Replace comments and string/char literal bodies with spaces while keeping newlines."""
    out: list[str] = []
    i = 0
    n = len(source)
    block_depth = 0
    while i < n:
        ch = source[i]
        nxt = source[i + 1] if i + 1 < n else ""
        if block_depth > 0:
            if ch == "/" and nxt == "*":
                block_depth += 1
                out.append("  ")
                i += 2
            elif ch == "*" and nxt == "/":
                block_depth -= 1
                out.append("  ")
                i += 2
            else:
                out.append("\n" if ch == "\n" else " ")
                i += 1
            continue
        if ch == "/" and nxt == "/":
            out.append("  ")
            i += 2
            while i < n and source[i] != "\n":
                out.append(" ")
                i += 1
            continue
        if ch == "/" and nxt == "*":
            block_depth = 1
            out.append("  ")
            i += 2
            continue
        # Raw strings r#"..."#
        if ch == "r" and (nxt == '"' or nxt == "#"):
            j = i + 1
            hashes = 0
            while j < n and source[j] == "#":
                hashes += 1
                j += 1
            if j < n and source[j] == '"':
                out.append(" " * (j - i + 1))
                i = j + 1
                end_seq = '"' + "#" * hashes
                while i < n:
                    if source.startswith(end_seq, i):
                        out.append(" " * len(end_seq))
                        i += len(end_seq)
                        break
                    out.append("\n" if source[i] == "\n" else " ")
                    i += 1
                continue
        if ch == '"':
            out.append(" ")
            i += 1
            while i < n:
                if source[i] == "\\" and i + 1 < n:
                    out.append("\n" if source[i + 1] == "\n" else "  ")
                    i += 2
                    continue
                if source[i] == '"':
                    out.append(" ")
                    i += 1
                    break
                out.append("\n" if source[i] == "\n" else " ")
                i += 1
            continue
        if ch == "'":
            # Distinguish char literals from lifetimes like 'a or 'static.
            if nxt == "\\" or (i + 2 < n and source[i + 2] == "'"):
                out.append(" ")
                i += 1
                while i < n:
                    if source[i] == "\\" and i + 1 < n:
                        out.append("  ")
                        i += 2
                        continue
                    if source[i] == "'":
                        out.append(" ")
                        i += 1
                        break
                    out.append("\n" if source[i] == "\n" else " ")
                    i += 1
                continue
        out.append(ch)
        i += 1
    return "".join(out)


def mask_cfg_test_spans(cleaned: str) -> list[bool]:
    """Return a per-line mask where True means the line belongs to production code."""
    lines = cleaned.splitlines()
    keep = [True] * len(lines)
    # Build line start offsets for mapping character spans back to line indices.
    offsets: list[int] = []
    pos = 0
    for line in cleaned.splitlines(keepends=True):
        offsets.append(pos)
        pos += len(line)

    def char_to_line(idx: int) -> int:
        lo, hi = 0, len(offsets) - 1
        while lo <= hi:
            mid = (lo + hi) // 2
            if offsets[mid] <= idx:
                lo = mid + 1
            else:
                hi = mid - 1
        return max(0, hi)

    n = len(cleaned)
    for match in CFG_TEST_RE.finditer(cleaned):
        start_line = char_to_line(match.start())
        idx = match.end()
        # Skip whitespace and additional attributes before the item.
        while idx < n:
            if cleaned[idx].isspace():
                idx += 1
            elif cleaned[idx : idx + 2] == "#[":
                close = cleaned.find("]", idx)
                if close == -1:
                    break
                idx = close + 1
            else:
                break
        brace = cleaned.find("{", idx)
        semi = cleaned.find(";", idx)
        if semi != -1 and (brace == -1 or semi < brace):
            end_line = char_to_line(semi)
        elif brace != -1:
            depth = 0
            cur = brace
            while cur < n:
                if cleaned[cur] == "{":
                    depth += 1
                elif cleaned[cur] == "}":
                    depth -= 1
                    if depth == 0:
                        break
                cur += 1
            end_line = char_to_line(min(cur, n - 1))
        else:
            end_line = start_line
        for li in range(start_line, min(end_line + 1, len(lines))):
            keep[li] = False
    return keep


def find_long_functions(cleaned: str, prod_mask: list[bool]) -> list[tuple[str, int, int]]:
    """Return (fn_name, start_line_1idx, loc_count) for production functions."""
    lines = cleaned.splitlines()
    results: list[tuple[str, int, int]] = []
    n = len(lines)
    i = 0
    while i < n:
        if not prod_mask[i]:
            i += 1
            continue
        match = FN_DECL_RE.match(lines[i])
        if not match:
            i += 1
            continue
        fn_name = match.group(1)
        # Find opening brace of the function body (skip trait method declarations ending with ';').
        j = i
        body_start = -1
        while j < n:
            if not prod_mask[j]:
                break
            line = lines[j]
            brace_pos = line.find("{")
            semi_pos = line.find(";")
            if semi_pos != -1 and (brace_pos == -1 or semi_pos < brace_pos):
                body_start = -1
                break
            if brace_pos != -1:
                body_start = j
                break
            j += 1
        if body_start == -1:
            i += 1
            continue
        depth = 0
        end_line = body_start
        started = False
        for k in range(body_start, n):
            depth += lines[k].count("{")
            if depth > 0:
                started = True
            depth -= lines[k].count("}")
            end_line = k
            if started and depth <= 0:
                break
        span = end_line - i + 1
        results.append((fn_name, i + 1, span))
        i = body_start + 1
    return results


def iter_rust_files(crates_dir: pathlib.Path) -> Iterable[pathlib.Path]:
    if not crates_dir.is_dir():
        return
    for path in sorted(crates_dir.rglob("*.rs")):
        yield path


def check_core_isolation(
    root: pathlib.Path,
    exceptions: list[tuple[str, str]],
) -> list[str]:
    violations: list[str] = []
    core_dir = root / "crates" / "asgard-core"
    if not core_dir.is_dir():
        return violations
    targets: list[pathlib.Path] = list(core_dir.rglob("*.rs"))
    cargo_toml = core_dir / "Cargo.toml"
    if cargo_toml.is_file():
        targets.append(cargo_toml)
    for path in sorted(targets):
        rel = path.relative_to(root).as_posix()
        if is_exempt(rel, "core-isolation", exceptions):
            continue
        raw = path.read_text(encoding="utf-8")
        cleaned = strip_comments_and_strings(raw) if path.suffix == ".rs" else raw
        for lineno, line in enumerate(cleaned.splitlines(), start=1):
            if path.name == "Cargo.toml" and line.lstrip().startswith("#"):
                continue
            if CORE_FORBIDDEN_CRATES.search(line):
                violations.append(f"core-ui-isolation: {rel}:{lineno}")
    return violations


def main() -> int:
    root = repo_root()
    crates_dir = root / "crates"
    exceptions = load_active_exceptions(root)

    warnings: list[str] = []
    violations: list[str] = []
    checked_files = 0
    max_file_loc = 0
    max_fn_loc = 0

    for path in iter_rust_files(crates_dir):
        checked_files += 1
        rel = path.relative_to(root).as_posix()
        raw = path.read_text(encoding="utf-8")
        raw_lines = raw.splitlines()
        cleaned = strip_comments_and_strings(raw)
        prod_mask = mask_cfg_test_spans(cleaned)

        prod_loc = sum(
            1
            for idx, is_prod in enumerate(prod_mask)
            if is_prod and idx < len(raw_lines) and raw_lines[idx].strip()
        )
        max_file_loc = max(max_file_loc, prod_loc)
        if prod_loc > FILE_HARD_LIMIT and not is_exempt(rel, "file-modularity", exceptions):
            violations.append(f"file-too-large ({prod_loc} > {FILE_HARD_LIMIT} prod LOC): {rel}")
        elif prod_loc > FILE_SOFT_LIMIT:
            warnings.append(f"file-near-limit ({prod_loc} > {FILE_SOFT_LIMIT} prod LOC): {rel}")

        for fn_name, start_line, span in find_long_functions(cleaned, prod_mask):
            max_fn_loc = max(max_fn_loc, span)
            if span > FN_HARD_LIMIT and not is_exempt(rel, "function-size", exceptions):
                violations.append(
                    f"fn-too-large ({span} > {FN_HARD_LIMIT} LOC): {rel}:{start_line} ({fn_name})"
                )
            elif span > FN_SOFT_LIMIT:
                warnings.append(
                    f"fn-near-limit ({span} > {FN_SOFT_LIMIT} LOC): {rel}:{start_line} ({fn_name})"
                )

    violations.extend(check_core_isolation(root, exceptions))

    print(
        f"modularity: checked {checked_files} .rs file(s) "
        f"(max file={max_file_loc} prod LOC, max fn={max_fn_loc} LOC)"
    )
    for w in warnings:
        print(f"WARN  {w}")
    for v in violations:
        print(f"FAIL  {v}")

    if violations:
        print(f"modularity: {len(violations)} violation(s) found")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
