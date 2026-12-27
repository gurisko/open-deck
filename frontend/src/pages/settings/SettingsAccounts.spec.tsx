import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, screen } from '@testing-library/react/pure';

import { URLS } from '@/constants';
import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsAccounts from './SettingsAccounts';

afterEach(() => {
    cleanup();
    mocks.clear();
});

const token = pb.create(pb.CredentialTypeSchema, { id: 'generic-token', name: 'Generic token' });

function setup(accounts: pb.Account[] | (() => never)) {
    registerMocks(pb.services.AccountManagementService, {
        getAllAccounts: typeof accounts === 'function' ? accounts : () => ({ accounts }),
    });
    registerMocks(pb.services.CredentialManagementService, {
        getCredentialTypes: () => ({ credentialTypes: [token] }),
    });
    renderAt('/settings/accounts', [{ path: '/settings/accounts', Component: SettingsAccounts }]);
}

describe('the accounts settings', () => {
    test('each account leads to its own page', async () => {
        setup([pb.create(pb.AccountSchema, { id: 'a 1', typeId: 'generic-token', name: 'Home server' })]);

        const row = await screen.findByRole('link', { name: 'Home server' });

        expect(row.getAttribute('href')).toBe(URLS.pages.settings.account('a 1'));
    });

    test('an account says its type and how many widgets use it', async () => {
        setup([
            pb.create(pb.AccountSchema, {
                id: 'a1',
                typeId: 'generic-token',
                name: 'Home server',
                connectedWidgets: ['w1', 'w2'],
            }),
        ]);

        const row = await screen.findByRole('link', { name: 'Home server' });

        expect(row.textContent).toContain('Generic token · Used by 2 widgets');
    });

    test('an account of a type the Deck no longer knows names the type by its id', async () => {
        setup([pb.create(pb.AccountSchema, { id: 'a1', typeId: 'gone-type', name: 'Old' })]);

        const row = await screen.findByRole('link', { name: 'Old' });

        expect(row.textContent).toContain('gone-type');
    });

    test('with no accounts it says so', async () => {
        setup([]);

        expect(await screen.findByText('No accounts yet')).toBeTruthy();
    });

    test('adding an account opens a page of its own', async () => {
        setup([]);

        const add = await screen.findByRole('link', { name: 'Add an account' });

        expect(add.getAttribute('href')).toBe(URLS.pages.settings.accountNew);
    });

    test('a list the device did not give says so', async () => {
        setup(() => {
            throw proto.lostConnection();
        });

        expect(await screen.findByText('The accounts could not be loaded')).toBeTruthy();
    });
});
