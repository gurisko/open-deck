import { useCallback, useEffect, useRef, useState } from 'react';
import { useIntl } from 'react-intl';

import { delay } from '@/lib/async';
import * as fn from '@/lib/display';
import * as pb from '@/proto';

// The device notices a closed preview only some time after the stream is aborted.
const PREVIEW_RELEASE_MS = 600;

export interface ScenePreview {
    // Why the device screen no longer shows the scene, once it stops.
    lost: null | string;
    // Ends the preview, resolving once the device has let the scene go.
    stop(): Promise<void>;
}

/** Keeps `sceneId` on the device screen while the page is open. */
export function useScenePreview(sceneId: string): ScenePreview {
    const intl = useIntl();
    const [lost, setLost] = useState<null | string>(null);
    const running = useRef<AbortController>(null);
    useEffect(() => {
        const controller = new AbortController();
        running.current = controller;
        void (async () => {
            try {
                for await (const _ of pb.rpc.scenes.previewScene({ value: sceneId }, { signal: controller.signal })) {
                    setLost(null);
                }
            } catch ($) {
                if (pb.abort.is($)) return;
                setLost(
                    fn.runningWidgetLimitErrorMessage(intl, $) ??
                        intl.formatMessage({
                            defaultMessage: 'The Deck stopped showing the preview. Saving still works.',
                            description:
                                'Notice on a widget’s settings page when the device screen no longer shows the scene being edited',
                        }),
                );
            }
        })();
        return () => controller.abort();
    }, [sceneId, intl]);
    const stop = useCallback(async () => {
        running.current?.abort();
        await delay(PREVIEW_RELEASE_MS);
    }, []);
    return { lost, stop };
}
