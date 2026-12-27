import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react/pure';
import { create } from '@bufbuild/protobuf';
import { Code, ConnectError } from '@connectrpc/connect';
import { RawIntlProvider } from 'react-intl';

import { URLS } from '@/constants';
import { deferred } from '@/lib/async';
import { intlFor } from '@/lib/intl';
import { toast } from '@/lib/toast';
import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { BadRequestSchema } from '@/proto/gen/google/rpc/error_details_pb';
import { mocks } from '@/proto/transport';
import { CLOCK_UID, fullscreenScene, Landed, placedWidget, registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsAccount from './SettingsAccount';

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
});

const DESTINATIONS = 'Allowed destinations (optional)';

const secret = pb.create(pb.ManifestParamDefinitionSchema, {
    key: 'token',
    name: 'Token',
    kind: { case: 'paramString', value: {} },
});
const token = pb.create(pb.CredentialTypeSchema, { id: 'token', name: 'Generic token', fields: [secret] });
const pinned = pb.create(pb.CredentialTypeSchema, {
    id: 'pinned',
    name: 'Pinned service',
    egress: pb.create(pb.EgressPolicySchema, {
        pin: { case: 'hosts', value: pb.create(pb.HostPinSchema, { allowHosts: ['api.example.com'] }) },
    }),
});
const home = () =>
    pb.create(pb.AccountSchema, {
        id: 'a1',
        typeId: 'token',
        name: 'Home server',
        allowHosts: ['home.example.com'],
    });

interface Device {
    upserted: pb.UpsertAccountRequest[];
    removed: string[];
}

function setup(
    path: string,
    options: {
        accounts?: pb.Account[];
        upsert?: (req: pb.UpsertAccountRequest) => unknown;
        answer?: boolean;
        scenes?: pb.Scene[];
    } = {},
) {
    const device: Device = { upserted: [], removed: [] };
    registerMocks(pb.services.AccountManagementService, {
        getAllAccounts: () => ({ accounts: options.accounts ?? [home()] }),
        upsertAccount: ({ req }) => {
            device.upserted.push(req);
            return (options.upsert?.(req) ?? { value: 'a-new' }) as never;
        },
        removeAccount: ({ req }) => {
            device.removed.push(req.value);
            return {};
        },
    });
    registerMocks(pb.services.CredentialManagementService, {
        getCredentialTypes: () => ({ credentialTypes: [token, pinned] }),
    });
    registerMocks(pb.services.SceneManagementService, {
        getScenes: () => pb.create(pb.GetScenesResponseSchema, { scenes: options.scenes ?? [] }),
        getAvailableWidgets: () => ({
            widgets: [pb.create(pb.WidgetManifestSchema, { uid: CLOCK_UID, name: 'Clock' })],
        }),
    });
    const { confirm } = renderAt(
        path,
        [
            { path: '/settings/accounts/new', Component: SettingsAccount },
            { path: '/settings/accounts/:id', Component: SettingsAccount },
            { path: '*', Component: Landed },
        ],
        options.answer ?? true,
    );
    return { device, confirm };
}

const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save' }));

async function fillNew(type = 'Generic token') {
    fireEvent.click(await screen.findByRole('combobox', { name: 'Type' }));
    fireEvent.click(
        within(document.getElementById('account-type') ?? document.body).getByRole('option', { name: type }),
    );
    fireEvent.change(screen.getByRole('textbox', { name: 'Name' }), { target: { value: 'Office' } });
}

