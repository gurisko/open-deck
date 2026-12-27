import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react/pure';
import { IntlProvider } from 'react-intl';

import * as pb from '@/proto';
import { TimeOfDayField } from './TimeOfDayField';

afterEach(cleanup);

function renderField(format: pb.TimeFormat, value = '19:30', language = 'en-US') {
    const onChange = rstest.fn();
    render(
        <IntlProvider locale="en">
            <TimeOfDayField
                id="t"
                labelText="Time"
                value={value}
                format={format}
                language={language}
                onChange={onChange}
            />
        </IntlProvider>,
    );
    const group = within(screen.getByRole('group', { name: 'Time' }));
    return { group, onChange };
}

const options = (select: HTMLElement) =>
    within(select)
        .getAllByRole('option')
        .map(o => o.textContent);

describe('on a 24-hour device', () => {
    test('offers the hours 00 to 23 and no half of the day', () => {
        const { group } = renderField(pb.TimeFormat.TIME_FORMAT_24_HOUR);

        const hours = options(group.getByRole('combobox', { name: 'Hour' }));
        expect([hours.length, hours[0], hours[23]]).toEqual([24, '00', '23']);
        expect(group.queryByRole('combobox', { name: 'AM or PM' })).toBeNull();
    });

    test('shows the time as it is', () => {
        const { group } = renderField(pb.TimeFormat.TIME_FORMAT_24_HOUR);

        expect(group.getByRole<HTMLSelectElement>('combobox', { name: 'Hour' }).selectedOptions[0].textContent).toBe(
            '19',
        );
    });

    test('takes an hour past noon as it is', () => {
        const { group, onChange } = renderField(pb.TimeFormat.TIME_FORMAT_24_HOUR, '07:30');

        fireEvent.change(group.getByRole('combobox', { name: 'Hour' }), { target: { value: '21' } });

        expect(onChange).toHaveBeenCalledWith('21:30');
    });
});

describe('on a 12-hour device', () => {
    test('offers the hours 12 and 1 to 11, then the half of the day', () => {
        const { group } = renderField(pb.TimeFormat.TIME_FORMAT_12_HOUR);

        expect(options(group.getByRole('combobox', { name: 'Hour' }))).toEqual([
            '12',
            '1',
            '2',
            '3',
            '4',
            '5',
            '6',
            '7',
            '8',
            '9',
            '10',
            '11',
        ]);
        expect(options(group.getByRole('combobox', { name: 'AM or PM' }))).toEqual(['AM', 'PM']);
    });

    test('shows an evening time as its hour and PM', () => {
        const { group } = renderField(pb.TimeFormat.TIME_FORMAT_12_HOUR);

        const selected = (name: string) =>
            group.getByRole<HTMLSelectElement>('combobox', { name }).selectedOptions[0].textContent;
        expect([selected('Hour'), selected('Minute'), selected('AM or PM')]).toEqual(['7', '30', 'PM']);
    });

    test('takes 7 PM as 19:00', () => {
        const { group, onChange } = renderField(pb.TimeFormat.TIME_FORMAT_12_HOUR, '07:00');

        fireEvent.change(group.getByRole('combobox', { name: 'AM or PM' }), { target: { value: 'pm' } });

        expect(onChange).toHaveBeenCalledWith('19:00');
    });

    test('takes 12 AM as midnight', () => {
        const { group, onChange } = renderField(pb.TimeFormat.TIME_FORMAT_12_HOUR, '07:00');

        fireEvent.change(group.getByRole('combobox', { name: 'Hour' }), { target: { value: '12' } });

        expect(onChange).toHaveBeenCalledWith('00:00');
    });
});

test('takes any minute of the hour', () => {
    const { group, onChange } = renderField(pb.TimeFormat.TIME_FORMAT_24_HOUR, '07:00');

    fireEvent.change(group.getByRole('combobox', { name: 'Minute' }), { target: { value: '59' } });

    expect(onChange).toHaveBeenCalledWith('07:59');
});

test('a refused time describes the field', () => {
    render(
        <IntlProvider locale="en">
            <TimeOfDayField
                id="t"
                labelText="Time"
                value="07:00"
                format={pb.TimeFormat.TIME_FORMAT_24_HOUR}
                language="en-US"
                invalidText="Not a time!"
                onChange={() => undefined}
            />
        </IntlProvider>,
    );

    expect(screen.getByRole('group', { name: 'Time', description: 'Not a time!' })).toBeTruthy();
});

describe('the half of the day', () => {
    const order = (language: string) =>
        renderField(pb.TimeFormat.TIME_FORMAT_12_HOUR, '19:30', language)
            .group.getAllByRole('combobox')
            .map(list => list.getAttribute('aria-label') ?? list.id);

    test('comes after the time in English', () => {
        expect(order('en-US')).toEqual(['t-hour', 't-minute', 't-period']);
    });

    test('comes before the time in Chinese, as Chinese writes it', () => {
        expect(order('zh')).toEqual(['t-period', 't-hour', 't-minute']);
    });
});
