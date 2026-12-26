import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, render, screen, within } from '@testing-library/react/pure';
import { useEffect } from 'react';
import { RawIntlProvider } from 'react-intl';
import { MemoryRouter, Route, Routes } from 'react-router';

import { intlFor } from '@/lib/intl';
import type { Capabilities } from '@/lib/system';
import type { ServiceMocks } from '@/lib/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { deckCapabilities } from '@/pages/workspace/Display/capabilities.fixture';
import { LayoutApp } from './LayoutApp';

rstest.mock('@/routes', () => ({ default: { navigate: rstest.fn() } }));

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    store.setHardwareCapabilities(null);
});

type AnyService = Parameters<typeof mocks.service>[0];
function registerMocks<S extends AnyService>(service: S, methods: Partial<ServiceMocks<S>>): void {
    mocks.service(service, methods as ServiceMocks<S>);
}

/** The session check's answer, as the store holds it after asking the device. */
async function session(isAuthenticated: boolean, caps: Capabilities = deckCapabilities()): Promise<void> {
    store.setHardwareCapabilities(caps);
    registerMocks(pb.services.AuthenticationService, { isAuthenticated: () => ({ value: isAuthenticated }) });
    registerMocks(pb.services.SystemService, { hasPassword: () => ({ value: true }) });
    rstest.spyOn(store, 'loadFormats').mockResolvedValue();
    await store.fetchSessionInfo();
}

function Mounted({ onMount }: { onMount(): void }) {
    useEffect(onMount, [onMount]);
    return null;
}

function renderLayout(onMount: () => void = () => {}) {
    render(
        <RawIntlProvider value={intlFor({ tag: 'en' })}>
            <MemoryRouter initialEntries={['/widgets']}>
                <Routes>
                    <Route element={<LayoutApp />}>
                        <Route path="*" element={<Mounted onMount={onMount} />} />
                    </Route>
                </Routes>
            </MemoryRouter>
        </RawIntlProvider>,
    );
}

const destinations = () =>
    within(screen.getByRole('navigation', { name: 'Main' }))
        .getAllByRole('link')
        .map(a => [a.textContent, a.getAttribute('href')]);

describe('LayoutApp', () => {
    test('a page does not mount without a session', async () => {
        await session(false);
        const mounted = rstest.fn();

        renderLayout(mounted);

        expect(mounted).not.toHaveBeenCalled();
    });

    test('a page mounts with a session', async () => {
        await session(true);
        const mounted = rstest.fn();

        renderLayout(mounted);

        expect(mounted).toHaveBeenCalledOnce();
    });

    test('navigates to Home, Widgets, Alarms and Settings', async () => {
        await session(true);

        renderLayout();

        expect(destinations()).toEqual([
            ['Home', '/'],
            ['Widgets', '/widgets'],
            ['Alarms', '/alarms'],
            ['Settings', '/settings'],
        ]);
    });

    test('leaves out Alarms on a device without them', async () => {
        await session(true, deckCapabilities({ alarmSupported: false }));

        renderLayout();

        expect(destinations().map(([label]) => label)).not.toContain('Alarms');
    });

    test('has one main region, which the skip link leads to', async () => {
        await session(true);

        renderLayout();

        const main = screen.getByRole('main');
        expect(screen.getAllByRole('main')).toHaveLength(1);
        expect(screen.getByRole('link', { name: 'Skip to main content' }).getAttribute('href')).toBe(`#${main.id}`);
    });
});
