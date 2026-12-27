import invariant from 'invariant';

import { parseTimeOfDay } from '@/lib/time';
import * as pb from '@/proto';

type Day = Exclude<pb.Weekday, pb.Weekday.UNSPECIFIED>;

/** A moment on the device's clock: the weekday, and the minutes since its midnight. */
export interface DeviceClock {
    weekday: Day;
    minutes: number;
}

const WEEKDAYS: Record<string, Day> = {
    Mon: pb.Weekday.MONDAY,
    Tue: pb.Weekday.TUESDAY,
    Wed: pb.Weekday.WEDNESDAY,
    Thu: pb.Weekday.THURSDAY,
    Fri: pb.Weekday.FRIDAY,
    Sat: pb.Weekday.SATURDAY,
    Sun: pb.Weekday.SUNDAY,
};

const DAY_MINUTES = 24 * 60;

/** `at` on the clock of a device in `timeZone`, an IANA zone such as Europe/Prague. */
export function deviceClock(at: Date, timeZone: string): DeviceClock {
    const options: Intl.DateTimeFormatOptions = {
        weekday: 'short',
        hour: 'numeric',
        minute: 'numeric',
        hourCycle: 'h23',
    };
    let format: Intl.DateTimeFormat;
    try {
        format = new Intl.DateTimeFormat('en-US', { ...options, timeZone });
    } catch {
        // A zone this browser does not know: its own clock is the closest guess.
        format = new Intl.DateTimeFormat('en-US', options);
    }
    const parts = Object.fromEntries(format.formatToParts(at).map(part => [part.type, part.value]));
    const weekday = WEEKDAYS[parts.weekday ?? ''];
    invariant(weekday, 'BUG: en-US names every weekday by its short English name');
    return { weekday, minutes: Number(parts.hour) * 60 + Number(parts.minute) };
}

export interface NextAlarm {
    alarm: pb.Alarm;
    // 0 for today, 1 for tomorrow, up to 7 for this weekday next week.
    inDays: number;
    weekday: Day;
}

/** The alarm that rings first after `now`; `null` when none is on. */
export function nextAlarm(alarms: pb.Alarm[], now: DeviceClock): null | NextAlarm {
    let soonest: null | (NextAlarm & { in: number }) = null;
    for (const alarm of alarms) {
        const time = alarm.enabled ? parseTimeOfDay(alarm.time) : null;
        if (!time) continue;
        const minutes = time.hour * 60 + time.minute;
        for (let inDays = 0; inDays <= 7; inDays++) {
            if (inDays === 0 && minutes <= now.minutes) continue;
            const weekday = (((now.weekday - 1 + inDays) % 7) + 1) as Day;
            // An alarm on no day rings once, at its next time.
            if (alarm.repeat.length && !alarm.repeat.includes(weekday)) continue;
            const until = inDays * DAY_MINUTES + minutes - now.minutes;
            if (!soonest || until < soonest.in) soonest = { alarm, inDays, weekday, in: until };
            break;
        }
    }
    return soonest && { alarm: soonest.alarm, inDays: soonest.inDays, weekday: soonest.weekday };
}
