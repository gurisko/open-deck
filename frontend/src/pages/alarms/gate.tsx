// Copyright (C) 2025  Braiins Systems s.r.o.
// Copyright (C) 2026  Braiins Forge s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

import { type ReactElement, useEffect } from 'react';
import { useNavigate } from 'react-router';

import { URLS } from '@/constants';
import { alarmsAvailable } from '@/lib/capabilities';
import type { Capabilities } from '@/lib/system';

export function alarmsRedirectTarget(caps: Capabilities): null | string {
    return alarmsAvailable(caps) ? null : URLS.home;
}

export function AlarmsCapabilityGate(props: {
    capabilities: Capabilities;
    children: ReactElement;
}): null | ReactElement {
    const navigate = useNavigate();
    const target = alarmsRedirectTarget(props.capabilities);

    useEffect(() => {
        if (target !== null) void navigate(target, { replace: true });
    }, [navigate, target]);

    if (target !== null) return null;
    return props.children;
}
