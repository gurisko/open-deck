import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';
import { RawIntlProvider } from 'react-intl';

import { URLS } from '@/constants';
import { deferred } from '@/lib/async';
import { deckCapabilities } from '@/lib/capabilities.fixture';
import { intlFor } from '@/lib/intl';
import { Toaster } from '@/lib/toast';
import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { Landed, registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsNetworkJoin from './SettingsNetworkJoin';

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    store.setHardwareCapabilities(null);
});

type Join = Pick<pb.SetWifiRequest, 'ssid' | 'encryptionType' | 'password'>;

function setup(
    path: string,
    answer: (req: pb.SetWifiRequest) => unknown = () => ({}),
    confirmed = true,
    forgetAnswer: () => unknown = () => ({}),
) {
    store.setHardwareCapabilities(deckCapabilities());
    const device = { joined: [] as Join[], forgotten: [] as string[] };
    registerMocks(pb.NetworkService, {
        setWifi: ({ req }) => {
            device.joined.push({ ssid: req.ssid, encryptionType: req.encryptionType, password: req.password });
            return answer(req) as never;
        },
        forgetWifi: ({ req }) => {
            device.forgotten.push(req.ssid);
            return forgetAnswer() as never;
        },
    });
    const { confirm } = renderAt(
        path,
        [
            { path: '/settings/network/join', Component: SettingsNetworkJoin },
            { path: '*', Component: Landed },
        ],
        confirmed,
    );
    render(<RawIntlProvider value={intlFor({ tag: 'en' })} children={<Toaster />} />);
    return { ...device, confirm };
}

const home = URLS.pages.settings.networkJoin({ ssid: 'Home', encryptionType: pb.EncryptionType.WPA2 });
const cafe = URLS.pages.settings.networkJoin({ ssid: 'Cafe', encryptionType: pb.EncryptionType.NONE });
const join = () => fireEvent.click(screen.getByRole('button', { name: 'Join' }));
const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });
const errorOf = (label: string) => {
    const field = screen.getByLabelText(label);
    return document.getElementById(field.getAttribute('aria-errormessage') ?? '')?.textContent;
};

async function pickSecurity(name: string) {
    fireEvent.click(screen.getByRole('combobox', { name: 'Security' }));
    fireEvent.click(within(document.getElementById('wifi-security') ?? document.body).getByRole('option', { name }));
}

describe('joining a network the Deck found', () => {
    test('joins with the password, then shows the network settings', async () => {
        const device = setup(home);
        type('Password', 'hunter22');

        join();

        await screen.findByText('at /settings/network');
        expect(await screen.findByText('The Deck joined Home.')).toBeTruthy();
        expect(device.joined).toEqual([{ ssid: 'Home', encryptionType: pb.EncryptionType.WPA2, password: 'hunter22' }]);
    });

    // A nearby access point names itself, so its name must not draw as markup, such as a link.
    test('a network named in markup is named as text', async () => {
        setup(URLS.pages.settings.networkJoin({ ssid: '<b>x</b>', encryptionType: pb.EncryptionType.NONE }));

        join();

        expect(await screen.findByText('The Deck joined <b>x</b>.')).toBeTruthy();
    });

    test('names the network', () => {
        setup(home);

        expect(screen.getByRole('heading', { level: 1, name: 'Join Home' })).toBeTruthy();
    });

    test('an empty password is refused under its field', async () => {
        const device = setup(home);

        join();

        await waitFor(() => expect(errorOf('Password')).toBe('Enter the password.'));
        expect(device.joined).toEqual([]);
    });

    test('an open network joins without a password', async () => {
        const device = setup(cafe);

        expect(screen.queryByLabelText('Password')).toBeNull();
        join();

        await waitFor(() =>
            expect(device.joined).toEqual([{ ssid: 'Cafe', encryptionType: pb.EncryptionType.NONE, password: '' }]),
        );
    });

    test('a refusal shows the device’s words and keeps the password for another try', async () => {
        setup(home, () => {
            throw new ConnectError('The password for Home was rejected.', Code.InvalidArgument);
        });
        type('Password', 'wrong');

        join();

        expect(await screen.findByText('The password for Home was rejected.')).toBeTruthy();
        expect(screen.getByLabelText<HTMLInputElement>('Password').value).toBe('wrong');
    });

    test('a join that loses the Deck says so in the page’s words', async () => {
        setup(home, () => {
            throw proto.lostConnection();
        });
        type('Password', 'secret');

        join();

        expect(await screen.findByText('The Deck could not join the network.')).toBeTruthy();
    });

    test('locks the form while the Deck joins', async () => {
        const held = deferred<void>();
        setup(home, () => held.then(() => ({})));
        type('Password', 'hunter22');

        join();

        await waitFor(() => expect(screen.getByLabelText<HTMLInputElement>('Password').disabled).toBe(true));
        held.resolve();
        await screen.findByText('at /settings/network');
    });

    test('a join the Deck never answers says where it may have gone', async () => {
        setup(home, () => {
            throw new ConnectError('deadline exceeded', Code.DeadlineExceeded);
        });
        type('Password', 'hunter22');

        join();

        await screen.findByText('at /settings/network');
        expect(
            await screen.findByText(
                'The Deck may have switched to Home. If this page stops responding, connect to Home and open the Deck there.',
            ),
        ).toBeTruthy();
    });
});

