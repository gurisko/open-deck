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

"""Unit tests for a walk's shots: which pages are shot, which a walk must reach, and their names."""

from collections.abc import Iterator
from pathlib import Path
from typing import ClassVar, cast

import pytest

from web_probe import device
from web_probe.browser import Probe
from web_probe.device import REQUIRED_PATHS, PagesMissing, shoot_pages, shot_name

OUT = Path("out")
ITEMS = ("/widgets/clock", "/scenes/s1", "/alarms/a1")


class Shooter:
    """A probe taking its shots without a browser."""

    def shot(self, file: Path) -> Path:
        return file


def walked(monkeypatch: pytest.MonkeyPatch, paths: list[str]) -> list[tuple[str, Path]]:
    """The shots of a UI whose crawl reaches `paths`."""

    def pages(_probe: Probe) -> Iterator[str]:
        yield from paths

    monkeypatch.setattr(device, "pages", pages)
    return list(shoot_pages(cast(Probe, cast(object, Shooter())), OUT))


def test_every_page_reached_is_shot_as_itself(monkeypatch: pytest.MonkeyPatch) -> None:
    shots = walked(monkeypatch, [*REQUIRED_PATHS, *ITEMS])

    assert shots[-1] == ("/alarms/a1", OUT / "alarms_a1.png")


def test_a_walk_missing_a_settings_section_is_refused(monkeypatch: pytest.MonkeyPatch) -> None:
    reached = [path for path in REQUIRED_PATHS if path != "/settings/updates"]

    with pytest.raises(PagesMissing, match="/settings/updates"):
        _ = walked(monkeypatch, [*reached, *ITEMS])


def test_a_walk_reaching_no_alarm_only_warns(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _ = walked(monkeypatch, [*REQUIRED_PATHS, "/widgets/clock", "/scenes/s1", "/alarms/new"])

    assert "an alarm" in capsys.readouterr().err


def test_a_deck_without_alarms_sound_or_network_only_warns(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _ = walked(monkeypatch, [*REQUIRED_PATHS, "/widgets/clock", "/scenes/s1"])

    told = capsys.readouterr().err
    assert all(
        page in told for page in ("the alarms", "the sound settings", "the network settings")
    )


@pytest.mark.parametrize(
    ("path", "name"),
    [
        ("/", "home.png"),
        ("/settings", "settings.png"),
        ("/settings/updates", "settings_updates.png"),
        ("/scenes/1", "scenes_1.png"),
        ("/widgets/clock/instances/w1", "widgets_clock_instances_w1.png"),
    ],
)
def test_every_page_gets_a_file_of_its_own(path: str, name: str) -> None:
    assert shot_name(path) == name


class Site:
    """A probe over a UI whose settings page links the support archive's download,
    and whose home links the login page."""

    LINKS: ClassVar[dict[str, list[str]]] = {
        "/": ["/settings", "/login"],
        "/settings": ["/", "/api/get_support_archive", "/settings/device"],
        "/settings/device": ["/settings"],
    }

    def __init__(self) -> None:
        self.visited: list[str] = []

    def visit(self, path: str) -> None:
        self.visited.append(path)

    def navigation_paths(self) -> list[str]:
        return []

    def links(self) -> list[str]:
        return self.LINKS[self.visited[-1]]


def test_the_walk_opens_neither_the_api_nor_the_login_page() -> None:
    site = Site()

    walked = list(device.pages(cast(Probe, cast(object, site))))

    assert (walked, set(site.visited)) == (
        ["/", "/settings", "/settings/device"],
        {"/", "/settings", "/settings/device"},
    )
