import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, render, screen } from '@testing-library/react/pure';
import { HelmetProvider } from '@dr.pogodin/react-helmet';
import { RawIntlProvider } from 'react-intl';
import { createMemoryRouter, matchRoutes, RouterProvider } from 'react-router';

import { intlFor } from '@/lib/intl';
import type { ServiceMocks } from '@/lib/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { deckCapabilities } from '@/lib/capabilities.fixture';
import { routes } from './routeTree';

rstest.mock('@/routes', () => ({ default: { navigate: rstest.fn() } }));
// jsdom has no canvas, which lottie probes on import.
rstest.mock('lottie-web', () => ({ default: { loadAnimation: () => ({ destroy() {} }) } }));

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

async function signIn(): Promise<void> {
    store.setHardwareCapabilities(deckCapabilities());
    registerMocks(pb.services.AuthenticationService, { isAuthenticated: () => ({ value: true }) });
    registerMocks(pb.services.SystemService, { hasPassword: () => ({ value: true }) });
    rstest.spyOn(store, 'loadFormats').mockResolvedValue();
    await store.fetchSessionInfo();
}

function renderAt(path: string) {
    const router = createMemoryRouter(routes, { initialEntries: [path] });
    render(
        <HelmetProvider>
            <RawIntlProvider value={intlFor({ tag: 'en' })}>
                <RouterProvider router={router} />
            </RawIntlProvider>
        </HelmetProvider>,
    );
    return router;
}

const leafId = (path: string): undefined | string => matchRoutes(routes, path)?.at(-1)?.route.id;

describe('route tree', () => {
    test.each([
        ['/', 'Home'],
        ['/widgets', 'Widgets'],
        ['/widgets/add', 'Add a widget'],
        ['/widgets/add/file', 'Install from a file'],
        ['/widgets/clock', 'Widget'],
        ['/widgets/clock/instances/w1', 'Widget settings'],
        ['/scenes', 'Scenes'],
        ['/scenes/new', 'New scene'],
        ['/scenes/s1', 'Scene'],
        ['/scenes/s1/add?row=1&column=1', 'Add a widget'],
        ['/scenes/s1/widgets/w1', 'Size and place'],
        ['/alarms/new', 'New alarm'],
        ['/alarms/a1', 'Alarm'],
    ])('%s shows the page titled %s', async (path, title) => {
        await signIn();

        renderAt(path);

        expect(await screen.findByRole('heading', { level: 1, name: title })).toBeTruthy();
    });

    test.each([
        ['/alarms', 'legacy-alarms'],
        ['/settings/time', 'legacy-settings-time'],
        ['/settings/display', 'legacy-settings-display'],
        ['/settings/sound', 'legacy-settings-sound'],
        ['/settings/network', 'legacy-network'],
        ['/settings/security', 'legacy-settings-security'],
        ['/settings/accounts', 'legacy-accounts'],
        ['/settings/updates', 'legacy-settings-updates'],
        ['/settings/device', 'legacy-settings-device'],
    ])('%s keeps today’s page until its own is built', (path, id) => {
        expect(leafId(path)).toBe(id);
    });

    test.each(['/settings/bogus', '/widgets/clock/extra', '/nowhere'])('%s is not found', path => {
        expect(leafId(path)).toBe('not-found');
    });

    test('the first setup keeps its own page outside the app', () => {
        expect(leafId('/init_setup')).toBe('init-setup');
    });
});
