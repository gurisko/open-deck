import { afterEach, beforeEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react/pure';
import { create } from '@bufbuild/protobuf';
import { Code, ConnectError } from '@connectrpc/connect';

import { deckCapabilities } from '@/lib/capabilities.fixture';
import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { BadRequestSchema } from '@/proto/gen/google/rpc/error_details_pb';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { Landed, registerMocks, renderAt } from '../widgets/widgets.fixture';
import AlarmEdit from './AlarmEdit';

beforeEach(() => store.setHardwareCapabilities(deckCapabilities()));
afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    store.setHardwareCapabilities(null);
});

const sounds = [
    pb.create(pb.SoundInfoSchema, { id: 'birds', name: 'Birds' }),
    pb.create(pb.SoundInfoSchema, { id: 'bells', name: 'Bells' }),
];

const wake = () =>
    pb.create(pb.AlarmSchema, {
        id: 'a1',
        name: 'Wake up',
        time: '07:30',
        enabled: false,
        repeat: [pb.Weekday.MONDAY, pb.Weekday.FRIDAY],
        sound: sounds[1],
        snoozeOptions: { kind: { case: 'off', value: {} } },
    });

function setup(timeFormat = pb.TimeFormat.TIME_FORMAT_24_HOUR) {
    const device = {
        added: [] as pb.AddAlarmRequest[],
        set: [] as pb.SetAlarmRequest[],
        deleted: [] as string[],
    };
    registerMocks(pb.services.AlarmService, {
        listAlarms: () => ({ alarms: [wake()] }),
        getAlarmInfo: () =>
            pb.create(pb.AlarmInfoResponseSchema, {
                time: '06:45',
                soundId: 'birds',
                snoozeOptions: {
                    kind: {
                        case: 'snooze',
                        value: {
                            limit: pb.SnoozeLimit.SNOOZE_LIMIT_3,
                            duration: pb.SnoozeDuration.SNOOZE_DURATION_10_MINUTES,
                        },
                    },
                },
            }),
        addAlarm: ({ req }) => {
            device.added.push(req);
            return {};
        },
        setAlarm: ({ req }) => {
            device.set.push(req);
            return {};
        },
        deleteAlarm: ({ req }) => {
            device.deleted.push(req.value);
            return {};
        },
    });
    registerMocks(pb.services.ConfigurationService, {
        listSounds: () => ({ sounds }),
        getGeneralSettingsData: () =>
            pb.create(pb.GeneralSettingsDataResponseSchema, { timeFormat, language: 'en-US' }),
    });
    return device;
}

const routes = [
    { path: '/alarms', Component: Landed },
    { path: '/alarms/new', Component: AlarmEdit },
    { path: '/alarms/:id', Component: AlarmEdit },
];

const time = () => screen.findByRole('group', { name: 'Time' });
const list = (field: HTMLElement, name: string) => within(field).getByRole<HTMLSelectElement>('combobox', { name });
const selected = (field: HTMLElement, name: string) => list(field, name).selectedOptions[0].textContent;
const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save' }));

describe('a new alarm', () => {
    test('starts from the device’s defaults', async () => {
        setup();
        renderAt('/alarms/new', routes);

        const field = await time();
        expect([selected(field, 'Hour'), selected(field, 'Minute')]).toEqual(['06', '45']);
        expect(screen.getByRole('switch', { name: 'Allow snoozing' }).getAttribute('aria-checked')).toBe('true');
    });

    test('is added turned on, with the days picked, and the list opens', async () => {
        const device = setup();
        renderAt('/alarms/new', routes);
        await time();

        fireEvent.click(screen.getByRole('button', { name: 'Saturday' }));
        fireEvent.click(screen.getByRole('button', { name: 'Sunday' }));
        save();

        expect(await screen.findByText('at /alarms')).toBeTruthy();
        expect(device.added).toMatchObject([
            {
                time: '06:45',
                enabled: true,
                soundId: 'birds',
                repeat: [pb.Weekday.SATURDAY, pb.Weekday.SUNDAY],
                snoozeOptions: {
                    kind: {
                        case: 'snooze',
                        value: {
                            limit: pb.SnoozeLimit.SNOOZE_LIMIT_3,
                            duration: pb.SnoozeDuration.SNOOZE_DURATION_10_MINUTES,
                        },
                    },
                },
            },
        ]);
    });
});

describe('the time', () => {
    test('is picked on a 24-hour device’s clock', async () => {
        const device = setup(pb.TimeFormat.TIME_FORMAT_24_HOUR);
        renderAt('/alarms/a1', routes);
        const field = await time();

        expect(within(field).queryByRole('combobox', { name: 'AM or PM' })).toBeNull();
        fireEvent.change(list(field, 'Hour'), { target: { value: '21' } });
        save();

        await waitFor(() => expect(device.set.map(r => r.time)).toEqual(['21:30']));
    });

    test('is picked on a 12-hour device’s clock', async () => {
        const device = setup(pb.TimeFormat.TIME_FORMAT_12_HOUR);
        renderAt('/alarms/a1', routes);
        const field = await time();

        expect([selected(field, 'Hour'), selected(field, 'AM or PM')]).toEqual(['7', 'AM']);
        fireEvent.change(list(field, 'AM or PM'), { target: { value: 'pm' } });
        save();

        await waitFor(() => expect(device.set.map(r => r.time)).toEqual(['19:30']));
    });

    test('titles the page as the device writes it, under the alarm’s label', async () => {
        setup(pb.TimeFormat.TIME_FORMAT_12_HOUR);
        renderAt('/alarms/a1', routes);

        const title = await screen.findByRole('heading', { level: 1, name: '7:30 AM' });
        expect(title.nextElementSibling?.textContent).toBe('Wake up');
    });
});

