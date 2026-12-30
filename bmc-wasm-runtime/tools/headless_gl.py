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

"""Run a capture on the software EGL CI renders its baselines with.

  headless_gl.py CMD [ARGS...]

Under a Nix toolchain, CMD runs on surfaceless llvmpipe from the flake's pinned Mesa,
set up as `capture.nix` and the `ci` profile in `nix/profiles.nix` set it up.
That toolchain's GL loader looks for drivers only in /run/opengl-driver,
so off NixOS it finds no EGL display at all,
and a GPU where it does find one renders frames that differ from the baselines.
A system toolchain links the host's glibc, which Nix's Mesa cannot load into,
so there CMD runs unchanged on the machine's own driver.
"""

import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]


def nix_toolchain() -> bool:
    return (shutil.which('cc') or '').startswith('/nix/store/')


def store_path(attribute: str) -> str:
    return subprocess.run(
        [
            'nix',
            'build',
            '--no-link',
            '--print-out-paths',
            f'{REPO}#pkgs.{attribute}^out',
        ],
        check=True,
        stdout=subprocess.PIPE,
        text=True,
    ).stdout.strip()


def main() -> None:
    command = sys.argv[1:]
    if not command:
        sys.exit('usage: headless_gl.py CMD [ARGS...]')

    env = dict(os.environ)
    if nix_toolchain():
        mesa = store_path('mesa')
        libglvnd = store_path('libGL')
        library_path = [f'{mesa}/lib', f'{libglvnd}/lib']
        if env.get('LD_LIBRARY_PATH'):
            library_path.append(env['LD_LIBRARY_PATH'])
        env |= {
            'EGL_PLATFORM': 'surfaceless',
            'LIBGL_ALWAYS_SOFTWARE': '1',
            'MESA_LOADER_DRIVER_OVERRIDE': 'llvmpipe',
            '__EGL_VENDOR_LIBRARY_FILENAMES': f'{mesa}/share/glvnd/egl_vendor.d/50_mesa.json',
            'LD_LIBRARY_PATH': ':'.join(library_path),
        }

    os.execvpe(command[0], command, env)


if __name__ == '__main__':
    main()