describe('a new account', () => {
    test('saves its type, name, secret and destinations, then shows the accounts', async () => {
        const { device } = setup(URLS.pages.settings.accountNew);
        await fillNew();
        fireEvent.change(screen.getByLabelText('Token'), { target: { value: 's3cret' } });
        fireEvent.change(screen.getByLabelText(DESTINATIONS), { target: { value: 'a.example.com' } });

        save();

        await screen.findByText('at /settings/accounts');
        expect(device.upserted.map(r => [r.id, r.typeId, r.name, r.fieldValues, r.allowHosts])).toEqual([
            ['', 'token', 'Office', { token: 's3cret' }, ['a.example.com']],
        ]);
    });

    // The server reports a destination by its line, so the text on screen must be the list it received.
    test('tidies the destinations and freezes them while the save is in flight', async () => {
        const held = deferred<void>();
        const { device } = setup(URLS.pages.settings.accountNew, { upsert: () => held.then(() => ({ value: 'x' })) });
        await fillNew();
        const destinations = screen.getByLabelText<HTMLTextAreaElement>(DESTINATIONS);
        fireEvent.change(destinations, { target: { value: ' a.example.com\n\nb.example.com\n' } });

        save();

        await waitFor(() => expect(destinations.disabled).toBe(true));
        expect([destinations.value, device.upserted[0]?.allowHosts]).toEqual([
            'a.example.com\nb.example.com',
            ['a.example.com', 'b.example.com'],
        ]);
        held.resolve();
    });

    test('a type that pins where its secret goes asks for no destinations', async () => {
        setup(URLS.pages.settings.accountNew);

        await fillNew('Pinned service');

        expect(screen.queryByLabelText(DESTINATIONS)).toBeNull();
    });

    test('a refusal naming the name shows under it', async () => {
        setup(URLS.pages.settings.accountNew, {
            upsert: () => {
                throw new ConnectError('Some of the fields are invalid.', Code.InvalidArgument, undefined, [
                    {
                        desc: BadRequestSchema,
                        value: create(BadRequestSchema, {
                            fieldViolations: [{ field: 'name', description: 'Already taken.' }],
                        }),
                    },
                ]);
            },
        });
        await fillNew();

        save();

        const name = screen.getByRole('textbox', { name: 'Name' });
        await waitFor(() => expect(name.getAttribute('aria-invalid')).toBe('true'));
        expect(document.getElementById(name.getAttribute('aria-errormessage') ?? '')?.textContent).toBe(
            'Already taken.',
        );
    });

    test('a save that loses the device says so in the page’s words', async () => {
        setup(URLS.pages.settings.accountNew, {
            upsert: () => {
                throw proto.lostConnection();
            },
        });
        await fillNew();

        save();

        expect(await screen.findByText('The account could not be saved.')).toBeTruthy();
    });

    test('a refusal keeps the device’s words, and the destinations unfrozen', async () => {
        setup(URLS.pages.settings.accountNew, {
            upsert: () => {
                throw new ConnectError('The account store is busy.', Code.Unavailable);
            },
        });
        await fillNew();

        save();

        expect(await screen.findByText('The account store is busy.')).toBeTruthy();
        expect(screen.getByLabelText<HTMLTextAreaElement>(DESTINATIONS).disabled).toBe(false);
    });
});

describe('an existing account', () => {
    test('opens on its name and destinations, with its type fixed', async () => {
        setup(URLS.pages.settings.account('a1'));

        const name = await screen.findByRole<HTMLInputElement>('textbox', { name: 'Name' });

        expect([
            name.value,
            screen.getByLabelText<HTMLTextAreaElement>(DESTINATIONS).value,
            screen.queryByRole('combobox', { name: 'Type' }),
            screen.getByText('Generic token') != null,
        ]).toEqual(['Home server', 'home.example.com', null, true]);
    });

    test('has nothing to save until something changes', async () => {
        setup(URLS.pages.settings.account('a1'));

        await screen.findByRole('textbox', { name: 'Name' });

        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled).toBe(true);
    });

    test('a secret left empty is not sent, which keeps the saved one', async () => {
        const { device } = setup(URLS.pages.settings.account('a1'));
        fireEvent.change(await screen.findByRole('textbox', { name: 'Name' }), { target: { value: 'Home' } });

        save();

        await screen.findByText('at /settings/accounts');
        expect(device.upserted.map(r => [r.id, r.typeId, r.name, r.fieldValues])).toEqual([['a1', '', 'Home', {}]]);
    });

    test('says that an empty secret keeps the saved one', async () => {
        setup(URLS.pages.settings.account('a1'));

        expect(await screen.findByText('Leave a field empty to keep what is saved in it.')).toBeTruthy();
    });

    test('a deleted account says it no longer exists', async () => {
        setup(URLS.pages.settings.account('gone'));

        expect(await screen.findByText('This account no longer exists')).toBeTruthy();
    });

    test('delete names the widgets it unbinds, and deletes once confirmed', async () => {
        const success = rstest.spyOn(toast, 'success');
        const { device, confirm } = setup(URLS.pages.settings.account('a1'), {
            accounts: [{ ...home(), connectedWidgets: ['w1'] }],
            scenes: [fullscreenScene('s1', placedWidget('w1', CLOCK_UID))],
        });

        fireEvent.click(await screen.findByRole('button', { name: 'Delete account' }));

        await screen.findByText('at /settings/accounts');
        expect(device.removed).toEqual(['a1']);
        expect(success).toHaveBeenCalledWith('Account deleted.');
        const [{ message }] = confirm.mock.calls[0] as unknown as [{ message: ReactNode }];
        cleanup();
        render(<RawIntlProvider value={intlFor({ tag: 'en' })} children={message} />);
        expect(screen.getByRole('listitem').textContent).toBe('Clock');
    });

    test('a declined delete keeps the account', async () => {
        const { device, confirm } = setup(URLS.pages.settings.account('a1'), { answer: false });

        fireEvent.click(await screen.findByRole('button', { name: 'Delete account' }));

        await waitFor(() => expect(confirm).toHaveBeenCalled());
        expect(device.removed).toEqual([]);
    });
});
