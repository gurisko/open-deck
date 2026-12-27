import { useCallback, useContext, useState } from 'react';
import { useIntl } from 'react-intl';
import { Link, useNavigate, useParams } from 'react-router';
import { Play, Stop, TrashCan } from '@carbon/icons-react';
import { TextInput } from '@carbon/react';
import { isEqual } from 'es-toolkit';

import {
    Button,
    Dropdown,
    InlineNotification,
    InlineNotificationsGroup,
    LoadError,
    Loading,
    Page,
    SaveBar,
    Section,
    TimeOfDayField,
    Toggle,
    ToggleChips,
} from '@/components';
import { URLS } from '@/constants';
import AppContext from '@/context';
import { useLeaveGuard, useLoad } from '@/lib/react/hooks';
import { timeOfDayLabel } from '@/lib/time';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { store, useStore } from '@/store';
import { usePageTitles } from '../titles';
import { AlarmsCapabilityGate } from './gate';
import { useSoundPreview } from './sound';

import css from './AlarmEdit.scss';

interface Values {
    time: string;
    name: string;
    repeat: pb.Weekday[];
    soundId: string;
    snooze: boolean;
    snoozeLimit: pb.SnoozeLimit;
    snoozeDuration: pb.SnoozeDuration;
}

// The fields that show the device's refusal under themselves; any other shows above the Save bar.
const FIELDS_WITH_ERRORS = ['time', 'name', 'soundId'] satisfies Array<keyof pb.SetAlarmRequest>;
type Refusal = pb.FormErrors<pb.SetAlarmRequest>;

interface Loaded {
    // `null` for a new alarm.
    alarm: null | pb.Alarm;
    initial: Values;
    sounds: pb.SoundInfo[];
}

type Outcome = { kind: 'found'; data: Loaded } | { kind: 'missing' };

function valuesOf(alarm: Pick<pb.Alarm, 'time' | 'name' | 'repeat' | 'snoozeOptions'>, soundId: string): Values {
    const snooze = alarm.snoozeOptions?.kind.case === 'snooze' ? alarm.snoozeOptions.kind.value : null;
    return {
        time: alarm.time,
        name: alarm.name,
        repeat: alarm.repeat,
        soundId,
        snooze: !!snooze,
        snoozeLimit: snooze?.limit || pb.SnoozeLimit.SNOOZE_LIMIT_FOREVER,
        snoozeDuration: snooze?.duration || pb.SnoozeDuration.SNOOZE_DURATION_5_MINUTES,
    };
}

function snoozeOptions(values: Values): pb.SnoozeOptionsWrapper {
    return pb.create(pb.SnoozeOptionsWrapperSchema, {
        kind: values.snooze
            ? { case: 'snooze', value: { limit: values.snoozeLimit, duration: values.snoozeDuration } }
            : { case: 'off', value: {} },
    });
}

async function loadAlarm(id: null | string, signal: AbortSignal): Promise<Outcome> {
    const [{ alarms }, { sounds }, defaults] = await Promise.all([
        pb.rpc.alarm.listAlarms({}, { signal }),
        pb.rpc.config.listSounds({}, { signal }),
        id === null ? pb.rpc.alarm.getAlarmInfo({}, { signal }) : null,
        // The time is picked on the device's 12 or 24-hour clock, which may have changed since sign-in.
        store.readGeneralSettings(),
    ]);
    if (id === null) {
        const initial = valuesOf(defaults ?? pb.create(pb.AlarmInfoResponseSchema), defaults?.soundId ?? '');
        return { kind: 'found', data: { alarm: null, initial, sounds } };
    }
    const alarm = alarms.find(a => a.id === id);
    if (!alarm) return { kind: 'missing' };
    return { kind: 'found', data: { alarm, initial: valuesOf(alarm, alarm.sound?.id ?? ''), sounds } };
}

