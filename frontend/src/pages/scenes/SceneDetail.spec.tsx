import { afterEach, beforeEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import { deckCapabilities } from '@/lib/capabilities.fixture';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { toast } from '@/lib/toast';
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
import SceneDetail from './SceneDetail';

beforeEach(() => store.setHardwareCapabilities(deckCapabilities()));
afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
});

const clock = installedWidget({ packageName: 'widget-clock', uid: CLOCK_UID, displayName: 'Clock' });
const weather = installedWidget({ icon: '/icons/weather.png' });

function sized(widget: pb.Widget, size: pb.WidgetSize): pb.Widget {
    return pb.create(pb.WidgetSchema, { ...widget, size });
}

interface Setup {
    scene?: pb.Scene;
    running?: { count: number; max: number };
    refuseRemove?: Error;
}

function setup({ scene, running = { count: 1, max: 6 }, refuseRemove }: Setup = {}) {
    const device = {
        updates: [] as pb.UpdateSceneRequest[],
        removed: [] as string[],
        cloned: [] as string[],
        previews: 0,
    };
    registerMocks(pb.services.UpgradeService, { listInstalledWidgets: () => installedList([clock, weather]) });
    registerMocks(pb.services.SceneManagementService, {
        getScene: ({ req }) => {
            if (!scene || req.value !== scene.id) throw new ConnectError('no such scene', Code.NotFound);
            return { scene, runningWidgetCount: running.count, maxRunningWidgetCount: running.max };
        },
        getSceneCycling: () =>
            pb.create(pb.GetSceneCyclingResponseSchema, {
                sceneCycling: { automaticCyclingEnabled: true, automaticCyclingDefaultDurationSec: 30 },
            }),
        updateScene: ({ req }) => {
            device.updates.push(req);
            return {};
        },
        cloneScene: ({ req }) => {
            device.cloned.push(req.value);
            return { value: 'copy' };
        },
        removeScene: ({ req }) => {
            if (refuseRemove) throw refuseRemove;
            device.removed.push(req.value);
            return {};
        },
        previewScene: () => {
            device.previews += 1;
            return (async function* () {})();
        },
    });
    return device;
}

const routes = [
    { path: '/scenes', Component: Landed },
    { path: '/scenes/:id', Component: SceneDetail },
    { path: '/scenes/:id/add', Component: Landed },
    { path: '/widgets/:uid/instances/:widgetId', Component: Landed },
];

describe('a full-screen scene', () => {
    test('links its widget to the widget’s settings', async () => {
        setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)) });
        renderAt('/scenes/s1', routes);
        const list = await screen.findByRole('list', { name: 'Widget on this scene' });
        expect(within(list).getByRole('link', { name: /Clock/ }).getAttribute('href')).toBe(
            `/widgets/${CLOCK_UID}/instances/w1`,
        );
    });

    test('is titled by its widget', async () => {
        setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)) });
        renderAt('/scenes/s1', routes);
        expect(await screen.findByRole('heading', { level: 1, name: 'Clock' })).toBeTruthy();
    });
});

describe('a scene of widgets side by side', () => {
    const scene = combinedScene('s2', [
        sized(placedWidget('w1', CLOCK_UID), pb.WidgetSize.LARGE),
        sized(placedWidget('w2', WEATHER_UID, { row: 0, col: 2 }), pb.WidgetSize.SMALL),
    ]);

    test('links a widget in the grid to its settings', async () => {
        setup({ scene });
        renderAt('/scenes/s2', routes);
        const grid = await screen.findByRole('group', { name: 'Layout of Clock · Weather' });
        expect(within(grid).getByRole('link', { name: 'Weather settings, row 1, column 3' }).getAttribute('href')).toBe(
            `/widgets/${WEATHER_UID}/instances/w2`,
        );
    });

    test('links a free space to adding a widget there', async () => {
        setup({ scene });
        renderAt('/scenes/s2', routes);
        const grid = await screen.findByRole('group', { name: 'Layout of Clock · Weather' });
        expect(within(grid).getByRole('link', { name: 'Add a widget at row 2, column 4' }).getAttribute('href')).toBe(
            '/scenes/s2/add?row=2&column=4',
        );
    });

    test('offers one free space for each uncovered cell', async () => {
        setup({ scene });
        renderAt('/scenes/s2', routes);
        const grid = await screen.findByRole('group', { name: 'Layout of Clock · Weather' });
        // Large covers four cells and small one: three of eight stay free.
        expect(within(grid).getAllByRole('link', { name: /^Add a widget/ })).toHaveLength(3);
    });

    test('offers no free space at the running-widget limit', async () => {
        setup({ scene, running: { count: 6, max: 6 } });
        renderAt('/scenes/s2', routes);
        const grid = await screen.findByRole('group', { name: 'Layout of Clock · Weather' });
        expect(within(grid).queryAllByRole('link', { name: /^Add a widget/ })).toHaveLength(0);
    });

    test('links each widget to its size and place', async () => {
        setup({ scene });
        renderAt('/scenes/s2', routes);
        const list = await screen.findByRole('list', { name: 'Widgets on this scene' });
        const links = within(list).getAllByRole('link', { name: 'Size and place' });
        expect(links.map(a => a.getAttribute('href'))).toEqual(['/scenes/s2/widgets/w1', '/scenes/s2/widgets/w2']);
    });

    test('shows each widget’s picture in the list', async () => {
        setup({ scene });
        renderAt('/scenes/s2', routes);
        const list = await screen.findByRole('list', { name: 'Widgets on this scene' });
        const row = within(list).getByRole('link', { name: 'Weather' });
        expect(row.querySelector('img')?.getAttribute('src')).toBe('/icons/weather.png');
    });

    test('draws the grid in the shape of the screen', async () => {
        setup({ scene });
        renderAt('/scenes/s2', routes);
        const grid = await screen.findByRole('group', { name: 'Layout of Clock · Weather' });
        expect(grid.style.aspectRatio).toBe('1280 / 480');
    });
});

