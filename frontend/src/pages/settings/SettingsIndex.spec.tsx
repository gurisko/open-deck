import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react/pure';
import { HelmetProvider } from '@dr.pogodin/react-helmet';
import { RawIntlProvider } from 'react-intl';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router';

import { intlFor } from '@/lib/intl';
import type { Capabilities } from '@/lib/system';
import type { ServiceMocks } from '@/lib/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { deckCapabilities } from '@/lib/capabilities.fixture';
import SettingsIndex from './SettingsIndex';

rstest.mock('@/routes', () => ({ default: { navigate: rstest.fn() } }));

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.clearAllMocks();
    store.setHardwareCapabilities(null);
});

type AnyService = Parameters<typeof mocks.service>[0];
function registerMocks<S extends AnyService>(service: S, methods: Partial<ServiceMocks<S>>): void {
    mocks.service(service, methods as ServiceMocks<S>);
}

async function signIn(hasPassword: boolean): Promise<ReturnType<typeof rstest.fn>> {
    store.setHardwareCapabilities(deckCapabilities());
    let authenticated = true;
    const logout = rstest.fn(() => {
        if (hasPassword) authenticated = false;
        return {};
    });
    registerMocks(pb.services.AuthenticationService, { logout, isAuthenticated: () => ({ value: authenticated }) });
    registerMocks(pb.services.SystemService, { hasPassword: () => ({ value: hasPassword }) });
    rstest.spyOn(store, 'loadFormats').mockResolvedValue();
    await store.fetchSessionInfo();
    return logout;
}

function Landed() {
    return <p children={`at ${useLocation().pathname}`} />;
}

function renderIndex(caps: Capabilities = deckCapabilities(), path = '/settings') {
    store.setHardwareCapabilities(caps);
    render(
        <HelmetProvider>
            <RawIntlProvider value={intlFor({ tag: 'en' })}>
                <MemoryRouter initialEntries={[path]}>
                    <Routes>
                        <Route path="/settings" element={<SettingsIndex />} />
                        <Route path="/settings/:section" element={<Landed />} />
                    </Routes>
                </MemoryRouter>
            </RawIntlProvider>
        </HelmetProvider>,
    );
}

const sectionLinks = () =>
    within(screen.getByRole('list', { name: 'Settings sections' }))
        .getAllByRole('link')
        .map(a => [a.textContent, a.getAttribute('href')]);

describe('SettingsIndex', () => {
    test('links every section by its own path', () => {
        renderIndex();

        expect(sectionLinks()).toEqual([
            ['Time and units', '/settings/time'],
            ['Display', '/settings/display'],
            ['Sound and light', '/settings/sound'],
            ['Network', '/settings/network'],
            ['Security', '/settings/security'],
            ['Accounts', '/settings/accounts'],
            ['Updates', '/settings/updates'],
            ['Device', '/settings/device'],
        ]);
    });

    test('leaves out the sections the hardware cannot use', () => {
        renderIndex(
            deckCapabilities({
                wifiSupported: false,
                ethernetSupported: false,
                soundSupported: false,
                ledSupported: false,
            }),
        );

        const hrefs = sectionLinks().map(([, href]) => href);
        expect(hrefs).not.toContain('/settings/network');
        expect(hrefs).not.toContain('/settings/sound');
    });

    test.each([
        ['#general', '/settings/time'],
        ['#display', '/settings/display'],
        ['#sound-and-light', '/settings/sound'],
        ['#security', '/settings/security'],
        ['#network', '/settings/network'],
        ['#accounts', '/settings/accounts'],
        ['#updates', '/settings/updates'],
    ])('the old tab link %s opens %s', async (hash, section) => {
        renderIndex(deckCapabilities(), `/settings${hash}`);

        expect(await screen.findByText(`at ${section}`)).toBeTruthy();
    });

    test('an unknown hash stays on the section list', () => {
        renderIndex(deckCapabilities(), '/settings#constructor');

        expect(screen.getByRole('list', { name: 'Settings sections' })).toBeTruthy();
    });

    test('a Deck without a password offers no log out', async () => {
        await signIn(false);
        renderIndex(deckCapabilities());

        expect(screen.queryByRole('button', { name: 'Log out' })).toBeNull();
    });

    test('a Deck with a password ends the session from here', async () => {
        const logout = await signIn(true);
        renderIndex(deckCapabilities());

        fireEvent.click(screen.getByRole('button', { name: 'Log out' }));

        await waitFor(() => expect(store.state.sessionInfo.isAuthenticated).toBe(false));
        expect(logout).toHaveBeenCalledOnce();
    });

    test('links the documentation', () => {
        renderIndex();

        const link = screen.getByRole('link', { name: /Documentation/ });
        expect([link.getAttribute('href'), link.getAttribute('target')]).toEqual([
            'https://academy.braiins.com/',
            '_blank',
        ]);
    });
});
