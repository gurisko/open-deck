import { useCallback } from 'react';
import { useIntl } from 'react-intl';
import { Navigate, type RouteObject } from 'react-router';

import { Loading, LoadError, Page } from '@/components';
import { URLS } from '@/constants';
import { useLoad } from '@/lib/react/hooks';
import * as pb from '@/proto';
import { usePageTitles } from '../titles';

/** The page of the scene the Deck shows, or `null` when it shows none of the stored scenes. */
async function findCurrentScene(signal: AbortSignal): Promise<null | string> {
    const { scenes, activeSceneId } = await pb.rpc.scenes.getScenes({}, { signal });
    const current = scenes.find(s => s.id === activeSceneId);
    return current ? URLS.pages.scenes.detail(current.id) : null;
}

/** Where the Deck's connect-info QR code sends a phone: on to the scene on screen, else the scene list. */
function SceneCurrentLink() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const found = useLoad(useCallback((signal: AbortSignal) => findCurrentScene(signal), []));

    if (found.state === 'loading') return <Loading active />;
    if (found.state === 'done') {
        return <Navigate to={found.data ?? URLS.pages.scenes.list} replace />;
    }
    return (
        <Page title={t.scene} parent={{ to: URLS.pages.scenes.list, title: t.scenes }} narrow>
            <LoadError
                title={formatMessage({
                    defaultMessage: 'The scene on the Deck could not be found',
                    description:
                        'Notice after a phone scanned the QR code on the Deck’s connect-info screen, when the device did not answer',
                })}
                error={found.error}
                onRetry={found.reload}
            />
        </Page>
    );
}

/** The link the Deck's connect-info screen encodes in its QR code. */
export const sceneCurrentRoute: RouteObject = { path: '/scenes/current', Component: SceneCurrentLink };