describe('an alarm', () => {
    test('shows what it is set to', async () => {
        setup();
        renderAt('/alarms/a1', routes);
        await time();

        const days = within(screen.getByRole('group', { name: 'Repeat on' }));
        expect(days.getAllByRole('button', { pressed: true }).map(b => b.getAttribute('aria-label'))).toEqual([
            'Monday',
            'Friday',
        ]);
        expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Label' }).value).toBe('Wake up');
        expect(screen.getByRole('combobox', { name: 'Sound' }).textContent).toContain('Bells');
    });

    test('previews its sound with a button named for it', async () => {
        setup();
        renderAt('/alarms/a1', routes);
        await time();

        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Play the sound' }).disabled).toBe(false);
    });

    test('cannot be saved unchanged', async () => {
        setup();
        renderAt('/alarms/a1', routes);
        await time();

        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled).toBe(true);
    });

    test('keeps whether it is on when saved', async () => {
        const device = setup();
        renderAt('/alarms/a1', routes);
        await time();

        fireEvent.change(screen.getByRole('textbox', { name: 'Label' }), { target: { value: 'Gym' } });
        save();

        expect(await screen.findByText('at /alarms')).toBeTruthy();
        expect(device.set).toMatchObject([{ id: 'a1', name: 'Gym', enabled: false, soundId: 'bells' }]);
    });

    test('sends snoozing turned on with its limit and length', async () => {
        const device = setup();
        renderAt('/alarms/a1', routes);
        await time();

        fireEvent.click(screen.getByRole('switch', { name: 'Allow snoozing' }));
        save();

        await waitFor(() =>
            expect(device.set[0]?.snoozeOptions?.kind).toMatchObject({
                case: 'snooze',
                value: {
                    limit: pb.SnoozeLimit.SNOOZE_LIMIT_FOREVER,
                    duration: pb.SnoozeDuration.SNOOZE_DURATION_5_MINUTES,
                },
            }),
        );
    });

    test('that no longer exists says so', async () => {
        setup();
        renderAt('/alarms/gone', routes);

        expect(await screen.findByText('This alarm no longer exists')).toBeTruthy();
    });

    test('left with a change asks first', async () => {
        setup();
        const { confirm } = renderAt('/alarms/a1', routes, false);
        await time();

        fireEvent.change(screen.getByRole('textbox', { name: 'Label' }), { target: { value: 'Gym' } });
        fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

        await waitFor(() => expect(confirm).toHaveBeenCalledOnce());
        expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Label' }).value).toBe('Gym');
    });
});

describe('deleting', () => {
    test('asks, deletes the alarm and opens the list', async () => {
        const device = setup();
        const { confirm } = renderAt('/alarms/a1', routes);
        await time();

        fireEvent.click(screen.getByRole('button', { name: 'Delete alarm' }));

        expect(await screen.findByText('at /alarms')).toBeTruthy();
        expect([confirm.mock.calls.length, device.deleted]).toEqual([1, ['a1']]);
    });

    test('declined keeps the alarm', async () => {
        const device = setup();
        renderAt('/alarms/a1', routes, false);
        await time();

        fireEvent.click(screen.getByRole('button', { name: 'Delete alarm' }));

        await waitFor(() => expect(screen.getByRole('button', { name: 'Delete alarm' })).toBeTruthy());
        expect(device.deleted).toEqual([]);
    });

    test('is not offered for a new alarm', async () => {
        setup();
        renderAt('/alarms/new', routes);
        await time();

        expect(screen.queryByRole('button', { name: 'Delete alarm' })).toBeNull();
    });
});

describe('a refused save', () => {
    async function refuse(error: unknown) {
        setup();
        rstest.spyOn(pb.rpc.alarm, 'setAlarm').mockRejectedValue(error);
        renderAt('/alarms/a1', routes);
        await time();
        fireEvent.change(screen.getByRole('textbox', { name: 'Label' }), { target: { value: 'Gym' } });
        save();
    }

    const violation = (field: string, description: string) =>
        new ConnectError('Some of the fields are invalid.', Code.InvalidArgument, undefined, [
            { desc: BadRequestSchema, value: create(BadRequestSchema, { fieldViolations: [{ field, description }] }) },
        ]);

    test('that lost the device says so in its own words', async () => {
        await refuse(proto.lostConnection());

        expect(await screen.findByText('The alarm could not be saved.')).toBeTruthy();
        expect(screen.queryByText(/Failed to fetch/)).toBeNull();
    });

    test('of the sound shows under the sound', async () => {
        await refuse(violation('sound_id', 'Invalid sound!'));

        expect(await screen.findByRole('combobox', { name: 'Sound', description: 'Invalid sound!' })).toBeTruthy();
    });

    test('of a field the form does not draw shows above the Save bar', async () => {
        await refuse(violation('snooze_options', 'Missing value!'));

        expect(await screen.findByRole('alertdialog', { name: 'Missing value!' })).toBeTruthy();
    });

    test.each(pb.SetAlarmRequestSchema.fields.map(field => field.name))('of %s shows once', async field => {
        await refuse(violation(field, 'Not accepted!'));

        await waitFor(() => expect(screen.getAllByText('Not accepted!')).toHaveLength(1));
    });
});

test('without alarms on the device, the page goes Home', async () => {
    setup();
    store.setHardwareCapabilities(deckCapabilities({ alarmSupported: false }));
    renderAt('/alarms/a1', [...routes, { path: '/', Component: Landed }]);

    expect(await screen.findByText('at /')).toBeTruthy();
});
