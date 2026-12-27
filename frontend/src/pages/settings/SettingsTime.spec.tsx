import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import { deckSystemWire } from '@/lib/capabilities.fixture';
import { toast } from '@/lib/toast';
import { proto } from '@/mocks/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { Landed, registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsTime from './SettingsTime';

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    boot(false);
});

function boot(i18n: boolean) {
    Object.assign(window, { SYSTEM: { ...deckSystemWire(), i18n } });
    store.boot();
    Reflect.deleteProperty(window, 'SYSTEM');
}

const prague = pb.create(pb.TimezoneSchema, { id: 'Europe/Prague', label: 'Prague', offset: '+02:00' });
const london = pb.create(pb.TimezoneSchema, { id: 'Europe/London', label: 'London', offset: '+01:00' });
const languages = [
    pb.create(pb.LanguageInfoSchema, { tag: 'en-GB', nativeName: 'English (UK)' }),
    pb.create(pb.LanguageInfoSchema, { tag: 'cs', nativeName: 'Čeština' }),
    pb.create(pb.LanguageInfoSchema, { tag: 'de', nativeName: 'Deutsch' }),
];

const held = () =>
    pb.create(pb.GeneralSettingsDataResponseSchema, {
        timeFormat: pb.TimeFormat.TIME_FORMAT_24_HOUR,
        dateFormat: pb.DateFormat.DD_MM_YYYY_DOT,
        numberFormat: pb.NumberFormat.SPACE_GROUP_COMMA_DECIMAL,
        firstDayOfWeek: pb.Weekday.MONDAY,
        temperatureUnit: pb.TemperatureUnit.CELSIUS,
        unitSystem: pb.UnitSystem.METRIC,
        language: 'en-GB',
    });

function hold(
    general: pb.GeneralSettingsDataResponse,
    change: Partial<Omit<pb.GeneralSettingsDataResponse, '$typeName' | '$unknown'>>,
) {
    return pb.create(pb.GeneralSettingsDataResponseSchema, { ...general, ...change });
}

function setup({ i18n = true, general = held(), catalog = true, answers = true } = {}) {
    boot(i18n);
    const device = { general, timezone: prague, saved: [] as string[] };
    registerMocks(pb.services.ConfigurationService, {
        getGeneralSettingsData: () => device.general,
        setTimeFormat: ({ req }) => {
            device.saved.push('time format');
            device.general = hold(device.general, { timeFormat: req.timeFormat });
            return {};
        },
        setDateFormat: ({ req }) => {
            device.saved.push('date format');
            device.general = hold(device.general, { dateFormat: req.dateFormat });
            return {};
        },
        setUnitSystem: ({ req }) => {
            device.saved.push('unit system');
            device.general = hold(device.general, { unitSystem: req.unitSystem });
            return {};
        },
        setLanguage: ({ req }) => {
            device.saved.push('language');
            device.general = hold(device.general, { language: req.language });
            return {};
        },
    });
    registerMocks(pb.services.SystemService, {
        getTimezone: () => {
            if (!answers) throw proto.lostConnection();
            return { timezone: device.timezone };
        },
        getTimezoneList: () => ({ timezones: [prague, london] }),
        setTimezone: ({ req }) => {
            device.saved.push(`time zone ${req.id}`);
            return {};
        },
    });
    registerMocks(pb.services.LanguageService, {
        listLanguages: () => ({ languages }),
        getWebCatalog: () => {
            if (!catalog) throw new ConnectError('mock: catalog unavailable', Code.Unavailable);
            return { messages: {} };
        },
    });
    renderAt('/settings/time', [
        { path: '/settings', Component: Landed },
        { path: '/settings/time', Component: SettingsTime },
    ]);
    return device;
}

const field = (name: string) => screen.findByRole('combobox', { name });
async function pick(name: string, option: string | RegExp) {
    fireEvent.click(await field(name));
    fireEvent.click(await screen.findByRole('option', { name: option }));
}
const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save' }));
const saved = () =>
    waitFor(() => expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled).toBe(true));

