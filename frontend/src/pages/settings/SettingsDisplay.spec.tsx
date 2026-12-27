import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react/pure';

import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { Landed, registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsDisplay from './SettingsDisplay';

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
});

const range = { min: 0, max: 100, step: 1 };

function setup(
    init: Partial<Omit<pb.DisplaySettingsResponse, '$typeName' | '$unknown'>> = {},
    answered = Promise.resolve(),
) {
    const sent: Array<[string, unknown]> = [];
    const record =
        (name: string) =>
        ({ req }: { req: unknown }) => {
            sent.push([name, req]);
            return {};
        };
    registerMocks(pb.services.ConfigurationService, {
        getDisplaySettings: () =>
            pb.create(pb.DisplaySettingsResponseSchema, {
                brightness: { ...range, value: 70 },
                brightnessNightmode: { ...range, value: 10 },
                nightmodeEnabled: true,
                nightmodeInterval: { from: '22:30', to: '06:45' },
                nightmodeScreenOffTimeoutSecs: 30,
                ...init,
            }),
        getGeneralSettingsData: () =>
            pb.create(pb.GeneralSettingsDataResponseSchema, {
                timeFormat: pb.TimeFormat.TIME_FORMAT_24_HOUR,
                language: 'en-US',
            }),
        setBrightness: async ({ req }) => {
            await answered;
            return record('brightness')({ req: req.value });
        },
        setNightmodeEnabled: ({ req }) => record('night mode')({ req: req.value }),
        setNightmodeInterval: ({ req }) => record('night hours')({ req: [req.from, req.to] }),
        setBrightnessNightmode: ({ req }) => record('night brightness')({ req: req.value }),
        setNightmodeScreenOffTimeout: ({ req }) => record('screen off')({ req: req.value }),
    });
    renderAt('/settings/display', [
        { path: '/settings', Component: Landed },
        { path: '/settings/display', Component: SettingsDisplay },
    ]);
    return sent;
}

const nightSwitch = () => screen.findByRole('switch', { name: 'Use night mode' });
const number = (name: string) => screen.getByRole<HTMLInputElement>('spinbutton', { name });
const hours = (name: string) => within(screen.getByRole('group', { name }));
const pickTime = (field: string, part: string, value: string) =>
    fireEvent.change(hours(field).getByRole('combobox', { name: part }), { target: { value } });
const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save' }));
const saveButton = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Save' });

