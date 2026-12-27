import { useCallback, useContext, useEffect, useRef, useState } from 'react';
import { useIntl } from 'react-intl';

import AppContext from '@/context';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';

/** Plays a sound on the device until it ends, `stop` is called or the page is left. */
export function useSoundPreview() {
    const { device } = useContext(AppContext);
    const { formatMessage } = useIntl();
    const [playing, setPlaying] = useState(false);
    const running = useRef<null | AbortController>(null);

    const stop = useCallback(() => {
        running.current?.abort();
        running.current = null;
        setPlaying(false);
    }, []);
    useEffect(() => () => running.current?.abort(), []);

    const play = async (sound: pb.SoundInfo) => {
        running.current?.abort();
        const controller = new AbortController();
        running.current = controller;
        setPlaying(true);
        try {
            await device.sound.play(sound, controller.signal);
        } catch ($) {
            if (!controller.signal.aborted) {
                toast.error(
                    pb.collectAllErrorsAsFormattedList(
                        $,
                        formatMessage({
                            defaultMessage: 'The sound could not be played.',
                            description: 'Toast when the device did not play the alarm sound picked to hear it',
                        }),
                    ),
                );
            }
        } finally {
            if (running.current === controller) {
                running.current = null;
                setPlaying(false);
            }
        }
    };

    return { playing, play, stop };
}
