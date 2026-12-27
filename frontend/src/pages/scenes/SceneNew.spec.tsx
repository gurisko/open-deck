import { afterEach, beforeEach, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import { deckCapabilities } from '@/lib/capabilities.fixture';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import {
    CLOCK_UID,
    combinedScene,
    fullscreenScene,
    installedList,
    installedWidget,
    Landed,
    placedWidget,
    registerMocks,
    renderAt,
    WEATHER_UID,
} from '../widgets/widgets.fixture';
import SceneNew from './SceneNew';

beforeEach(() => store.setHardwareCapabilities(deckCapabilities()));
afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
});

const NEWS_UID = '9d1f8a52-6a3e-4c1b-9a77-0f1d1c2b3a4e';
const manifest = (uid: string, name: string, supportedSizes: pb.WidgetSize[], subname?: string) =>
    pb.create(pb.WidgetManifestSchema, { uid, name, subname, supportedSizes });

interface Setup {
    refuseWidget?: Error;
    running?: number;
    // Whether the widget the new scene shows waits for a setting.
    needsSetup?: boolean;
}

function setup({ refuseWidget, running = 1, needsSetup = false }: Setup = {}) {
    const device = {
        fullscreen: [] as pb.AddFullscreenSceneRequest[],
        combined: 0,
        widgets: [] as pb.AddWidgetRequest[],
        removed: [] as string[],
    };
    registerMocks(pb.services.UpgradeService, {
        // In the order, and by the names, the widgets page lists them.
        listInstalledWidgets: () =>
            installedList([
                installedWidget({ uid: WEATHER_UID, displayName: 'Weather' }),
                installedWidget({ packageName: 'widget-clock', uid: CLOCK_UID, displayName: 'Clock' }),
            ]),
        getInstallableWidgets: () =>
            pb.create(pb.GetInstallableWidgetsResponseSchema, {
                widgets: [{ uid: NEWS_UID, displayName: 'News', supportedSizes: [pb.WidgetSize.FULL] }],
            }),
    });
    registerMocks(pb.services.SceneManagementService, {
        getScenes: () =>
            pb.create(pb.GetScenesResponseSchema, { runningWidgetCount: running, maxRunningWidgetCount: 6 }),
        getAvailableWidgets: () =>
            pb.create(pb.GetAvailableWidgetsResponseSchema, {
                widgets: [
                    manifest(CLOCK_UID, 'Clock', [pb.WidgetSize.FULL]),
                    manifest(
                        WEATHER_UID,
                        'Weather',
                        [pb.WidgetSize.MEDIUM, pb.WidgetSize.LARGE, pb.WidgetSize.FULL],
                        'Forecast',
                    ),
                ],
            }),
        addFullscreenScene: ({ req }) => {
            device.fullscreen.push(req);
            return { value: 'new-full' };
        },
        addCombinedScene: () => {
            device.combined += 1;
            return { value: 'new-grid' };
        },
        addWidget: ({ req }) => {
            if (refuseWidget) throw refuseWidget;
            device.widgets.push(req);
            return { value: 'w1' };
        },
        removeScene: ({ req }) => {
            device.removed.push(req.value);
            return {};
        },
        getScene: ({ req }) => {
            const widget = pb.create(pb.WidgetSchema, {
                ...placedWidget(req.value === 'new-full' ? 'w-full' : 'w1', WEATHER_UID),
                needsSetup,
            });
            return {
                scene:
                    req.value === 'new-full' ? fullscreenScene(req.value, widget) : combinedScene(req.value, [widget]),
                runningWidgetCount: running,
                maxRunningWidgetCount: 6,
            };
        },
    });
    return device;
}

const routes = [
    { path: '/scenes/new', Component: SceneNew },
    { path: '/scenes/:id', Component: Landed },
    { path: '/widgets/add', Component: Landed },
    { path: '/widgets/:uid/instances/:widgetId', Component: Landed },
];

