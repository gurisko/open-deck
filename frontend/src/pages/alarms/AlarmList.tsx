import { useEffect, useState } from 'react';
import { useIntl } from 'react-intl';
import { Add, Alarm } from '@carbon/icons-react';

import { Button, Empty, LinkList, LinkRowControl, LoadError, Loading, Page, Toggle } from '@/components';
import { URLS } from '@/constants';
import { joinFacts } from '@/lib/format';
import { useLoad } from '@/lib/react/hooks';
import { timeOfDayLabel } from '@/lib/time';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { store, useStore } from '@/store';
import { usePageTitles } from '../titles';
import { AlarmsCapabilityGate } from './gate';

async function loadAlarms(signal: AbortSignal): Promise<pb.Alarm[]> {
    const [{ alarms }] = await Promise.all([
        pb.rpc.alarm.listAlarms({}, { signal }),
        // The times are written on the device's 12 or 24-hour clock, which may have changed since sign-in.
        store.readGeneralSettings(),
    ]);
    // `HH:MM` on the 24-hour clock, which sorts as text.
    return [...alarms].sort((a, b) => a.time.localeCompare(b.time) || a.name.localeCompare(b.name));
}

export default function AlarmList() {
    const capabilities = useStore(x => x.state.hardwareCapabilities);
    return <AlarmsCapabilityGate capabilities={capabilities} children={<AlarmsPage />} />;
}

function AlarmsPage() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const loaded = useLoad(loadAlarms);

    return (
        <Page
            title={t.alarms}
            narrow
            actions={
                <Button
                    id="alarms-add"
                    icon={Add}
                    to={URLS.pages.alarms.new}
                    children={formatMessage({
                        defaultMessage: 'Add an alarm',
                        description: 'Button at the top of the alarms, opening the page that adds one',
                    })}
                />
            }
        >
            {loaded.state === 'loading' ? <Loading active /> : null}
            {loaded.state === 'failed' ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The alarms could not be loaded',
                        description: 'Notice in place of the alarms when the device did not list them',
                    })}
                    error={loaded.error}
                    onRetry={loaded.reload}
                />
            ) : null}
            {loaded.state === 'done' ? <Alarms loaded={loaded.data} /> : null}
        </Page>
    );
}

function Alarms({ loaded }: { loaded: pb.Alarm[] }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const formats = useStore(x => x.formats);
    const [alarms, setAlarms] = useState(loaded);
    useEffect(() => setAlarms(loaded), [loaded]);

    const turn = async (id: string, enabled: boolean) => {
        const setEnabled = (value: boolean) =>
            setAlarms(current => current.map(a => (a.id === id ? { ...a, enabled: value } : a)));
        setEnabled(enabled);
        try {
            await pb.rpc.alarm.setAlarmEnabled({ id, enabled });
        } catch ($) {
            setEnabled(!enabled);
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The alarm could not be turned on or off.',
                        description: 'Toast when the device refused to turn an alarm on or off, or did not answer',
                    }),
                ),
            );
        }
    };

    if (!alarms.length) {
        return (
            <Empty
                icon={Alarm}
                iconSize={32}
                title={formatMessage({
                    defaultMessage: 'No alarms yet',
                    description: 'Shown in place of the alarms when there are none',
                })}
            />
        );
    }

    return (
        <LinkList
            label={formatMessage({
                defaultMessage: 'Alarms',
                description: 'Screen-reader name of the list of alarms',
            })}
            items={alarms.map(alarm => {
                const time = timeOfDayLabel(alarm.time, formats.language, formats.time);
                const repeat =
                    pb.weekdayListToString(intl, alarm.repeat, formats.firstDay) ||
                    formatMessage({
                        defaultMessage: 'Once',
                        description: 'In the list of alarms: this alarm repeats on no day and rings only once',
                    });
                return {
                    to: URLS.pages.alarms.detail(alarm.id),
                    label: time,
                    description: joinFacts(
                        formatMessage,
                        [repeat, alarm.name, alarm.sound?.name ?? ''].filter(Boolean),
                    ),
                    icon: Alarm,
                    end: (
                        <LinkRowControl>
                            <Toggle
                                id={`alarm-on-${alarm.id}`}
                                size="sm"
                                hideLabel
                                labelText={formatMessage(
                                    {
                                        defaultMessage: 'Alarm at {time}',
                                        description:
                                            "Screen-reader name of an alarm's on/off switch in the alarm list; time is the alarm's time, such as 10:15 PM",
                                    },
                                    { time },
                                )}
                                toggled={alarm.enabled}
                                onToggle={enabled => void turn(alarm.id, enabled)}
                            />
                        </LinkRowControl>
                    ),
                };
            })}
        />
    );
}
