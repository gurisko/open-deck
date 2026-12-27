import * as pb from '@/proto';
import { assertUnreachable } from '@/lib/ts';

export interface UpdateProgress {
    packagePhase: null | pb.PackageUpgradePhase;
    download: null | pb.UpgradeDownloadProgress;
}

/** The progress stream closed before saying the update finished. */
export class UpdateEndedEarly extends Error {}

/**
 * Updates the one widget package `packageName` within the running system.
 * Resolves `up-to-date` when the device found nothing to update.
 */
export async function updateWidget(
    packageName: string,
    signal: AbortSignal,
    onProgress: (progress: UpdateProgress) => void,
): Promise<'updated' | 'up-to-date'> {
    const offer = await pb.rpc.upgrade.checkForUpgrade(
        { scope: pb.UpgradeScope.WIDGETS, updateWidgets: [packageName] },
        { signal },
    );
    if (offer.upgradeId == null) return 'up-to-date';
    await runWidgetUpdate(offer.upgradeId, signal, onProgress);
    return 'updated';
}

/** Runs the widgets-only update a check prepared as `upgradeId`, resolving once it finished. */
export async function runWidgetUpdate(
    upgradeId: string,
    signal: AbortSignal,
    onProgress: (progress: UpdateProgress) => void,
): Promise<void> {
    let progress: UpdateProgress = { packagePhase: null, download: null };
    for await (const { event } of pb.rpc.upgrade.startUpgrade({ upgradeId }, { signal })) {
        switch (event.case) {
            case 'download':
                progress = { ...progress, download: event.value };
                break;
            case 'packagePhase':
                progress = { packagePhase: event.value, download: null };
                break;
            case 'finished':
                return;
            // A widgets-only update never moves the firmware.
            case 'firmwarePhase':
            case undefined:
                continue;
            default:
                return assertUnreachable(event, 'upgrade progress event');
        }
        onProgress(progress);
    }
    throw new UpdateEndedEarly();
}
