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

import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react/pure';
import { use, useEffect } from 'react';
import { RawIntlProvider } from 'react-intl';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router';

import AppContext from '@/context';
import { pseudoIntl } from '@/mocks/intl';
import type { ServiceMocks } from '@/lib/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { deckCapabilities } from '@/lib/capabilities.fixture';
import Root from './Root';

rstest.mock('@/routes', () => ({ default: { navigate: rstest.fn() } }));

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    rstest.clearAllMocks();
    store.setHardwareCapabilities(null);
});

function AskWithoutLabels() {
    const { confirm } = use(AppContext);
    useEffect(() => {
        void confirm({ title: 'Delete the alarm?', message: 'It will not ring again.' });
    }, [confirm]);
    return null;
}

describe('Root confirmation', () => {
    test('a confirmation without labels words its buttons through the catalog', async () => {
        store.setHardwareCapabilities(deckCapabilities());
        render(
            <RawIntlProvider value={pseudoIntl}>
                <MemoryRouter>
                    <Routes>
                        <Route element={<Root />}>
                            <Route path="*" element={<AskWithoutLabels />} />
                        </Route>
                    </Routes>
                </MemoryRouter>
            </RawIntlProvider>,
        );

        const dialog = await screen.findByRole('dialog');
        expect(within(dialog).queryByRole('button', { name: 'Confirm' })).toBeNull();
        expect(within(dialog).queryByRole('button', { name: 'Cancel' })).toBeNull();
        const respelled = within(dialog).getAllByRole('button', { name: /^\[.+\]$/ });
        expect(respelled.length, 'the pseudo-locale brackets what it respells').toBeGreaterThanOrEqual(2);
    });
});

function AskWithCancelLabel() {
    const { confirm } = use(AppContext);
    useEffect(() => {
        void confirm({ title: 'Leave?', message: 'Changes go.', cancelLabel: 'Keep editing' });
    }, [confirm]);
    return null;
}

test('a confirmation names its way back when asked to', async () => {
    store.setHardwareCapabilities(deckCapabilities());
    render(
        <RawIntlProvider value={pseudoIntl}>
            <MemoryRouter>
                <Routes>
                    <Route element={<Root />}>
                        <Route path="*" element={<AskWithCancelLabel />} />
                    </Route>
                </Routes>
            </MemoryRouter>
        </RawIntlProvider>,
    );

    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByRole('button', { name: 'Keep editing' })).toBeTruthy();
});

function AskFromButton() {
    const { confirm } = use(AppContext);
    return <button type="button" onClick={() => void confirm({ message: 'Restart?' })} children="Restart" />;
}

// A keyboard user goes on from where they were, not from the top of the page.
test('a closed confirmation gives the focus back to what opened it', async () => {
    store.setHardwareCapabilities(deckCapabilities());
    render(
        <RawIntlProvider value={pseudoIntl}>
            <MemoryRouter>
                <Routes>
                    <Route element={<Root />}>
                        <Route path="*" element={<AskFromButton />} />
                    </Route>
                </Routes>
            </MemoryRouter>
        </RawIntlProvider>,
    );
    const opener = await screen.findByRole('button', { name: 'Restart' });
    opener.focus();
    fireEvent.click(opener);
    await screen.findByRole('dialog');

    const back = document.querySelector<HTMLButtonElement>(
        '#confirmation-modal .cds--modal-footer .cds--btn--secondary',
    );
    back?.click();

    await waitFor(() => expect(document.activeElement).toBe(opener));
});

type AnyService = Parameters<typeof mocks.service>[0];
function registerMocks<S extends AnyService>(service: S, methods: Partial<ServiceMocks<S>>): void {
    mocks.service(service, methods as ServiceMocks<S>);
}

async function session(isAuthenticated: boolean): Promise<void> {
    store.setHardwareCapabilities(deckCapabilities());
    registerMocks(pb.services.AuthenticationService, { isAuthenticated: () => ({ value: isAuthenticated }) });
    registerMocks(pb.services.SystemService, { hasPassword: () => ({ value: true }) });
    rstest.spyOn(store, 'loadFormats').mockResolvedValue();
    await store.fetchSessionInfo();
}

function Landed() {
    const { pathname, search, hash } = useLocation();
    return <p children={`at ${pathname}${search}${hash}`} />;
}

function renderRootAt(path: string) {
    render(
        <RawIntlProvider value={pseudoIntl}>
            <MemoryRouter initialEntries={[path]}>
                <Routes>
                    <Route element={<Root />}>
                        <Route path="*" element={<Landed />} />
                    </Route>
                </Routes>
            </MemoryRouter>
        </RawIntlProvider>,
    );
}

describe('Root login', () => {
    test('a deep link without a session goes to the login, which keeps the page', async () => {
        await session(false);
        const { default: router } = await import('@/routes');

        renderRootAt('/settings/updates?x=1#top');

        await rstest.waitFor(() =>
            expect(router.navigate).toHaveBeenCalledWith('/login?next=%2Fsettings%2Fupdates%3Fx%3D1%23top', {
                replace: true,
            }),
        );
    });

    test('after the login it returns to the page it kept', async () => {
        await session(true);

        renderRootAt('/login?next=%2Fwidgets%2Fclock%3Ftab%3D1');

        expect(await screen.findByText('at /widgets/clock?tab=1')).toBeTruthy();
    });

    test('a page elsewhere is refused for Home', async () => {
        await session(true);

        renderRootAt('/login?next=%2F%2Fevil.example%2F');

        expect(await screen.findByText('at /')).toBeTruthy();
    });
});
