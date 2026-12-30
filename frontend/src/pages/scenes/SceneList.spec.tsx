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
import SceneList from './SceneList';

beforeEach(() => store.setHardwareCapabilities(deckCapabilities()));
afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
});

const clock = installedWidget({ packageName: 'widget-clock', uid: CLOCK_UID, displayName: 'Clock' });
const weather = installedWidget();

interface Setup {
    scenes?: pb.Scene[];
    cycling?: Partial<pb.SceneCycling>;
    running?: { count: number; max: number };
    refuseUpdate?: Error;
}

/** A device that keeps its scenes and cycling as the writes leave them. */
function setup({ scenes = [], cycling = {}, running = { count: 1, max: 6 }, refuseUpdate }: Setup = {}) {
    const device = {
        scenes,
        cycling: pb.create(pb.SceneCyclingSchema, {
            automaticCyclingEnabled: true,
            automaticCyclingDefaultDurationSec: 30,
            transition: pb.SceneCyclingTransition.SLIDE,
            ...cycling,
        }),
        updates: [] as pb.UpdateSceneRequest[],
        moves: [] as pb.MoveSceneRequest[],
    };
    registerMocks(pb.services.UpgradeService, { listInstalledWidgets: () => installedList([clock, weather]) });
    registerMocks(pb.services.SceneManagementService, {
        getScenes: () =>
            pb.create(pb.GetScenesResponseSchema, {
                scenes: device.scenes,
                runningWidgetCount: running.count,
                maxRunningWidgetCount: running.max,
            }),
        getSceneCycling: () => pb.create(pb.GetSceneCyclingResponseSchema, { sceneCycling: device.cycling }),
        setSceneCycling: ({ req }) => {
            if (req.sceneCycling) device.cycling = req.sceneCycling;
            return {};
        },
        updateScene: ({ req }) => {
            device.updates.push(req);
            if (refuseUpdate) throw refuseUpdate;
            device.scenes = device.scenes.map(s =>
                s.id === req.id ? { ...s, enabled: req.enabled, cycleDurationSec: req.cycleDurationSec } : s,
            );
            return {};
        },
        moveScene: ({ req }) => {
            device.moves.push(req);
            const moved = device.scenes.find(s => s.id === req.id);
            const rest = device.scenes.filter(s => s.id !== req.id);
            if (moved) device.scenes = [...rest.slice(0, req.index), moved, ...rest.slice(req.index)];
            return {};
        },
    });
    const rendered = renderAt('/scenes', [
        { path: '/scenes', Component: SceneList },
        { path: '*', Component: Landed },
    ]);
    return { ...rendered, device };
}

const twoScenes = () => [
    fullscreenScene('s1', placedWidget('w1', CLOCK_UID)),
    combinedScene('s2', [placedWidget('w2', WEATHER_UID), placedWidget('w3', CLOCK_UID, { row: 0, col: 2 })]),
];

// Carbon keeps the open menu `visibility: hidden` until it can measure where to put it, which jsdom never lets it.
const menuItem = async (name: string) => (await screen.findByText(name)).closest('button') as HTMLButtonElement;
const sceneList = () => screen.findByRole('list', { name: 'Scenes' });
const rows = async () => within(await sceneList()).getAllByRole('listitem');
const rowOf = async (name: string) => {
    const link = await screen.findByRole('link', { name });
    const row = link.closest<HTMLElement>('[role="listitem"]');
    if (!row) throw new Error(`no row holds ${name}`);
    return within(row);
};

