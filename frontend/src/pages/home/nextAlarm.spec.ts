import { describe, expect, test } from '@rstest/core';

import * as pb from '@/proto';
import { deviceClock, nextAlarm } from './nextAlarm';

const alarm = (id: string, time: string, repeat: pb.Weekday[] = [], enabled = true) =>
    pb.create(pb.AlarmSchema, { id, time, repeat, enabled });

const now = { weekday: pb.Weekday.WEDNESDAY, minutes: 8 * 60 } as const;

const next = (alarms: pb.Alarm[]) => {
    const found = nextAlarm(alarms, now);
    return found && [found.alarm.id, found.inDays];
};

describe('nextAlarm', () => {
    test('a one-off alarm later today rings today', () => {
        expect(next([alarm('a', '09:15')])).toEqual(['a', 0]);
    });

    test('a one-off alarm whose time has passed rings tomorrow', () => {
        expect(next([alarm('a', '07:00')])).toEqual(['a', 1]);
    });

    test('an alarm at this very minute rings next time round', () => {
        expect(next([alarm('a', '08:00')])).toEqual(['a', 1]);
    });

    test('a repeating alarm waits for the next of its days', () => {
        expect(next([alarm('a', '06:30', [pb.Weekday.MONDAY])])).toEqual(['a', 5]);
    });

    test('an alarm only on today that has passed rings in a week', () => {
        expect(next([alarm('a', '07:00', [pb.Weekday.WEDNESDAY])])).toEqual(['a', 7]);
    });

    test('of several alarms the soonest wins', () => {
        expect(
            next([alarm('later', '10:00'), alarm('tomorrow', '06:00'), alarm('soon', '08:30', [pb.Weekday.WEDNESDAY])]),
        ).toEqual(['soon', 0]);
    });

    test('an alarm that is off never rings', () => {
        expect(next([alarm('a', '09:00', [], false)])).toBeNull();
    });
});

describe('deviceClock', () => {
    test('reads the weekday and time on the device’s own time zone', () => {
        // Sunday 23:30 in UTC is already Monday in Prague.
        expect(deviceClock(new Date('2026-12-27T23:30:00Z'), 'Europe/Prague')).toEqual({
            weekday: pb.Weekday.MONDAY,
            minutes: 30,
        });
    });

    test('writes midnight as the day’s first minute', () => {
        expect(deviceClock(new Date('2026-12-28T00:00:00Z'), 'UTC')).toEqual({
            weekday: pb.Weekday.MONDAY,
            minutes: 0,
        });
    });

    test('a time zone the browser does not know falls back to the browser’s own', () => {
        const at = new Date('2026-12-28T12:00:00Z');
        const own = Intl.DateTimeFormat().resolvedOptions().timeZone;
        expect(deviceClock(at, 'Nowhere/Atlantis')).toEqual(deviceClock(at, own));
    });
});
