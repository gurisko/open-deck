import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import { URLS } from '@/constants';
import { deckCapabilities } from '@/lib/capabilities.fixture';
import { toast } from '@/lib/toast';
import type { ServiceMocks } from '@/lib/proto';
import type { Capabilities } from '@/lib/system';
import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { Landed, registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsNetwork from './SettingsNetwork';

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    store.setHardwareCapabilities(null);
});

const net = (ssid: string, encryptionType: pb.EncryptionType, signalStrength = pb.SignalStrength.STRONG) =>
    pb.create(pb.WifiNetworkSchema, { ssid, encryptionType, signalStrength });

function setup(
    methods: Partial<ServiceMocks<typeof pb.NetworkService>> = {},
    capabilities: Capabilities = deckCapabilities(),
) {
    store.setHardwareCapabilities(capabilities);
    const device = { scans: 0, forgotten: [] as string[] };
    registerMocks(pb.NetworkService, {
        getNetworkInfo: () =>
            pb.create(pb.NetworkInfoResponseSchema, {
                ipAddress: '192.168.1.20',
                hostname: 'deck',
                macAddress: '00:11:22:33:44:55',
            }),
        getWifiStatus: () => pb.create(pb.WifiStatusResponseSchema, { status: { network: net('Office', 4) } }),
        getWifiSavedNetworks: () =>
            pb.create(pb.WifiSavedNetworksResponseSchema, {
                status: [{ network: net('Cabin', pb.EncryptionType.WPA2, pb.SignalStrength.UNSPECIFIED) }],
            }),
        forgetWifi: ({ req }) => {
            device.forgotten.push(req.ssid);
            return {};
        },
        scanWifi: () => {
            device.scans += 1;
            return pb.create(pb.ScanWifiResponseSchema, {
                networks: [net('Office', 4), net('Home', pb.EncryptionType.WPA2), net('Cafe', pb.EncryptionType.NONE)],
            });
        },
        ...methods,
    });
    renderAt('/settings/network', [
        { path: '/settings/network', Component: SettingsNetwork },
        { path: '*', Component: Landed },
    ]);
    return device;
}

const networks = () => within(screen.getByRole('list', { name: 'Wi-Fi networks' }));

describe('the network settings', () => {
    test('show the Deck’s address, name and hardware address', async () => {
        setup();

        await screen.findByText('192.168.1.20');

        expect(screen.getAllByRole('definition').map(d => d.textContent)).toEqual(
            expect.arrayContaining(['192.168.1.20', 'deck', '00:11:22:33:44:55']),
        );
    });

    test('show the network the Deck is on', async () => {
        setup();

        expect(await screen.findByText('Office')).toBeTruthy();
    });

    test('list the networks found and saved, each leading to its join page', async () => {
        setup();

        const home = await screen.findByRole('link', { name: 'Home' });

        expect([
            home.getAttribute('href'),
            networks()
                .getAllByRole('link')
                .map(link => link.getAttribute('aria-label')),
        ]).toEqual([
            URLS.pages.settings.networkJoin({ ssid: 'Home', encryptionType: pb.EncryptionType.WPA2 }),
            ['Home', 'Cafe', 'Cabin', 'Other network'],
        ]);
    });

    test('lead a saved network to a join page that can forget it', async () => {
        setup();

        const cabin = await screen.findByRole('link', { name: 'Cabin' });

        expect(cabin.getAttribute('href')).toBe(
            URLS.pages.settings.networkJoin({ ssid: 'Cabin', encryptionType: pb.EncryptionType.WPA2 }, true),
        );
    });

    test('forget the network the Deck is on once confirmed', async () => {
        const device = setup();

        fireEvent.click(await screen.findByRole('button', { name: 'Forget this network' }));

        await waitFor(() => expect(device.forgotten).toEqual(['Office']));
    });

    test('say the Deck left when forgetting its network cuts the page off', async () => {
        const shown = rstest.spyOn(toast, 'show');
        setup({
            forgetWifi: () => {
                throw proto.lostConnection();
            },
        });

        fireEvent.click(await screen.findByRole('button', { name: 'Forget this network' }));

        await waitFor(() => expect(shown).toHaveBeenCalledWith('warning', expect.anything(), expect.anything()));
    });

    test('show a refusal to forget its network rather than say it left', async () => {
        const [shown, failed] = [rstest.spyOn(toast, 'show'), rstest.spyOn(toast, 'error')];
        setup({
            forgetWifi: () => {
                throw new ConnectError('The network could not be forgotten.', Code.Internal);
            },
        });

        fireEvent.click(await screen.findByRole('button', { name: 'Forget this network' }));

        await waitFor(() => expect(failed).toHaveBeenCalled());
        expect(shown).not.toHaveBeenCalled();
    });

    test('say which networks are open', async () => {
        setup();

        expect((await screen.findByRole('link', { name: 'Cafe' })).textContent).toContain('Open');
    });

    test('lead to joining a network by its name', async () => {
        setup();

        const other = await screen.findByRole('link', { name: 'Other network' });

        expect(other.getAttribute('href')).toBe(URLS.pages.settings.networkJoin());
    });

    test('scan again when asked', async () => {
        const device = setup();
        await screen.findByRole('link', { name: 'Home' });

        fireEvent.click(screen.getByRole('button', { name: 'Scan again' }));

        await waitFor(() => expect(device.scans).toBe(2));
    });

    // A long list would push it out of sight on a phone, and with it the sign that a scan runs.
    test('offer the scan above the networks', async () => {
        setup();
        await screen.findByRole('link', { name: 'Home' });

        const scan = screen.getByRole('button', { name: 'Scan again' });
        const list = screen.getByRole('list', { name: 'Wi-Fi networks' });

        expect(scan.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    });

    test('a scan that fails says why, and still lists the saved networks', async () => {
        setup({
            scanWifi: () => {
                throw new ConnectError('The radio is off.', Code.Unavailable);
            },
        });

        expect(await screen.findByText('The radio is off.')).toBeTruthy();
        expect(networks().getByRole('link', { name: 'Cabin' })).toBeTruthy();
    });

    test('a scan that loses the Deck says so in the page’s words', async () => {
        setup({
            scanWifi: () => {
                throw proto.lostConnection();
            },
        });

        expect(await screen.findByText('The Deck could not scan for Wi-Fi networks.')).toBeTruthy();
    });

    test('a Deck without Wi-Fi shows no networks', async () => {
        setup({}, deckCapabilities({ wifiSupported: false, ethernetSupported: true }));

        await screen.findByText('192.168.1.20');

        expect(screen.queryByRole('list', { name: 'Wi-Fi networks' })).toBeNull();
    });

    test('a Deck without a network to set sends the visitor back to the settings', async () => {
        setup({}, deckCapabilities({ wifiSupported: false, ethernetSupported: false }));

        expect(await screen.findByText('at /settings')).toBeTruthy();
    });

    test('a load that loses the device says so', async () => {
        setup({
            getNetworkInfo: () => {
                throw proto.lostConnection();
            },
        });

        expect(await screen.findByText('The settings could not be loaded')).toBeTruthy();
    });
});
