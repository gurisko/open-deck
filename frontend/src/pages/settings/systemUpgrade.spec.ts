import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { waitFor } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import type { ServiceMocks } from '@/lib/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { registerMocks } from '../widgets/widgets.fixture';
import { type RunView, runSystemUpgrade, UpgradeEndedEarly } from './systemUpgrade';

afterEach(() => {
    mocks.clear();
});

type Progress = pb.UpgradeProgress;
const pkgPhase = (value: pb.PackageUpgradePhase): Progress => ({ event: { case: 'packagePhase', value } }) as Progress;
const fwPhase = (value: pb.FirmwareUpgradePhase): Progress => ({ event: { case: 'firmwarePhase', value } }) as Progress;
const finished: Progress = { event: { case: 'finished', value: {} } } as Progress;

const packageOffer = pb.create(pb.CheckForUpgradeResponseSchema, {
    upgradeId: 'u1',
    disruption: pb.UpgradeDisruption.APP_RESTART,
    packages: {},
});
const firmwareOffer = pb.create(pb.CheckForUpgradeResponseSchema, {
    upgradeId: 'u1',
    disruption: pb.UpgradeDisruption.REBOOT,
    firmware: { version: '26.07' },
});

// Long enough that a restart a test expects lands inside it however loaded the run;
// a test that waits a window out shortens it.
const timings = { pollMs: 1, restartTimeoutMs: 5_000, packageReconcileMs: 5_000 };
const ELAPSED_MS = 30;

/** A device whose server instance changes after `restartAfter` reads, never when `null`. */
function device(stream: () => AsyncGenerator<Progress>, restartAfter: null | number = null) {
    let reads = 0;
    registerMocks(pb.services.UpgradeService, {
        startUpgrade: stream as ServiceMocks<typeof pb.services.UpgradeService>['startUpgrade'],
    });
    registerMocks(pb.services.MetadataService, {
        getServerInstance: () => {
            reads += 1;
            const restarted = restartAfter !== null && reads > restartAfter;
            return pb.create(pb.GetServerInstanceResponseSchema, { serverInstanceId: restarted ? 'after' : 'before' });
        },
    });
}

function run(
    offer: pb.CheckForUpgradeResponse,
    signal = new AbortController().signal,
    windows: Partial<typeof timings> = {},
) {
    const views: RunView[] = [];
    const reload = rstest.fn();
    const outcome = runSystemUpgrade(offer, signal, view => views.push(view), { ...timings, ...windows, reload });
    return { views, reload, outcome };
}

describe('a system upgrade', () => {
    test('a failure after activating surfaces as a failure, not a restart', async () => {
        device(async function* () {
            yield pkgPhase(pb.PackageUpgradePhase.ACTIVATING);
            throw new ConnectError('activation failed', Code.Internal);
        });

        const { views, outcome } = run(packageOffer);

        await expect(outcome).rejects.toThrow('activation failed');
        expect(views.some(v => v.kind === 'restarting')).toBe(false);
    });

    test('packages that finish without a restart settle once the window has passed', async () => {
        device(async function* () {
            yield pkgPhase(pb.PackageUpgradePhase.ACTIVATING);
            yield finished;
        });

        const { views, reload, outcome } = run(packageOffer, undefined, { packageReconcileMs: ELAPSED_MS });

        expect([await outcome, reload.mock.calls.length]).toEqual(['packages-updated', 0]);
        expect(views.at(-1)).toMatchObject({ kind: 'upgrading', progress: { finalizing: true } });
    });

    test('packages that restart the server reload the page', async () => {
        device(async function* () {
            yield finished;
        }, 1);

        const { reload, outcome } = run(packageOffer);

        expect([await outcome, reload.mock.calls.length]).toEqual(['reloading', 1]);
    });

    test('firmware applied shows the restart, and reloads once the Deck is back', async () => {
        device(async function* () {
            yield fwPhase(pb.FirmwareUpgradePhase.APPLYING);
        }, 3);

        const { views, reload, outcome } = run(firmwareOffer);

        expect([await outcome, reload.mock.calls.length]).toEqual(['reloading', 1]);
        expect(views.at(-1)).toMatchObject({ kind: 'restarting', disruption: pb.UpgradeDisruption.REBOOT });
    });

    test('a connection the reboot cuts after applying is no failure', async () => {
        device(async function* () {
            yield fwPhase(pb.FirmwareUpgradePhase.APPLYING);
            throw new ConnectError('Failed to fetch', Code.Unknown);
        }, 3);

        const { outcome } = run(firmwareOffer);

        expect(await outcome).toBe('reloading');
    });

    test('a Deck that does not come back is reported as such', async () => {
        device(async function* () {
            yield fwPhase(pb.FirmwareUpgradePhase.APPLYING);
        });

        const { outcome } = run(firmwareOffer, undefined, { restartTimeoutMs: ELAPSED_MS });

        expect(await outcome).toBe('did-not-return');
    });

    test('a stream that ends before finishing is a failure', async () => {
        device(async function* () {
            yield pkgPhase(pb.PackageUpgradePhase.BUILDING);
        });

        const { outcome } = run(packageOffer);

        await expect(outcome).rejects.toBeInstanceOf(UpgradeEndedEarly);
    });

    test('an abort while waiting for the restart stops quietly', async () => {
        device(async function* () {
            yield fwPhase(pb.FirmwareUpgradePhase.APPLYING);
        });
        const controller = new AbortController();

        const { views, outcome } = run(firmwareOffer, controller.signal);
        await waitFor(() => expect(views.some(v => v.kind === 'restarting')).toBe(true));
        controller.abort();

        expect(await outcome).toBe('aborted');
    });
});
