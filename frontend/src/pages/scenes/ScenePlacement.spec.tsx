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
    installedList,
    installedWidget,
    Landed,
    placedWidget,
    registerMocks,
    renderAt,
    WEATHER_UID,
} from '../widgets/widgets.fixture';
import ScenePlacement from './ScenePlacement';

beforeEach(() => store.setHardwareCapabilities(deckCapabilities()));
afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
});

const clock = installedWidget({ packageName: 'widget-clock', uid: CLOCK_UID, displayName: 'Clock' });
const weather = installedWidget();

const sized = (widget: pb.Widget, size: pb.WidgetSize) => pb.create(pb.WidgetSchema, { ...widget, size });

// A large clock on the left half, a small weather beside it at row 1, column 3.
const scene = () =>
    combinedScene('s2', [
        sized(placedWidget('w1', CLOCK_UID), pb.WidgetSize.LARGE),
        sized(placedWidget('w2', WEATHER_UID, { row: 0, col: 2 }), pb.WidgetSize.SMALL),
    ]);

function setup() {
    const device = { updates: [] as pb.UpdateWidgetRequest[], removed: [] as pb.RemoveWidgetRequest[] };
    registerMocks(pb.services.UpgradeService, { listInstalledWidgets: () => installedList([clock, weather]) });
    registerMocks(pb.services.SceneManagementService, {
        getScene: ({ req }) => {
            if (req.value !== 's2') throw new ConnectError('no such scene', Code.NotFound);
            return { scene: scene(), runningWidgetCount: 2, maxRunningWidgetCount: 6 };
        },
        getWidgetManifest: ({ req }) =>
            pb.create(pb.WidgetManifestSchema, {
                uid: req.value,
                name: 'Weather',
                supportedSizes: [pb.WidgetSize.SMALL, pb.WidgetSize.MEDIUM, pb.WidgetSize.FULL],
            }),
        updateWidget: ({ req }) => {
            device.updates.push(req);
            return {};
        },
        removeWidget: ({ req }) => {
            device.removed.push(req);
            return {};
        },
        previewScene: () => (async function* () {})(),
    });
    return device;
}

const routes = [
    { path: '/scenes/:id', Component: Landed },
    { path: '/scenes/:id/widgets/:widgetId', Component: ScenePlacement },
];

const open = () => renderAt('/scenes/s2/widgets/w2', routes);
const grid = () => screen.findByRole('group', { name: 'Layout of Clock · Weather' });

test('offers the sizes the widget has, short of full screen', async () => {
    setup();
    open();
    const sizes = await screen.findByRole('group', { name: 'Size' });
    expect(
        within(sizes)
            .getAllByRole('radio')
            .map(r => r.getAttribute('value')),
    ).toEqual([String(pb.WidgetSize.SMALL), String(pb.WidgetSize.MEDIUM)]);
});

test('offers only the free spaces the widget fits', async () => {
    setup();
    open();
    // The three cells around it on the right half; the clock covers the left.
    expect(within(await grid()).getAllByRole('button', { name: /^Move Weather to/ })).toHaveLength(3);
});

test('previews a new place on the device', async () => {
    const device = setup();
    open();
    fireEvent.click(within(await grid()).getByRole('button', { name: 'Move Weather to row 2, column 4' }));
    await waitFor(() => expect(device.updates).toHaveLength(1));
    expect(device.updates[0]).toMatchObject({ id: 'w2', sceneId: 's2', position: { row: 1, col: 3 } });
    expect(device.updates[0].params).toBeUndefined();
});

test('saves the new size', async () => {
    const device = setup();
    open();
    fireEvent.click(await screen.findByRole('radio', { name: 'Medium' }));
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(device.updates.at(-1)).toMatchObject({ size: pb.WidgetSize.MEDIUM }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Save' }).hasAttribute('disabled')).toBe(true));
});

test('puts the widget back when left unsaved', async () => {
    const device = setup();
    const { confirm } = open();
    fireEvent.click(within(await grid()).getByRole('button', { name: 'Move Weather to row 2, column 4' }));
    await waitFor(() => expect(device.updates).toHaveLength(1));
    fireEvent.click(screen.getByRole('link', { name: /^Back to/ }));
    expect(await screen.findByText('at /scenes/s2')).toBeTruthy();
    expect(confirm).toHaveBeenCalledOnce();
    await waitFor(() =>
        expect(device.updates.at(-1)).toMatchObject({ position: { row: 0, col: 2 }, size: pb.WidgetSize.SMALL }),
    );
});

test('removes the widget from the scene', async () => {
    const device = setup();
    open();
    fireEvent.click(await screen.findByRole('button', { name: 'Remove from scene' }));
    expect(await screen.findByText('at /scenes/s2')).toBeTruthy();
    expect(device.removed).toMatchObject([{ id: 'w2', sceneId: 's2' }]);
});

test('says which placement on the scene it is', async () => {
    setup();
    open();
    expect(await screen.findByText('On Clock · Weather, row 1, column 3')).toBeTruthy();
});

test('names no page to go back to until the widget is known', async () => {
    setup();
    open();
    expect(screen.queryByRole('link', { name: /^Back to/ })).toBeNull();
    expect(await screen.findByRole('link', { name: 'Back to Clock · Weather' })).toBeTruthy();
});

test('says when the widget is no longer on the scene', async () => {
    setup();
    renderAt('/scenes/s2/widgets/gone', routes);
    expect(await screen.findByText('This widget is no longer on the scene')).toBeTruthy();
});
