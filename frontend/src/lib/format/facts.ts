import type { IntlShape } from 'react-intl';

/** Facts about one thing as one line, such as an alarm's days, name and sound, in the order given. */
export function joinFacts(formatMessage: IntlShape['formatMessage'], facts: readonly string[]): string {
    const [first = '', ...rest] = facts;
    return rest.reduce(
        (before, after) =>
            formatMessage(
                {
                    defaultMessage: '{before} · {after}',
                    description:
                        'Separator between facts shown on one line about one thing, such as “Weekdays · Wake up · Bells” under an alarm, or the widget names of a scene, “Clock · Weather”; before may itself hold several facts already joined',
                },
                { before, after },
            ),
        first,
    );
}