describe('the display settings', () => {
    test('show what the device holds', async () => {
        setup();

        expect((await nightSwitch()).getAttribute('aria-checked')).toBe('true');
        expect(number('Screen brightness').value).toBe('70');
        expect(number('Brightness at night').value).toBe('10');
        expect(
            ['Starts at', 'Ends at'].map(name =>
                ['Hour', 'Minute'].map(
                    part => hours(name).getByRole<HTMLSelectElement>('combobox', { name: part }).value,
                ),
            ),
        ).toEqual([
            ['22', '30'],
            ['6', '45'],
        ]);
        expect(screen.getByRole('combobox', { name: 'Turn the screen off after' }).textContent).toContain('30 secs');
    });

    test('hide the night hours while night mode is off', async () => {
        setup({ nightmodeEnabled: false });
        await nightSwitch();

        expect(screen.queryByRole('group', { name: 'Starts at' })).toBeNull();
    });

    test('save a new brightness alone', async () => {
        const sent = setup();
        await nightSwitch();

        fireEvent.change(number('Screen brightness'), { target: { value: '40' } });
        save();

        await waitFor(() => expect(sent).toEqual([['brightness', 40]]));
    });

    test('save the night hours with the Save button, like every other field', async () => {
        const sent = setup();
        await nightSwitch();

        pickTime('Starts at', 'Hour', '23');
        save();

        await waitFor(() => expect(sent).toEqual([['night hours', ['23:30', '06:45']]]));
    });

    test('turning night mode on for the first time sends the hours shown', async () => {
        const sent = setup({ nightmodeEnabled: false, nightmodeInterval: undefined });

        fireEvent.click(await nightSwitch());
        save();

        await waitFor(() =>
            expect(sent).toEqual([
                ['night mode', true],
                ['night hours', ['22:00', '07:00']],
            ]),
        );
    });

    test('refuse night hours that start when they end', async () => {
        const sent = setup();
        await nightSwitch();

        pickTime('Ends at', 'Hour', '22');
        pickTime('Ends at', 'Minute', '30');

        expect(screen.getByText('Night mode cannot start and end at the same time.')).toBeTruthy();
        expect(saveButton().disabled).toBe(true);
        expect(sent).toEqual([]);
    });

    test('a screen that never turns off says so', async () => {
        setup({ nightmodeScreenOffTimeoutSecs: 0 });

        expect((await screen.findByRole('combobox', { name: 'Turn the screen off after' })).textContent).toContain(
            'Never',
        );
    });

    test('the screen-off choice says what it does in night mode', async () => {
        setup();

        const choice = await screen.findByRole('combobox', { name: 'Turn the screen off after' });

        const hint = document.getElementById(choice.getAttribute('aria-describedby') ?? '');
        expect(hint?.textContent).toBe('In night mode, the screen turns off when left untouched. Touch it to wake it.');
    });

    test('offer the screen-off delays in words', async () => {
        setup();

        fireEvent.click(await screen.findByRole('combobox', { name: 'Turn the screen off after' }));

        const menu = within(document.getElementById('settings-screen-off') ?? document.body);
        expect(menu.getAllByRole('option').map(o => o.textContent)).toEqual([
            'Never',
            '5 secs',
            '10 secs',
            '15 secs',
            '30 secs',
            '1 min',
            '2 min',
            '5 min',
            '10 min',
        ]);
    });

    test('a device that does not answer says so', async () => {
        registerMocks(pb.services.ConfigurationService, {
            getDisplaySettings: () => {
                throw proto.lostConnection();
            },
        });
        renderAt('/settings/display', [
            { path: '/settings', Component: Landed },
            { path: '/settings/display', Component: SettingsDisplay },
        ]);

        expect(await screen.findByText('The settings could not be loaded')).toBeTruthy();
    });

    test('a moved brightness shows on the screen before it is saved', async () => {
        const sent = setup();
        await nightSwitch();

        fireEvent.change(number('Screen brightness'), { target: { value: '40' } });

        await waitFor(() => expect(sent).toEqual([['brightness', 40]]));
        expect(saveButton().disabled).toBe(false);
    });

    test('leaving without saving puts the saved brightness back', async () => {
        const sent = setup();
        await nightSwitch();
        fireEvent.change(number('Brightness at night'), { target: { value: '30' } });
        await waitFor(() => expect(sent).toEqual([['night brightness', 30]]));

        fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

        expect(await screen.findByText('at /settings')).toBeTruthy();
        await waitFor(() =>
            expect(sent).toEqual([
                ['night brightness', 30],
                ['night brightness', 10],
            ]),
        );
    });

    test('closing or reloading the tab puts the saved brightness back', async () => {
        const sent = setup();
        await nightSwitch();
        fireEvent.change(number('Screen brightness'), { target: { value: '40' } });
        await waitFor(() => expect(sent).toEqual([['brightness', 40]]));

        fireEvent(window, new Event('pagehide'));

        await waitFor(() => expect(sent.at(-1)).toEqual(['brightness', 70]));
    });

    test('a page put away and brought back shows the moved brightness again', async () => {
        const sent = setup();
        await nightSwitch();
        fireEvent.change(number('Screen brightness'), { target: { value: '40' } });
        await waitFor(() => expect(sent).toEqual([['brightness', 40]]));

        fireEvent(window, new Event('pagehide'));
        await waitFor(() => expect(sent.at(-1)).toEqual(['brightness', 70]));
        fireEvent(window, new Event('pageshow'));

        await waitFor(() => expect(sent.at(-1)).toEqual(['brightness', 40]));
    });

    test('a saved brightness stays once the page is left', async () => {
        const sent = setup();
        await nightSwitch();
        fireEvent.change(number('Screen brightness'), { target: { value: '40' } });
        save();
        await waitFor(() => expect(saveButton().disabled).toBe(true));

        fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

        expect(await screen.findByText('at /settings')).toBeTruthy();
        expect(sent.every(([name, value]) => name === 'brightness' && value === 40)).toBe(true);
    });

    test('a brightness moved while a save is on its way is still put back on leaving', async () => {
        let answer = () => {};
        const sent = setup({}, new Promise<void>(resolve => (answer = resolve)));
        await nightSwitch();
        fireEvent.change(number('Screen brightness'), { target: { value: '40' } });
        save();
        fireEvent.change(number('Screen brightness'), { target: { value: '50' } });
        // Outlasts the pause before a preview is sent, so it queues behind the save.
        await act(() => new Promise(resolve => setTimeout(resolve, 400)));
        answer();
        await waitFor(() =>
            expect(sent).toEqual([
                ['brightness', 40],
                ['brightness', 50],
            ]),
        );

        fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

        expect(await screen.findByText('at /settings')).toBeTruthy();
        await waitFor(() => expect(sent.at(-1)).toEqual(['brightness', 40]));
    });
});