describe('its time on screen', () => {
    test('saves a picked time, keeping the scene on', async () => {
        const device = setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)) });
        renderAt('/scenes/s1', routes);
        fireEvent.click(await screen.findByRole('combobox', { name: /Show this scene for/ }));
        fireEvent.click(screen.getByRole('option', { name: '1 minute' }));
        await waitFor(() => expect(device.updates).toHaveLength(1));
        expect(device.updates[0]).toMatchObject({ id: 's1', enabled: true, cycleDurationSec: 60 });
    });

    test('names the default time', async () => {
        setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)) });
        renderAt('/scenes/s1', routes);
        await screen.findByRole('combobox', { name: /Show this scene for/ });
        expect(screen.getByText('Default (30 seconds)')).toBeTruthy();
    });
});

describe('deleting it', () => {
    test('asks, deletes and goes back to the scenes', async () => {
        const device = setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)) });
        const { confirm } = renderAt('/scenes/s1', routes);
        fireEvent.click(await screen.findByRole('button', { name: 'Delete scene' }));
        expect(await screen.findByText('at /scenes', {}, { timeout: 3000 })).toBeTruthy();
        expect(confirm).toHaveBeenCalledOnce();
        expect(device.removed).toEqual(['s1']);
    });

    test('keeps it when the confirmation is declined', async () => {
        const device = setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)) });
        renderAt('/scenes/s1', routes, false);
        fireEvent.click(await screen.findByRole('button', { name: 'Delete scene' }));
        await waitFor(() => expect(screen.getByRole('button', { name: 'Delete scene' })).toBeTruthy());
        expect(device.removed).toEqual([]);
    });

    test('stays and says so when the device refuses', async () => {
        const error = rstest.spyOn(toast, 'error');
        setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)), refuseRemove: new Error('busy') });
        renderAt('/scenes/s1', routes);
        fireEvent.click(await screen.findByRole('button', { name: 'Delete scene' }));
        await waitFor(() => expect(error).toHaveBeenCalled(), { timeout: 3000 });
        expect(screen.queryByText('at /scenes')).toBeNull();
    });
});

describe('duplicating it', () => {
    test('opens the copy', async () => {
        const device = setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)) });
        const { router } = renderAt('/scenes/s1', routes);
        fireEvent.click(await screen.findByRole('button', { name: 'Duplicate scene' }));
        await waitFor(() => expect(router.state.location.pathname).toBe('/scenes/copy'));
        expect(device.cloned).toEqual(['s1']);
    });

    test('is refused at the running-widget limit', async () => {
        setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)), running: { count: 6, max: 6 } });
        renderAt('/scenes/s1', routes);
        expect((await screen.findByRole('button', { name: 'Duplicate scene' })).hasAttribute('disabled')).toBe(true);
    });
});

test('keeps the scene on the device screen while open', async () => {
    const device = setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)) });
    renderAt('/scenes/s1', routes);
    await screen.findByRole('heading', { level: 1, name: 'Clock' });
    // The stream opens from an effect and reaches the device a few ticks after the page draws.
    await waitFor(() => expect(device.previews).toBe(1));
});

test('names no page to go back to until the scene is known', async () => {
    setup({ scene: fullscreenScene('s1', placedWidget('w1', CLOCK_UID)) });
    renderAt('/scenes/s1', routes);
    expect(screen.queryByRole('heading', { level: 1 })).toBeNull();
    expect(await screen.findByRole('heading', { level: 1, name: 'Clock' })).toBeTruthy();
});

test('says when the scene no longer exists', async () => {
    setup();
    renderAt('/scenes/gone', routes);
    expect(await screen.findByText('This scene no longer exists')).toBeTruthy();
});
