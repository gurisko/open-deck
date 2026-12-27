import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react/pure';

import { deckCapabilities } from '@/lib/capabilities.fixture';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { store } from '@/store';
import { Landed, registerMocks, renderAt } from '../widgets/widgets.fixture';
import SettingsSound from './SettingsSound';

// A preview goes out 300 ms after the last change, then takes a round trip, which a loaded run can stretch past 1 s.
const PREVIEW_WAIT = { timeout: 3_000 };

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
    store.setHardwareCapabilities(null);
});

const range = { min: 0, max: 100, step: 1 };

function setup(outputs = { soundSupported: true, ledSupported: true }) {
    store.setHardwareCapabilities(deckCapabilities(outputs));
    const asked: string[] = [];
    const sent: Array<[string, unknown]> = [];
    registerMocks(pb.services.ConfigurationService, {
        getSoundVolumeSettings: () => {
            asked.push('sound');
            return pb.create(pb.SoundVolumeSettingsResponseSchema, {
                volume: { ...range, value: 40 },
                volumeNightmode: { ...range, value: 20 },
            });
        },
        getBootSoundSettings: () => {
            asked.push('boot sound');
            return pb.create(pb.BootSoundSettingsResponseSchema, { bootSoundEnabled: true });
        },
        getLedSettings: () => {
            asked.push('led');
            return pb.create(pb.LedSettingsResponseSchema, { ledEnabled: true, ledEnabledNightmode: false });
        },
        setSoundVolume: ({ req }) => {
            sent.push(['volume', req.value]);
            return {};
        },
        setSoundVolumeNightmode: ({ req }) => {
            sent.push(['night volume', req.value]);
            return {};
        },
        setBootSoundEnabled: ({ req }) => {
            sent.push(['boot sound', req.value]);
            return {};
        },
        setLedEnabledNightmode: ({ req }) => {
            sent.push(['night led', req.value]);
            return {};
        },
    });
    renderAt('/settings/sound', [
        { path: '/settings', Component: Landed },
        { path: '/settings/sound', Component: SettingsSound },
    ]);
    return { asked, sent };
}

const toggle = (name: string) => screen.findByRole('switch', { name });
const number = (name: string) => screen.getByRole<HTMLInputElement>('spinbutton', { name });
const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save' }));

describe('the sound and light settings', () => {
    test('show what the device holds', async () => {
        setup();

        expect((await toggle('Play a sound at startup')).getAttribute('aria-checked')).toBe('true');
        expect([number('Volume').value, number('Volume at night').value]).toEqual(['40', '20']);
        expect((await toggle('Light up for notifications')).getAttribute('aria-checked')).toBe('true');
        expect((await toggle('Light up in night mode too')).getAttribute('aria-checked')).toBe('false');
    });

    test('save only what changed', async () => {
        const { sent } = setup();

        fireEvent.click(await toggle('Play a sound at startup'));
        fireEvent.click(await toggle('Light up in night mode too'));
        fireEvent.change(number('Volume'), { target: { value: '55' } });
        save();

        await waitFor(() =>
            expect(sent).toEqual([
                ['volume', 55],
                ['boot sound', false],
                ['night led', true],
            ]),
        );
    });

    test('a Deck without an LED shows and asks only for the sound', async () => {
        const { asked } = setup({ soundSupported: true, ledSupported: false });
        await toggle('Play a sound at startup');

        expect(screen.queryByRole('switch', { name: 'Light up for notifications' })).toBeNull();
        expect(asked.sort()).toEqual(['boot sound', 'sound']);
    });

    test('a Deck without a speaker shows and asks only for the LED', async () => {
        const { asked } = setup({ soundSupported: false, ledSupported: true });
        await toggle('Light up for notifications');

        expect(screen.queryByRole('spinbutton', { name: 'Volume' })).toBeNull();
        expect(asked).toEqual(['led']);
    });

    test('a Deck with neither goes back to the settings', async () => {
        const { asked } = setup({ soundSupported: false, ledSupported: false });

        expect(await screen.findByText('at /settings')).toBeTruthy();
        expect(asked).toEqual([]);
    });

    test('a moved volume plays on the device before it is saved', async () => {
        const { sent } = setup();
        await toggle('Play a sound at startup');

        fireEvent.change(number('Volume at night'), { target: { value: '35' } });

        await waitFor(() => expect(sent).toEqual([['night volume', 35]]), PREVIEW_WAIT);
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled).toBe(false);
    });

    test('leaving without saving puts the saved volume back on the device', async () => {
        const { sent } = setup();
        await toggle('Play a sound at startup');
        fireEvent.change(number('Volume'), { target: { value: '55' } });
        await waitFor(() => expect(sent).toEqual([['volume', 55]]), PREVIEW_WAIT);

        fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

        expect(await screen.findByText('at /settings')).toBeTruthy();
        expect(sent).toEqual([
            ['volume', 55],
            ['volume', 40],
        ]);
    });

    test('a saved volume stays once the page is left', async () => {
        const { sent } = setup();
        await toggle('Play a sound at startup');
        fireEvent.change(number('Volume'), { target: { value: '55' } });
        save();
        await waitFor(() =>
            expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled).toBe(true),
        );

        fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

        expect(await screen.findByText('at /settings')).toBeTruthy();
        expect(sent.every(([, value]) => value === 55)).toBe(true);
    });
});
