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

"""The device's own web UI: logging in, its pages, and its language picker.

Elements are found by the ids the frontend derives from its form paths (`getID`),
by their roles and by ARIA relations, which no language changes, never by wording.
"""

import re
from collections.abc import Callable, Generator, Iterator
from contextlib import contextmanager
from pathlib import Path

from bmc_tui import console
from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Locator, Response
from playwright.sync_api import TimeoutError as PlaywrightTimeoutError

from web_probe.browser import Probe, Unreachable, crawl

LOGIN_PATH = "/login"
SETTINGS_PATH = "/settings"
_SETTINGS_SECTIONS = ("time", "display", "security", "accounts", "updates", "device")
# Every walk shoots these, so a crawl that missed one is refused rather than passing without it.
REQUIRED_PATHS = (
    "/",
    "/widgets",
    "/scenes",
    SETTINGS_PATH,
    *(f"{SETTINGS_PATH}/{section}" for section in _SETTINGS_SECTIONS),
)
# Pages a device shows only with the hardware for them, and one page of each kind of item,
# which a device holding no such item cannot show.
_OPTIONAL_PAGES = {
    "the alarms": re.compile(r"^/alarms$"),
    "the sound settings": re.compile(rf"^{SETTINGS_PATH}/sound$"),
    "the network settings": re.compile(rf"^{SETTINGS_PATH}/network$"),
    "a widget": re.compile(r"^/widgets/(?!add$)[^/]+$"),
    "a scene": re.compile(r"^/scenes/(?!new$)[^/]+$"),
    "an alarm": re.compile(r"^/alarms/(?!new$)[^/]+$"),
}
# The support archive's download, which a visit would start in place of a page.
_API_PREFIX = "/api/"
# The Wi-Fi wizard of a device at factory defaults or reconfiguring its Wi-Fi,
# and the device setup of one whose setup is pending.
_CONNECT_PATH = "/init_connect"
SETUP_PATHS = (_CONNECT_PATH, "/init_setup")
_SETUP_LANGUAGE = "#initial-setup-language"
_SETUP_CONTINUE = "#initial-setup-welcome-continue"
_SETUP_NETWORKS = '#initial-setup-wifi-networks[aria-busy="false"]'
_SETUP_NETWORK = '#initial-setup-wifi-networks [role~="button"]'
_SETUP_OTHER_NETWORKS = "#initial-setup-wifi-other-networks"
_SETUP_PASSWORD_FORM = "#initial-setup-wifi-selected-network-dropdown"
_SETUP_MANUAL_FORM = "#initial-setup-wifi-manual-ssid"
_SETUP_BACK = "#initial-setup-wifi-back"
_SCAN_WIFI = ".InitialSetupService/ScanWifi"
# The setup page scrolls inside itself past the viewport's height,
# which a full-page shot misses, so the viewport is what has to fit the form.
_SETUP_SHOT_HEIGHT = 1_600

# A login the device answers does so well within this.
LOGIN_TIMEOUT_MS = 10_000

_PASSWORD = "#login-password"
_SUBMIT = "#login-submit"
_LANGUAGE_PATH = f"{SETTINGS_PATH}/time"
_LANGUAGE = "#settings-language"
_SAVE = "#save-bar-save"

_INTERRUPTED = "the walk was interrupted"

# What the login form shows when the device refuses: an error notification for the form,
# or the password field marked invalid. Either describes the reason through `aria-describedby`.
_REFUSAL = f'form [role="alertdialog"], {_PASSWORD}[aria-invalid="true"]'


class LoginRefused(Exception):  # noqa: N818  names what happened, as `TimeoutError` does
    """The login form showed the device's refusal."""


class LoginStalled(Exception):  # noqa: N818  names what happened, as `TimeoutError` does
    """The login page neither left nor showed a refusal after the password was submitted."""


class LanguageUnknown(Exception):  # noqa: N818  names what happened, as `TimeoutError` does
    """The language picker shows none of the device's languages as its own."""


class PagesMissing(Exception):  # noqa: N818  names what happened, as `TimeoutError` does
    """The walk shot none of a page every walk has to: the crawl never reached it."""


class SetupSwitchMissing(Exception):  # noqa: N818  names what happened, as `TimeoutError` does
    """The setup pages show no language switch, so they cannot be shot in the walk's language."""


class SetupLanguageMissing(Exception):  # noqa: N818  names what happened, as `TimeoutError` does
    """The setup pages' language switch does not offer the walk's language."""


class LanguageStuck(Exception):  # noqa: N818  names what happened, as `TimeoutError` does
    """The device's language could not be set back after the walk switched it."""


class Interrupted(Exception):  # noqa: N818  names what happened, as `TimeoutError` does
    """A Ctrl-C ended the walk in the middle of what the message names."""


@contextmanager
def _while(doing: str) -> Generator[None]:
    try:
        yield
    except KeyboardInterrupt as interrupted:
        raise Interrupted(f"{_INTERRUPTED} while {doing}") from interrupted