describe('joining a network by its name', () => {
    test('joins with the name, security and password given', async () => {
        const device = setup(URLS.pages.settings.networkJoin());
        type('Network name (SSID)', 'Hidden');
        await pickSecurity('WPA2');
        type('Password', 'hunter22');

        join();

        await waitFor(() =>
            expect(device.joined).toEqual([
                { ssid: 'Hidden', encryptionType: pb.EncryptionType.WPA2, password: 'hunter22' },
            ]),
        );
    });

    test('an empty name is refused under its field', async () => {
        const device = setup(URLS.pages.settings.networkJoin());

        join();

        await waitFor(() => expect(errorOf('Network name (SSID)')).toBe('Enter a network name.'));
        expect(device.joined).toEqual([]);
    });

    test('a password typed before choosing no security is not sent', async () => {
        const device = setup(URLS.pages.settings.networkJoin());
        type('Network name (SSID)', 'Hidden');
        await pickSecurity('WPA2');
        type('Password', 'hunter22');
        await pickSecurity('None');

        join();

        await waitFor(() =>
            expect(device.joined).toEqual([{ ssid: 'Hidden', encryptionType: pb.EncryptionType.NONE, password: '' }]),
        );
    });

    test('a network whose security is unknown opens with its name filled in', () => {
        setup(URLS.pages.settings.networkJoin({ ssid: 'Cabin', encryptionType: pb.EncryptionType.UNSPECIFIED }));

        expect(screen.getByLabelText<HTMLInputElement>('Network name (SSID)').value).toBe('Cabin');
    });
});

describe('forgetting a saved network', () => {
    const saved = URLS.pages.settings.networkJoin({ ssid: 'Home', encryptionType: pb.EncryptionType.WPA2 }, true);
    const forget = async () => fireEvent.click(await screen.findByRole('button', { name: 'Forget this network' }));

    test('forgets it once confirmed, then shows the network settings', async () => {
        const device = setup(saved);

        await forget();

        await screen.findByText('at /settings/network');
        expect(device.forgotten).toEqual(['Home']);
    });

    test('keeps it when the forget is declined', async () => {
        const device = setup(saved, undefined, false);

        await forget();

        await waitFor(() => expect(device.confirm).toHaveBeenCalled());
        await new Promise(settled => setTimeout(settled, 0));
        expect([device.forgotten, screen.queryByText('at /settings/network')]).toEqual([[], null]);
    });

    test('a forget the Deck refuses says so and stays on the page', async () => {
        setup(saved, undefined, true, () => {
            throw new ConnectError('The network could not be forgotten.', Code.Internal);
        });

        await forget();

        expect(await screen.findByText(/The network could not be forgotten/)).toBeTruthy();
        expect(screen.queryByText('at /settings/network')).toBeNull();
    });

    test('a network the Deck has not saved offers no forget', () => {
        setup(home);

        expect(screen.queryByRole('button', { name: 'Forget this network' })).toBeNull();
    });
});