export default function AlarmEdit() {
    const capabilities = useStore(x => x.state.hardwareCapabilities);
    return <AlarmsCapabilityGate capabilities={capabilities} children={<AlarmPage />} />;
}

function AlarmPage() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const { id = null } = useParams();
    const load = useCallback((signal: AbortSignal) => loadAlarm(id, signal), [id]);
    const loaded = useLoad(load);

    if (loaded.state === 'done' && loaded.data.kind === 'found') {
        return <AlarmForm key={id ?? 'new'} loaded={loaded.data.data} />;
    }
    if (loaded.state === 'loading') return <Loading active />;

    return (
        <Page
            title={id === null ? t.alarmNew : t.alarm}
            parent={{ to: URLS.pages.alarms.list, title: t.alarms }}
            narrow
        >
            {loaded.state === 'failed' ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The alarm could not be loaded',
                        description: 'Notice in place of an alarm’s settings when the device did not answer',
                    })}
                    error={loaded.error}
                    onRetry={loaded.reload}
                />
            ) : (
                <AlarmMissing />
            )}
        </Page>
    );
}

function AlarmMissing() {
    const { formatMessage } = useIntl();
    return (
        <InlineNotification
            kind="info"
            lowContrast
            stretch
            hideCloseButton
            title={formatMessage({
                defaultMessage: 'This alarm no longer exists',
                description: 'Notice on the page of an alarm that was deleted',
            })}
            children={
                <Link
                    to={URLS.pages.alarms.list}
                    children={formatMessage({
                        defaultMessage: 'See all alarms',
                        description: 'Link under the notice that an alarm no longer exists, to the list of alarms',
                    })}
                />
            }
        />
    );
}

