import { useCallback, useMemo } from 'react';
import { useIntl } from 'react-intl';

import { serial } from '@/lib/async';
import * as fn from '@/lib/display';

/** How many widgets the device runs, of how many it can. */
export interface Running {
    count: number;
    max: number;
}

// A limit the device did not send is not a reached one.
export const atCapacity = ({ count, max }: Running): boolean => max > 0 && count >= max;

type SceneWrite = <T>(call: (options: { timeoutMs: number }) => Promise<T>) => Promise<T>;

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
