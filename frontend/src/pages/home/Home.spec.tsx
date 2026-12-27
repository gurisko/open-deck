import { afterEach, beforeEach, describe, expect, rstest, test } from '@rstest/core';
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react/pure';

import { deckCapabilities } from '@/lib/capabilities.fixture';
import { proto } from '@/mocks/proto';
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
import Home, { REFRESH_MS } from './Home';

beforeEach(() => {
    store.setHardwareCapabilities(deckCapabilities());
    // Wednesday, 7:00 on the device's clock.
    rstest.useFakeTimers({ toFake: ['Date'] });
    rstest.setSystemTime(new Date('2026-12-30T07:00:00Z'));
});
afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.useRealTimers();
    rstest.restoreAllMocks();
    store.setHardwareCapabilities(null);
});

const clock = installedWidget({
    packageName: 'widget-clock',
    uid: CLOCK_UID,
    displayName: 'Clock',
    icon: '/clock.png',
});
const weather = installedWidget();

const threeScenes = () => [
    fullscreenScene('s1', placedWidget('w1', CLOCK_UID)),
    combinedScene('s2', [placedWidget('w2', WEATHER_UID), placedWidget('w3', CLOCK_UID, { row: 0, col: 2 })]),
    fullscreenScene('s3', placedWidget('w4', WEATHER_UID), false),
];

const wake = (init: Partial<Omit<pb.Alarm, '$typeName' | '$unknown'>> = {}) =>
    pb.create(pb.AlarmSchema, { id: 'a1', name: 'Wake up', time: '06:30', enabled: true, ...init });

interface Setup {
    scenes?: pb.Scene[];
    active?: null | string;
    previewing?: boolean;
    cycling?: boolean;
    widgets?: pb.InstalledWidget[];
    alarms?: pb.Alarm[];
    timeFormat?: pb.TimeFormat;
    ssid?: null | string;
    wifiFails?: boolean;
    scenesFail?: boolean;
    alarmsFail?: boolean;
    catalogReachable?: boolean;
}

function setup({
    scenes = threeScenes(),
    active = 's2',
    previewing = false,
    cycling = true,
    widgets = [clock, weather],
    alarms = [wake()],
    timeFormat = pb.TimeFormat.TIME_FORMAT_24_HOUR,
    ssid = 'Office',
    wifiFails = false,
    scenesFail = false,
    alarmsFail = false,
    catalogReachable = true,
}: Setup = {}) {
    const device = { updates: [] as pb.UpdateSceneRequest[], checks: 0, active, previewing };
    registerMocks(pb.services.SceneManagementService, {
        getScenes: () => {
            if (scenesFail) throw proto.lostConnection();
            return pb.create(pb.GetScenesResponseSchema, {
                scenes,
                activeSceneId: device.active ?? undefined,
                previewing: device.previewing,
                runningWidgetCount: 1,
                maxRunningWidgetCount: 6,
            });
        },
        getSceneCycling: () =>
            pb.create(pb.GetSceneCyclingResponseSchema, {
                sceneCycling: { automaticCyclingEnabled: cycling, automaticCyclingDefaultDurationSec: 30 },
            }),
        updateScene: ({ req }) => {
            device.updates.push(req);
            return {};
        },
    });
    registerMocks(pb.services.UpgradeService, {
        listInstalledWidgets: () => installedList(widgets, catalogReachable),
        checkForUpgrade: () => {
            device.checks++;
            return pb.create(pb.CheckForUpgradeResponseSchema);
        },
    });
    registerMocks(pb.services.AlarmService, {
        listAlarms: () => {
            if (alarmsFail) throw proto.lostConnection();
            return { alarms };
        },
    });
    registerMocks(pb.services.ConfigurationService, {
        getGeneralSettingsData: () =>
            pb.create(pb.GeneralSettingsDataResponseSchema, { timeFormat, language: 'en-US' }),
    });
    registerMocks(pb.services.SystemService, {
        getTimezone: () => ({ timezone: pb.create(pb.TimezoneSchema, { id: 'UTC', label: 'UTC', offset: '+00:00' }) }),
    });
    registerMocks(pb.NetworkService, {
        getWifiStatus: () => {
            if (wifiFails) throw proto.lostConnection();
            return pb.create(pb.WifiStatusResponseSchema, {
                status: { enabled: true, network: ssid === null ? undefined : { ssid } },
            });
        },
    });
    renderAt('/', [
        { path: '/', Component: Home },
        { path: '*', Component: Landed },
    ]);
    return device;
}

