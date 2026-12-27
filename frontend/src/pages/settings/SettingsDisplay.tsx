import { type IntlShape, useIntl } from 'react-intl';

import { Section, Slider, TimeOfDayField, Toggle } from '@/components';
import * as pb from '@/proto';
import { store, useStore } from '@/store';
import { usePageTitles } from '../titles';
import { SettingsForm, type SettingsPreviews, useSettingsForm } from './form';
import { ChoiceField, LoadedSettingsPage } from './SettingsPage';

interface Values {
    brightness: number;
    nightMode: boolean;
    nightFrom: string;
    nightTo: string;
    nightBrightness: number;
    screenOffSeconds: number;
}

interface Range {
    min: number;
    max: number;
    step: number;
}

interface Loaded {
    values: Values;
    range: Range;
    nightRange: Range;
    // A device that was never in night mode holds no hours for it, which turning it on must send.
    hasNightHours: boolean;
}

const DEFAULT_NIGHT = { from: '22:00', to: '07:00' };
const SCREEN_OFF_SECONDS = [0, 5, 10, 15, 30, 60, 120, 300, 600];

function rangeOf(info: undefined | pb.BrightnessInfo, fallback?: Range): Range {
    return {
        min: info?.min ?? fallback?.min ?? 0,
        max: info?.max ?? fallback?.max ?? 100,
        step: info?.step || fallback?.step || 1,
    };
}

async function loadDisplay(signal: AbortSignal): Promise<Loaded> {
    const [d] = await Promise.all([
        pb.rpc.config.getDisplaySettings({}, { signal }),
        // The night hours are picked on the device's 12 or 24-hour clock, which may have changed since sign-in.
        store.readGeneralSettings(),
    ]);
    const range = rangeOf(d.brightness);
    return {
        values: {
            brightness: d.brightness?.value ?? range.min,
            nightMode: d.nightmodeEnabled,
            nightFrom: d.nightmodeInterval?.from || DEFAULT_NIGHT.from,
            nightTo: d.nightmodeInterval?.to || DEFAULT_NIGHT.to,
            nightBrightness: d.brightnessNightmode?.value ?? range.min,
            screenOffSeconds: d.nightmodeScreenOffTimeoutSecs ?? 0,
        },
        range,
        nightRange: rangeOf(d.brightnessNightmode, range),
        hasNightHours: !!d.nightmodeInterval?.from && !!d.nightmodeInterval.to,
    };
}

const previews: SettingsPreviews<Values> = {
    brightness: async value => void (await pb.rpc.config.setBrightness({ value })),
    nightBrightness: async value => void (await pb.rpc.config.setBrightnessNightmode({ value })),
};

async function saveDisplay(changed: Partial<Values>, values: Values, hasNightHours: boolean): Promise<void> {
    if (changed.brightness !== undefined) await pb.rpc.config.setBrightness({ value: changed.brightness });
    if (changed.nightMode !== undefined) await pb.rpc.config.setNightmodeEnabled({ value: changed.nightMode });
    const hoursChanged = changed.nightFrom !== undefined || changed.nightTo !== undefined;
    if (hoursChanged || (changed.nightMode && !hasNightHours))
        await pb.rpc.config.setNightmodeInterval({ from: values.nightFrom, to: values.nightTo });
    if (changed.nightBrightness !== undefined)
        await pb.rpc.config.setBrightnessNightmode({ value: changed.nightBrightness });
    if (changed.screenOffSeconds !== undefined)
        await pb.rpc.config.setNightmodeScreenOffTimeout({ value: changed.screenOffSeconds });
}

function screenOffLabel(intl: IntlShape, seconds: number): string {
    if (seconds === 0) {
        return intl.formatMessage({
            defaultMessage: 'Never',
            description: 'Screen auto-off choice that keeps the screen on through night mode',
        });
    }
    if (seconds < 60) {
        return intl.formatMessage(
            {
                defaultMessage: '{count, plural, one {{count} sec} other {{count} secs}}',
                description: 'Screen auto-off delay of count seconds, abbreviated',
            },
            { count: seconds },
        );
    }
    return intl.formatMessage(
        {
            defaultMessage: '{count, plural, one {{count} min} other {{count} min}}',
            description: 'Screen auto-off delay of count minutes, abbreviated',
        },
        { count: seconds / 60 },
    );
}

