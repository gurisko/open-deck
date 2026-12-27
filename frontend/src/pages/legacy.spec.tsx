import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { act, cleanup, render, screen } from '@testing-library/react/pure';
import { useState } from 'react';
import { HelmetProvider } from '@dr.pogodin/react-helmet';
import { RawIntlProvider } from 'react-intl';
import { createMemoryRouter, RouterProvider } from 'react-router';

import { intlFor } from '@/lib/intl';
import { store } from '@/store';
import { deckCapabilities } from '@/lib/capabilities.fixture';
import { LegacySettings } from './legacy';

// Today's Settings page takes its tab once, when it mounts.
rstest.mock('./workspace/Settings', () => ({
    Tab: { display: 'display', security: 'security' },
    isTabAvailable: () => true,
    default: ({ tab }: { tab: string }) => {
        const [shown] = useState(tab);
        return <p children={`showing ${shown}`} />;
    },
}));

afterEach(() => {
    cleanup();
    store.setHardwareCapabilities(null);
});

describe('LegacySettings', () => {
    test('moving between two sections shows the second one', async () => {
        store.setHardwareCapabilities(deckCapabilities());
        const router = createMemoryRouter(
            [
                {
                    path: '/settings/display',
                    element: <LegacySettings tab={'display' as never} title="settingsDisplay" />,
                },
                {
                    path: '/settings/security',
                    element: <LegacySettings tab={'security' as never} title="settingsSecurity" />,
                },
            ],
            { initialEntries: ['/settings/display'] },
        );
        render(
            <HelmetProvider>
                <RawIntlProvider value={intlFor({ tag: 'en' })}>
                    <RouterProvider router={router} />
                </RawIntlProvider>
            </HelmetProvider>,
        );
        expect(screen.getByText('showing display')).toBeTruthy();

        await act(() => router.navigate('/settings/security'));

        expect(screen.getByText('showing security')).toBeTruthy();
    });
});
