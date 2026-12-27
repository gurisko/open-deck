import { delay } from '@/lib/async';
import { getTimestamp } from '@/lib/time';
import { assertUnreachable } from '@/lib/ts';
import * as pb from '@/proto';
import type { UpgradeShape, UpgradeStepperProps } from './UpgradeStepper';

/** What a running system upgrade shows. */
export type RunView =
    | { kind: 'upgrading'; progress: UpgradeStepperProps }
    | { kind: 'restarting'; disruption: pb.UpgradeDisruption; startTime: number };

/**
 * How a run that did not fail ended: `reloading` once the restarted Deck is back,
 * `did-not-return` when a reboot outlasted its wait.
 */
export type RunOutcome = 'packages-updated' | 'reloading' | 'did-not-return' | 'aborted';

/** The progress stream closed before the upgrade finished or the Deck rebooted. */
export class UpgradeEndedEarly extends Error {}

export interface RunOptions {
    // A restart shows as a new server instance id, which a fast restart cannot outrun as it can a ping.
    pollMs: number;
    // Generous, so a slow but successful reboot is never reported as a failure.
    restartTimeoutMs: number;
    // How long a finished package run is watched for a service restart before it counts as settled.
    packageReconcileMs: number;
    reload(): void;
}

const DEFAULT_OPTIONS: RunOptions = {
    pollMs: 500,
    restartTimeoutMs: 5 * 60 * 1_000,
    packageReconcileMs: 10 * 1_000,
    reload: () => window.location.reload(),
};

// Exhaustive, so a new phase forces a decision on whether the reboot follows it.
function isTerminalFirmwarePhase(phase: pb.FirmwareUpgradePhase): boolean {
    switch (phase) {
        case pb.FirmwareUpgradePhase.APPLYING:
            return true;
        case pb.FirmwareUpgradePhase.UNSPECIFIED:
        case pb.FirmwareUpgradePhase.DOWNLOADING:
        case pb.FirmwareUpgradePhase.VERIFYING:
            return false;
        default:
            return assertUnreachable(phase, 'firmware upgrade phase');
    }
}

/**
 * Runs the upgrade `offer` prepared, showing its progress through `show`.
 * Firmware ends in a reboot after APPLYING with no `finished`, so a stream that closes or breaks then is its success;
 * packages end in `finished`, after which the server may still restart.
 * Rejects with the device's refusal or with `UpgradeEndedEarly`.
 */
export async function runSystemUpgrade(
    offer: pb.CheckForUpgradeResponse,
    signal: AbortSignal,
    show: (view: RunView) => void,
    options: Partial<RunOptions> = {},
): Promise<RunOutcome> {
    const { pollMs, restartTimeoutMs, packageReconcileMs, reload } = { ...DEFAULT_OPTIONS, ...options };
    if (offer.upgradeId == null) throw new Error('BUG: an upgrade runs only from an offer with an id');

    const shape: UpgradeShape =
        offer.firmware != null && offer.packages != null ? 'combined' : offer.firmware != null ? 'firmware' : 'package';
    const startTime = getTimestamp();
    let firmwareRebooting = false;
    let download: null | pb.UpgradeDownloadProgress = null;
    let firmwarePhase: null | pb.FirmwareUpgradePhase = null;
    let packagePhase: null | pb.PackageUpgradePhase = null;
    const progress = (finalizing = false) =>
        show({
            kind: 'upgrading',
            progress: { shape, firmwarePhase, packagePhase, download, startTime, finalizing },
        });

    // `null` when unreachable, which leaves a restart undetectable.
    const instanceId = async (): Promise<null | string> => {
        try {
            return (await pb.rpc.meta.getServerInstance({}, { signal })).serverInstanceId;
        } catch ($) {
            if (pb.abort.is($)) throw $;
            return null;
        }
    };
    const baseline = await instanceId();

    // Errors while the Deck restarts are expected, so they only mean another poll.
    const awaitRestart = async (timeoutMs: number): Promise<'restarted' | 'settled' | 'aborted'> => {
        const deadline = Date.now() + timeoutMs;
        while (!signal.aborted && Date.now() < deadline) {
            try {
                const { serverInstanceId } = await pb.rpc.meta.getServerInstance({}, { signal });
                if (baseline != null && serverInstanceId !== baseline) return 'restarted';
            } catch ($) {
                if (pb.abort.is($)) return 'aborted';
            }
            await delay(pollMs);
        }
        return signal.aborted ? 'aborted' : 'settled';
    };

    const afterReboot = async (): Promise<RunOutcome> => {
        show({ kind: 'restarting', disruption: offer.disruption, startTime: getTimestamp() });
        const outcome = await awaitRestart(restartTimeoutMs);
        if (outcome === 'restarted') reload();
        return outcome === 'restarted' ? 'reloading' : outcome === 'settled' ? 'did-not-return' : 'aborted';
    };

    try {
        for await (const { event } of pb.rpc.upgrade.startUpgrade({ upgradeId: offer.upgradeId }, { signal })) {
            switch (event.case) {
                case 'download':
                    download = event.value;
                    progress();
                    break;
                case 'firmwarePhase':
                    firmwareRebooting ||= isTerminalFirmwarePhase(event.value);
                    firmwarePhase = event.value;
                    download = null;
                    progress();
                    break;
                case 'packagePhase':
                    // ACTIVATING precedes the activation, which can still fail.
                    packagePhase = event.value;
                    download = null;
                    progress();
                    break;
                case 'finished': {
                    progress(true);
                    const outcome = await awaitRestart(packageReconcileMs);
                    if (outcome === 'restarted') reload();
                    return outcome === 'restarted'
                        ? 'reloading'
                        : outcome === 'settled'
                          ? 'packages-updated'
                          : 'aborted';
                }
                case undefined:
                    break;
                default:
                    assertUnreachable(event, 'upgrade progress event');
            }
        }
    } catch ($) {
        if (firmwareRebooting && !pb.abort.is($)) return afterReboot();
        throw $;
    }
    if (firmwareRebooting) return afterReboot();
    throw new UpgradeEndedEarly();
}
