import { useState } from 'react';
import { useIntl } from 'react-intl';
import { Navigate, useNavigate, useSearchParams } from 'react-router';
import { TrashCan } from '@carbon/icons-react';
import { TextInput } from '@carbon/react';
import { Code, ConnectError } from '@connectrpc/connect';

import { Button, InlineNotificationsGroup, PasswordInput, SaveBar, Section } from '@/components';
import { URLS } from '@/constants';
import { wifiConfigurable } from '@/lib/capabilities';
import { useLeaveGuard } from '@/lib/react/hooks';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { useStore } from '@/store';
import { usePageTitles } from '../titles';
import { useForgetWifi } from './forgetWifi';
import { ChoiceField, SettingsPage } from './SettingsPage';

// The device settles a join within two 30-attempt waits, for the station
// then for an address (`ATTEMPTS_TO_GET_IP` in bmc-net-drv's wifi utils),
// one of which took 59 s on a Deck.
//
// No answer by now means it left the network the browser reaches it through.
const WIFI_JOIN_DEADLINE_MS = 150_000;

type Security = (typeof pb.wifiEncryptionTypeOptions)[number];

interface Values {
    ssid: string;
    security: Security;
    password: string;
}

/** The network a join page is for, as the list of networks links to it; `null` for one named by hand. */
function listedNetwork(params: URLSearchParams): null | Values {
    const ssid = params.get('ssid');
    const security = pb.wifiEncryptionTypeOptions.find(x => String(x) === params.get('security'));
    return ssid && security !== undefined ? { ssid, security, password: '' } : null;
}

export default function SettingsNetworkJoin() {
    const capabilities = useStore(x => x.state.hardwareCapabilities);
    const [params] = useSearchParams();
    if (!wifiConfigurable(capabilities)) return <Navigate to={URLS.pages.settings.section('network')} replace />;
    return (
        <JoinForm
            key={params.toString()}
            listed={listedNetwork(params)}
            ssid={params.get('ssid') ?? ''}
            saved={params.get('saved') === '1'}
        />
    );
}

