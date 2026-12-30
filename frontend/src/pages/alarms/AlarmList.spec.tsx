import { afterEach, beforeEach, expect, rstest, test } from '@rstest/core';
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';
import { Outlet } from 'react-router';

import { deckCapabilities } from '@/lib/capabilities.fixture';
import { Toaster, toast } from '@/lib/toast';
import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { Landed, registerMocks, renderAt } from '../widgets/widgets.fixture';
import AlarmList from './AlarmList';

beforeEach(() => store.setHardwareCapabilities(deckCapabilities()));
afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    store.setHardwareCapabilities(null);
});

const wake = () =>
    pb.create(pb.AlarmSchema, {
        id: 'a1',
        name: 'Wake up',
        time: '19:30',
        enabled: true,
        repeat: [pb.Weekday.MONDAY, pb.Weekday.WEDNESDAY],
        sound: { id: 'bells', name: 'Bells' },
    });

function setup(alarms = [wake()], timeFormat = pb.TimeFormat.TIME_FORMAT_24_HOUR) {
    const device = { enabled: [] as pb.SetAlarmEnabledRequest[], timeFormat };
    registerMocks(pb.services.AlarmService, {
        listAlarms: () => ({ alarms }),
        setAlarmEnabled: ({ req }) => {
            device.enabled.push(req);
            return {};
        },
    });
    registerMocks(pb.services.ConfigurationService, {
        getGeneralSettingsData: () =>
            pb.create(pb.GeneralSettingsDataResponseSchema, { timeFormat: device.timeFormat, language: 'en-US' }),
    });
    return device;
}

const routes = [
    {
        element: (
            <>
                <Outlet />
                <Toaster />
            </>
        ),
        children: [
            { path: '/', Component: Landed },
            { path: '/alarms', Component: AlarmList },
        ],
    },
];

const list = async () => within(await screen.findByRole('list', { name: 'Alarms' }));

test('each alarm links to its page, named by its time and described by its days, label and sound', async () => {
    setup();
    renderAt('/alarms', routes);

    const link = (await list()).getByRole('link', { name: '19:30' });
    expect(link.getAttribute('href')).toBe('/alarms/a1');
    expect(document.getElementById(link.getAttribute('aria-describedby') ?? '')?.textContent).toBe(
        'Mon and Wed · Wake up · Bells',
    );
});

test('lists the alarms by the time they ring, then by name', async () => {
    const at = (id: string, time: string, name: string) => pb.create(pb.AlarmSchema, { ...wake(), id, time, name });
    setup([at('a1', '10:50', 'Late'), at('a2', '07:15', 'Run'), at('a3', '07:15', 'Coffee')]);
    renderAt('/alarms', routes);

    const links = (await list()).getAllByRole('link');
    expect(links.map(link => link.getAttribute('href'))).toEqual(['/alarms/a3', '/alarms/a2', '/alarms/a1']);
});

test('a 12-hour device lists the times on its own clock', async () => {
    setup([wake()], pb.TimeFormat.TIME_FORMAT_12_HOUR);
    renderAt('/alarms', routes);

    expect((await list()).getByRole('link', { name: '7:30 PM' })).toBeTruthy();
});

test('the times follow a later change of the device clock', async () => {
    const device = setup();
    renderAt('/alarms', routes);
    await list();

    device.timeFormat = pb.TimeFormat.TIME_FORMAT_12_HOUR;
    await act(() => store.loadFormats());

    expect(screen.getByRole('link', { name: '7:30 PM' })).toBeTruthy();
});

test('an alarm that repeats on no day says it rings once', async () => {
    setup([pb.create(pb.AlarmSchema, { id: 'a2', time: '06:00' })]);
    renderAt('/alarms', routes);

    const link = (await list()).getByRole('link', { name: '06:00' });
    expect(document.getElementById(link.getAttribute('aria-describedby') ?? '')?.textContent).toBe('Once');
});

test('a switch beside each alarm turns it off', async () => {
    const device = setup();
    renderAt('/alarms', routes);

    const toggle = (await list()).getByRole('switch', { name: 'Alarm at 19:30' });
    fireEvent.click(toggle);

    await waitFor(() => expect(device.enabled).toMatchObject([{ id: 'a1', enabled: false }]));
    // The switch follows the device's answer, a render after the call resolves.
    await waitFor(() => expect(toggle.getAttribute('aria-checked')).toBe('false'));
});

test('a switch the device refuses goes back and says why in the page’s words', async () => {
    setup();
    rstest.spyOn(pb.rpc.alarm, 'setAlarmEnabled').mockRejectedValue(proto.lostConnection());
    renderAt('/alarms', routes);

    const toggle = (await list()).getByRole('switch', { name: 'Alarm at 19:30' });
    fireEvent.click(toggle);

    expect(await screen.findByText('The alarm could not be turned on or off.')).toBeTruthy();
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    expect(screen.queryByText(/Failed to fetch/)).toBeNull();
});

test.each([
    ['lost', 'drops', 0, false],
    ['still valid', 'shows', 1, true],
])('a switch refused for its session, the session %s, %s the toast', async (_session, _outcome, toasts, valid) => {
    setup();
    rstest
        .spyOn(pb.rpc.alarm, 'setAlarmEnabled')
        .mockRejectedValue(new ConnectError('no session', Code.Unauthenticated));
    const recheckSession = rstest
        .spyOn(store, 'recheckSession')
        .mockImplementation(async () => toast.releaseErrors(valid));
    renderAt('/alarms', routes);

    fireEvent.click((await list()).getByRole('switch', { name: 'Alarm at 19:30' }));

    await waitFor(() => expect(recheckSession).toHaveBeenCalledOnce());
    await waitFor(() => expect(screen.queryAllByText('no session')).toHaveLength(toasts));
});

test('without alarms, the page says so and still offers to add one', async () => {
    setup([]);
    renderAt('/alarms', routes);

    expect(await screen.findByText('No alarms yet')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Add an alarm' }).getAttribute('href')).toBe('/alarms/new');
});

test('without alarms on the device, the page goes Home', async () => {
    setup();
    store.setHardwareCapabilities(deckCapabilities({ alarmSupported: false }));
    renderAt('/alarms', routes);

    expect(await screen.findByText('at /')).toBeTruthy();
});
