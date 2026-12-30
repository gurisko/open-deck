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

"""Cover what counts as a linked ban, which exceptions hold, and how they are drawn."""

import re

import pytest
from check_wasm_crates import Bans, Findings, Paint, dependency_paths, judge, report

TREE = """\
0 clock v0.1.0 (/repo/clock)
1 sdk v0.2.0 (/repo/sdk)
2 icu_locale v2.0.0
1 chrono v0.4.45

0 weather v0.1.0 (/repo/weather)
1 chrono v0.4.45
"""


def found(
    patterns: list[str], exceptions: dict[str, list[str]] | None = None
) -> Findings:
    return judge(dependency_paths(TREE), Bans(patterns, exceptions or {}))


def test_names_the_path_to_a_banned_crate():
    assert found(['icu_*']).linked == [('clock', 'sdk', 'icu_locale')]


def test_what_a_banned_crate_pulls_in_is_not_named():
    assert found(['sdk', 'icu_*']).linked == [('clock', 'sdk')]


def test_a_crate_linked_twice_is_named_once_by_its_shortest_path():
    paths = [('clock', 'sdk', 'icu'), ('clock', 'icu')]
    assert judge(paths, Bans(['icu'], {})).linked == [('clock', 'icu')]


def test_a_sibling_is_not_nested_under_the_crate_before_it():
    assert ('clock', 'chrono') in found(['chrono']).linked


def test_an_exception_covers_its_own_package_alone():
    assert found(['chrono'], {'clock': ['chrono']}).linked == [('weather', 'chrono')]


def test_an_exception_covers_its_own_crate_alone():
    findings = found(['icu_*', 'chrono'], {'clock': ['chrono'], 'weather': ['chrono']})
    assert findings.linked == [('clock', 'sdk', 'icu_locale')]


def test_an_exception_nothing_needs_is_refused():
    assert found(['icu'], {'weather': ['icu']}).unneeded == [('weather', 'icu')]


def test_an_exception_of_another_workspace_is_left_alone():
    assert found(['icu'], {'elsewhere': ['icu']}).unneeded == []


def test_a_line_of_another_shape_fails():
    with pytest.raises(ValueError, match='unexpected'):
        _ = dependency_paths('clock v0.1.0')


MIXED = Findings(
    linked=[
        ('weather', 'sdk', 'icu'),
        ('clock', 'sdk', 'icu'),
        ('nameday', 'names', 'icu'),
        ('image', 'icu'),
    ],
    unneeded=[('clock', 'chrono')],
)


def test_the_chart_runs_from_the_banned_crate_down_to_the_widgets():
    assert (
        report(MIXED, Paint(color=False))
        == """\
✗ icu is banned from wasm, and 4 packages would ship it

icu linked by
├── names linked by
│   └── nameday
├── sdk linked by
│   └── clock     weather
└── image

✗ Exceptions nothing needs any more; remove them

clock links no chrono"""
    )


def test_color_changes_nothing_but_the_color():
    colored = report(MIXED, Paint(color=True))
    assert re.sub(r'\x1b\[[0-9;]*m', '', colored) == report(MIXED, Paint(color=False))
