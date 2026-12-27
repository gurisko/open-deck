import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen } from '@testing-library/react/pure';
import { RawIntlProvider } from 'react-intl';

import { intlFor } from '@/lib/intl';
import { SaveBar, type SaveBarProps } from './SaveBar';

afterEach(cleanup);

function renderBar(props: Partial<SaveBarProps> = {}) {
    const onSave = rstest.fn();
    const onCancel = rstest.fn();
    render(
        <RawIntlProvider value={intlFor({ tag: 'en' })}>
            <SaveBar onSave={onSave} onCancel={onCancel} {...props} />
        </RawIntlProvider>,
    );
    return { onSave, onCancel };
}

describe('SaveBar', () => {
    test('Save and Cancel each run their own handler', () => {
        const { onSave, onCancel } = renderBar();

        fireEvent.click(screen.getByRole('button', { name: 'Save' }));
        fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

        expect([onSave.mock.calls.length, onCancel.mock.calls.length]).toEqual([1, 1]);
    });

    test('a page with nothing to save keeps Save off but Cancel on', () => {
        renderBar({ saveDisabled: true });

        expect([
            (screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement).disabled,
            (screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled,
        ]).toEqual([true, false]);
    });

    test('while saving, Save cannot be pressed again', () => {
        const { onSave } = renderBar({ saving: true });

        fireEvent.click(screen.getByRole('button', { name: /Save/ }));

        expect(onSave).not.toHaveBeenCalled();
    });

    test('takes a page’s own wording for its buttons', () => {
        renderBar({ saveLabel: 'Apply', cancelLabel: 'Discard' });

        expect(screen.getAllByRole('button').map(b => b.textContent)).toEqual(['Discard', 'Apply']);
    });
});
