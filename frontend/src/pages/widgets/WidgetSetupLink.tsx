import { useCallback, useEffect } from 'react';
import invariant from 'invariant';
import { useIntl } from 'react-intl';
import { Navigate, type RouteObject, useParams } from 'react-router';

import { Loading, LoadError, Page } from '@/components';
import { URLS } from '@/constants';
import { useLoad } from '@/lib/react/hooks';
import { sceneWidgets } from '@/lib/scenes';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { usePageTitles } from '../titles';

/** The settings page of the placed widget `widgetId`, or `null` when no scene shows it. */
async function findInstance(widgetId: string, signal: AbortSignal): Promise<null | string> {
    const { scenes } = await pb.rpc.scenes.getScenes({}, { signal });
    const widget = scenes.flatMap(sceneWidgets).find(w => w.id === widgetId);
    const uid = widget?.config?.widgetUid;
    return uid ? URLS.pages.widgets.instance(uid, widgetId) : null;
}

/** Where the Deck's setup card sends a phone: on to the settings of the widget the card stands in for. */
function WidgetSetupLink() {
    const { widgetId } = useParams();
    invariant(widgetId, 'BUG: the setup link route has a widget id');
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const found = useLoad(useCallback((signal: AbortSignal) => findInstance(widgetId, signal), [widgetId]));
    const gone = found.state === 'done' && found.data === null;

    useEffect(() => {
        if (!gone) return;
        toast.show(
            'warning',
            formatMessage({
                defaultMessage: 'That widget is no longer on the Deck.',
                description:
                    'Notice after a phone scanned the QR code the Deck showed for a widget that needed a setting, when no scene shows that widget any more',
            }),
            // One notice, however often the effect runs.
            { id: `setup-link-gone-${widgetId}` },
        );
    }, [gone, formatMessage, widgetId]);

    if (found.state === 'loading') return <Loading active />;
    if (found.state === 'done') {
        return <Navigate to={found.data ?? URLS.pages.widgets.list} replace />;
    }
    return (
        <Page title={t.widgetInstance} parent={{ to: URLS.pages.widgets.list, title: t.widgets }} narrow>
            <LoadError
                title={formatMessage({
                    defaultMessage: 'The widget could not be found',
                    description:
                        'Notice after a phone scanned the QR code the Deck showed for a widget that needed a setting, when the device did not answer',
                })}
                error={found.error}
                onRetry={found.reload}
            />
        </Page>
    );
}

/** The link the Deck's setup card encodes in its QR code, as `bmc/src/web_links.rs` builds it. */
export const setupLinkRoute: RouteObject = { path: '/w/:widgetId', Component: WidgetSetupLink };