const region = async (name: string) => within(await screen.findByRole('region', { name }));
const rowsOf = async (name: string) =>
    (await region(name))
        .getAllByRole('link')
        .map(link => [
            link.getAttribute('aria-label'),
            document.getElementById(link.getAttribute('aria-describedby') ?? '')?.textContent ?? null,
            link.getAttribute('href'),
        ]);

describe('Home', () => {
    describe('what is on the Deck', () => {
        test('names the scene on screen and the next one that is on, each leading to its page', async () => {
            setup();

            expect(await rowsOf('Now showing')).toEqual([
                ['Weather · Clock', 'On screen now', '/scenes/s2'],
                ['Clock', 'Next', '/scenes/s1'],
            ]);
        });

        test('names no next scene while the scenes do not cycle', async () => {
            setup({ cycling: false });

            expect(await rowsOf('Now showing')).toEqual([['Weather · Clock', 'On screen now', '/scenes/s2']]);
        });

        test('says a preview holds the screen, and why no scene is next', async () => {
            setup({ previewing: true });

            expect(await rowsOf('Now showing')).toEqual([
                ['Weather · Clock', 'Previewing · the scenes cycle again once the preview closes', '/scenes/s2'],
            ]);
        });

        test('says a preview holds the screen even while the scenes do not cycle', async () => {
            setup({ previewing: true, cycling: false });

            expect(await rowsOf('Now showing')).toEqual([['Weather · Clock', 'Previewing', '/scenes/s2']]);
        });

        test('follows the Deck on to the next scene while the page stays open', async () => {
            // Faked only here, since `waitFor` polls on a real interval.
            rstest.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval'] });
            rstest.setSystemTime(new Date('2026-12-30T07:00:00Z'));
            const device = setup();
            await rowsOf('Now showing');

            device.active = 's1';
            await act(() => rstest.advanceTimersByTimeAsync(REFRESH_MS));

            await waitFor(async () =>
                expect(await rowsOf('Now showing')).toEqual([
                    ['Clock', 'On screen now', '/scenes/s1'],
                    ['Weather · Clock', 'Next', '/scenes/s2'],
                ]),
            );
        });

        test('shows the widget’s picture beside the scene', async () => {
            setup({ active: 's1' });

            const row = (await region('Now showing')).getByRole('link', { name: 'Clock' });
            expect(row.querySelector('img')?.getAttribute('src')).toBe('/clock.png');
        });

        test('says so when no scene is on', async () => {
            setup({
                scenes: threeScenes().map(scene => ({ ...scene, enabled: false })),
                active: null,
            });

            expect((await region('Now showing')).getByText('No scene is on')).toBeTruthy();
        });
    });

    describe('scenes', () => {
        test('a switch turns a scene off on the device, keeping its time on screen', async () => {
            const [first, ...rest] = threeScenes();
            const device = setup({ scenes: [{ ...first, cycleDurationSec: 90 }, ...rest] });

            fireEvent.click((await region('Scenes')).getByRole('switch', { name: 'Show Clock' }));

            await waitFor(() =>
                expect(device.updates).toEqual([
                    expect.objectContaining({ id: 's1', enabled: false, cycleDurationSec: 90 }),
                ]),
            );
        });

        test('turning the next scene off names the one after it as next', async () => {
            setup();

            fireEvent.click((await region('Scenes')).getByRole('switch', { name: 'Show Clock' }));

            await waitFor(async () =>
                expect(await rowsOf('Now showing')).toEqual([['Weather · Clock', 'On screen now', '/scenes/s2']]),
            );
        });

        test('scenes of the same name are told apart by their place, switches included', async () => {
            setup({
                scenes: [
                    fullscreenScene('s1', placedWidget('w1', CLOCK_UID)),
                    combinedScene('s2', [
                        placedWidget('w2', CLOCK_UID),
                        placedWidget('w3', CLOCK_UID, { row: 0, col: 1 }),
                    ]),
                    fullscreenScene('s3', placedWidget('w4', CLOCK_UID)),
                ],
                active: 's2',
            });

            const section = await region('Scenes');
            const names = ['Show Scene 1: Clock', 'Show 2 × Clock', 'Show Scene 3: Clock'];
            expect(names.map(name => section.queryByRole('switch', { name }) !== null)).toEqual([true, true, true]);
        });

        test('describe each scene as the scenes page does', async () => {
            setup();

            const scenes = (await rowsOf('Scenes')).filter(([, , href]) => href !== '/scenes');
            expect(scenes.map(([, description]) => description)).toEqual([
                'Full screen · On screen for 30 seconds',
                'Widgets side by side · On screen for 30 seconds',
                'Full screen · Turned off',
            ]);
        });

        test('a scene with a widget that is not installed says so on its row', async () => {
            setup({ scenes: [...threeScenes(), fullscreenScene('s4', placedWidget('w9', 'gone'))] });

            const rows = within((await region('Scenes')).getByRole('list')).getAllByRole('listitem');
            expect(rows.map(row => within(row).queryByText('A widget is not installed') !== null)).toEqual([
                false,
                false,
                false,
                true,
            ]);
        });

        test('leads to all the scenes', async () => {
            setup();

            expect((await region('Scenes')).getByRole('link', { name: 'See all scenes' }).getAttribute('href')).toBe(
                '/scenes',
            );
        });

        test('without scenes offers to add one', async () => {
            setup({ scenes: [], active: null });

            expect((await region('Scenes')).getByRole('link', { name: 'Add a scene' }).getAttribute('href')).toBe(
                '/scenes/new',
            );
        });
    });

    describe('next alarm', () => {
        test('reads on the device’s 12-hour clock with its day and label, leading to its page', async () => {
            setup({ timeFormat: pb.TimeFormat.TIME_FORMAT_12_HOUR });

            expect(await rowsOf('Next alarm')).toEqual([['6:30 AM', 'Tomorrow · Wake up', '/alarms/a1']]);
        });

        test('moves on to the next day once the alarm’s time passes while the page stays open', async () => {
            // Faked only here, since `waitFor` polls on a real interval.
            rstest.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval'] });
            rstest.setSystemTime(new Date('2026-12-30T06:29:50Z'));
            setup();
            expect(await rowsOf('Next alarm')).toEqual([['06:30', 'Today · Wake up', '/alarms/a1']]);

            await act(() => rstest.advanceTimersByTimeAsync(REFRESH_MS));

            await waitFor(async () =>
                expect(await rowsOf('Next alarm')).toEqual([['06:30', 'Tomorrow · Wake up', '/alarms/a1']]),
            );
        });

        test('names the weekday of an alarm further off', async () => {
            setup({ alarms: [wake({ time: '21:15', repeat: [pb.Weekday.FRIDAY], name: '' })] });

            expect(await rowsOf('Next alarm')).toEqual([['21:15', 'Friday', '/alarms/a1']]);
        });

        test('without alarms offers to add one', async () => {
            setup({ alarms: [] });

            expect((await region('Next alarm')).getByRole('link', { name: 'Add an alarm' }).getAttribute('href')).toBe(
                '/alarms/new',
            );
        });

        test('with every alarm off leads to the alarms', async () => {
            setup({ alarms: [wake({ enabled: false })] });

            const section = await region('Next alarm');
            expect(section.getByText('No alarm is on')).toBeTruthy();
            expect(section.getByRole('link', { name: 'See all alarms' }).getAttribute('href')).toBe('/alarms');
        });

        test('a Deck without alarms shows no alarm', async () => {
            store.setHardwareCapabilities(deckCapabilities({ alarmSupported: false }));
            setup();

            await screen.findByRole('region', { name: 'Now showing' });
            expect(screen.queryByRole('region', { name: 'Next alarm' })).toBeNull();
        });
    });

    describe('status', () => {
        test('names the Wi-Fi network the Deck is on, leading to the network settings', async () => {
            setup();

            expect(await rowsOf('Status')).toEqual([['Office', 'Wi-Fi', '/settings/network']]);
        });

        test('says when the Deck is on no Wi-Fi network', async () => {
            setup({ ssid: null });

            expect(await rowsOf('Status')).toEqual([['Not connected', 'Wi-Fi · Join a network', '/settings/network']]);
        });

        test('names a network as text, never as markup', async () => {
            setup({ ssid: '<b>x</b>' });

            expect((await region('Status')).getByRole('link', { name: '<b>x</b>' })).toBeTruthy();
        });

        test('names the widgets with an update, leading to the updates page', async () => {
            const device = setup({
                widgets: [clock, installedWidget({ availableVersion: '1.1.0' })],
            });

            expect((await rowsOf('Status'))[0]).toEqual([
                '1 widget update is available',
                'Weather',
                '/settings/updates',
            ]);
            expect(device.checks).toBe(0);
        });

        test('counts the updates that install now, as the updates page does', async () => {
            setup({
                widgets: [
                    installedWidget({ availableVersion: '1.1.0' }),
                    installedWidget({
                        uid: CLOCK_UID,
                        displayName: 'Clock',
                        availableVersion: '2.0.0',
                        needsSystemUpdate: true,
                    }),
                ],
            });

            expect((await rowsOf('Status'))[0]).toEqual([
                '1 widget update is available',
                'Weather',
                '/settings/updates',
            ]);
        });

        test('updates that all wait for a system update say so', async () => {
            setup({
                widgets: [
                    weather,
                    installedWidget({
                        uid: CLOCK_UID,
                        displayName: 'Clock',
                        availableVersion: '2.0.0',
                        needsSystemUpdate: true,
                    }),
                ],
            });

            expect((await rowsOf('Status'))[0]).toEqual([
                '1 widget update waits for a system update',
                'Clock',
                '/settings/updates',
            ]);
        });

        test('shows no update while every widget is up to date', async () => {
            setup();

            expect((await rowsOf('Status')).map(([label]) => label)).toEqual(['Office']);
        });

        test('says when the widget catalog cannot be reached, so no update is not read as up to date', async () => {
            setup({ catalogReachable: false });

            expect((await rowsOf('Status'))[0]).toEqual([
                'Widget updates cannot be checked',
                'The widget catalog cannot be reached',
                '/settings/updates',
            ]);
        });

        test('a Wi-Fi status that failed to load says so, and the rest still shows', async () => {
            setup({ wifiFails: true });

            expect((await region('Status')).getByText('The Wi-Fi status could not be loaded')).toBeTruthy();
            expect(await rowsOf('Now showing')).toHaveLength(2);
        });
    });

    describe('a failed load', () => {
        test('of the scenes says so under their heading', async () => {
            setup({ scenesFail: true });

            expect((await region('Scenes')).getByText('The scenes could not be loaded')).toBeTruthy();
        });

        test('of everything says so once', async () => {
            setup({ scenesFail: true, alarmsFail: true, wifiFails: true });

            expect(await screen.findByText('The home page could not be loaded')).toBeTruthy();
            expect(screen.getAllByRole('button', { name: 'Retry' })).toHaveLength(1);
        });
    });
});
