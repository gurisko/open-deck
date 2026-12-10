#!/usr/bin/env python3
# Copyright (C) 2026  Braiins Forge s.r.o.
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
# to grant any party a license to this program, or any part thereof,
# under any terms, and such a grant shall be considered distinct from
# the grant above.

"""Fail when a widget links a banned crate into its wasm.

    check_wasm_crates.py BANS_TOML CARGO_TOML

Linked crates come from `cargo tree`, which resolves features as the build does.
`cargo metadata` unifies them over every target, and so reports crates no widget links.
"""

import json
import math
import os
import re
import subprocess
import sys
import tomllib
from fnmatch import fnmatchcase
from pathlib import Path
from typing import NamedTuple, cast


class Bans(NamedTuple):
    patterns: list[str]
    # Package name -> the banned crates it may link.
    exceptions: dict[str, list[str]]


def read_bans(path: Path) -> Bans:
    document = tomllib.loads(path.read_text())
    return Bans(
        patterns=cast('list[str]', document['banned']),
        exceptions=cast('dict[str, list[str]]', document['exceptions']),
    )


def cargo(manifest: Path, command: str, *args: str) -> str:
    return subprocess.run(
        ['cargo', command, '--locked', f'--manifest-path={manifest}', *args],
        check=True,
        stdout=subprocess.PIPE,
        text=True,
    ).stdout


def member_ids(manifest: Path) -> list[str]:
    metadata = cast(
        'dict[str, list[str]]',
        json.loads(cargo(manifest, 'metadata', '--no-deps', '--format-version=1')),
    )
    return metadata['workspace_members']


def cargo_tree(manifest: Path, member_id: str) -> str:
    # One package at a time, as each widget ships:
    # `--workspace` would lend it features that only another one enables.
    return cargo(
        manifest,
        'tree',
        f'--package={member_id}',
        '--target=wasm32-unknown-unknown',
        '--edges=normal,no-proc-macro',
        '--prefix=depth',
        '--format= {p}',
        '--no-dedupe',
    )


def dependency_paths(tree: str) -> list[tuple[str, ...]]:
    """The path to each crate in the tree, from the workspace member that links it."""
    paths: list[tuple[str, ...]] = []
    path: list[str] = []

    for line in filter(None, tree.splitlines()):
        match = re.match(r'(\d+) (\S+) ', line)
        if match is None:
            raise ValueError(f'unexpected `cargo tree` line: {line!r}')

        del path[int(match[1]) :]
        path.append(match[2])
        paths.append(tuple(path))

    return paths


class Findings(NamedTuple):
    # The shortest path by which each member links each banned crate.
    linked: list[tuple[str, ...]]
    # Member and crate of each exception nothing needs any more.
    unneeded: list[tuple[str, str]]


def judge(paths: list[tuple[str, ...]], bans: Bans) -> Findings:
    linked: dict[tuple[str, str], tuple[str, ...]] = {}
    excepted: set[tuple[str, str]] = set()
    refused: tuple[str, ...] | None = None
    for path in paths:
        member, crate = path[0], path[-1]
        if not any(fnmatchcase(crate, pattern) for pattern in bans.patterns):
            continue

        if crate in bans.exceptions.get(member, []):
            excepted.add((member, crate))

        # What a refused crate pulls in goes with it,
        # so naming that too only buries the cause.
        elif refused is None or path[: len(refused)] != refused:
            refused = path
            known = linked.get((member, crate), path)
            linked[member, crate] = min(known, path, key=len)

    members = {path[0] for path in paths}
    return Findings(
        linked=list(linked.values()),
        unneeded=[
            (member, crate)
            for member, crates in bans.exceptions.items()
            if member in members
            for crate in crates
            if (member, crate) not in excepted
        ],
    )


class Paint:
    """ANSI styles, or the plain text where color is off."""

    def __init__(self, *, color: bool) -> None:
        self.color: bool = color

    def _sgr(self, code: str, text: str) -> str:
        return f'\x1b[{code}m{text}\x1b[0m' if self.color else text

    def banned(self, text: str) -> str:
        return self._sgr('1;31', text)

    def culprit(self, text: str) -> str:
        return self._sgr('1;33', text)

    def member(self, text: str) -> str:
        return self._sgr('36', text)

    def faint(self, text: str) -> str:
        return self._sgr('2', text)


def wants_color() -> bool:
    if os.environ.get('NO_COLOR'):
        return False
    return bool(os.environ.get('FORCE_COLOR')) or sys.stderr.isatty()


type Tree = dict[str, Tree]

# What the names of a column layout may fill, on top of a tree's own indent.
COLUMNS_WIDTH = 80


def columns(names: list[str], paint: Paint) -> list[str]:
    """The names down as many even columns as fit."""
    width = max(map(len, names)) + 3
    rows = math.ceil(len(names) / max(1, COLUMNS_WIDTH // width))
    return [
        ''.join(
            paint.member(name) + ' ' * (width - len(name)) for name in names[row::rows]
        ).rstrip()
        for row in range(rows)
    ]


def tree_lines(tree: Tree, paint: Paint) -> list[str]:
    """What links the crate above, the packages that end a path gathered last."""
    blocks = [
        [f'{paint.culprit(name)} {paint.faint("linked by")}', *tree_lines(below, paint)]
        for name, below in sorted(tree.items())
        if below
    ]
    if members := sorted(name for name, below in tree.items() if not below):
        blocks.append(columns(members, paint))

    lines: list[str] = []
    for index, block in enumerate(blocks):
        last = index == len(blocks) - 1
        head, rest = ('└── ', '    ') if last else ('├── ', '│   ')
        lines.append(paint.faint(head) + block[0])
        lines += [paint.faint(rest) + line for line in block[1:]]
    return lines


def report(findings: Findings, paint: Paint) -> str:
    by_crate: dict[str, list[tuple[str, ...]]] = {}
    for path in findings.linked:
        by_crate.setdefault(path[-1], []).append(path)

    sections: list[list[str]] = []
    for crate, paths in by_crate.items():
        tree: Tree = {}
        for path in paths:
            node = tree
            for name in reversed(path[:-1]):
                node = node.setdefault(name, {})
        count = f'{len(paths)} package{"" if len(paths) == 1 else "s"}'
        sections.append(
            [
                f'{paint.banned("✗ " + crate)} is banned from wasm, and {count} would ship it',
                '',
                f'{paint.banned(crate)} {paint.faint("linked by")}',
                *tree_lines(tree, paint),
            ]
        )

    if findings.unneeded:
        sections.append(
            [
                f'{paint.banned("✗ Exceptions")} nothing needs any more; remove them',
                '',
                *(
                    f'{paint.member(member)} {paint.faint("links no")} {crate}'
                    for member, crate in findings.unneeded
                ),
            ]
        )

    return '\n\n'.join('\n'.join(section) for section in sections)


def main() -> int:
    if len(sys.argv) != 3:
        sys.exit(f'Usage: {sys.argv[0]} BANS_TOML CARGO_TOML')
    bans = read_bans(Path(sys.argv[1]))
    manifest = Path(sys.argv[2])
    paths = [
        path
        for member_id in member_ids(manifest)
        for path in dependency_paths(cargo_tree(manifest, member_id))
    ]
    if all(len(path) == 1 for path in paths):
        sys.exit(
            '`cargo tree` lists no dependency of any widget, so there is nothing to judge'
        )

    findings = judge(paths, bans)
    if not any(findings):
        return 0
    print(f'\n{report(findings, Paint(color=wants_color()))}\n', file=sys.stderr)
    return 1


if __name__ == '__main__':
    sys.exit(main())
