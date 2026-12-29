import { afterEach, beforeEach, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import { deckCapabilities } from '@/lib/capabilities.fixture';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { sceneWidgets } from '@/lib/scenes';
import { store } from '@/store';
import {
    CLOCK_UID,
    combinedScene,
    installedList,
    installedWidget,
    Landed,
    placedWidget,
    registerMocks,
    renderAt,
    WEATHER_UID,
} from '../widgets/widgets.fixture';
import SceneAddWidget from './SceneAddWidget';

beforeEach(() => store.setHardwareCapabilities(deckCapabilities()));
afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
});

const NEWS_UID = '9d1f8a52-6a3e-4c1b-9a77-0f1d1c2b3a4e';
const clock = installedWidget({ packageName: 'widget-clock', uid: CLOCK_UID, displayName: 'Clock' });
const weather = installedWidget();
const manifest = (uid: string, name: string, supportedSizes: pb.WidgetSize[]) =>
    pb.create(pb.WidgetManifestSchema, { uid, name, supportedSizes });

// A large clock covers the left half, leaving the right half free.
const scene = combinedScene('s2', [
    pb.create(pb.WidgetSchema, { ...placedWidget('w1', CLOCK_UID), size: pb.WidgetSize.LARGE }),
]);

// `needsSetup`: whether the widget added waits for a setting.
function setup({ refuseAdd, needsSetup = false }: { refuseAdd?: Error; needsSetup?: boolean } = {}) {
    const device = { added: [] as pb.AddWidgetRequest[] };
    registerMocks(pb.services.UpgradeService, {
        listInstalledWidgets: () => installedList([clock, weather]),
        getInstallableWidgets: () =>
            pb.create(pb.GetInstallableWidgetsResponseSchema, {
                widgets: [
                    { uid: NEWS_UID, displayName: 'News', supportedSizes: [pb.WidgetSize.SMALL] },
                    { uid: WEATHER_UID, displayName: 'Weather', supportedSizes: [pb.WidgetSize.SMALL] },
                ],
            }),
    });
    registerMocks(pb.services.SceneManagementService, {
        getScene: ({ req }) => {
            if (req.value !== 's2') throw new ConnectError('no such scene', Code.NotFound);
            const added = device.added.map(() =>
                pb.create(pb.WidgetSchema, { ...placedWidget('w9', WEATHER_UID, { row: 1, col: 2 }), needsSetup }),
            );
            const withAdded = combinedScene('s2', [...sceneWidgets(scene), ...added]);
            return { scene: withAdded, runningWidgetCount: 1, maxRunningWidgetCount: 6 };
        },
        getAvailableWidgets: () =>
            pb.create(pb.GetAvailableWidgetsResponseSchema, {
                widgets: [
                    manifest(CLOCK_UID, 'Clock', [pb.WidgetSize.FULL]),
                    manifest(WEATHER_UID, 'Weather', [pb.WidgetSize.SMALL, pb.WidgetSize.MEDIUM, pb.WidgetSize.LARGE]),
                ],
            }),
        addWidget: ({ req }) => {
            if (refuseAdd) throw refuseAdd;
            device.added.push(req);
            return { value: 'w9' };
        },
    });
    return device;
}

const routes = [
    { path: '/scenes/:id', Component: Landed },
    { path: '/scenes/:id/add', Component: SceneAddWidget },
    { path: '/widgets/add', Component: Landed },
    { path: '/widgets/:uid/instances/:widgetId', Component: Landed },
];

test('offers the installed widgets that fit the space', async () => {
    setup();
    renderAt('/scenes/s2/add?row=2&column=4', routes);
    const list = await screen.findByRole('list', { name: 'Installed widgets' });
    // The clock only fills the whole screen.
    expect(
        within(list)
            .getAllByRole('link')
            .map(a => a.getAttribute('aria-label')),
    ).toEqual(['Weather']);
});

test('leads an installed widget on to picking its size', async () => {
    setup();
    renderAt('/scenes/s2/add?row=2&column=4', routes);
    const list = await screen.findByRole('list', { name: 'Installed widgets' });
    expect(within(list).getByRole('link', { name: 'Weather' }).getAttribute('href')).toBe(
        `/scenes/s2/add?row=2&column=4&widget=${WEATHER_UID}`,
    );
});

test('sends a widget that is not installed to the catalog', async () => {
    setup();
    renderAt('/scenes/s2/add?row=2&column=4', routes);
    const list = await screen.findByRole('list', { name: 'Widgets to install' });
    const links = within(list).getAllByRole('link');
    expect(links.map(a => [a.getAttribute('aria-label'), a.getAttribute('href')])).toEqual([['News', '/widgets/add']]);
});

test('offers the sizes that fit the space', async () => {
    setup();
    renderAt(`/scenes/s2/add?row=2&column=4&widget=${WEATHER_UID}`, routes);
    const sizes = await screen.findByRole('group', { name: 'Size' });
    // Large fits in the free right half, so all three are offered.
    expect(within(sizes).getAllByRole('radio')).toHaveLength(3);
});

test('names the widget and the space it goes to above its sizes', async () => {
    setup();
    renderAt(`/scenes/s2/add?row=2&column=4&widget=${WEATHER_UID}`, routes);
    expect(await screen.findByText('Weather to Clock, row 2, column 4')).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Size' })).toBeTruthy();
});

test('adds the widget at the picked size and opens the scene', async () => {
    const device = setup();
    renderAt(`/scenes/s2/add?row=2&column=4&widget=${WEATHER_UID}`, routes);
    fireEvent.click(await screen.findByRole('radio', { name: 'Medium' }));
    fireEvent.click(screen.getByRole('button', { name: 'Add to scene' }));
    expect(await screen.findByText('at /scenes/s2')).toBeTruthy();
    expect(device.added).toMatchObject([
        { sceneId: 's2', size: pb.WidgetSize.MEDIUM, position: { row: 1, col: 2 }, config: { widgetUid: WEATHER_UID } },
    ]);
});

test('opens the settings of a widget that waits for one, once it is added', async () => {
    setup({ needsSetup: true });
    renderAt(`/scenes/s2/add?row=2&column=4&widget=${WEATHER_UID}`, routes);
    fireEvent.click(await screen.findByRole('button', { name: 'Add to scene' }));
    expect(await screen.findByText(`at /widgets/${WEATHER_UID}/instances/w9`)).toBeTruthy();
});

test('says why the device refused the widget', async () => {
    setup({ refuseAdd: new ConnectError('limit', Code.ResourceExhausted) });
    renderAt(`/scenes/s2/add?row=2&column=4&widget=${WEATHER_UID}`, routes);
    fireEvent.click(await screen.findByRole('button', { name: 'Add to scene' }));
    expect(await screen.findByText('Running widget limit reached.')).toBeTruthy();
});

test('says when the space is not on the scene', async () => {
    setup();
    renderAt('/scenes/s2/add?row=5&column=1', routes);
    expect(await screen.findByText('That space is not on the scene')).toBeTruthy();
});
