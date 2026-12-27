import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, screen, waitFor } from '@testing-library/react/pure';

import { URLS } from '@/constants';
import { loginHref, nextFromSearch } from '@/lib/nav/next';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { setupLinkRoute } from './WidgetSetupLink';
import {
    CLOCK_UID,
    combinedScene,
    fullscreenScene,
    Landed,
    placedWidget,
    registerMocks,
    renderAt,
    WEATHER_UID,
} from './widgets.fixture';

afterEach(() => {
    rstest.restoreAllMocks();
    cleanup();
    mocks.clear();
});

// The path the device's `web_links::widget_setup_path` test pins.
const WIDGET_ID = '0b6f3c52-9d1e-4f7a-8c2b-5e4d3a2f1b0c';
const SETUP_LINK = `/w/${WIDGET_ID}`;

function onDevice(scenes: pb.Scene[]) {
    registerMocks(pb.services.SceneManagementService, {
        getScenes: () => pb.create(pb.GetScenesResponseSchema, { scenes }),
    });
}

function open(path: string | string[]) {
    return renderAt(path, [setupLinkRoute, { path: '*', Component: Landed }]);
}

describe('the setup card’s link', () => {
    test('leads to the settings of the widget it names', async () => {
        onDevice([fullscreenScene('s1', placedWidget(WIDGET_ID, WEATHER_UID))]);

        open(SETUP_LINK);

        expect(await screen.findByText(`at ${URLS.pages.widgets.instance(WEATHER_UID, WIDGET_ID)}`)).toBeTruthy();
    });

    test('finds the widget among others on any scene', async () => {
        onDevice([
            fullscreenScene('s1', placedWidget('clock-1', CLOCK_UID)),
            combinedScene('s2', [
                placedWidget('clock-2', CLOCK_UID),
                placedWidget(WIDGET_ID, WEATHER_UID, { row: 0, col: 1 }),
            ]),
        ]);

        open(SETUP_LINK);

        expect(await screen.findByText(`at ${URLS.pages.widgets.instance(WEATHER_UID, WIDGET_ID)}`)).toBeTruthy();
    });

    test('leads to the widget list for a widget no scene shows', async () => {
        onDevice([fullscreenScene('s1', placedWidget('clock-1', CLOCK_UID))]);

        open(SETUP_LINK);

        expect(await screen.findByText(`at ${URLS.pages.widgets.list}`)).toBeTruthy();
    });

    test('says why it left a widget no scene shows for the list', async () => {
        const show = rstest.spyOn(toast, 'show');
        onDevice([]);

        open(SETUP_LINK);

        await waitFor(() => expect(show).toHaveBeenCalledWith('warning', expect.any(String), expect.anything()));
    });

    test('does not stay in the history', async () => {
        onDevice([fullscreenScene('s1', placedWidget(WIDGET_ID, WEATHER_UID))]);
        const { router } = open(['/before', SETUP_LINK]);
        await screen.findByText(`at ${URLS.pages.widgets.instance(WEATHER_UID, WIDGET_ID)}`);

        await router.navigate(-1);

        expect(await screen.findByText('at /before')).toBeTruthy();
    });

    test('survives the login', () => {
        const login = new URL(loginHref(SETUP_LINK), 'http://deck.invalid');

        expect(nextFromSearch(login.search)).toBe(SETUP_LINK);
    });
});
