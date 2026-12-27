import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import WidgetDetail from './WidgetDetail';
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
} from './widgets.fixture';

rstest.mock('@/routes', () => ({ default: { navigate: rstest.fn() } }));

afterEach(() => {
    cleanup();
    mocks.clear();
});

type Progress = pb.UpgradeProgress;
const phase = (value: pb.PackageUpgradePhase) => ({ event: { case: 'packagePhase', value } }) as Progress;
const finished = { event: { case: 'finished', value: {} } } as Progress;

interface Setup {
    widgets?: pb.InstalledWidget[];
    scenes?: pb.Scene[];
    upgrade?: Partial<Parameters<typeof registerMocks<typeof pb.services.UpgradeService>>[1]>;
    answer?: boolean;
    path?: string;
}

function setup({ widgets = [installedWidget()], scenes = [], upgrade = {}, answer = true, path }: Setup = {}) {
    registerMocks(pb.services.UpgradeService, {
        listInstalledWidgets: () => installedList(widgets),
        ...upgrade,
    });
    registerMocks(pb.services.SceneManagementService, {
        getScenes: () => pb.create(pb.GetScenesResponseSchema, { scenes }),
        getWidgetManifest: ({ req }) =>
            pb.create(pb.WidgetManifestSchema, {
                uid: req.value,
                name: 'Weather',
                description: 'Current conditions and forecast for a chosen location',
            }),
    });
    return renderAt(
        path ?? `/widgets/${WEATHER_UID}`,
        [
            { path: '/widgets/:uid', Component: WidgetDetail },
            { path: '*', Component: Landed },
        ],
        answer,
    );
}

const heading = () => screen.findByRole('heading', { level: 1, name: 'Weather' });

