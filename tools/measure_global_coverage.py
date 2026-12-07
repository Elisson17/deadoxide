#!/usr/bin/env python3
"""Recompute the transparent, manually audited global Deadoxide coverage index.

This is NOT a source-to-source method equivalence checker, and never edits files.
The qualitative subsystem scores live in docs/GLOBAL_COVERAGE.md.
"""

from __future__ import annotations

import os
import re
from decimal import Decimal
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
REPORT = ROOT / "docs/GLOBAL_COVERAGE.md"
FAMILIES = (
    ("Mundo, mapas e ambiente", 1, 10),
    ("Renderização, UI e áudio", 11, 18),
    ("Personagem e sobrevivência", 19, 28),
    ("Itens, crafting e construção", 29, 35),
    ("Agentes e atividades do mundo", 36, 43),
    ("Lua, persistência, rede e plataforma", 44, 50),
)


def scores() -> dict[int, Decimal]:
    contents = REPORT.read_text(encoding="utf-8")
    result: dict[int, Decimal] = {}
    for number, value in re.findall(
        r"^\|\s*(\d{1,2})\s*\|[^|]+\|\s*([0-4](?:[,.]5)?)\s*\|",
        contents,
        re.MULTILINE,
    ):
        number = int(number)
        if number in result:
            raise ValueError(f"duplicate domain {number}")
        result[number] = Decimal(value.replace(",", "."))
    if set(result) != set(range(1, 51)):
        raise ValueError(f"expected domains 1..50, got {sorted(result)}")
    return result


def count_files(folder: Path, extension: str) -> str:
    if not folder.is_dir():
        return "unavailable"
    return str(sum(path.is_file() for path in folder.rglob(f"*.{extension}")))


def main() -> None:
    result = scores()
    total = sum(result.values(), Decimal(0))
    maximum = len(result) * 4
    print(f"Deadoxide: {len(result)} functional areas, {total}/{maximum} = "
          f"{total / maximum * 100:.2f}% (manual functional engineering index)")
    for label, first, last in FAMILIES:
        part = sum((result[index] for index in range(first, last + 1)), Decimal(0))
        possible = (last - first + 1) * 4
        print(f"  {label}: {part}/{possible} = {part / possible * 100:.2f}%")
    print(f"Decompiled Java files: {count_files(ROOT / 'decompiled', 'java')}")
    print(f"Rust crate source files: {count_files(ROOT / 'crates', 'rs')}")
    installed = os.environ.get("PZ_ROOT") or os.environ.get("DEADOXIDE_GAME_ROOT")
    if installed:
        game = Path(installed)
        print(f"Original Lua scripts: {count_files(game / 'media/lua', 'lua')}")
        print(f"Original .txt script files: {count_files(game / 'media/scripts', 'txt')}")
    else:
        print("PZ_ROOT not configured: installed original Lua and script counts skipped")
    ledger = (ROOT / "docs/CLASS_LEDGER.md").read_text(encoding="utf-8")
    m = re.search(
        r"Total:\s*(\d+) of (\d+) classes touched,\s*"
        r"(\d+) of (\d+) method names cited",
        ledger,
    )
    if not m:
        raise ValueError("class ledger summary changed: update its parser")
    touched, classes, cited, methods = (int(n) for n in m.groups())
    print(f"Class ledger snapshot: {touched}/{classes} classes "
          f"({touched / classes * 100:.2f}%), {cited}/{methods} method names "
          f"({cited / methods * 100:.2f}%) cited, NOT verified behavioral parity")


if __name__ == "__main__":
    main()
