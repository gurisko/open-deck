import { useIntl } from 'react-intl';
import { Navigate } from 'react-router';

import { Section, Slider, Toggle } from '@/components';
import { URLS } from '@/constants';
import { ledConfigurable, soundConfigurable, soundOrLightConfigurable } from '@/lib/capabilities';
import type { Capabilities } from '@/lib/system';
import * as pb from '@/proto';
import { store, useStore } from '@/store';
import { usePageTitles } from '../titles';
import { SettingsForm, type SettingsPreviews, useSettingsForm } from './form';
import { LoadedSettingsPage } from './SettingsPage';

// A device without a speaker or an LED holds none of their values; those stay unchanged, and so unsaved.
interface Values {
    volume: number;
    nightVolume: number;
    bootSound: boolean;
    led: boolean;
    nightLed: boolean;
}

interface Range {
    min: number;
    max: number;
    step: number;
}

interface Loaded {
    values: Values;
    sound: null | { range: Range; nightRange: Range };
    led: boolean;
}

function rangeOf(volume: undefined | pb.SoundVolume): Range {
    return { min: volume?.min ?? 0, max: volume?.max ?? 100, step: volume?.step || 1 };
}

async function loadSound(signal: AbortSignal): Promise<Loaded> {
    const capabilities = store.state.hardwareCapabilities;
    const [volume, bootSound, led] = await Promise.all([
        soundConfigurable(capabilities) ? pb.rpc.config.getSoundVolumeSettings({}, { signal }) : null,
        soundConfigurable(capabilities) ? pb.rpc.config.getBootSoundSettings({}, { signal }) : null,
        ledConfigurable(capabilities) ? pb.rpc.config.getLedSettings({}, { signal }) : null,
    ]);
    return {
        values: {
            volume: volume?.volume?.value ?? 0,
            nightVolume: volume?.volumeNightmode?.value ?? 0,
            bootSound: bootSound?.bootSoundEnabled ?? false,
            led: led?.ledEnabled ?? false,
            nightLed: led?.ledEnabledNightmode ?? false,
        },
        sound: volume && { range: rangeOf(volume.volume), nightRange: rangeOf(volume.volumeNightmode) },
        led: led !== null,
    };
}

async function saveSound(changed: Partial<Values>): Promise<void> {
    if (changed.volume !== undefined) await pb.rpc.config.setSoundVolume({ value: changed.volume });
    if (changed.nightVolume !== undefined) await pb.rpc.config.setSoundVolumeNightmode({ value: changed.nightVolume });
    if (changed.bootSound !== undefined) await pb.rpc.config.setBootSoundEnabled({ value: changed.bootSound });
    if (changed.led !== undefined) await pb.rpc.config.setLedEnabled({ value: changed.led });
    if (changed.nightLed !== undefined) await pb.rpc.config.setLedEnabledNightmode({ value: changed.nightLed });
}

const previews: SettingsPreviews<Values> = {
    volume: async (value, rpc) => void (await rpc.config.setSoundVolume({ value })),
    nightVolume: async (value, rpc) => void (await rpc.config.setSoundVolumeNightmode({ value })),
};

export default function SettingsSound() {
    const capabilities: Capabilities = useStore(x => x.state.hardwareCapabilities);
    const title = usePageTitles().settingsSound;
    if (!soundOrLightConfigurable(capabilities)) return <Navigate to={URLS.pages.settings.index} replace />;
    return <LoadedSettingsPage title={title} load={loadSound} children={loaded => <SoundForm loaded={loaded} />} />;
}

function SoundForm({ loaded }: { loaded: Loaded }) {
    const { formatMessage } = useIntl();
    const form = useSettingsForm(loaded.values, saveSound, previews);
    const { values, change } = form;
    const { sound } = loaded;

    return (
        <SettingsForm form={form}>
            {sound ? (
                <Section
                    title={formatMessage({
                        defaultMessage: 'Sound',
                        description: 'Heading above the Deck’s volume and its startup sound',
                    })}
                >
                    <Slider
                        id="settings-volume"
                        labelText={formatMessage({
                            defaultMessage: 'Volume',
                            description: 'Label of the slider setting how loud the Deck plays alarms and sounds',
                        })}
                        {...sound.range}
                        value={values.volume}
                        onChange={({ value }) => change({ volume: value })}
                    />
                    <Slider
                        id="settings-night-volume"
                        labelText={formatMessage({
                            defaultMessage: 'Volume at night',
                            description: 'Label of the slider setting how loud the Deck plays sounds in night mode',
                        })}
                        {...sound.nightRange}
                        value={values.nightVolume}
                        onChange={({ value }) => change({ nightVolume: value })}
                    />
                    <Toggle
                        id="settings-boot-sound"
                        labelText={formatMessage({
                            defaultMessage: 'Play a sound at startup',
                            description: 'Switch: the Deck plays a sound with its startup animation',
                        })}
                        toggled={values.bootSound}
                        onToggle={bootSound => change({ bootSound })}
                    />
                </Section>
            ) : null}
            {loaded.led ? (
                <Section
                    title={formatMessage({
                        defaultMessage: 'Notification light',
                        description: 'Heading above the settings of the Deck’s LED, which lights up for notifications',
                    })}
                >
                    <Toggle
                        id="settings-led"
                        labelText={formatMessage({
                            defaultMessage: 'Light up for notifications',
                            description: 'Switch: the Deck’s LED lights up for notifications and alarms',
                        })}
                        toggled={values.led}
                        onToggle={led => change({ led })}
                    />
                    <Toggle
                        id="settings-night-led"
                        labelText={formatMessage({
                            defaultMessage: 'Light up in night mode too',
                            description: 'Switch: the Deck’s LED lights up for notifications also during night mode',
                        })}
                        toggled={values.nightLed}
                        onToggle={nightLed => change({ nightLed })}
                    />
                </Section>
            ) : null}
        </SettingsForm>
    );
}
