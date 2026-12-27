import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { paramDef } from '@/lib/display/test-helpers';
import WidgetInstance from './WidgetInstance';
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

afterEach(() => {
    rstest.restoreAllMocks();
    cleanup();
    mocks.clear();
});

const COUNT_INPUT_ID = 'display-comp-manifest-form-param-count';
const PATH = `/widgets/${WEATHER_UID}/instances/w1`;

const weather = pb.create(pb.WidgetManifestSchema, {
    uid: WEATHER_UID,
    name: 'Weather',
    supportedSizes: [pb.WidgetSize.FULL],
    params: [paramDef('paramInteger', 'count')],
});

const count = (value: number) =>
    pb.create(pb.FieldValuesSchema, { fields: { count: { kind: { case: 'integerValue', value } } } });

function placed(params: pb.FieldValues): pb.Widget {
    return pb.create(pb.WidgetSchema, {
        id: 'w1',
        size: pb.WidgetSize.FULL,
        position: { row: 0, col: 0 },
        config: { widgetUid: WEATHER_UID, params },
    });
}

interface Setup {
    manifest?: pb.WidgetManifest;
    installed?: pb.InstalledWidget[];
    catalog?: pb.InstallableWidget[];
    scene?: (widget: pb.Widget) => pb.Scene;
    answer?: boolean;
    refuse?: (req: pb.UpdateWidgetRequest) => undefined | Error;
    accounts?: pb.Account[];
}

/** A device whose one Weather widget stores what the last UpdateWidget sent, as the real one does. */
function setup({
    manifest = weather,
    installed = [installedWidget()],
    catalog = [],
    scene = widget => fullscreenScene('s1', widget),
    answer = true,
    refuse = () => undefined,
    accounts = [],
}: Setup = {}) {
    const device = { stored: count(7), updates: [] as pb.UpdateWidgetRequest[], previews: 0, installs: [] as string[] };
    registerMocks(pb.services.UpgradeService, {
        listInstalledWidgets: () => installedList(installed),
        getInstallableWidgets: () => pb.create(pb.GetInstallableWidgetsResponseSchema, { widgets: catalog }),
        installWidget: ({ req }) => {
            device.installs.push(req.value);
            installed = [...installed, installedWidget({ packageName: req.value })];
            return {};
        },
    });
    registerMocks(pb.services.SceneManagementService, {
        getScenes: () => pb.create(pb.GetScenesResponseSchema, { scenes: [scene(placed(device.stored))] }),
        getWidgetManifest: ({ req }) => {
            if (req.value !== manifest.uid || !installed.some(w => w.uid === req.value)) {
                throw new ConnectError('widget not found', Code.NotFound);
            }
            return manifest;
        },
        previewScene: () => {
            device.previews += 1;
            return (async function* () {})();
        },
        updateWidget: ({ req }) => {
            device.updates.push(req);
            const refusal = refuse(req);
            if (refusal) throw refusal;
            if (req.params) device.stored = req.params;
            return {};
        },
    });
    registerMocks(pb.services.AccountManagementService, { getAllAccounts: () => ({ accounts }) });
    registerMocks(pb.services.CredentialManagementService, { getCredentialTypes: () => ({ credentialTypes: [] }) });
    registerMocks(pb.services.SystemService, { getTimezoneList: () => ({ timezones: [] }) });

    const rendered = renderAt(
        [`/widgets/${WEATHER_UID}`, PATH],
        [
            { path: '/widgets/:uid/instances/:widgetId', Component: WidgetInstance },
            { path: '*', Component: Landed },
        ],
        answer,
    );
    return { ...rendered, device };
}

const stored = (params: undefined | pb.FieldValues) => params?.fields.count?.kind.value;
const countInput = async () =>
    await waitFor(() => {
        const input = document.getElementById(COUNT_INPUT_ID);
        if (!input) throw new Error('the count field is not drawn yet');
        return input as HTMLInputElement;
    });

async function changeCount(value: string, device: { updates: pb.UpdateWidgetRequest[] }) {
    const before = device.updates.length;
    fireEvent.change(await countInput(), { target: { value } });
    // The live preview writes the change to the device after a pause in the typing.
    await waitFor(() => expect(device.updates.length).toBe(before + 1));
}

