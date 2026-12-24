import { useCallback, useEffect, useState } from 'react';
import { useIntl } from 'react-intl';
import { Navigate } from 'react-router';
import { Add, Renew, TrashCan, Wifi } from '@carbon/icons-react';

import {
    Button,
    Facts,
    InlineNotification,
    LinkList,
    type LinkListItem,
    Section,
    WifiSignalStrength,
} from '@/components';
import { URLS } from '@/constants';
import { networkConfigurable, wifiConfigurable } from '@/lib/capabilities';
import * as pb from '@/proto';
import { useStore } from '@/store';
import { usePageTitles } from '../titles';
import { useForgetWifi } from './forgetWifi';
import { LoadedSettingsPage } from './SettingsPage';

import css from './SettingsNetwork.scss';

interface Loaded {
    info: pb.NetworkInfoResponse;
    // `null` on a Deck without Wi-Fi.
    current: null | pb.WifiNetwork;
    saved: pb.WifiNetwork[];
}

type Scan = { state: 'scanning' } | { state: 'done'; networks: pb.WifiNetwork[] } | { state: 'failed'; reason: string };

export default function SettingsNetwork() {
    const capabilities = useStore(x => x.state.hardwareCapabilities);
    if (!networkConfigurable(capabilities)) return <Navigate to={URLS.pages.settings.index} replace />;
    return <NetworkPage wifi={wifiConfigurable(capabilities)} />;
}

function NetworkPage({ wifi }: { wifi: boolean }) {
    const t = usePageTitles();
    const load = useCallback(
        async (signal: AbortSignal): Promise<Loaded> => {
            const [info, status, saved] = await Promise.all([
                pb.rpc.net.getNetworkInfo({}, { signal }),
                wifi ? pb.rpc.net.getWifiStatus({}, { signal }) : null,
                wifi ? pb.rpc.net.getWifiSavedNetworks({}, { signal }) : null,
            ]);
            return {
                info,
                current: status?.status?.network ?? null,
                saved: saved?.status.flatMap(x => x.network ?? []) ?? [],
            };
        },
        [wifi],
    );
    return (
        <LoadedSettingsPage title={t.settingsNetwork} load={load}>
            {(loaded, reload) => <Network loaded={loaded} wifi={wifi} reload={reload} />}
        </LoadedSettingsPage>
    );
}

function Network({ loaded, wifi, reload }: { loaded: Loaded; wifi: boolean; reload: () => void }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const { info, current } = loaded;

    return (
        <>
            <Section
                title={formatMessage({
                    defaultMessage: 'Status',
                    description: 'Heading above the Deck’s address and name on the network',
                })}
            >
                <Facts
                    items={[
                        {
                            term: formatMessage({
                                defaultMessage: 'IP address',
                                description: 'Label of the Deck’s IPv4 address on the network settings page',
                            }),
                            value: info.ipAddress || pb.notAvailable(intl),
                        },
                        {
                            term: formatMessage({
                                defaultMessage: 'Hostname',
                                description: "Label of the device's hostname in the network status list",
                            }),
                            value: info.hostname || pb.notAvailable(intl),
                        },
                        {
                            term: formatMessage({
                                defaultMessage: 'MAC address',
                                description: 'Label of the Deck’s hardware address on the network settings page',
                            }),
                            value: info.macAddress || pb.notAvailable(intl),
                        },
                    ]}
                />
            </Section>
            {wifi ? <WifiSection current={current} saved={loaded.saved} reload={reload} /> : null}
        </>
    );
}