function AlarmForm({ loaded }: { loaded: Loaded }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const t = usePageTitles();
    const navigate = useNavigate();
    const { confirm } = useContext(AppContext);
    const formats = useStore(x => x.formats);
    const preview = useSoundPreview();
    const { alarm, sounds } = loaded;

    const [values, setValues] = useState(loaded.initial);
    const [saving, setSaving] = useState(false);
    const [refusal, setRefusal] = useState<null | Refusal>(null);
    const dirty = !isEqual(values, loaded.initial);
    const guard = useLeaveGuard(dirty);

    const change = (next: Partial<Values>) => {
        setValues(current => ({ ...current, ...next }));
        setRefusal(null);
    };
    const fieldError = (field: (typeof FIELDS_WITH_ERRORS)[number]) =>
        pb.renderFieldErrorsAsList(refusal?.fields[field]);
    const sound = sounds.find(s => s.id === values.soundId) ?? null;
    const savedTime = alarm ? timeOfDayLabel(alarm.time, formats.language, formats.time) : null;

    const save = async () => {
        setSaving(true);
        const request = {
            name: values.name,
            time: values.time,
            repeat: values.repeat,
            soundId: values.soundId || undefined,
            snoozeOptions: snoozeOptions(values),
        };
        try {
            if (alarm) await pb.rpc.alarm.setAlarm({ ...request, id: alarm.id, enabled: alarm.enabled });
            else await pb.rpc.alarm.addAlarm({ ...request, enabled: true });
            guard.markSaved();
            toast.success(
                formatMessage({
                    defaultMessage: 'Alarm saved.',
                    description: 'Toast after a new or changed alarm was saved on the device',
                }),
            );
            void navigate(URLS.pages.alarms.list);
        } catch ($) {
            setRefusal(
                pb.parseFormErrors<pb.SetAlarmRequest>($, {
                    knownFields: FIELDS_WITH_ERRORS,
                    fallback: formatMessage({
                        defaultMessage: 'The alarm could not be saved.',
                        description: 'Notice when the device refused a new or changed alarm, or did not answer',
                    }),
                }),
            );
        } finally {
            setSaving(false);
        }
    };

    const remove = async (target: pb.Alarm) => {
        const sure = await confirm({
            size: 'sm',
            danger: true,
            title: formatMessage(
                {
                    defaultMessage: 'Delete the alarm at {time}?',
                    description:
                        'Title of the confirmation before deleting an alarm; time is its time, such as 7:00 AM or 07:00',
                },
                { time: savedTime },
            ),
            message: formatMessage({
                defaultMessage: 'It will not ring again.',
                description: 'Confirmation before deleting an alarm',
            }),
            confirmLabel: formatMessage({
                defaultMessage: 'Delete',
                description: 'Button confirming that an alarm is deleted',
            }),
            cancelLabel: formatMessage({
                defaultMessage: 'Keep',
                description: 'Button keeping an alarm, declining to delete it',
            }),
        });
        if (!sure) return;
        try {
            await pb.rpc.alarm.deleteAlarm({ value: target.id });
            guard.markSaved();
            toast.success(
                formatMessage({
                    defaultMessage: 'Alarm deleted.',
                    description: 'Toast after an alarm was deleted',
                }),
            );
            void navigate(URLS.pages.alarms.list, { replace: true });
        } catch ($) {
            setRefusal({
                global: pb.collectAllErrors(
                    $,
                    formatMessage({
                        defaultMessage: 'The alarm could not be deleted.',
                        description: 'Notice when the device refused to delete an alarm, or did not answer',
                    }),
                ),
                fields: {},
            });
        }
    };

    const firstDays = pb.weekdaysFrom(formats.firstDay);

    return (
        <Page
            title={savedTime ?? t.alarmNew}
            subtitle={alarm?.name || undefined}
            parent={{ to: URLS.pages.alarms.list, title: t.alarms }}
            narrow
        >
            <Section
                title={formatMessage({
                    defaultMessage: 'When',
                    description: 'Heading above an alarm’s time and the days it repeats on',
                })}
            >
                <TimeOfDayField
                    id="alarm-time"
                    labelText={formatMessage({
                        defaultMessage: 'Time',
                        description: 'Label of the time an alarm rings at',
                    })}
                    value={values.time}
                    format={formats.time}
                    language={formats.language}
                    invalidText={fieldError('time')}
                    onChange={time => change({ time })}
                />
                <ToggleChips<pb.Weekday>
                    legendText={formatMessage({
                        defaultMessage: 'Repeat on',
                        description: 'Label of the days of the week an alarm rings on, each a button turned on or off',
                    })}
                    items={firstDays.map(day => ({
                        value: day,
                        label: pb.weekdayToString(intl, day),
                        name: pb.weekdayToString(intl, day, true),
                    }))}
                    value={values.repeat}
                    onChange={repeat => change({ repeat })}
                />
                <p
                    children={formatMessage({
                        defaultMessage: 'With no day picked, the alarm rings once.',
                        description: 'Hint under the days of the week an alarm repeats on',
                    })}
                />
            </Section>
            <Section
                title={formatMessage({
                    defaultMessage: 'Sound',
                    description: 'Heading above the choice of the sound an alarm rings with',
                })}
            >
                <div className={css.sound}>
                    <Dropdown<null | pb.SoundInfo>
                        id="alarm-sound"
                        className={css.soundList}
                        size="lg"
                        titleText={formatMessage({
                            defaultMessage: 'Sound',
                            description: 'Screen-reader name of the choice of the sound an alarm rings with',
                        })}
                        hideLabel
                        label={formatMessage({
                            defaultMessage: 'Pick a sound',
                            description: 'Shown in the choice of an alarm’s sound while none is picked',
                        })}
                        items={sounds}
                        selectedItem={sound}
                        itemToString={s => s?.name ?? ''}
                        invalid={!!fieldError('soundId')}
                        invalidText={fieldError('soundId')}
                        onChange={({ selectedItem }) => {
                            preview.stop();
                            change({ soundId: selectedItem?.id ?? '' });
                        }}
                    />
                    <Button
                        id="alarm-sound-preview"
                        kind="secondary"
                        size="lg"
                        icon={preview.playing ? Stop : Play}
                        title={
                            preview.playing
                                ? formatMessage({
                                      defaultMessage: 'Stop the sound',
                                      description:
                                          'Name of the button previewing an alarm sound, while the sound plays',
                                  })
                                : formatMessage({
                                      defaultMessage: 'Play the sound',
                                      description: 'Name of the button previewing an alarm sound',
                                  })
                        }
                        disabled={!sound}
                        onClick={() => (preview.playing ? preview.stop() : sound && void preview.play(sound))}
                    />
                </div>
            </Section>
            <Section
                title={formatMessage({
                    defaultMessage: 'Snooze',
                    description: 'Heading above whether and how an alarm can be snoozed, put off for a few minutes',
                })}
            >
                <Toggle
                    id="alarm-snooze"
                    labelText={formatMessage({
                        defaultMessage: 'Allow snoozing',
                        description: 'Switch: a ringing alarm can be put off for a few minutes',
                    })}
                    toggled={values.snooze}
                    onToggle={snooze => change({ snooze })}
                />
                {values.snooze ? (
                    <>
                        <Dropdown<Exclude<pb.SnoozeLimit, 0>>
                            id="alarm-snooze-limit"
                            size="lg"
                            titleText={formatMessage({
                                defaultMessage: 'Snooze limit',
                                description: 'Label of the choice of how many times an alarm can be snoozed',
                            })}
                            label=""
                            items={pb.alarmSnoozeLimitOptions}
                            selectedItem={values.snoozeLimit || undefined}
                            itemToString={x => pb.alarmSnoozeLimitToString(intl, x) ?? ''}
                            onChange={({ selectedItem }) => selectedItem && change({ snoozeLimit: selectedItem })}
                        />
                        <Dropdown<Exclude<pb.SnoozeDuration, 0>>
                            id="alarm-snooze-duration"
                            size="lg"
                            titleText={formatMessage({
                                defaultMessage: 'Snooze length',
                                description: 'Label of the choice of how long one snooze puts an alarm off',
                            })}
                            label=""
                            items={pb.alarmSnoozeDurationOptions}
                            selectedItem={values.snoozeDuration || undefined}
                            itemToString={x => pb.alarmSnoozeDurationToString(intl, x) ?? ''}
                            onChange={({ selectedItem }) => selectedItem && change({ snoozeDuration: selectedItem })}
                        />
                    </>
                ) : null}
            </Section>
            <Section
                title={formatMessage({
                    defaultMessage: 'Label',
                    description: 'Heading above an alarm’s optional name of the owner’s choice',
                })}
            >
                <TextInput
                    id="alarm-name"
                    size="lg"
                    hideLabel
                    labelText={formatMessage({
                        defaultMessage: 'Label',
                        description: 'Screen-reader name of the field for an alarm’s optional name',
                    })}
                    placeholder={formatMessage({
                        defaultMessage: 'Optional',
                        description: 'Placeholder in the empty field for an alarm’s name, which may stay empty',
                    })}
                    value={values.name}
                    invalid={!!fieldError('name')}
                    invalidText={fieldError('name')}
                    onChange={e => change({ name: e.target.value })}
                />
            </Section>
            <InlineNotificationsGroup
                items={refusal?.global.map(title => ({ title, lowContrast: true }))}
                kind="error"
                stretch
            />
            {alarm ? (
                <Section
                    actions={
                        <Button
                            id="alarm-delete"
                            kind="danger--tertiary"
                            icon={TrashCan}
                            onClick={() => void remove(alarm)}
                            children={formatMessage({
                                defaultMessage: 'Delete alarm',
                                description: 'Button deleting an alarm, after a confirmation',
                            })}
                        />
                    }
                />
            ) : null}
            <SaveBar
                onSave={() => void save()}
                onCancel={() => void navigate(URLS.pages.alarms.list)}
                saveDisabled={!!alarm && !dirty}
                saving={saving}
            />
        </Page>
    );
}