def log_in(probe: Probe, password: str) -> None:
    """Pass the login page if the device shows one. A device without a password shows none."""
    probe.visit("/")
    if probe.path() != LOGIN_PATH:
        return
    probe.page.fill(_PASSWORD, password)
    probe.page.click(_SUBMIT)
    refused = probe.page.locator(_REFUSAL)

    # The app's side navigation shows only once the device took the login.
    logged_in = probe.page.get_by_role("navigation")
    try:
        logged_in.or_(refused).first.wait_for(timeout=LOGIN_TIMEOUT_MS)
    except PlaywrightTimeoutError as error:
        seconds = LOGIN_TIMEOUT_MS // 1000
        msg = f"the login page showed neither the app nor an error within {seconds} s"
        raise LoginStalled(msg) from error

    if not refused.count():
        probe.page.wait_for_load_state("networkidle")
        return

    said = _description(probe, refused.first)
    raise LoginRefused(f"the device refused the login: {said or 'no reason shown'}")


def _description(probe: Probe, element: Locator) -> str:
    """The text of the elements `element` is described by, through its `aria-describedby`."""
    ids = (element.get_attribute("aria-describedby") or "").split()
    # An attribute selector takes a generated id as it is, where `#id` would need it CSS-escaped.
    texts = (text for id_ in ids for text in probe.page.locator(f'[id="{id_}"]').all_inner_texts())
    return " ".join(text.strip() for text in texts)


def in_setup(probe: Probe) -> bool:
    """Whether the device serves a setup wizard in place of the app, as one being set up does."""
    probe.visit("/")
    return probe.path().startswith(SETUP_PATHS)


def offered_languages(probe: Probe) -> list[str]:
    """The tags the language picker offers.
    Empty when the device offers no languages, as one without its i18n marker (`/etc/bmc/i18n`),
    which then shows no picker."""
    probe.visit(_LANGUAGE_PATH)
    picker = probe.page.locator(_LANGUAGE)
    if picker.count() == 0:
        return []
    picker.click()
    options = probe.page.locator('[role="option"] [lang]').all()
    tags = [tag for option in options if (tag := option.get_attribute("lang"))]
    probe.page.keyboard.press("Escape")
    return tags


def current_language(probe: Probe) -> str | None:
    """The tag the language picker shows as the device's, or none without a picker."""
    probe.visit(_LANGUAGE_PATH)
    shown = probe.page.locator(f"{_LANGUAGE} [lang]")
    return shown.first.get_attribute("lang") if shown.count() else None


def set_language(probe: Probe, tag: str) -> None:
    """Pick `tag` in the language picker, save it, and wait until the page speaks it."""
    probe.visit(_LANGUAGE_PATH)
    probe.page.click(_LANGUAGE)
    probe.page.click(f'[role="option"] [lang="{tag}"]')
    probe.page.click(_SAVE)
    _ = probe.page.wait_for_selector(f'html[lang="{tag}"]', state="attached")


@contextmanager
def speaking(probe: Probe, tag: str) -> Generator[None]:
    """The device speaking `tag` for the block and its own language again after it:
    the language is the device's setting, its screens follow it too.
    Refused before any switch when its own language is none it offers,
    as that could not be set back."""
    before = current_language(probe)
    if before is None:
        msg = (
            "the device's own language is none it offers, so a switch could not be set back:"
            " pick one in its settings first"
        )
        raise LanguageUnknown(msg)
    with _switched(probe, tag, before, set_language):
        yield


@contextmanager
def _switched(
    probe: Probe, tag: str, before: str, pick: Callable[[Probe, str], None]
) -> Generator[None]:
    if before == tag:
        yield
        return

    try:
        # Inside the `try`: the switch can fail waiting
        # for the page after the device took it.
        pick(probe, tag)
        yield
    except BaseException:
        # The block's own error explains the failure.
        # One from setting the language back must not replace it, nor go unsaid.
        try:
            _set_language_back(probe, before, pick)
        except LanguageStuck as stuck:
            console.error(console.lit(stuck))
        raise
    _set_language_back(probe, before, pick)


def _set_language_back(probe: Probe, before: str, pick: Callable[[Probe, str], None]) -> None:
    doing = f"setting the device's language back to {before}"
    try:
        with _while(doing):
            pick(probe, before)
    except (PlaywrightError, Unreachable) as error:
        raise LanguageStuck(f"{doing} failed: {str(error).splitlines()[0]}") from error


