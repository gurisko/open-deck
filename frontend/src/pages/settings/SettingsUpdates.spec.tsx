import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import type { ServiceMocks } from '@/lib/proto';
import { toast } from '@/lib/toast';
import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsUpdates from './SettingsUpdates';

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    rstest.useRealTimers();
});

type Progress = pb.UpgradeProgress;
const pkgPhase = (value: pb.PackageUpgradePhase): Progress => ({ event: { case: 'packagePhase', value } }) as Progress;
const finished: Progress = { event: { case: 'finished', value: {} } } as Progress;
type Upgrades = ServiceMocks<typeof pb.services.UpgradeService>;

const change = (name: string, versionFrom?: string, versionTo?: string) =>
    pb.create(pb.PackageChangeSchema, {
        name,
        versionFrom,
        versionTo,
        category: name.startsWith('widget-') ? 'widget' : 'system',
    });

const systemOffer = () =>
    pb.create(pb.CheckForUpgradeResponseSchema, {
        upgradeId: 'sys-1',
        disruption: pb.UpgradeDisruption.APP_RESTART,
        packages: {
            bmcVersion: '2026.07.04-424f9a7f-26.07',
            bmcChangelog: 'Faster clock.',
            downloadSizeBytes: 2_000_000n,
            changes: [
                change('core', '26.06', '26.07'),
                change('widget-clock', '0.1.0', '0.1.0'),
                change('widget-ticker', '0.1.0', '0.2.0'),
            ],
        },
    });

const widgetsOffer = () =>
    pb.create(pb.CheckForUpgradeResponseSchema, {
        upgradeId: 'wid-1',
        packages: {
            changes: [change('core', '26.06', '26.07'), change('widget-ticker', '0.1.0', '0.2.0')],
            widgetsNeedSystemUpdate: ['widget-weather'],
        },
    });

interface Options {
    offers?: Partial<Record<pb.UpgradeScope, () => pb.CheckForUpgradeResponse>>;
    startUpgrade?: Upgrades['startUpgrade'];
    automatic?: () => boolean;
    setAutomatic?: () => void;
    answer?: boolean;
    strict?: boolean;
    installed?: Partial<Omit<pb.InstalledWidget, '$typeName' | '$unknown'>>[];
}

function setup(options: Options = {}) {
    const device = {
        checked: [] as pb.UpgradeScope[],
        started: [] as string[],
        metadataReads: 0,
        automatic: false,
        installed: options.installed,
    };
    registerMocks(pb.services.MetadataService, {
        getMetadata: () => {
            device.metadataReads += 1;
            return pb.create(pb.MetadataSchema, {
                version: '2026-05-21-0-e05df053-26.05-plus',
                packagesVersion: device.metadataReads > 1 ? 'after-build' : '2026.05.21-e05df053-26.05',
            });
        },
        getServerInstance: () => pb.create(pb.GetServerInstanceResponseSchema, { serverInstanceId: 'same' }),
    });
    registerMocks(pb.services.UpgradeService, {
        checkForUpgrade: ({ req }) => {
            device.checked.push(req.scope);
            return options.offers?.[req.scope]?.() ?? pb.create(pb.CheckForUpgradeResponseSchema, {});
        },
        startUpgrade: (call => {
            device.started.push(call.req.upgradeId);
            return (options.startUpgrade ?? async function* () {})(call);
        }) as Upgrades['startUpgrade'],
        getAutoUpgrade: () => ({ enabled: options.automatic?.() ?? true }),
        listInstalledWidgets: () =>
            pb.create(pb.ListInstalledWidgetsResponseSchema, {
                widgets: device.installed ?? [
                    { packageName: 'widget-ticker', displayName: 'Ticker' },
                    { packageName: 'widget-weather', displayName: 'Weather' },
                    { packageName: 'widget-old', displayName: 'Old ticker' },
                ],
            }),
        getInstallableWidgets: () =>
            pb.create(pb.GetInstallableWidgetsResponseSchema, {
                widgets: [{ packageName: 'widget-new', displayName: 'Moon phase' }],
            }),
        setAutoUpgrade: () => {
            options.setAutomatic?.();
            return {};
        },
    });
    const { confirm } = renderAt(
        '/settings/updates',
        [{ path: '/settings/updates', Component: SettingsUpdates }],
        options.answer ?? true,
        options.strict,
    );
    return { device, confirm };
}

const click = (name: string) => fireEvent.click(screen.getByRole('button', { name }));
const system = () => within(screen.getByRole('region', { name: 'System' }));
const widgets = () => within(screen.getByRole('region', { name: 'Widgets' }));

