import { useCallback, useContext } from 'react';
import { useIntl } from 'react-intl';

import AppContext from '@/context';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';

/**
 * Forgets a saved Wi-Fi network once the user confirms; resolves to whether the Deck dropped it.
 * `connected` says the Deck is on it, which can cut off the page reaching the Deck through it.
 */
export function useForgetWifi(): (ssid: string, connected: boolean) => Promise<boolean> {
    const { formatMessage } = useIntl();
    const { confirm } = useContext(AppContext);
    return useCallback(
        async (ssid, connected) => {
            const sure = await confirm({
                size: 'sm',
                danger: true,
                title: formatMessage(
                    {
                        defaultMessage: 'Forget {network}?',
                        description:
                            'Asked before the network settings drop a saved Wi-Fi network, the question; network is its name',
                    },
                    { network: ssid },
                ),
                message: connected
                    ? formatMessage({
                          defaultMessage:
                              'The Deck will leave this network and join another saved one in range, or else ask for a network on its screen. This page may stop responding until you reach the Deck on its new network.',
                          description:
                              'Asked before the network settings drop the saved Wi-Fi network the Deck is on, under the question',
                      })
                    : formatMessage({
                          defaultMessage: 'The Deck will no longer join this network on its own.',
                          description:
                              'Asked before the network settings drop a saved Wi-Fi network the Deck is not on, under the question',
                      }),
                confirmLabel: formatMessage({
                    defaultMessage: 'Forget',
                    description:
                        'Asked before the network settings drop a saved Wi-Fi network, the button that drops it',
                }),
            });
            if (!sure) return false;

            const leftNetwork = () =>
                toast.show(
                    'warning',
                    formatMessage({
                        defaultMessage:
                            'The Deck left this network. If this page stops responding, find the Deck on its screen.',
                        description: 'Notice after the network settings forgot the Wi-Fi network the Deck was on',
                    }),
                    { duration: Number.POSITIVE_INFINITY },
                );
            try {
                await pb.rpc.net.forgetWifi({ ssid });
            } catch ($) {
                // Leaving the network this page reaches the Deck through can cut the answer off.
                if (connected && pb.isConnectionLost($)) {
                    leftNetwork();
                    return true;
                }
                toast.error(
                    pb.collectAllErrorsAsFormattedList(
                        $,
                        formatMessage({
                            defaultMessage: 'Failed to forget the Wi-Fi network!',
                            description: 'Error when the Deck did not drop a saved Wi-Fi network',
                        }),
                    ),
                );
                return false;
            }
            if (connected) leftNetwork();
            return true;
        },
        [confirm, formatMessage],
    );
}
