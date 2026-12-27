import { describe, expect, test } from '@rstest/core';
import { createIntl, type IntlShape } from 'react-intl';

import { joinFacts } from './facts';

const { formatMessage } = createIntl({ locale: 'en' });

describe('joinFacts', () => {
    test('sets the facts apart with a dot', () => {
        expect(joinFacts(formatMessage, ['Weekdays', 'Wake up', 'Bells'])).toBe('Weekdays · Wake up · Bells');
    });

    test('leaves a single fact as it is', () => {
        expect(joinFacts(formatMessage, ['Weekdays'])).toBe('Weekdays');
    });

    test('joins no facts into nothing', () => {
        expect(joinFacts(formatMessage, [])).toBe('');
    });

    test('takes the separator from the language', () => {
        const translated = ((_descriptor: unknown, values?: Record<string, string>) =>
            `${values?.before}、${values?.after}`) as IntlShape['formatMessage'];

        expect(joinFacts(translated, ['A', 'B', 'C'])).toBe('A、B、C');
    });
});
