import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import { toast } from '@/lib/toast';
import { Landed, renderAt } from '../widgets/widgets.fixture';
import { SettingsForm, useSettingsForm } from './form';

afterEach(() => {
    cleanup();
    rstest.restoreAllMocks();
});

interface Values {
    name: string;
    loud: boolean;
}

function Editor({ save }: { save(changed: Partial<Values>, values: Values): Promise<void> }) {
    const form = useSettingsForm<Values>({ name: 'Deck', loud: false }, save);
    return (
        <SettingsForm form={form}>
            <input aria-label="Name" value={form.values.name} onChange={e => form.change({ name: e.target.value })} />
            <input
                aria-label="Loud"
                type="checkbox"
                checked={form.values.loud}
                onChange={e => form.change({ loud: e.target.checked })}
            />
        </SettingsForm>
    );
}

function setup(save = rstest.fn(async (_changed: Partial<Values>, _values: Values) => {})) {
    const page = renderAt('/settings/time', [
        { path: '/settings', Component: Landed },
        { path: '/settings/time', element: <Editor save={save} /> },
    ]);
    return { ...page, save };
}

const saveButton = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Save' });
const rename = (name: string) =>
    fireEvent.change(screen.getByRole('textbox', { name: 'Name' }), { target: { value: name } });

describe('a settings form', () => {
    test('has nothing to save until a field changes', () => {
        setup();

        expect(saveButton().disabled).toBe(true);
        rename('Kitchen');
        expect(saveButton().disabled).toBe(false);
    });

    test('saves only the fields that changed, with every value beside them', async () => {
        const { save } = setup();

        rename('Kitchen');
        fireEvent.click(saveButton());

        await waitFor(() => expect(save).toHaveBeenCalled());
        expect(save.mock.calls[0]).toEqual([{ name: 'Kitchen' }, { name: 'Kitchen', loud: false }]);
    });

    test('a field changed back to what the device holds is not saved', () => {
        setup();

        rename('Kitchen');
        rename('Deck');

        expect(saveButton().disabled).toBe(true);
    });

    test('stays on the page once saved, with nothing left to save', async () => {
        const saved = rstest.spyOn(toast, 'success');
        setup();

        rename('Kitchen');
        fireEvent.click(saveButton());

        await waitFor(() => expect(saved).toHaveBeenCalledWith('Settings saved.'));
        expect(saveButton().disabled).toBe(true);
        expect((screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement).value).toBe('Kitchen');
    });

    test('a refusal shows the device’s words and keeps the change to save again', async () => {
        setup(
            rstest.fn(async () => {
                throw new ConnectError('The name is too long', Code.InvalidArgument);
            }),
        );

        rename('Kitchen');
        fireEvent.click(saveButton());

        expect(await screen.findByText('The name is too long')).toBeTruthy();
        expect(saveButton().disabled).toBe(false);
    });

    test('the next change clears the refusal', async () => {
        setup(
            rstest.fn(async () => {
                throw new ConnectError('The name is too long', Code.InvalidArgument);
            }),
        );
        rename('Kitchen');
        fireEvent.click(saveButton());
        await screen.findByText('The name is too long');

        rename('Hall');

        expect(screen.queryByText('The name is too long')).toBeNull();
    });

    test('Cancel goes back to the settings', async () => {
        setup();

        fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

        expect(await screen.findByText('at /settings')).toBeTruthy();
    });

    test('leaving with a change asks first', async () => {
        const { confirm } = setup();

        rename('Kitchen');
        fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

        await waitFor(() => expect(confirm).toHaveBeenCalledTimes(1));
    });
});