// `ssid` prefills the name of a network whose security the link did not say.
// `saved` offers to forget the listed network, which the Deck remembers.
function JoinForm({ listed, ssid: named, saved }: { listed: null | Values; ssid: string; saved: boolean }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const t = usePageTitles();
    const navigate = useNavigate();
    const back = URLS.pages.settings.section('network');
    const forget = useForgetWifi();

    const [initial] = useState<Values>(listed ?? { ssid: named, security: pb.EncryptionType.WPA2, password: '' });
    const [values, setValues] = useState(initial);
    const [joining, setJoining] = useState(false);
    const [missing, setMissing] = useState<null | 'ssid' | 'password'>(null);
    const [refusal, setRefusal] = useState<string[]>([]);
    const open = values.security === pb.EncryptionType.NONE;
    const guard = useLeaveGuard(values.ssid !== initial.ssid || values.password !== '');

    const change = (next: Partial<Values>) => {
        setValues(current => ({ ...current, ...next }));
        setMissing(null);
        setRefusal([]);
    };

    const join = async () => {
        if (!values.ssid) return setMissing('ssid');
        if (!open && !values.password) return setMissing('password');
        const { ssid } = values;
        setJoining(true);
        try {
            await pb.rpc.net.setWifi(
                // The field hides for an open network, but keeps what was typed before choosing it.
                { ssid, encryptionType: values.security, password: open ? '' : values.password },
                { timeoutMs: WIFI_JOIN_DEADLINE_MS },
            );
            guard.markSaved();
            toast.success(
                <>
                    {formatMessage(
                        {
                            defaultMessage: 'The Deck joined {ssid}.',
                            description: 'Toast once the Deck joined a Wi-Fi network; ssid is the network’s name',
                        },
                        { ssid },
                    )}
                </>,
            );
            void navigate(back);
        } catch ($) {
            // The outcome is unknown, and the page may never hear from the device again.
            if (ConnectError.from($).code === Code.DeadlineExceeded) {
                guard.markSaved();
                toast.show(
                    'warning',
                    <>
                        {formatMessage(
                            {
                                defaultMessage:
                                    'The Deck may have switched to {ssid}. If this page stops responding, connect to {ssid} and open the Deck there.',
                                description:
                                    'Notice after joining a Wi-Fi network got no answer from the Deck; ssid is the name of the network it was asked to join',
                            },
                            { ssid },
                        )}
                    </>,
                    { duration: Number.POSITIVE_INFINITY },
                );
                void navigate(back);
                return;
            }
            setRefusal(
                pb.collectAllErrors(
                    $,
                    formatMessage({
                        defaultMessage: 'The Deck could not join the network.',
                        description: 'Notice when joining a Wi-Fi network failed without a reason of its own',
                    }),
                ),
            );
            setJoining(false);
        }
    };

    return (
        <SettingsPage
            title={
                listed
                    ? formatMessage(
                          {
                              defaultMessage: 'Join {ssid}',
                              description: 'Title of the page joining the Deck to a Wi-Fi network it found',
                          },
                          { ssid: listed.ssid },
                      )
                    : t.settingsNetworkJoin
            }
            parent={{ to: back, title: t.settingsNetwork }}
        >
            <Section>
                {listed ? null : (
                    <>
                        <TextInput
                            id="wifi-ssid"
                            size="lg"
                            labelText={formatMessage({
                                defaultMessage: 'Network name (SSID)',
                                description: 'Label of the field for the name of a Wi-Fi network to join',
                            })}
                            value={values.ssid}
                            disabled={joining}
                            invalid={missing === 'ssid'}
                            invalidText={formatMessage({
                                defaultMessage: 'Enter a network name.',
                                description: 'Error under the Wi-Fi network name field left empty',
                            })}
                            onChange={e => change({ ssid: e.target.value })}
                        />
                        <ChoiceField<Security>
                            id="wifi-security"
                            labelText={formatMessage({ defaultMessage: 'Security' })}
                            items={pb.wifiEncryptionTypeOptions}
                            value={values.security}
                            itemToString={x => pb.wifiEncryptionTypeToString(intl, x) ?? ''}
                            onChange={security => change({ security })}
                        />
                    </>
                )}
                {open ? (
                    <p
                        children={formatMessage({
                            defaultMessage: 'This network is open and needs no password.',
                            description: 'On the page joining a Wi-Fi network that anyone can join',
                        })}
                    />
                ) : (
                    <PasswordInput
                        id="wifi-password"
                        size="lg"
                        autoComplete="off"
                        labelText={formatMessage({ defaultMessage: 'Password' })}
                        value={values.password}
                        disabled={joining}
                        invalid={missing === 'password'}
                        invalidText={formatMessage({
                            defaultMessage: 'Enter the password.',
                            description: 'Error under the Wi-Fi password field left empty',
                        })}
                        onChange={e => change({ password: e.target.value })}
                    />
                )}
            </Section>
            <InlineNotificationsGroup
                items={refusal.map(title => ({ title, lowContrast: true }))}
                kind="error"
                stretch
            />
            {listed && saved ? (
                <Section
                    actions={
                        <Button
                            id="network-forget"
                            kind="danger--tertiary"
                            icon={TrashCan}
                            disabled={joining}
                            onClick={() =>
                                void forget(listed.ssid, false).then(forgotten => {
                                    if (!forgotten) return;
                                    guard.markSaved();
                                    void navigate(back);
                                })
                            }
                            children={formatMessage({
                                defaultMessage: 'Forget this network',
                                description: 'Button dropping a saved Wi-Fi network, after a confirmation',
                            })}
                        />
                    }
                />
            ) : null}
            <SaveBar
                onSave={() => void join()}
                onCancel={() => void navigate(back)}
                saving={joining}
                saveLabel={formatMessage({
                    defaultMessage: 'Join',
                    description: 'Button at the bottom of the page joining the Deck to a Wi-Fi network',
                })}
            />
        </SettingsPage>
    );
}