describe('SceneList', () => {
    test('lists the scenes in their order, named by their widgets, each leading to its page', async () => {
        setup({ scenes: twoScenes() });

        const links = (await rows()).map(row => within(row).getByRole('link'));
        expect(links.map(link => [link.getAttribute('aria-label'), link.getAttribute('href')])).toEqual([
            ['Clock', '/scenes/s1'],
            ['Weather · Clock', '/scenes/s2'],
        ]);
    });

    test('scenes of the same name are told apart by their place, switches included', async () => {
        setup({
            scenes: [
                fullscreenScene('s1', placedWidget('w1', CLOCK_UID)),
                fullscreenScene('s2', placedWidget('w2', CLOCK_UID)),
            ],
        });

        const links = (await rows()).map(row => within(row).getByRole('link').getAttribute('aria-label'));
        expect(links).toEqual(['Scene 1: Clock', 'Scene 2: Clock']);
        expect(screen.getByRole('switch', { name: 'Show Scene 2: Clock' })).toBeTruthy();
    });

    test('says how long each scene stays on screen', async () => {
        const [own, byDefault] = twoScenes();
        setup({ scenes: [{ ...own, cycleDurationSec: 90 }, byDefault] });

        expect((await rowOf('Clock')).getByText(/1 minute, 30 seconds/)).toBeTruthy();
        expect((await rowOf('Weather · Clock')).getByText(/30 seconds/)).toBeTruthy();
    });

    test('a scene with a widget that is not installed says so on its row', async () => {
        setup({ scenes: [...twoScenes(), fullscreenScene('s3', placedWidget('w9', 'gone'))] });

        expect((await rows()).map(row => within(row).queryByText('A widget is not installed') !== null)).toEqual([
            false,
            false,
            true,
        ]);
    });

    test('turning a scene off keeps its own time on screen', async () => {
        const [own, other] = twoScenes();
        const { device } = setup({ scenes: [{ ...own, cycleDurationSec: 90 }, other] });

        fireEvent.click((await rowOf('Clock')).getByRole('switch', { name: 'Show Clock' }));

        await waitFor(() => expect(device.updates).toHaveLength(1));
        expect(device.updates[0]).toMatchObject({ id: 's1', enabled: false, cycleDurationSec: 90 });
    });

    test('a switch the device refuses says why and flips back', async () => {
        const [scene] = twoScenes();
        setup({
            scenes: [{ ...scene, enabled: false }],
            refuseUpdate: new ConnectError('full', Code.ResourceExhausted),
        });

        const showError = rstest.spyOn(toast, 'error');
        const toggle = (await rowOf('Clock')).getByRole('switch', { name: 'Show Clock' });
        fireEvent.click(toggle);

        await waitFor(() => expect(showError).toHaveBeenCalledWith('Running widget limit reached.'));
        await waitFor(() => expect(toggle.getAttribute('aria-checked')).toBe('false'));
    });

    test('Move down puts a scene after the next one, on the device too', async () => {
        const { device } = setup({ scenes: twoScenes() });

        fireEvent.click((await rowOf('Clock')).getByRole('button', { name: 'Move Clock' }));
        fireEvent.click(await menuItem('Move down'));

        await waitFor(() => expect(device.moves).toEqual([expect.objectContaining({ id: 's1', index: 1 })]));
        const names = (await rows()).map(row => within(row).getAllByRole('link')[0].getAttribute('aria-label'));
        expect(names).toEqual(['Weather · Clock', 'Clock']);
    });

    test('the first scene cannot move up, nor the last down', async () => {
        setup({ scenes: twoScenes() });

        const disabled = async (scene: string, name: string) => {
            fireEvent.click((await rowOf(scene)).getByRole('button', { name: `Move ${scene}` }));
            const item = await menuItem(name);
            fireEvent.keyDown(item, { key: 'Escape' });
            return item.disabled;
        };
        expect([await disabled('Clock', 'Move up'), await disabled('Weather · Clock', 'Move down')]).toEqual([
            true,
            true,
        ]);
    });

    test('turning cycling off keeps the time on screen and the transition', async () => {
        const { device } = setup({ scenes: twoScenes(), cycling: { transition: pb.SceneCyclingTransition.FADE } });

        fireEvent.click(await screen.findByRole('switch', { name: 'Cycle through the scenes' }));

        await waitFor(() => expect(device.cycling.automaticCyclingEnabled).toBe(false));
        expect(device.cycling).toMatchObject({
            automaticCyclingDefaultDurationSec: 30,
            transition: pb.SceneCyclingTransition.FADE,
        });
    });

    test('names the scene night mode shows: the first one turned on', async () => {
        const [off, on] = twoScenes();
        setup({ scenes: [{ ...off, enabled: false }, on] });

        const night = await screen.findByRole('region', { name: 'Night mode' });
        expect(within(night).getByText(/Weather · Clock/)).toBeTruthy();
        expect(within(night).getByRole('link', { name: 'Night mode settings' }).getAttribute('href')).toBe(
            '/settings/display',
        );
    });

    test('adding a scene opens its own page', async () => {
        setup({ scenes: twoScenes() });

        expect((await screen.findByRole('link', { name: 'Add a scene' })).getAttribute('href')).toBe('/scenes/new');
    });

    test('with every widget slot in use, says so and offers no new scene', async () => {
        setup({ scenes: twoScenes(), running: { count: 6, max: 6 } });

        expect(await screen.findByText('Running widget limit reached')).toBeTruthy();
        expect(screen.queryByRole('link', { name: 'Add a scene' })).toBeNull();
        expect((screen.getByRole('button', { name: 'Add a scene' }) as HTMLButtonElement).disabled).toBe(true);
    });

    test('without scenes, says so', async () => {
        setup();

        expect(await screen.findByText('No scenes yet')).toBeTruthy();
    });

    test('a list the device does not give says so and retries', async () => {
        registerMocks(pb.services.UpgradeService, { listInstalledWidgets: () => installedList([]) });
        registerMocks(pb.services.SceneManagementService, {
            getScenes: () => {
                throw new ConnectError('down', Code.Unavailable);
            },
            getSceneCycling: () => pb.create(pb.GetSceneCyclingResponseSchema, {}),
        });
        renderAt('/scenes', [{ path: '/scenes', Component: SceneList }]);

        expect(await screen.findByText('The scenes could not be loaded')).toBeTruthy();
        expect(screen.getByRole('button', { name: 'Retry' })).toBeTruthy();
    });
});
