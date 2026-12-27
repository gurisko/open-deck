import { useState } from 'react';
import { useIntl } from 'react-intl';

import { ComboBox, LanguagePicker, Section } from '@/components';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { store, useStore } from '@/store';
import { usePageTitles } from '../titles';
import { SettingsForm, useSettingsForm } from './form';
import { ChoiceField, LoadedSettingsPage } from './SettingsPage';

interface Values {
    timezone: string;
    timeFormat: pb.TimeFormat;
    dateFormat: pb.DateFormat;
    firstDayOfWeek: pb.Weekday;
    // Empty while the device is set to a language it no longer offers.
    language: string;
    numberFormat: pb.NumberFormat;
    temperatureUnit: pb.TemperatureUnit;
    unitSystem: pb.UnitSystem;
}

interface Loaded {
    values: Values;
    timezones: pb.Timezone[];
    languages: pb.LanguageInfo[];
}

// A reload request; the default 3 s takes it away before it is read.
const LANGUAGE_RELOAD_TOAST_SECONDS = 10;

const TIME_FORMATS = [pb.TimeFormat.TIME_FORMAT_12_HOUR, pb.TimeFormat.TIME_FORMAT_24_HOUR];
const TEMPERATURE_UNITS = Array.from(pb.temperatureUnitOptions.keys());

async function loadTime(signal: AbortSignal): Promise<Loaded> {
    const [general, { timezone }, { timezones }, languages] = await Promise.all([
        store.readGeneralSettings(),
        pb.rpc.sys.getTimezone({}, { signal }),
        pb.rpc.sys.getTimezoneList({}, { signal }),
        // Without the list the picker is empty, which is no reason to hold back the other settings.
        store.i18n
            ? pb.rpc.language.listLanguages({}, { signal }).then(
                  x => x.languages,
                  () => [],
              )
            : [],
    ]);
    return {
        values: {
            timezone: timezone?.id ?? '',
            timeFormat: general.timeFormat,
            dateFormat: general.dateFormat,
            firstDayOfWeek: general.firstDayOfWeek,
            language: general.language ?? '',
            numberFormat: general.numberFormat,
            temperatureUnit: general.temperatureUnit,
            unitSystem: general.unitSystem,
        },
        timezones,
        languages,
    };
}

async function saveTime(changed: Partial<Values>): Promise<void> {
    const { timezone, language, ...formats } = changed;
    if (timezone !== undefined) await pb.rpc.sys.setTimezone({ id: timezone });
    try {
        if (formats.timeFormat !== undefined) await pb.rpc.config.setTimeFormat({ timeFormat: formats.timeFormat });
        if (formats.dateFormat !== undefined) await pb.rpc.config.setDateFormat({ dateFormat: formats.dateFormat });
        if (formats.firstDayOfWeek !== undefined)
            await pb.rpc.config.setFirstDayOfWeek({ firstDayOfWeek: formats.firstDayOfWeek });
        if (formats.numberFormat !== undefined)
            await pb.rpc.config.setNumberFormat({ numberFormat: formats.numberFormat });
        if (formats.temperatureUnit !== undefined)
            await pb.rpc.config.setTemperatureUnit({ temperatureUnit: formats.temperatureUnit });
        if (formats.unitSystem !== undefined) await pb.rpc.config.setUnitSystem({ unitSystem: formats.unitSystem });
        if (language !== undefined && !(await store.setLanguage(language))) {
            toast.error(
                store.intl().formatMessage({
                    defaultMessage: 'Language saved; reload the page to see it',
                    description:
                        'Settings error toast when the device saved the new language but the page could not load its translation; the page stays in its current language until reloaded',
                }),
                { duration: LANGUAGE_RELOAD_TOAST_SECONDS },
            );
        }
    } finally {
        // A save the device took but whose answer was lost changes the formats all the same.
        if (Object.keys(formats).length > 0 || language !== undefined) await store.loadFormats();
    }
}

export default function SettingsTime() {
    return (
        <LoadedSettingsPage
            title={usePageTitles().settingsTime}
            load={loadTime}
            children={loaded => <TimeForm loaded={loaded} />}
        />
    );
}

