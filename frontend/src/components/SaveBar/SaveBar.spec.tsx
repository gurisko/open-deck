import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen } from '@testing-library/react/pure';
import { RawIntlProvider } from 'react-intl';

import { headingFocus } from '@/lib/dom';
import { intlFor } from '@/lib/intl';
import { SaveBar, type SaveBarProps } from './SaveBar';

afterEach(() => {
    cleanup();
    rstest.restoreAllMocks();
});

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

    test('a save that keeps the page hands the focus to its heading', () => {
        const page = (saving: boolean) => (
            <RawIntlProvider value={intlFor({ tag: 'en' })}>
                <main>
                    <h1 tabIndex={-1} children="Clock" />
                    <SaveBar onSave={() => {}} onCancel={() => {}} saveDisabled={!saving} saving={saving} />
                </main>
            </RawIntlProvider>
        );
        const { rerender } = render(page(true));

        rerender(page(false));

        expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'Clock' }));
    });

    test('a save that keeps the page leaves no focus for the next page to take', () => {
        const page = (saving: boolean) => (
            <RawIntlProvider value={intlFor({ tag: 'en' })}>
                <main>
                    <h1 tabIndex={-1} children="Clock" />
                    <SaveBar onSave={() => {}} onCancel={() => {}} saveDisabled={!saving} saving={saving} />
                </main>
            </RawIntlProvider>
        );
        const { rerender } = render(page(true));
        rerender(page(false));
        (document.activeElement as HTMLElement).blur();

        expect(headingFocus.take()).toBe(false);
    });

    // Joining a Wi-Fi network may take minutes before the page moves on.
    test('a save that takes long and then leaves the page still hands the focus on', () => {
        const now = rstest.spyOn(performance, 'now').mockReturnValue(0);
        const bar = (saving: boolean) => (
            <RawIntlProvider value={intlFor({ tag: 'en' })}>
                <SaveBar onSave={() => {}} onCancel={() => {}} saving={saving} />
            </RawIntlProvider>
        );
        const { rerender, unmount } = render(bar(false));
        fireEvent.click(screen.getByRole('button', { name: 'Save' }));
        rerender(bar(true));
        now.mockReturnValue(150_000);

        unmount();

        expect(headingFocus.take()).toBe(true);
    });
});
