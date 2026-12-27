import { useIntl } from 'react-intl';
import { Select, SelectItem } from '@carbon/react';

import { dayPeriods, parseTimeOfDay, timeOfDayValue } from '@/lib/time';
import * as pb from '@/proto';

import css from './TimeOfDayField.scss';

export interface TimeOfDayFieldProps {
    id: string;
    labelText: string;
    // The device's `HH:MM`, whichever clock it shows.
    value: string;
    onChange(value: string): void;
    format: pb.TimeFormat;
    // Writes the numbers and names the halves of a 12-hour day.
    language: string;
    invalidText?: null | string;
}

const HOURS_24 = Array.from({ length: 24 }, (_, hour) => hour);
const HOURS_12 = [12, ...Array.from({ length: 11 }, (_, i) => i + 1)];
const MINUTES = Array.from({ length: 60 }, (_, minute) => minute);

/**
 * A time of day picked from lists, as the device's own 12 or 24-hour clock writes it.
 * Not `<input type="time">`, which follows the browser's clock rather than the device's.
 */
export function TimeOfDayField({ id, labelText, value, onChange, format, language, invalidText }: TimeOfDayFieldProps) {
    const { formatMessage } = useIntl();
    const { hour, minute } = parseTimeOfDay(value) ?? { hour: 0, minute: 0 };
    const twelveHour = format === pb.TimeFormat.TIME_FORMAT_12_HOUR;
    const afternoon = hour >= 12;
    const padded = new Intl.NumberFormat(language, { minimumIntegerDigits: 2 });
    const plain = new Intl.NumberFormat(language);
    const [am, pm] = dayPeriods(language);
    const errorId = `${id}-error`;

    const set = (nextHour: number, nextMinute: number) => onChange(timeOfDayValue(nextHour, nextMinute));

    return (
        <fieldset className={css.root} aria-describedby={invalidText ? errorId : undefined}>
            <legend className={css.legend} children={labelText} />
            <div className={css.lists}>
                <Select
                    id={`${id}-hour`}
                    className={css.list}
                    size="lg"
                    hideLabel
                    invalid={!!invalidText}
                    labelText={formatMessage({
                        defaultMessage: 'Hour',
                        description: 'Screen-reader name of the list picking the hour of a time, such as an alarm’s',
                    })}
                    value={twelveHour ? hour % 12 || 12 : hour}
                    onChange={e => {
                        const picked = Number(e.target.value);
                        set(twelveHour ? (picked % 12) + (afternoon ? 12 : 0) : picked, minute);
                    }}
                    children={(twelveHour ? HOURS_12 : HOURS_24).map(h => (
                        <SelectItem key={h} value={h} text={(twelveHour ? plain : padded).format(h)} />
                    ))}
                />
                <Select
                    id={`${id}-minute`}
                    className={css.list}
                    size="lg"
                    hideLabel
                    invalid={!!invalidText}
                    labelText={formatMessage({
                        defaultMessage: 'Minute',
                        description: 'Screen-reader name of the list picking the minutes of a time, such as an alarm’s',
                    })}
                    value={minute}
                    onChange={e => set(hour, Number(e.target.value))}
                    children={MINUTES.map(m => <SelectItem key={m} value={m} text={padded.format(m)} />)}
                />
                {twelveHour ? (
                    <Select
                        id={`${id}-period`}
                        className={css.list}
                        size="lg"
                        hideLabel
                        invalid={!!invalidText}
                        labelText={formatMessage({
                            defaultMessage: 'AM or PM',
                            description:
                                'Screen-reader name of the list picking the half of the day of a 12-hour time; its options read AM and PM',
                        })}
                        value={afternoon ? 'pm' : 'am'}
                        onChange={e => set((hour % 12) + (e.target.value === 'pm' ? 12 : 0), minute)}
                    >
                        <SelectItem value="am" text={am} />
                        <SelectItem value="pm" text={pm} />
                    </Select>
                ) : null}
            </div>
            {invalidText ? <div id={errorId} className={css.error} children={invalidText} /> : null}
        </fieldset>
    );
}
