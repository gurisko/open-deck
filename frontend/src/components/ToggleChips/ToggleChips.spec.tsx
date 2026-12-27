import { afterEach, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react/pure';

import { ToggleChips } from './ToggleChips';

afterEach(cleanup);

const days = [
    { value: 1, label: 'Mon', name: 'Monday' },
    { value: 2, label: 'Tue', name: 'Tuesday' },
    { value: 3, label: 'Wed', name: 'Wednesday' },
];

function renderChips(value: number[]) {
    const onChange = rstest.fn();
    render(<ToggleChips legendText="Repeat" items={days} value={value} onChange={onChange} />);
    return { group: within(screen.getByRole('group', { name: 'Repeat' })), onChange };
}

test('each chip is a button named in full that says whether it is on', () => {
    const { group } = renderChips([2]);

    expect(group.getAllByRole('button').map(b => [b.getAttribute('aria-label'), b.textContent, b.ariaPressed])).toEqual(
        [
            ['Monday', 'Mon', 'false'],
            ['Tuesday', 'Tue', 'true'],
            ['Wednesday', 'Wed', 'false'],
        ],
    );
});

test('turning a chip on adds it in the chips’ order', () => {
    const { group, onChange } = renderChips([3]);

    fireEvent.click(group.getByRole('button', { name: 'Monday' }));

    expect(onChange).toHaveBeenCalledWith([1, 3]);
});

test('turning a chip off leaves the others', () => {
    const { group, onChange } = renderChips([1, 2]);

    fireEvent.click(group.getByRole('button', { name: 'Monday' }));

    expect(onChange).toHaveBeenCalledWith([2]);
});