const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;
const backLink = () => screen.getByRole('link', { name: 'Back to Weather' });

describe('WidgetInstance', () => {
    test('is titled by the widget, names its scene and leads back to the widget', async () => {
        setup({
            installed: [
                installedWidget(),
                installedWidget({ packageName: 'widget-clock', uid: CLOCK_UID, displayName: 'Clock' }),
            ],
            scene: widget =>
                combinedScene('s1', [
                    placedWidget('c1', CLOCK_UID),
                    { ...widget, position: pb.create(pb.WidgetPositionSchema, { row: 0, col: 2 }) },
                ]),
        });

        expect(await screen.findByRole('heading', { level: 1, name: 'Weather' })).toBeTruthy();
        expect(screen.getByText('On Clock · Weather, row 1, column 3')).toBeTruthy();
        expect(backLink().getAttribute('href')).toBe(`/widgets/${WEATHER_UID}`);
    });

    test('a widget alone on its scene is named by the scene only', async () => {
        setup();

        expect(await screen.findByText('On Weather')).toBeTruthy();
    });

    test('while loading, names no page to go back to', async () => {
        setup();

        expect(screen.queryByRole('link', { name: /^Back to/ })).toBeNull();
        expect(await screen.findByRole('link', { name: 'Back to Weather' })).toBeTruthy();
    });

    test('shows the stored settings and puts the scene on the device screen', async () => {
        const { device } = setup();

        expect((await countInput()).value).toBe('7');
        // The stream opens from an effect and reaches the device a few ticks after the form draws.
        await waitFor(() => expect(device.previews).toBe(1));
    });

    test('a change shows on the device while the page is open', async () => {
        const { device } = setup();

        await changeCount('8', device);

        expect(stored(device.updates.at(-1)?.params)).toBe(8);
    });

    test('Save is off until something changes', async () => {
        const { device } = setup();
        await countInput();
        expect(button('Save').disabled).toBe(true);

        await changeCount('8', device);

        expect(button('Save').disabled).toBe(false);
    });

    test('Save keeps the change, and leaving afterwards asks nothing', async () => {
        const { confirm, device, router } = setup();
        await changeCount('8', device);

        fireEvent.click(button('Save'));
        // The toast comes before the clean form renders, and the leave guard reads that render.
        // Save is disabled while saving too: disabled and no longer busy, it shows the form clean.
        await waitFor(() =>
            expect([button('Save').disabled, button('Save').getAttribute('aria-busy')]).toEqual([true, null]),
        );
        fireEvent.click(backLink());

        await screen.findByText(`at /widgets/${WEATHER_UID}`);
        expect([stored(device.stored), confirm.mock.calls.length, router.state.location.pathname]).toEqual([
            8,
            0,
            `/widgets/${WEATHER_UID}`,
        ]);
    });

    test('leaving with a previewed change asks, then puts the saved settings back on the device', async () => {
        const { confirm, device } = setup();
        await changeCount('8', device);

        fireEvent.click(backLink());

        await screen.findByText(`at /widgets/${WEATHER_UID}`);
        expect(confirm).toHaveBeenCalledTimes(1);
        await waitFor(() => expect(stored(device.updates.at(-1)?.params)).toBe(7));
        expect(stored(device.stored)).toBe(7);
    });

    test('the browser’s Back asks and rolls back the same way', async () => {
        const { device, router } = setup();
        await changeCount('8', device);

        await router.navigate(-1);

        await screen.findByText(`at /widgets/${WEATHER_UID}`);
        await waitFor(() => expect(stored(device.stored)).toBe(7));
    });

    // The device puts back a preview, not a save, once the page that sent it is gone.
    test('a change is sent as a preview, and Save as a save', async () => {
        const { device } = setup();
        await changeCount('8', device);

        fireEvent.click(button('Save'));

        await waitFor(() => expect(device.updates.map(update => update.preview)).toEqual([true, false]));
    });

    test('closing or reloading the tab puts the saved settings back on the device', async () => {
        const { device } = setup();
        await changeCount('8', device);

        fireEvent(window, new Event('pagehide'));

        await waitFor(() => expect([stored(device.stored), device.updates.at(-1)?.preview]).toEqual([7, false]));
    });

    test('Stay keeps the page and the change on the device', async () => {
        const { confirm, device } = setup({ answer: false });
        await changeCount('8', device);

        fireEvent.click(backLink());

        await waitFor(() => expect(confirm).toHaveBeenCalledTimes(1));
        expect([(await countInput()).value, stored(device.stored)]).toEqual(['8', 8]);
    });

    test('Cancel asks too and rolls the device back', async () => {
        const { confirm, device } = setup();
        await changeCount('8', device);

        fireEvent.click(button('Cancel'));

        await screen.findByText(`at /widgets/${WEATHER_UID}`);
        expect([confirm.mock.calls.length, stored(device.stored)]).toEqual([1, 7]);
    });

    test('Cancel with nothing changed leaves without asking or writing', async () => {
        const { confirm, device } = setup();
        await countInput();

        fireEvent.click(button('Cancel'));

        await screen.findByText(`at /widgets/${WEATHER_UID}`);
        expect([confirm.mock.calls.length, device.updates.length]).toEqual([0, 0]);
    });

    test('a change left before its preview was sent writes nothing at all', async () => {
        const { device } = setup();
        fireEvent.change(await countInput(), { target: { value: '8' } });

        fireEvent.click(backLink());

        await screen.findByText(`at /widgets/${WEATHER_UID}`);
        await new Promise(resolve => setTimeout(resolve, 400));
        expect(device.updates).toEqual([]);
    });

    test('the link to Accounts inside the form asks before dropping the edit', async () => {
        const pooled = pb.create(pb.WidgetManifestSchema, {
            ...weather,
            credentials: [
                pb.create(pb.CredentialSlotDefinitionSchema, { key: 'pool', typeId: 'braiins-pool', label: 'Pool' }),
            ],
        });
        const { confirm, device } = setup({ manifest: pooled });
        await changeCount('8', device);

        fireEvent.click(await screen.findByRole('link', { name: 'add one in Accounts' }));

        await screen.findByText('at /settings/accounts');
        expect([confirm.mock.calls.length, stored(device.stored)]).toEqual([1, 7]);
    });

    test('a refused save says why and keeps the page dirty', async () => {
        const { device } = setup({
            refuse: req =>
                stored(req.params) === 9 ? new ConnectError('The Deck is busy.', Code.Unavailable) : undefined,
        });
        await changeCount('8', device);
        fireEvent.change(await countInput(), { target: { value: '9' } });

        fireEvent.click(button('Save'));

        expect(await screen.findByText('The Deck is busy.')).toBeTruthy();
        expect(button('Save').disabled).toBe(false);
    });

    test('a widget no scene places here says so', async () => {
        setup({ scene: () => fullscreenScene('s1', placedWidget('other', WEATHER_UID)) });

        expect(await screen.findByText('This widget is no longer on that scene')).toBeTruthy();
    });

    test('a widget no scene places here leads on to the scenes', async () => {
        setup({ scene: () => fullscreenScene('s1', placedWidget('other', WEATHER_UID)) });

        expect((await screen.findByRole('link', { name: 'See all scenes' })).getAttribute('href')).toBe('/scenes');
    });

    describe('a widget that is not installed', () => {
        const listed = pb.create(pb.InstallableWidgetSchema, {
            packageName: 'widget-weather',
            uid: WEATHER_UID,
            displayName: 'Weather',
            version: '1.0.0',
        });

        test('offers to install it when the catalog has it', async () => {
            const { device } = setup({ installed: [], catalog: [listed] });

            fireEvent.click(await screen.findByRole('button', { name: 'Install Weather' }));

            expect((await countInput()).value).toBe('7');
            expect(device.installs).toEqual(['widget-weather']);
        });

        test('leads to the catalog when the catalog does not list it', async () => {
            setup({ installed: [] });

            expect((await screen.findByRole('link', { name: 'Find it in the catalog' })).getAttribute('href')).toBe(
                '/widgets/add',
            );
        });

        test('says so rather than failing', async () => {
            setup({ installed: [] });

            expect(await screen.findByText('This widget is not installed')).toBeTruthy();
        });
    });
});
