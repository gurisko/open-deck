import { CarbonFormField } from '../CarbonFormField';

import css from './ToggleChips.scss';

export interface ToggleChip<T extends string | number> {
    value: T;
    label: string;
    // Its full name, when the label is shortened.
    name?: string;
}

export interface ToggleChipsProps<T extends string | number> {
    legendText: string;
    items: ToggleChip<T>[];
    value: readonly T[];
    // The chips that are on, in the items' order.
    onChange(value: T[]): void;
}

/** A row of chips each turned on or off with a tap, such as the days an alarm repeats on. */
export function ToggleChips<T extends string | number>({ legendText, items, value, onChange }: ToggleChipsProps<T>) {
    const toggle = (chip: T) => {
        const on = value.includes(chip) ? value.filter(x => x !== chip) : [...value, chip];
        onChange(items.map(item => item.value).filter(x => on.includes(x)));
    };

    return (
        <CarbonFormField group labelText={legendText}>
            <div className={css.chips}>
                {items.map(item => (
                    <button
                        key={item.value}
                        type="button"
                        className={css.chip}
                        aria-label={item.name}
                        aria-pressed={value.includes(item.value)}
                        onClick={() => toggle(item.value)}
                        children={item.label}
                    />
                ))}
            </div>
        </CarbonFormField>
    );
}