describe('the system updates', () => {
    test('show the release the Deck runs, and its full builds on request', async () => {
        setup();

        await screen.findByText('26.05');

        expect(system().getByText('2026-05-21-0-e05df053-26.05-plus')).toBeTruthy();
        expect(system().getByText('2026.05.21-e05df053-26.05')).toBeTruthy();
    });

    test('check the system alone, and say when it is up to date', async () => {
        const { device } = setup();
        await screen.findByText('26.05');

        click('Check for system updates');

        expect(await screen.findByText('The system is up to date.')).toBeTruthy();
        expect(device.checked).toEqual([pb.UpgradeScope.SYSTEM]);
    });

    test('an update shows its release, size, moved packages and notes', async () => {
        setup({ offers: { [pb.UpgradeScope.SYSTEM]: systemOffer } });
        await screen.findByText('26.05');

        click('Check for system updates');

        await screen.findByText('System 26.07 is available.');
        const moved = within(screen.getByRole('list', { name: 'Packages the update changes' }));
        expect([
            moved.getAllByRole('listitem').map(item => item.firstElementChild?.textContent),
            system().getByText('2 MB') != null,
            system().getByText('Faster clock.') != null,
        ]).toEqual([['System', 'Ticker'], true, true]);
    });

    test('an update starts once confirmed, a double tap starting it once', async () => {
        const { device, confirm } = setup({ offers: { [pb.UpgradeScope.SYSTEM]: systemOffer } });
        await screen.findByText('26.05');
        click('Check for system updates');
        await screen.findByText('System 26.07 is available.');

        click('Update the system');
        click('Update the system');

        await waitFor(() => expect(device.started).toEqual(['sys-1']));
        expect(confirm).toHaveBeenCalledTimes(1);
    });

    test('a system update awaiting its confirmation holds the widget updates back', async () => {
        const { confirm } = setup({ offers: { [pb.UpgradeScope.SYSTEM]: systemOffer } });
        let answer: (sure: boolean) => void = () => {};
        confirm.mockImplementation(() => new Promise<boolean>(resolve => (answer = resolve)));
        await screen.findByText('26.05');
        click('Check for system updates');
        await screen.findByText('System 26.07 is available.');

        click('Update the system');
        const check = widgets().getByRole<HTMLButtonElement>('button', { name: 'Check for widget updates' });
        await waitFor(() => expect(check.disabled).toBe(true));
        act(() => answer(false));

        await waitFor(() => expect(check.disabled).toBe(false));
    });

    test('a declined update does not start', async () => {
        const { device, confirm } = setup({ offers: { [pb.UpgradeScope.SYSTEM]: systemOffer }, answer: false });
        await screen.findByText('26.05');
        click('Check for system updates');
        await screen.findByText('System 26.07 is available.');

        click('Update the system');

        await waitFor(() => expect(confirm).toHaveBeenCalled());
        expect([device.started, screen.getByRole('button', { name: 'Update the system' }) != null]).toEqual([[], true]);
    });

    test('a failed update says why and checks again', async () => {
        const { device } = setup({
            offers: { [pb.UpgradeScope.SYSTEM]: systemOffer },
            startUpgrade: async function* () {
                yield pkgPhase(pb.PackageUpgradePhase.ACTIVATING);
                throw new ConnectError('activation failed', Code.Internal);
            },
        });
        await screen.findByText('26.05');
        click('Check for system updates');
        await screen.findByText('System 26.07 is available.');

        click('Update the system');

        expect(await screen.findByText('activation failed')).toBeTruthy();
        await waitFor(() => expect(device.checked).toEqual([pb.UpgradeScope.SYSTEM, pb.UpgradeScope.SYSTEM]));
    });

    test('a failed update without a reason of its own says the system could not be updated', async () => {
        setup({
            offers: { [pb.UpgradeScope.SYSTEM]: systemOffer },
            startUpgrade: async function* () {
                yield pkgPhase(pb.PackageUpgradePhase.ACTIVATING);
                throw proto.lostConnection();
            },
        });
        await screen.findByText('26.05');
        click('Check for system updates');
        await screen.findByText('System 26.07 is available.');

        click('Update the system');

        expect(await screen.findByText('The system could not be updated.')).toBeTruthy();
    });

    test('a finished update reads the installed build again', async () => {
        rstest.useFakeTimers({ shouldAdvanceTime: true });
        const success = rstest.spyOn(toast, 'success');
        const { device } = setup({
            offers: { [pb.UpgradeScope.SYSTEM]: systemOffer },
            startUpgrade: async function* () {
                yield finished;
            },
        });
        await screen.findByText('26.05');
        click('Check for system updates');
        await screen.findByText('System 26.07 is available.');

        click('Update the system');
        await act(() => rstest.advanceTimersByTimeAsync(11_000));

        expect(await screen.findByText('after-build')).toBeTruthy();
        expect([success.mock.calls.at(-1), device.metadataReads]).toEqual([['The system is updated.'], 2]);
    });

    test('a check that loses the device says so in the page’s words', async () => {
        setup({
            offers: {
                [pb.UpgradeScope.SYSTEM]: () => {
                    throw proto.lostConnection();
                },
            },
        });
        await screen.findByText('26.05');

        click('Check for system updates');

        expect(await screen.findByText('The Deck could not check for updates.')).toBeTruthy();
    });

    test('a check the device refuses keeps its words', async () => {
        setup({
            offers: {
                [pb.UpgradeScope.SYSTEM]: () => {
                    throw new ConnectError('The upgrade server cannot be reached.', Code.Unavailable);
                },
            },
        });
        await screen.findByText('26.05');

        click('Check for system updates');

        expect(await screen.findByText('The upgrade server cannot be reached.')).toBeTruthy();
    });
});

