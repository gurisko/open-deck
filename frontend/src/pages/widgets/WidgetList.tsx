import { useIntl } from 'react-intl';
import { Add, Application } from '@carbon/icons-react';

import { Button, InlineNotification, LinkList, Loading, LoadError, Page } from '@/components';
import { URLS } from '@/constants';
import { useLoad } from '@/lib/react/hooks';
import * as pb from '@/proto';
import { usePageTitles } from '../titles';
import { widgetKey } from './widgets';
import { WidgetStatus } from './WidgetStatus';

import css from './WidgetList.scss';

const loadInstalled = (signal: AbortSignal) => pb.rpc.upgrade.listInstalledWidgets({}, { signal });

export default function WidgetList() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const installed = useLoad(loadInstalled);

    const add = (
        <Button
            id="widgets-add"
            to={URLS.pages.widgets.add}
            icon={Add}
            children={formatMessage({
                defaultMessage: 'Add a widget',
                description: 'Button at the top of the installed widgets, opening the catalog to install another',
            })}
        />
    );

    return (
        <Page title={t.widgets} narrow actions={add}>
            {installed.state === 'loading' ? <Loading active /> : null}
            {installed.state === 'failed' ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The widgets could not be loaded',
                        description: 'Notice in place of the installed widgets when the device did not list them',
                    })}
                    error={installed.error}
                    onRetry={installed.reload}
                />
            ) : null}
            {installed.state === 'done' ? (
                <div className={css.content}>
                    {installed.data.catalogReachable ? null : (
                        <InlineNotification
                            kind="info"
                            lowContrast
                            stretch
                            hideCloseButton
                            title={formatMessage({
                                defaultMessage: 'The widget catalog cannot be reached',
                                description:
                                    'Notice above the installed widgets when the Deck cannot reach the online catalog',
                            })}
                            children={formatMessage({
                                defaultMessage: 'Updates are not shown until the Deck can reach it again.',
                                description:
                                    'Notice above the installed widgets, after saying the online widget catalog cannot be reached',
                            })}
                        />
                    )}
                    <LinkList
                        label={formatMessage({
                            defaultMessage: 'Installed widgets',
                            description: 'Screen-reader name of the list of the widgets installed on the Deck',
                        })}
                        items={installed.data.widgets.map(widget => ({
                            to: URLS.pages.widgets.detail(widgetKey(widget)),
                            label: widget.displayName,
                            image: widget.icon,
                            icon: Application,
                            description: <WidgetSummary widget={widget} />,
                        }))}
                    />
                </div>
            ) : null}
        </Page>
    );
}

function WidgetSummary({ widget }: { widget: pb.InstalledWidget }) {
    const { formatMessage } = useIntl();
    const count = widget.usedInScenes.length;
    return (
        <>
            <span
                className={css.line}
                children={formatMessage(
                    {
                        defaultMessage: 'Version {version}',
                        description: 'Installed version of a widget, in the list of widgets; version is like 1.2.0',
                    },
                    { version: widget.version },
                )}
            />
            <WidgetStatus widget={widget} />
            <span
                className={css.line}
                children={formatMessage(
                    {
                        defaultMessage:
                            '{count, plural, =0 {Not on any scene} one {On {count} scene} other {On {count} scenes}}',
                        description:
                            'How many scenes, screens the Deck cycles through, show a widget; in the list of widgets',
                    },
                    { count },
                )}
            />
        </>
    );
}
