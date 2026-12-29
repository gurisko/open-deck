import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { Code, ConnectError } from '@connectrpc/connect';
import { cleanup, screen } from '@testing-library/react/pure';

import { URLS } from '@/constants';
import { loginHref, nextFromSearch } from '@/lib/nav/next';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import { CLOCK_UID, fullscreenScene, Landed, placedWidget, registerMocks, renderAt } from '../widgets/widgets.fixture';
import { sceneCurrentRoute } from './SceneCurrentLink';

afterEach(() => {
    rstest.restoreAllMocks();
    cleanup();
    mocks.clear();
});

// The path the device-info overlay's connect-info QR code encodes.
const CURRENT_SCENE_LINK = '/scenes/current';

const SCENES = [
    fullscreenScene('s1', placedWidget('clock-1', CLOCK_UID)),
    fullscreenScene('s2', placedWidget('clock-2', CLOCK_UID)),
];

function onDevice(activeSceneId: string | undefined) {
    registerMocks(pb.services.SceneManagementService, {
        getScenes: () => pb.create(pb.GetScenesResponseSchema, { scenes: SCENES, activeSceneId }),
    });
}

function open(path: string | string[]) {
    return renderAt(path, [sceneCurrentRoute, { path: '*', Component: Landed }]);
}

describe('the current-scene link', () => {
    test('leads to the scene the Deck shows', async () => {
        onDevice('s2');

        open(CURRENT_SCENE_LINK);

        expect(await screen.findByText(`at ${URLS.pages.scenes.detail('s2')}`)).toBeTruthy();
    });

    test('leads to the scene list when the Deck shows no scene', async () => {
        onDevice(undefined);

        open(CURRENT_SCENE_LINK);

        expect(await screen.findByText(`at ${URLS.pages.scenes.list}`)).toBeTruthy();
    });

    test('leads to the scene list when the Deck shows a scene no longer stored', async () => {
        onDevice('gone');

        open(CURRENT_SCENE_LINK);

        expect(await screen.findByText(`at ${URLS.pages.scenes.list}`)).toBeTruthy();
    });

    test('does not stay in the history', async () => {
        onDevice('s1');
        const { router } = open(['/before', CURRENT_SCENE_LINK]);
        await screen.findByText(`at ${URLS.pages.scenes.detail('s1')}`);

        await router.navigate(-1);

        expect(await screen.findByText('at /before')).toBeTruthy();
    });

    test('survives the login', () => {
        const login = new URL(loginHref(CURRENT_SCENE_LINK), 'http://deck.invalid');

        expect(nextFromSearch(login.search)).toBe(CURRENT_SCENE_LINK);
    });

    test('says so when the device does not answer', async () => {
        registerMocks(pb.services.SceneManagementService, {
            getScenes: () => {
                throw new ConnectError('unreachable', Code.Unavailable);
            },
        });

        open(CURRENT_SCENE_LINK);

        expect(await screen.findByText('The scene on the Deck could not be found')).toBeTruthy();
    });
});
