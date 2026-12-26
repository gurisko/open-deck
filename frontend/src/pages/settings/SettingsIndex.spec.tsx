import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render, screen, within } from '@testing-library/react/pure';
import { HelmetProvider } from '@dr.pogodin/react-helmet';
import { RawIntlProvider } from 'react-intl';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router';

import { intlFor } from '@/lib/intl';
import type { Capabilities } from '@/lib/system';
import { store } from '@/store';
import { deckCapabilities } from '@/pages/workspace/Display/capabilities.fixture';
import SettingsIndex from './SettingsIndex';

afterEach(() => {
    cleanup();
    store.setHardwareCapabilities(null);
});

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
            ['Time and language', '/settings/time'],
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
        ['#updates', '/settings/updates'],
    ])('the old tab link %s opens %s', async (hash, section) => {
        renderIndex(deckCapabilities(), `/settings${hash}`);

        expect(await screen.findByText(`at ${section}`)).toBeTruthy();
    });

    test('an unknown hash stays on the section list', () => {
        renderIndex(deckCapabilities(), '/settings#constructor');

        expect(screen.getByRole('list', { name: 'Settings sections' })).toBeTruthy();
    });
});
