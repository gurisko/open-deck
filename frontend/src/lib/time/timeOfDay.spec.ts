import { describe, expect, test } from '@rstest/core';

import { TimeFormat } from '@/proto/gen/web/shared_pb';
import { dayPeriods, parseTimeOfDay, timeOfDayLabel, timeOfDayValue } from './index';

describe('parseTimeOfDay', () => {
    test('reads the hours and minutes of the device’s HH:MM', () => {
        expect(parseTimeOfDay('07:05')).toEqual({ hour: 7, minute: 5 });
    });

    test.each(['24:00', '12:60', '7', '', '07:05 PM'])('refuses %j', value => {
        expect(parseTimeOfDay(value)).toBeNull();
    });
});

test('timeOfDayValue pads the hours and minutes the device expects', () => {
    expect(timeOfDayValue(7, 5)).toBe('07:05');
});

describe('timeOfDayLabel', () => {
    test('writes a 24-hour device’s time with its hours past noon', () => {
        expect(timeOfDayLabel('19:30', 'en-US', TimeFormat.TIME_FORMAT_24_HOUR)).toBe('19:30');
    });

    test('writes a 12-hour device’s time with its half of the day', () => {
        expect(timeOfDayLabel('19:30', 'en-US', TimeFormat.TIME_FORMAT_12_HOUR)).toBe('7:30 PM');
    });

    test('writes midnight on a 12-hour device as 12 in the morning', () => {
        expect(timeOfDayLabel('00:15', 'en-US', TimeFormat.TIME_FORMAT_12_HOUR)).toBe('12:15 AM');
    });
});

test('dayPeriods names the halves of the day in the language', () => {
    expect(dayPeriods('en-US')).toEqual(['AM', 'PM']);
});