function WifiSection({
    current,
    saved,
    reload,
}: {
    current: null | pb.WifiNetwork;
    saved: pb.WifiNetwork[];
    reload: () => void;
}) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const forget = useForgetWifi();
    const savedSsids = new Set(saved.map(net => net.ssid));
    const [scan, setScan] = useState<Scan>({ state: 'scanning' });
    const [scans, setScans] = useState(0);
    // biome-ignore lint/correctness/useExhaustiveDependencies: each tap of Scan again bumps `scans` to run the scan anew
    useEffect(() => {
        const controller = new AbortController();
        setScan({ state: 'scanning' });
        pb.rpc.net
            .scanWifi({}, { signal: controller.signal })
            .then(({ networks }) => setScan({ state: 'done', networks }))
            .catch(($: unknown) => {
                if (pb.abort.is($)) return;
                setScan({
                    state: 'failed',
                    reason: pb.collectAllErrorsAsFormattedList(
                        $,
                        formatMessage({
                            defaultMessage: 'The Deck could not scan for Wi-Fi networks.',
                            description: 'Notice when a Wi-Fi scan failed without a reason of its own',
                        }),
                    ),
                });
            });
        return () => controller.abort();
    }, [scans, formatMessage]);

    // Found first, then saved ones out of reach; the Deck's own network shows above the list.
    const byName = new Map<string, pb.WifiNetwork>();
    for (const net of [...(scan.state === 'done' ? scan.networks : []), ...saved]) {
        if (net.ssid && net.ssid !== current?.ssid && !byName.has(net.ssid)) byName.set(net.ssid, net);
    }
    const rows: LinkListItem[] = [...byName.values()].map(net => ({
        to: URLS.pages.settings.networkJoin(net, savedSsids.has(net.ssid)),
        label: net.ssid,
        description:
            net.encryptionType === pb.EncryptionType.NONE
                ? formatMessage({
                      defaultMessage: 'Open, no password',
                      description: 'In the list of Wi-Fi networks: a network anyone can join without a password',
                  })
                : (pb.wifiEncryptionTypeToString(intl, net.encryptionType) ?? undefined),
        // A saved network out of reach has no signal to show.
        ...(net.signalStrength === pb.SignalStrength.UNSPECIFIED
            ? { icon: Wifi }
            : { media: <WifiSignalStrength size={32} state={net.signalStrength} aria-hidden /> }),
    }));
    rows.push({
        to: URLS.pages.settings.networkJoin(),
        label: formatMessage({
            defaultMessage: 'Other network',
            description: 'Last row of the Wi-Fi networks, joining one by typing its name, such as a hidden network',
        }),
        icon: Add,
    });

    return (
        <Section title={formatMessage({ defaultMessage: 'Wi-Fi' })}>
            {current ? (
                <>
                    <Facts
                        items={[
                            {
                                term: formatMessage({
                                    defaultMessage: 'Connected to',
                                    description: 'Label of the Wi-Fi network the Deck is on',
                                }),
                                value: current.ssid,
                            },
                        ]}
                    />
                    <div className={css.forget}>
                        <Button
                            id="network-forget-current"
                            kind="danger--tertiary"
                            icon={TrashCan}
                            onClick={() =>
                                void forget(current.ssid, true).then(forgotten => {
                                    if (forgotten) reload();
                                })
                            }
                            children={formatMessage({
                                defaultMessage: 'Forget this network',
                                description: 'Button dropping a saved Wi-Fi network, after a confirmation',
                            })}
                        />
                    </div>
                </>
            ) : (
                <p
                    children={formatMessage({
                        defaultMessage: 'The Deck is on no Wi-Fi network.',
                        description: 'On the network settings page, in place of the Wi-Fi network the Deck is on',
                    })}
                />
            )}
            {scan.state === 'failed' ? (
                <InlineNotification kind="error" lowContrast stretch hideCloseButton title={scan.reason} />
            ) : null}
            <div className={css.scan}>
                <Button
                    id="network-scan"
                    kind="tertiary"
                    icon={Renew}
                    loading={scan.state === 'scanning'}
                    onClick={() => setScans(n => n + 1)}
                    children={formatMessage({
                        defaultMessage: 'Scan again',
                        description: 'Button looking again for the Wi-Fi networks in reach of the Deck',
                    })}
                />
            </div>
            <LinkList
                label={formatMessage({
                    defaultMessage: 'Wi-Fi networks',
                    description: 'Screen-reader name of the list of Wi-Fi networks the Deck can join',
                })}
                items={rows}
            />
        </Section>
    );
}
