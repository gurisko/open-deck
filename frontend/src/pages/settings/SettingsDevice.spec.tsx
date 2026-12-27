import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import { URLS } from '@/constants';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsDevice from './SettingsDevice';

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
});

function setup(answer: boolean, refuse = false) {
    const device = { asked: [] as string[] };
    const run = (what: string) => () => {
        if (refuse) throw new ConnectError(`The Deck refused to ${what}`, Code.FailedPrecondition);
        device.asked.push(what);
        return {};
    };
    registerMocks(pb.services.SystemService, { reboot: run('restart'), factoryReset: run('reset') });
    const { confirm } = renderAt('/settings/device', [{ path: '/settings/device', Component: SettingsDevice }], answer);
    return { device, confirm };
}

describe('the device settings', () => {
    test('restart the Deck once it is confirmed', async () => {
        const { device, confirm } = setup(true);

        fireEvent.click(screen.getByRole('button', { name: 'Restart the Deck' }));

        await waitFor(() => expect(device.asked).toEqual(['restart']));
        expect(confirm).toHaveBeenCalledWith(expect.objectContaining({ title: 'Restart the Deck?' }));
    });

    test('reset the Deck once it is confirmed', async () => {
        const { device, confirm } = setup(true);

        fireEvent.click(screen.getByRole('button', { name: 'Reset to factory settings' }));

        await waitFor(() => expect(device.asked).toEqual(['reset']));
        expect(confirm).toHaveBeenCalledWith(
            expect.objectContaining({ danger: true, title: 'Reset the Deck to factory settings?' }),
        );
    });

    test.each(['Restart the Deck', 'Reset to factory settings'])('%s does nothing when declined', async button => {
        const { device, confirm } = setup(false);

        fireEvent.click(screen.getByRole('button', { name: button }));

        await waitFor(() => expect(confirm).toHaveBeenCalled());
        expect(device.asked).toEqual([]);
    });

    test('a refusal shows the device’s words', async () => {
        const failed = rstest.spyOn(toast, 'error');
        setup(true, true);

        fireEvent.click(screen.getByRole('button', { name: 'Restart the Deck' }));

        await waitFor(() => expect(failed).toHaveBeenCalledWith('The Deck refused to restart'));
    });

    test('download the support archive as a file', () => {
        setup(true);

        const link = screen.getByRole('link', { name: 'Download the support archive' });

        expect([link.getAttribute('href'), link.hasAttribute('download')]).toEqual([URLS.api.supportArchive, true]);
    });

    test('has nothing to save', () => {
        setup(true);

        expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    });
});