describe('WidgetDetail', () => {
    test('is titled by the widget and shows its version and description', async () => {
        setup();

        await heading();
        expect(screen.getByText('Version 1.0.0')).toBeTruthy();
        expect(await screen.findByText('Current conditions and forecast for a chosen location')).toBeTruthy();
    });

    test('a widget that is not installed says so and leads back to the list', async () => {
        setup({ path: '/widgets/nope' });

        expect(await screen.findByText('This widget is not installed')).toBeTruthy();
        expect(screen.getByRole('link', { name: 'Installed widgets' }).getAttribute('href')).toBe('/widgets');
    });

    test('a package the device cannot tell the widget of is found by its package name', async () => {
        setup({
            widgets: [installedWidget({ uid: '', packageName: 'widget-ticker', displayName: 'widget-ticker' })],
            path: '/widgets/widget-ticker',
        });

        expect(await screen.findByRole('heading', { level: 1, name: 'widget-ticker' })).toBeTruthy();
    });

    describe('where it is shown', () => {
        const scenes = [
            fullscreenScene('s1', placedWidget('w-clock', CLOCK_UID)),
            fullscreenScene('s2', placedWidget('w1', WEATHER_UID)),
            combinedScene(
                's3',
                [placedWidget('w-clock-2', CLOCK_UID), placedWidget('w2', WEATHER_UID, { row: 1, col: 2 })],
                false,
            ),
        ];

        async function placements() {
            return within(await screen.findByRole('list', { name: 'Scenes showing Weather' }));
        }

        const widgets = [
            installedWidget(),
            installedWidget({ packageName: 'widget-clock', uid: CLOCK_UID, displayName: 'Clock' }),
        ];

        test('each placement links to its settings, naming the scene by its widgets', async () => {
            setup({ widgets, scenes });

            expect(
                (await placements())
                    .getAllByRole('link', { name: /^Settings/ })
                    .map(a => [a.getAttribute('aria-label'), a.getAttribute('href')]),
            ).toEqual([
                ['Settings on Weather', `/widgets/${WEATHER_UID}/instances/w1`],
                ['Settings on Clock · Weather', `/widgets/${WEATHER_UID}/instances/w2`],
            ]);
        });

        test('each placement also opens its scene', async () => {
            setup({ widgets, scenes });

            expect(
                (await placements())
                    .getAllByRole('link', { name: /^Open/ })
                    .map(a => [a.textContent, a.getAttribute('href')]),
            ).toEqual([
                ['Open Weather', '/scenes/s2'],
                ['Open Clock · Weather', '/scenes/s3'],
            ]);
        });

        test('a placement says how it shares the screen and whether its scene is off', async () => {
            setup({ widgets, scenes });

            const list = await placements();
            const describe = (name: string) =>
                document.getElementById(list.getByRole('link', { name }).getAttribute('aria-describedby') ?? '')
                    ?.textContent;
            expect([describe('Settings on Weather'), describe('Settings on Clock · Weather')]).toEqual([
                'Full screen',
                'With other widgets, in row 2, column 3Turned off',
            ]);
        });

        test('a widget on no scene says so', async () => {
            setup();

            expect(await screen.findByText('Weather is not on any scene yet.')).toBeTruthy();
        });
    });

    describe('updating', () => {
        const outdated = installedWidget({ availableVersion: '1.1.0' });

        test('updates only this widget and shows the new version', async () => {
            let widgets = [outdated];
            const checkForUpgrade = rstest.fn((_: { req: pb.CheckForUpgradeRequest }) =>
                pb.create(pb.CheckForUpgradeResponseSchema, { upgradeId: 'u1' }),
            );
            const startUpgrade = rstest.fn((_: { req: pb.StartUpgradeRequest }) =>
                (async function* () {
                    yield phase(pb.PackageUpgradePhase.BUILDING);
                    widgets = [installedWidget({ version: '1.1.0' })];
                    yield finished;
                })(),
            );
            setup({
                widgets,
                upgrade: { checkForUpgrade, startUpgrade, listInstalledWidgets: () => installedList(widgets) },
            });

            fireEvent.click(await screen.findByRole('button', { name: 'Update to 1.1.0' }));

            expect(await screen.findByText('Weather is updated to 1.1.0.')).toBeTruthy();
            expect(await screen.findByText('Version 1.1.0')).toBeTruthy();
            expect(checkForUpgrade.mock.lastCall?.[0].req).toMatchObject({
                scope: pb.UpgradeScope.WIDGETS,
                updateWidgets: ['widget-weather'],
            });
            expect(startUpgrade.mock.lastCall?.[0].req.upgradeId).toBe('u1');
        });

        test('a failed update shows the device’s reason and offers the update again', async () => {
            setup({
                widgets: [outdated],
                upgrade: {
                    checkForUpgrade: () => pb.create(pb.CheckForUpgradeResponseSchema, { upgradeId: 'u1' }),
                    startUpgrade: () =>
                        (async function* () {
                            yield phase(pb.PackageUpgradePhase.REALIZING);
                            throw new ConnectError('The download failed.', Code.Unavailable);
                        })(),
                },
            });

            fireEvent.click(await screen.findByRole('button', { name: 'Update to 1.1.0' }));

            expect(await screen.findByText('The download failed.')).toBeTruthy();
            expect(screen.getByRole('button', { name: 'Update to 1.1.0' })).toBeTruthy();
        });

        test('an update held back for the system leads to the system updates', async () => {
            setup({ widgets: [installedWidget({ availableVersion: '1.1.0', needsSystemUpdate: true })] });

            await heading();
            expect(screen.queryByRole('button', { name: 'Update to 1.1.0' })).toBeNull();
            expect(screen.getByRole('link', { name: 'System updates' }).getAttribute('href')).toBe('/settings/updates');
        });

        test('a built-in widget is updated with the system', async () => {
            setup({ widgets: [installedWidget({ availableVersion: '1.1.0', builtin: true })] });

            await heading();
            expect(screen.queryByRole('button', { name: 'Update to 1.1.0' })).toBeNull();
            expect(screen.getByRole('link', { name: 'System updates' })).toBeTruthy();
        });
    });

    describe('removing', () => {
        const removable = [installedWidget({ removable: true })];

        test('a widget the device would not remove offers no removal', async () => {
            setup({ widgets: [installedWidget({ removable: false })] });

            await heading();
            expect(screen.queryByRole('button', { name: 'Remove' })).toBeNull();
        });

        test('asks first, removes the package and returns to the list', async () => {
            const removeWidgetPackage = rstest.fn((_: { req: { value: string } }) => ({}));
            const { confirm } = setup({ widgets: removable, upgrade: { removeWidgetPackage } });

            fireEvent.click(await screen.findByRole('button', { name: 'Remove' }));

            expect(await screen.findByText('at /widgets')).toBeTruthy();
            expect(confirm).toHaveBeenCalledOnce();
            expect(removeWidgetPackage.mock.lastCall?.[0].req.value).toBe('widget-weather');
        });

        test('a declined confirmation removes nothing', async () => {
            const removeWidgetPackage = rstest.fn((_: { req: { value: string } }) => ({}));
            const { confirm } = setup({ widgets: removable, upgrade: { removeWidgetPackage }, answer: false });

            fireEvent.click(await screen.findByRole('button', { name: 'Remove' }));

            await waitFor(() => expect(confirm).toHaveBeenCalledOnce());
            expect(removeWidgetPackage).not.toHaveBeenCalled();
        });

        test('a refused removal shows the device’s reason', async () => {
            setup({
                widgets: removable,
                upgrade: {
                    removeWidgetPackage: () => {
                        throw new ConnectError('Another update is running.', Code.FailedPrecondition);
                    },
                },
            });

            fireEvent.click(await screen.findByRole('button', { name: 'Remove' }));

            expect(await screen.findByText('Another update is running.')).toBeTruthy();
        });
    });
});