def shoot_setup(probe: Probe, out: Path, tag: str) -> Iterator[tuple[str, Path]]:
    """The setup pages a device in setup shows without its setup changing, in `tag`.
    The Wi-Fi setup shows its list of networks and both its forms, left unsent,
    and the device setup its unsent form, as sending either would change the device."""
    viewport = probe.page.viewport_size
    assert viewport is not None, "BUG: `open_probe` always opens its page with a viewport"
    probe.page.set_viewport_size({"width": viewport["width"], "height": _SETUP_SHOT_HEIGHT})
    probe.visit("/")
    path = probe.path()
    before = _setup_language(probe)
    if before is None:
        raise SetupSwitchMissing("the setup pages show no language switch")
    if tag not in _setup_languages(probe):
        raise SetupLanguageMissing(f"the setup pages' language switch does not offer {tag}")

    with _switched(probe, tag, before, _set_setup_language):
        yield path, probe.shot(out / shot_name(path))
        if path == _CONNECT_PATH:
            # The list is not busy for the moment before its scan starts, so the answer comes first.
            with probe.page.expect_response(_is_scan_wifi):
                probe.page.click(_SETUP_CONTINUE)
            probe.page.locator(_SETUP_NETWORKS).wait_for()
            shown = f"{path}#wifi"
            yield shown, probe.shot(out / shot_name(shown))
            yield from _shoot_wifi_forms(probe, out, path)


def _shoot_wifi_forms(probe: Probe, out: Path, path: str) -> Iterator[tuple[str, Path]]:
    """The Wi-Fi setup's forms, each opened from the list and left by its back button unsent."""
    network = probe.page.locator(_SETUP_NETWORK).first
    if network.count() == 0:
        console.warn("the Wi-Fi setup listed no network, so its password form went unseen")
    else:
        network.click()
        probe.page.locator(_SETUP_PASSWORD_FORM).wait_for()
        shown = f"{path}#wifi-password"
        yield shown, probe.shot(out / shot_name(shown))
        probe.page.click(_SETUP_BACK)
        probe.page.locator(_SETUP_NETWORKS).wait_for()

    probe.page.click(_SETUP_OTHER_NETWORKS)
    probe.page.locator(_SETUP_MANUAL_FORM).wait_for()
    shown = f"{path}#wifi-manual"
    yield shown, probe.shot(out / shot_name(shown))
    probe.page.click(_SETUP_BACK)
    probe.page.locator(_SETUP_NETWORKS).wait_for()


def _is_scan_wifi(response: Response) -> bool:
    return response.url.endswith(_SCAN_WIFI)


def _setup_language(probe: Probe) -> str | None:
    shown = probe.page.locator(f"{_SETUP_LANGUAGE} [lang]")
    return shown.first.get_attribute("lang") if shown.count() else None


def _setup_languages(probe: Probe) -> list[str]:
    probe.page.click(_SETUP_LANGUAGE)
    options = probe.page.locator('[role="option"] [lang]').all()
    tags = [tag for option in options if (tag := option.get_attribute("lang"))]
    probe.page.keyboard.press("Escape")
    return tags


def _set_setup_language(probe: Probe, tag: str) -> None:
    probe.page.click(_SETUP_LANGUAGE)
    probe.page.click(f'[role="option"] [lang="{tag}"]')
    _ = probe.page.wait_for_selector(f'html[lang="{tag}"]', state="attached")


class _Unvisited:
    """The paths a walk never opens: the login page, and the API's, which serve no page."""

    def __contains__(self, path: object) -> bool:
        return isinstance(path, str) and (path == LOGIN_PATH or path.startswith(_API_PREFIX))


def pages(probe: Probe) -> Iterator[str]:
    """Every page the logged-in UI leads to from its home, the login page left out:
    its links, and the navigation's entries that navigate by script.
    The probe is on each page while its path is yielded."""
    probe.visit("/")
    navigation = probe.navigation_paths()

    def links(path: str) -> list[str]:
        probe.visit(path)
        return [*probe.links(), *navigation]

    return crawl("/", links, skip=_Unvisited())


def shot_name(path: str) -> str:
    """The file a page's shot is saved as: `/scenes/1` as `scenes_1.png`, `/` as `home.png`,
    `/settings/updates` as `settings_updates.png`."""
    name = path.strip("/").replace("/", "_").replace("#", "_")
    return f"{name or 'home'}.png"


def shoot_pages(probe: Probe, out: Path) -> Iterator[tuple[str, Path]]:
    """Every page `pages` reaches, shot whole into `out`, with the path it was shot at.
    A walk that shot none of `REQUIRED_PATHS` is refused once the crawl ends, not passed
    as if it had seen them; a missing optional page is only warned of, as the device may lack it."""
    shot: set[str] = set()
    for path in pages(probe):
        shot.add(path)
        yield path, probe.shot(out / shot_name(path))
    if missing := [path for path in REQUIRED_PATHS if path not in shot]:
        raise PagesMissing(f"the walk reached none of {', '.join(missing)}")
    for page, pattern in _OPTIONAL_PAGES.items():
        if not any(pattern.match(path) for path in shot):
            console.warn(f"the walk never reached {page}: does the device lack it?")


def shoot_login(probe: Probe, out: Path) -> Path | None:
    """The login page shot whole into `out`, in the device's language,
    or none from a device without a password, which shows no login page.
    Shot from a session of its own, as `speaking` can only set the language back while logged in."""
    with probe.logged_out() as guest:
        guest.visit("/")
        if guest.path() != LOGIN_PATH:
            return None
        return guest.shot(out / shot_name(LOGIN_PATH))
