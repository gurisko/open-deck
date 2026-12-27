import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { act, cleanup, fireEvent, screen, waitFor } from '@testing-library/react/pure';
import { create } from '@bufbuild/protobuf';
import { Code, ConnectError } from '@connectrpc/connect';

import { deckCapabilities } from '@/lib/capabilities.fixture';
import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { BadRequestSchema } from '@/proto/gen/google/rpc/error_details_pb';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsSecurity from './SettingsSecurity';

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    store.setHardwareCapabilities(null);
});

function wrongPassword(field: string): ConnectError {
    return new ConnectError('invalid', Code.InvalidArgument, undefined, [
        {
            desc: BadRequestSchema,
            value: create(BadRequestSchema, { fieldViolations: [{ field, description: 'The password is wrong' }] }),
        },
    ]);
}

async function setup(hasPassword: null | boolean, answer = true) {
    store.setHardwareCapabilities(deckCapabilities());
    const device = { password: hasPassword, sent: [] as Array<[string, unknown]>, refuse: null as null | ConnectError };
    registerMocks(pb.services.AuthenticationService, { isAuthenticated: () => ({ value: true }) });
    registerMocks(pb.services.SystemService, {
        hasPassword: () => {
            if (device.password === null) throw proto.lostConnection();
            return { value: device.password };
        },
        createPassword: ({ req }) => {
            if (device.refuse) throw device.refuse;
            device.sent.push(['create', req.password]);
            device.password = true;
            return {};
        },
        changePassword: ({ req }) => {
            if (device.refuse) throw device.refuse;
            device.sent.push(['change', [req.currentPassword, req.newPassword]]);
            return {};
        },
        removePassword: ({ req }) => {
            if (device.refuse) throw device.refuse;
            device.sent.push(['remove', req.password]);
            device.password = false;
            return {};
        },
    });
    rstest.spyOn(store, 'loadFormats').mockResolvedValue();
    rstest.spyOn(console, 'groupCollapsed').mockImplementation(() => {});
    rstest.spyOn(console, 'log').mockImplementation(() => {});
    rstest.spyOn(console, 'groupEnd').mockImplementation(() => {});
    await act(() => store.fetchSessionInfo());
    const page = renderAt('/settings/security', [{ path: '/settings/security', Component: SettingsSecurity }], answer);
    return { device, ...page };
}

const type = (name: string, value: string) => fireEvent.change(screen.getByLabelText(name), { target: { value } });
const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save' }));

describe('the security settings of a Deck without a password', () => {
    test('set a password, then offer to change it', async () => {
        const { device } = await setup(false);

        type('New password', 'hunter2');
        type('Repeat the new password', 'hunter2');
        save();

        expect(await screen.findByRole('heading', { name: 'Change the password' })).toBeTruthy();
        expect(device.sent).toEqual([['create', 'hunter2']]);
    });

    test('refuse two passwords that differ', async () => {
        const { device } = await setup(false);

        type('New password', 'hunter2');
        type('Repeat the new password', 'hunter3');
        save();

        expect(screen.getByText('The passwords do not match.')).toBeTruthy();
        expect(device.sent).toEqual([]);
    });

    test('offer no removal', async () => {
        await setup(false);

        expect(screen.queryByRole('button', { name: 'Remove the password' })).toBeNull();
    });
});

describe('the security settings of a Deck with a password', () => {
    test('change the password', async () => {
        const { device } = await setup(true);

        type('Current password', 'old');
        type('New password', 'new');
        type('Repeat the new password', 'new');
        save();

        await waitFor(() => expect((screen.getByLabelText('Current password') as HTMLInputElement).value).toBe(''));
        expect(device.sent).toEqual([['change', ['old', 'new']]]);
    });

    test('a wrong current password shows under its field', async () => {
        const { device } = await setup(true);
        device.refuse = wrongPassword('current_password');

        type('Current password', 'old');
        type('New password', 'new');
        type('Repeat the new password', 'new');
        save();

        expect(await screen.findByText('The password is wrong')).toBeTruthy();
        expect(screen.getByLabelText('Current password').getAttribute('aria-invalid')).toBe('true');
    });

    test('a refusal naming no field shows after every section, above the Save bar', async () => {
        const { device } = await setup(true);
        device.refuse = proto.lostConnection();

        type('Current password', 'old');
        type('New password', 'new');
        type('Repeat the new password', 'new');
        save();

        const notice = await screen.findByRole('alert');
        const removal = screen.getByRole('button', { name: 'Remove the password' });
        expect(removal.compareDocumentPosition(notice) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    });

    test('remove the password once the current one is entered and it is confirmed', async () => {
        const { device, confirm } = await setup(true);

        type('Current password', 'old');
        fireEvent.click(screen.getByRole('button', { name: 'Remove the password' }));

        expect(await screen.findByRole('heading', { name: 'Set a password' })).toBeTruthy();
        expect(device.sent).toEqual([['remove', 'old']]);
        expect(confirm).toHaveBeenCalledWith(expect.objectContaining({ danger: true, title: 'Remove the password?' }));
    });

    test('ask for the current password before a removal', async () => {
        const { device, confirm } = await setup(true);

        fireEvent.click(screen.getByRole('button', { name: 'Remove the password' }));

        expect(screen.getByText('Enter the current password to remove it.')).toBeTruthy();
        expect(confirm).not.toHaveBeenCalled();
        expect(device.sent).toEqual([]);
    });

    test('a declined removal keeps the password', async () => {
        const { device, confirm } = await setup(true, false);

        type('Current password', 'old');
        fireEvent.click(screen.getByRole('button', { name: 'Remove the password' }));

        await waitFor(() => expect(confirm).toHaveBeenCalled());
        expect(device.sent).toEqual([]);
    });
});

test('a Deck that does not say whether it has a password is asked again', async () => {
    const { device } = await setup(null);
    expect(screen.getByText('The Deck did not say whether it has a password')).toBeTruthy();

    device.password = false;
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));

    expect(await screen.findByRole('heading', { name: 'Set a password' })).toBeTruthy();
});