describe('the time and language settings', () => {
    test('show what the device holds', async () => {
        setup();

        expect(((await field('Time zone')) as HTMLInputElement).value).toBe('UTC+02:00 (Prague)');
        expect((await field('Time format')).textContent).toContain('24-hour');
        expect((await field('Date format')).textContent).toContain('DD.MM.YYYY');
        expect((await field('First day of the week')).textContent).toContain('Monday');
        expect((await field('Language')).textContent).toContain('English (UK)');
        expect((await field('Number format')).textContent).toContain('1 234 567,89');
        expect((await field('Temperature')).textContent).toContain('Celsius');
        expect((await field('Measurement system')).textContent).toContain('Metric');
    });

    test('save only what changed, and the page follows the new time format', async () => {
        const device = setup();

        await pick('Time format', '12-hour');
        await pick('Measurement system', /Imperial/);
        save();
        await saved();

        expect(device.saved).toEqual(['time format', 'unit system']);
        expect(store.formats.time).toBe(pb.TimeFormat.TIME_FORMAT_12_HOUR);
    });

    test('save a time zone picked from the list', async () => {
        const device = setup();

        await pick('Time zone', 'UTC+01:00 (London)');
        save();
        await saved();

        expect(device.saved).toEqual(['time zone Europe/London']);
    });

    test('clearing the time zone keeps the zone the Deck has', async () => {
        setup();
        const zone = (await field('Time zone')) as HTMLInputElement;

        fireEvent.click(screen.getByRole('button', { name: 'Clear selected item' }));
        fireEvent.blur(zone);

        await waitFor(() => expect(zone.value).toBe('UTC+02:00 (Prague)'));
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled).toBe(true);
    });

    test('find a time zone by typing part of its name', async () => {
        setup();
        const zone = await field('Time zone');

        fireEvent.change(zone, { target: { value: 'lond' } });

        expect(screen.getAllByRole('option').map(o => o.textContent)).toEqual(['UTC+01:00 (London)']);
    });

    test('a save the device loses still reads back what it holds', async () => {
        const device = setup();
        registerMocks(pb.services.ConfigurationService, {
            getGeneralSettingsData: () => device.general,
            setDateFormat: ({ req }) => {
                device.general = hold(device.general, { dateFormat: req.dateFormat });
                throw proto.lostConnection();
            },
        });

        await pick('Date format', 'M/D/YYYY');
        save();

        expect(await screen.findByText('The settings could not be saved.')).toBeTruthy();
        expect(store.formats.date).toBe(pb.DateFormat.M_D_YYYY_SLASH);
    });

    test('a language saved here is spoken without a reload', async () => {
        const device = setup();

        await pick('Language', 'Čeština');
        save();
        await saved();

        expect(device.saved).toEqual(['language']);
        expect(store.formats.language).toBe('cs');
    });

    test('a language the page could not load asks for a reload', async () => {
        rstest.spyOn(console, 'warn').mockImplementation(() => {});
        const failed = rstest.spyOn(toast, 'error');
        setup({ catalog: false });

        // Not a language an earlier spec loaded, whose catalog the store keeps.
        await pick('Language', 'Deutsch');
        save();

        await waitFor(() =>
            expect(failed).toHaveBeenCalledWith('Language saved; reload the page to see it', { duration: 10 }),
        );
    });

    test('a language the device no longer offers says so', async () => {
        setup({ general: pb.create(pb.GeneralSettingsDataResponseSchema, { ...held(), language: undefined }) });

        expect((await field('Language')).textContent).toContain('Language no longer available');
    });

    test('a device without languages offers no language, nor formats that follow one', async () => {
        setup({ i18n: false });

        fireEvent.click(await field('Date format'));

        expect(screen.queryByRole('combobox', { name: 'Language' })).toBeNull();
        expect(screen.queryByRole('option', { name: 'Follow the language' })).toBeNull();
    });

    test('a device without languages names no language in its headings', async () => {
        setup({ i18n: false });
        await field('Date format');

        expect(screen.getAllByRole('heading').map(h => h.textContent)).toEqual(['Time and units', 'Time', 'Units']);
    });

    test('a device that does not answer says so, and is asked again', async () => {
        setup({ answers: false });

        expect(await screen.findByText('The settings could not be loaded')).toBeTruthy();
        registerMocks(pb.services.SystemService, {
            getTimezone: () => ({ timezone: prague }),
            getTimezoneList: () => ({ timezones: [prague, london] }),
        });
        fireEvent.click(screen.getByRole('button', { name: 'Retry' }));

        expect(await field('Time zone')).toBeTruthy();
    });
});
