import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, fireEvent, screen, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import WidgetList from './WidgetList';
import { CLOCK_UID, installedList, installedWidget, Landed, registerMocks, renderAt } from './widgets.fixture';

afterEach(() => {
    cleanup();
    mocks.clear();
});

function renderList(answer: () => pb.ListInstalledWidgetsResponse) {
    registerMocks(pb.services.UpgradeService, { listInstalledWidgets: answer });
    return renderAt('/widgets', [
        { path: '/widgets', Component: WidgetList },
        { path: '/widgets/*', Component: Landed },
    ]);
}

async function rows() {
    return within(await screen.findByRole('list', { name: 'Installed widgets' }));
}

async function rowText(name: string): Promise<string> {
    const link = (await rows()).getByRole('link', { name });
    return document.getElementById(link.getAttribute('aria-describedby') ?? '')?.textContent ?? '';
}

const clock = installedWidget({ packageName: 'widget-clock', uid: CLOCK_UID, displayName: 'Clock', builtin: true });

describe('WidgetList', () => {
    test('each installed widget links to its own page', async () => {
        renderList(() => installedList([clock, installedWidget()]));

        expect(
            (await rows()).getAllByRole('link').map(a => [a.getAttribute('aria-label'), a.getAttribute('href')]),
        ).toEqual([
            ['Clock', `/widgets/${CLOCK_UID}`],
            ['Weather', '/widgets/2379712a-e573-46db-8e9c-94f6ed75d92c'],
        ]);
    });

    test('a package the device cannot tell the widget of is linked by its package name', async () => {
        renderList(() =>
            installedList([installedWidget({ uid: '', displayName: 'widget-ticker', packageName: 'widget-ticker' })]),
        );

        expect((await rows()).getByRole('link').getAttribute('href')).toBe('/widgets/widget-ticker');
    });

    test('a row shows the version and how many scenes use the widget', async () => {
        renderList(() => installedList([installedWidget({ version: '1.2.0', usedInScenes: ['Weather', 'Combined'] })]));

        expect(await rowText('Weather')).toBe('Version 1.2.0On 2 scenes');
    });

    test('a widget on no scene says so', async () => {
        renderList(() => installedList([installedWidget()]));

        expect(await rowText('Weather')).toContain('Not on any scene');
    });

    test('the built-in clock is marked as built in', async () => {
        renderList(() => installedList([clock]));

        expect(await rowText('Clock')).toContain('Built in');
    });

    test('an available update names its version', async () => {
        renderList(() => installedList([installedWidget({ availableVersion: '1.1.0' })]));

        expect(await rowText('Weather')).toContain('Update available: 1.1.0');
    });

    test('an update held back for a system update says so', async () => {
        renderList(() => installedList([installedWidget({ availableVersion: '1.1.0', needsSystemUpdate: true })]));

        const text = await rowText('Weather');
        expect(text).toContain('Needs a system update');
        expect(text).not.toContain('Update available');
    });

    test('an unreachable catalog is explained and the list still shows', async () => {
        renderList(() => installedList([installedWidget()], false));

        expect(await screen.findByText('The widget catalog cannot be reached')).toBeTruthy();
        expect((await rows()).getByRole('link', { name: 'Weather' })).toBeTruthy();
    });

    test('a failed load explains itself and loads again on Retry', async () => {
        let fail = true;
        renderList(() => {
            if (fail) throw new ConnectError('The device is busy.', Code.Unavailable);
            return installedList([installedWidget()]);
        });

        expect(await screen.findByText('The device is busy.')).toBeTruthy();
        fail = false;
        fireEvent.click(screen.getByRole('button', { name: 'Retry' }));

        expect((await rows()).getByRole('link', { name: 'Weather' })).toBeTruthy();
    });

    test('Add a widget opens the catalog', async () => {
        renderList(() => installedList([]));

        fireEvent.click(await screen.findByRole('link', { name: 'Add a widget' }));

        expect(await screen.findByText('at /widgets/add')).toBeTruthy();
    });
});