describe('the widget updates', () => {
    test('already known are listed on arrival, without a check', async () => {
        const { device } = setup({
            installed: [
                { packageName: 'widget-ticker', displayName: 'Ticker', version: '0.1.0', availableVersion: '0.2.0' },
                {
                    packageName: 'widget-weather',
                    displayName: 'Weather',
                    version: '1.0.0',
                    availableVersion: '2.0.0',
                    needsSystemUpdate: true,
                },
                { packageName: 'widget-old', displayName: 'Old ticker', version: '1.0.0' },
            ],
        });

        await screen.findByText('26.05');

        const known = within(await widgets().findByRole('list', { name: 'Widgets with an update' }));
        expect([
            known.getAllByRole('listitem').map(item => item.textContent),
            widgets().getByText('1 widget update is available.') != null,
            widgets().getByText('These need a system update first: Weather.') != null,
            device.checked,
        ]).toEqual([['Ticker0.1.0 → 0.2.0'], true, true, []]);
    });

    test('check the widgets alone, listing what moves and what waits for the system', async () => {
        const { device } = setup({ offers: { [pb.UpgradeScope.WIDGETS]: widgetsOffer } });
        await screen.findByText('26.05');

        click('Check for widget updates');

        await screen.findByText('1 widget update is available.');
        const moved = within(widgets().getByRole('list', { name: 'Widgets the update changes' }));
        expect([
            device.checked,
            moved.getAllByRole('listitem').map(item => item.firstElementChild?.textContent),
            widgets().getByText('These need a system update first: Weather.') != null,
        ]).toEqual([[pb.UpgradeScope.WIDGETS], ['Ticker'], true]);
    });

    test('a widget the catalog offers anew goes by its catalog name', async () => {
        setup({
            offers: {
                [pb.UpgradeScope.WIDGETS]: () =>
                    pb.create(pb.CheckForUpgradeResponseSchema, {
                        upgradeId: 'wid-2',
                        packages: { changes: [change('widget-new', undefined, '1.0.0')] },
                    }),
            },
        });
        await screen.findByText('26.05');

        click('Check for widget updates');

        expect(await widgets().findByText('Moon phase')).toBeTruthy();
    });

    // The planner leaves a removal without a category.
    test('a removal without a category still shows, by the widget’s name', async () => {
        setup({
            offers: {
                [pb.UpgradeScope.WIDGETS]: () =>
                    pb.create(pb.CheckForUpgradeResponseSchema, {
                        upgradeId: 'wid-4',
                        packages: {
                            changes: [pb.create(pb.PackageChangeSchema, { name: 'widget-old', versionFrom: '0.4.2' })],
                        },
                    }),
            },
        });
        await screen.findByText('26.05');

        click('Check for widget updates');

        expect(await widgets().findByText('Old ticker')).toBeTruthy();
        expect(widgets().getByText('A removed widget leaves the Deck and the scenes it was on.')).toBeTruthy();
    });

    test('a removal says what it means and counts as no update', async () => {
        setup({
            offers: {
                [pb.UpgradeScope.WIDGETS]: () =>
                    pb.create(pb.CheckForUpgradeResponseSchema, {
                        upgradeId: 'wid-3',
                        packages: {
                            changes: [change('widget-ticker', '0.1.0', '0.2.0'), change('widget-old', '0.4.2')],
                        },
                    }),
            },
        });
        await screen.findByText('26.05');

        click('Check for widget updates');

        await screen.findByText('Ready to install: 1 widget update and 1 removal.');
        expect(widgets().getByText('A removed widget leaves the Deck and the scenes it was on.')).toBeTruthy();
    });

    test('a new widget counts apart from the updates', async () => {
        setup({
            offers: {
                [pb.UpgradeScope.WIDGETS]: () =>
                    pb.create(pb.CheckForUpgradeResponseSchema, {
                        upgradeId: 'wid-5',
                        packages: {
                            changes: [
                                change('widget-ticker', '0.1.0', '0.2.0'),
                                pb.create(pb.PackageChangeSchema, {
                                    name: 'widget-moon',
                                    versionTo: '1.0.0',
                                    category: 'widget',
                                }),
                            ],
                        },
                    }),
            },
        });
        await screen.findByText('26.05');

        click('Check for widget updates');

        expect(await screen.findByText('Ready to install: 1 widget update and 1 new widget.')).toBeTruthy();
    });

    test('an update installs them, then checks again', async () => {
        const success = rstest.spyOn(toast, 'success');
        const { device } = setup({
            offers: { [pb.UpgradeScope.WIDGETS]: widgetsOffer },
            startUpgrade: async function* () {
                yield finished;
            },
        });
        await screen.findByText('26.05');
        click('Check for widget updates');
        await screen.findByText('1 widget update is available.');

        click('Update the widgets');

        await waitFor(() => expect(success).toHaveBeenCalledWith('The widgets are updated.'));
        expect([device.started, device.checked.length]).toEqual([['wid-1'], 2]);
    });

    test('installed are no longer listed as known updates', async () => {
        const success = rstest.spyOn(toast, 'success');
        const ticker = { packageName: 'widget-ticker', displayName: 'Ticker', version: '0.1.0' };
        const { device } = setup({
            installed: [{ ...ticker, availableVersion: '0.2.0' }],
            offers: { [pb.UpgradeScope.WIDGETS]: widgetsOffer },
            startUpgrade: async function* () {
                yield finished;
            },
        });
        await screen.findByText('26.05');
        await widgets().findByRole('list', { name: 'Widgets with an update' });
        click('Check for widget updates');
        await screen.findByRole('button', { name: 'Update the widgets' });
        device.installed = [{ ...ticker, version: '0.2.0' }];
        click('Update the widgets');
        await waitFor(() => expect(success).toHaveBeenCalledWith('The widgets are updated.'));

        // A system check returns the widgets to what the installed list knows.
        click('Check for system updates');
        await screen.findByText('The system is up to date.');

        expect(widgets().queryByRole('list', { name: 'Widgets with an update' })).toBeNull();
    });

    // The device holds one prepared update, which a check of the other scope replaces.
    test('a widget check drops the system update found before', async () => {
        setup({ offers: { [pb.UpgradeScope.SYSTEM]: systemOffer, [pb.UpgradeScope.WIDGETS]: widgetsOffer } });
        await screen.findByText('26.05');
        click('Check for system updates');
        await screen.findByText('System 26.07 is available.');

        click('Check for widget updates');

        await screen.findByText('1 widget update is available.');
        expect(screen.queryByRole('button', { name: 'Update the system' })).toBeNull();
    });
});