test('offers the installed widgets, each leading on to its layout', async () => {
    setup();
    renderAt('/scenes/new', routes);
    const list = await screen.findByRole('list', { name: 'Installed widgets' });
    expect(within(list).getByRole('link', { name: 'Weather' }).getAttribute('href')).toBe(
        `/scenes/new?widget=${WEATHER_UID}`,
    );
});

test('lists the installed widgets as the widgets page does', async () => {
    setup();
    renderAt('/scenes/new', routes);
    const list = await screen.findByRole('list', { name: 'Installed widgets' });
    expect(
        within(list)
            .getAllByRole('link')
            .map(a => a.getAttribute('aria-label')),
    ).toEqual(['Weather', 'Clock']);
});

test('sends a widget that is not installed to the catalog', async () => {
    setup();
    renderAt('/scenes/new', routes);
    const list = await screen.findByRole('list', { name: 'Widgets to install' });
    expect(within(list).getByRole('link', { name: 'News' }).getAttribute('href')).toBe('/widgets/add');
});

test('offers only full screen for a widget that cannot sit beside others', async () => {
    setup();
    renderAt(`/scenes/new?widget=${CLOCK_UID}`, routes);
    const layouts = await screen.findByRole('group', { name: 'Layout' });
    expect(within(layouts).getAllByRole('radio')).toHaveLength(1);
});

test('adds a full-screen scene and opens it', async () => {
    const device = setup();
    renderAt(`/scenes/new?widget=${WEATHER_UID}`, routes);
    fireEvent.click(await screen.findByRole('button', { name: 'Add scene' }));
    expect(await screen.findByText('at /scenes/new-full')).toBeTruthy();
    expect(device.fullscreen).toMatchObject([{ config: { widgetUid: WEATHER_UID } }]);
});

test('adds a scene beside other widgets at the smallest size the widget has', async () => {
    const device = setup();
    renderAt(`/scenes/new?widget=${WEATHER_UID}`, routes);
    fireEvent.click(await screen.findByRole('radio', { name: /^Beside other widgets/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Add scene' }));
    expect(await screen.findByText('at /scenes/new-grid')).toBeTruthy();
    expect(device.widgets).toMatchObject([
        {
            sceneId: 'new-grid',
            size: pb.WidgetSize.MEDIUM,
            position: { row: 0, col: 0 },
            config: { widgetUid: WEATHER_UID },
        },
    ]);
});

test('takes back the empty scene when its widget is refused, and says why', async () => {
    const device = setup({ refuseWidget: new ConnectError('limit', Code.ResourceExhausted) });
    renderAt(`/scenes/new?widget=${WEATHER_UID}`, routes);
    fireEvent.click(await screen.findByRole('radio', { name: /^Beside other widgets/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Add scene' }));
    expect(await screen.findByText('Running widget limit reached.')).toBeTruthy();
    await waitFor(() => expect(device.removed).toEqual(['new-grid']));
});

test('cannot add at the running-widget limit', async () => {
    setup({ running: 6 });
    renderAt(`/scenes/new?widget=${WEATHER_UID}`, routes);
    expect((await screen.findByRole('button', { name: 'Add scene' })).hasAttribute('disabled')).toBe(true);
});

test('opens the settings of a widget that waits for one, once its scene is added', async () => {
    setup({ needsSetup: true });
    renderAt(`/scenes/new?widget=${WEATHER_UID}`, routes);
    fireEvent.click(await screen.findByRole('button', { name: 'Add scene' }));
    expect(await screen.findByText(`at /widgets/${WEATHER_UID}/instances/w-full`)).toBeTruthy();
});

test('opens the settings of a widget that waits for one, once it is added beside others', async () => {
    setup({ needsSetup: true });
    renderAt(`/scenes/new?widget=${WEATHER_UID}`, routes);
    fireEvent.click(await screen.findByRole('radio', { name: /^Beside other widgets/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Add scene' }));
    expect(await screen.findByText(`at /widgets/${WEATHER_UID}/instances/w1`)).toBeTruthy();
});