function TimeForm({ loaded }: { loaded: Loaded }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const i18n = useStore(x => x.i18n);
    const form = useSettingsForm(loaded.values, saveTime);
    const { values, change } = form;
    const { timezones, languages } = loaded;
    const timezone = timezones.find(tz => tz.id === values.timezone) ?? null;
    const timezoneLabel = (tz: null | pb.Timezone) => pb.renderTimezone(intl, tz);
    // The Deck always has a zone, so clearing the field draws it afresh with the zone picked.
    const [timezoneClears, setTimezoneClears] = useState(0);

    return (
        <SettingsForm form={form}>
            <Section
                title={formatMessage({
                    defaultMessage: 'Time',
                    description: 'Heading above the settings of the time zone and how times and dates are written',
                })}
            >
                <ComboBox<pb.Timezone>
                    key={timezoneClears}
                    id="settings-timezone"
                    size="lg"
                    titleText={formatMessage({
                        defaultMessage: 'Time zone',
                        description: 'Label of the settings field picking the device’s time zone',
                    })}
                    items={timezones}
                    selectedItem={timezone}
                    itemToString={timezoneLabel}
                    // The field shows the zone picked, which lists every zone until something else is typed.
                    shouldFilterItem={({ item, inputValue }) =>
                        !inputValue ||
                        (timezone && inputValue === timezoneLabel(timezone)) ||
                        timezoneLabel(item).toLowerCase().includes(inputValue.toLowerCase())
                    }
                    onChange={({ selectedItem }) =>
                        selectedItem ? change({ timezone: selectedItem.id }) : setTimezoneClears(n => n + 1)
                    }
                />
                <ChoiceField
                    id="settings-time-format"
                    labelText={formatMessage({
                        defaultMessage: 'Time format',
                        description: 'Label of the settings field picking a 12-hour or a 24-hour clock',
                    })}
                    items={TIME_FORMATS}
                    value={values.timeFormat}
                    itemToString={x =>
                        x === pb.TimeFormat.TIME_FORMAT_12_HOUR
                            ? formatMessage({ defaultMessage: '12-hour' })
                            : formatMessage({ defaultMessage: '24-hour' })
                    }
                    onChange={timeFormat => change({ timeFormat })}
                />
                <ChoiceField
                    id="settings-date-format"
                    labelText={formatMessage({
                        defaultMessage: 'Date format',
                        description: 'Label of the settings field picking how dates are written, such as DD.MM.YYYY',
                    })}
                    items={pb.dateFormatOptions({ i18n })}
                    value={values.dateFormat}
                    itemToString={x => pb.dateFormatLabel(intl, x) ?? pb.notAvailable(intl)}
                    onChange={dateFormat => change({ dateFormat })}
                />
                <ChoiceField
                    id="settings-first-day"
                    labelText={formatMessage({
                        defaultMessage: 'First day of the week',
                        description:
                            'Label of the settings field picking the day calendars and alarms start the week on',
                    })}
                    items={pb.weekdayOptionsAll}
                    value={values.firstDayOfWeek}
                    itemToString={x => pb.weekdayToString(intl, x, true) ?? pb.notAvailable(intl)}
                    onChange={firstDayOfWeek => change({ firstDayOfWeek })}
                />
            </Section>
            <Section
                title={
                    i18n
                        ? formatMessage({
                              defaultMessage: 'Language and units',
                              description:
                                  'Heading above the settings of the language, the number format and the units',
                          })
                        : formatMessage({
                              defaultMessage: 'Units',
                              description:
                                  'Heading above the settings of the number format and the units, on a Deck offering no languages',
                          })
                }
            >
                {i18n ? (
                    <LanguagePicker
                        id="settings-language"
                        field={{
                            value: values.language || null,
                            items: languages,
                            unavailable: !values.language && languages.length > 0,
                            onChange: language => change({ language }),
                        }}
                    />
                ) : null}
                <ChoiceField
                    id="settings-number-format"
                    labelText={formatMessage({
                        defaultMessage: 'Number format',
                        description: 'Label of the settings field picking how numbers are written, such as 1,234.5',
                    })}
                    items={pb.numberFormatOptions({ i18n })}
                    value={values.numberFormat}
                    itemToString={x => pb.numberFormatLabel(intl, x) ?? pb.notAvailable(intl)}
                    onChange={numberFormat => change({ numberFormat })}
                />
                <ChoiceField
                    id="settings-temperature"
                    labelText={formatMessage({
                        defaultMessage: 'Temperature',
                        description: 'Label of the settings field picking Celsius or Fahrenheit',
                    })}
                    items={TEMPERATURE_UNITS}
                    value={values.temperatureUnit}
                    itemToString={x => pb.temperatureUnitToString(intl, x) ?? pb.notAvailable(intl)}
                    onChange={temperatureUnit => change({ temperatureUnit })}
                />
                <ChoiceField
                    id="settings-unit-system"
                    labelText={formatMessage({
                        defaultMessage: 'Measurement system',
                        description:
                            'Label of the settings field picking metric or imperial units of length and weight',
                    })}
                    items={pb.unitSystemOptions}
                    value={values.unitSystem}
                    itemToString={x => pb.unitSystemToString(intl, x) ?? pb.notAvailable(intl)}
                    onChange={unitSystem => change({ unitSystem })}
                />
            </Section>
        </SettingsForm>
    );
}
