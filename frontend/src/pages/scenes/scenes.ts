import { useCallback, useMemo } from 'react';
import { useIntl } from 'react-intl';

import { serial } from '@/lib/async';
import * as fn from '@/lib/display';
import { missingWidgets } from '@/lib/scenes';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';

/** How many widgets the device runs, of how many it can. */
export interface Running {
    count: number;
    max: number;
}

// A limit the device did not send is not a reached one.
export const atCapacity = ({ count, max }: Running): boolean => max > 0 && count >= max;

/** The sizes a widget can take beside others, smallest first. */
export const SIZES_BESIDE_OTHERS: fn.Size[] = [pb.WidgetSize.SMALL, pb.WidgetSize.MEDIUM, pb.WidgetSize.LARGE];

/**
 * The catalog's listings of the widgets `scenes` show but the Deck lacks, by uid,
 * so a page can name them; none when nothing is missing or the catalog cannot be read.
 */
export async function loadMissingListings(
    scenes: pb.Scene[],
    installedName: (uid: string) => string | undefined,
    signal: AbortSignal,
): Promise<Map<string, pb.InstallableWidget>> {
    const missing = missingWidgets(scenes, installedName);
    if (!missing.length) return new Map();
    const { widgets } = await pb.rpc.upgrade
        .getInstallableWidgets({}, { signal })
        .catch(() => pb.create(pb.GetInstallableWidgetsResponseSchema));
    return new Map(widgets.filter(w => missing.includes(w.uid)).map(w => [w.uid, w]));
}

export type SceneWrite = <T>(call: (options: { timeoutMs: number }) => Promise<T>) => Promise<T>;

/**
 * Runs a page's scene writes one after another, so none overtakes another still in flight,
 * each giving up after `fn.SCENE_WRITE_TIMEOUT_MS` with a message the page can show.
 */
export function useSceneWrites(): SceneWrite {
    const intl = useIntl();
    const queue = useMemo(() => serial(), []);
    return useCallback(
        call =>
            queue(async () => {
                try {
                    return await call({ timeoutMs: fn.SCENE_WRITE_TIMEOUT_MS });
                } catch ($) {
                    throw fn.explainTimeout(intl, $);
                }
            }),
        [queue, intl],
    );
}

/**
 * Turns a scene on or off through `write`, toasting why when the device refuses.
 * Resolves whether the device took it.
 */
export function useSceneSwitch(write: SceneWrite): (scene: pb.Scene, enabled: boolean) => Promise<boolean> {
    const intl = useIntl();
    return useCallback(
        async (scene, enabled) => {
            try {
                // The device takes the whole scene, so its own time on screen goes along unchanged.
                await write(options =>
                    pb.rpc.scenes.updateScene(
                        { id: scene.id, enabled, cycleDurationSec: scene.cycleDurationSec },
                        options,
                    ),
                );
                return true;
            } catch ($) {
                toast.error(
                    fn.runningWidgetLimitErrorMessage(intl, $) ??
                        pb.collectAllErrorsAsFormattedList(
                            $,
                            intl.formatMessage({
                                defaultMessage: 'The scene could not be turned on or off.',
                                description:
                                    'Toast when the device refused to turn a scene, a screen of widgets, on or off',
                            }),
                        ),
                );
                return false;
            }
        },
        [write, intl],
    );
}