export default function SettingsDisplay() {
    return (
        <LoadedSettingsPage
            title={usePageTitles().settingsDisplay}
            load={loadDisplay}
            children={loaded => <DisplayForm loaded={loaded} />}
        />
    );
}

function DisplayForm({ loaded }: { loaded: Loaded }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const formats = useStore(x => x.formats);
    const form = useSettingsForm(
        loaded.values,
        (changed, values) => saveDisplay(changed, values, loaded.hasNightHours),
        previews,
    );
    const { values, change } = form;
    const sameHours =
        values.nightMode && values.nightFrom === values.nightTo
            ? formatMessage({
                  defaultMessage: 'Night mode cannot start and end at the same time.',
                  description: 'Error under the time night mode ends, when it is the time it starts',
              })
            : undefined;

    return (
        <SettingsForm form={form} invalid={!!sameHours}>
            <Section
                title={formatMessage({
                    defaultMessage: 'Brightness',
                    description: 'Heading above the brightness of the Deck’s screen',
                })}
            >
                <Slider
                    id="settings-brightness"
                    labelText={formatMessage({
                        defaultMessage: 'Screen brightness',
                        description: 'Label of the slider setting how bright the Deck’s screen is',
                    })}
                    {...loaded.range}
                    value={values.brightness}
                    onChange={({ value }) => change({ brightness: value })}
                />
            </Section>
            <Section
                title={formatMessage({
                    defaultMessage: 'Night mode',
                    description: 'Heading above the settings of night mode, a dim red screen for the night hours',
                })}
            >
                <p
                    children={formatMessage({
                        defaultMessage:
                            'Dims the screen and turns it red for the night, to keep your eyes used to the dark.',
                        description: 'Text explaining night mode, above its switch',
                    })}
                />
                <Toggle
                    id="settings-night-mode"
                    labelText={formatMessage({
                        defaultMessage: 'Use night mode',
                        description: 'Switch turning night mode on for the night hours set below it',
                    })}
                    toggled={values.nightMode}
                    onToggle={nightMode => change({ nightMode })}
                />
                {values.nightMode ? (
                    <>
                        <TimeOfDayField
                            id="settings-night-from"
                            labelText={formatMessage({
                                defaultMessage: 'Starts at',
                                description: 'Label of the time night mode turns on every day',
                            })}
                            value={values.nightFrom}
                            format={formats.time}
                            language={formats.language}
                            onChange={nightFrom => change({ nightFrom })}
                        />
                        <TimeOfDayField
                            id="settings-night-to"
                            labelText={formatMessage({
                                defaultMessage: 'Ends at',
                                description: 'Label of the time night mode turns off every day',
                            })}
                            value={values.nightTo}
                            format={formats.time}
                            language={formats.language}
                            invalidText={sameHours}
                            onChange={nightTo => change({ nightTo })}
                        />
                        <Slider
                            id="settings-night-brightness"
                            labelText={formatMessage({
                                defaultMessage: 'Brightness at night',
                                description: 'Label of the slider setting how bright the screen is in night mode',
                            })}
                            {...loaded.nightRange}
                            value={values.nightBrightness}
                            onChange={({ value }) => change({ nightBrightness: value })}
                        />
                        <ChoiceField
                            id="settings-screen-off"
                            labelText={formatMessage({
                                defaultMessage: 'Turn the screen off after',
                                description:
                                    'Label of the choice of how long the screen stays on untouched in night mode',
                            })}
                            items={SCREEN_OFF_SECONDS}
                            value={values.screenOffSeconds}
                            itemToString={seconds => screenOffLabel(intl, seconds)}
                            onChange={screenOffSeconds => change({ screenOffSeconds })}
                        />
                        <p
                            children={formatMessage({
                                defaultMessage:
                                    'In night mode, the screen turns off when left untouched. Touch it to wake it.',
                                description:
                                    'Hint under the choice of how long the screen stays on untouched in night mode',
                            })}
                        />
                    </>
                ) : null}
            </Section>
        </SettingsForm>
    );
}