describe('the automatic updates', () => {
    const toggle = () =>
        screen.findByRole<HTMLButtonElement>('switch', { name: 'Install system updates automatically' });

    test('show in StrictMode, which mounts the page twice', async () => {
        setup({ automatic: () => true, strict: true });

        expect(await toggle()).toBeTruthy();
    });

    // Read-only rather than disabled, so the state stays legible.
    test('that are on cannot be switched off, and say who can', async () => {
        let turnedOn = 0;
        setup({ automatic: () => true, setAutomatic: () => (turnedOn += 1) });
        const on = await toggle();

        fireEvent.click(on);

        expect([on.getAttribute('aria-checked'), on.getAttribute('aria-readonly'), on.disabled, turnedOn]).toEqual([
            'true',
            'true',
            false,
            0,
        ]);
        expect(screen.getByText('Only a developer can turn them off again.')).toBeTruthy();
    });

    test('that are off can be switched back on', async () => {
        let enabled = false;
        setup({ automatic: () => enabled, setAutomatic: () => (enabled = true) });

        const success = rstest.spyOn(toast, 'success');

        fireEvent.click(await toggle());

        await waitFor(() => expect(success).toHaveBeenCalledWith('Automatic updates are on.'));
        expect(enabled).toBe(true);
    });

    test('a failed enable shows the device’s state again', async () => {
        setup({
            automatic: () => false,
            setAutomatic: () => {
                throw new ConnectError('config not saved', Code.Internal);
            },
        });

        fireEvent.click(await toggle());

        await waitFor(async () => expect((await toggle()).getAttribute('aria-checked')).toBe('false'));
        expect((await toggle()).disabled).toBe(false);
    });

    test('an unknown state shows no switch rather than a false Off', async () => {
        setup({
            automatic: () => {
                throw new ConnectError('unreachable', Code.Unavailable);
            },
        });

        expect(await screen.findByText('Whether the Deck updates itself is unknown.')).toBeTruthy();
        expect(screen.queryByRole('switch')).toBeNull();
    });
});
