import { useState } from 'react';
import { escape } from 'es-toolkit';
import { useIntl } from 'react-intl';
import { useNavigate } from 'react-router';
import { CheckmarkOutline, DocumentImport, Download } from '@carbon/icons-react';

import { Button, Empty, InlineNotification, Loading, LoadError, Page, Section } from '@/components';
import { URLS } from '@/constants';
import { useLoad } from '@/lib/react/hooks';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { usePageTitles } from '../titles';

import { WidgetPicture } from './WidgetPicture';

import css from './WidgetAdd.scss';

const loadCatalog = (signal: AbortSignal) => pb.rpc.upgrade.getInstallableWidgets({}, { signal });

export default function WidgetAdd() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const catalog = useLoad(loadCatalog);

    return (
        <Page title={t.widgetAdd} parent={{ to: URLS.pages.widgets.list, title: t.widgets }} narrow>
            <Section
                title={formatMessage({
                    defaultMessage: 'From the catalog',
                    description: 'Heading above the widgets the online catalog offers to install',
                })}
            >
                {catalog.state === 'loading' ? <Loading active /> : null}
                {catalog.state === 'failed' ? (
                    <LoadError
                        title={formatMessage({
                            defaultMessage: 'The catalog could not be loaded',
                            description: 'Notice in place of the widget catalog when the device could not list it',
                        })}
                        error={catalog.error}
                        onRetry={catalog.reload}
                    />
                ) : null}
                {catalog.state === 'done' ? <Catalog widgets={catalog.data.widgets} /> : null}
            </Section>
            <Section
                title={formatMessage({
                    defaultMessage: 'From a file',
                    description: 'Heading above the way to install a widget package from a file',
                })}
                actions={
                    <Button
                        id="widget-add-file"
                        kind="secondary"
                        icon={DocumentImport}
                        to={URLS.pages.widgets.addFile}
                        children={formatMessage({
                            defaultMessage: 'Install from a file',
                            description: 'Button opening the page that installs a widget package from a file',
                        })}
                    />
                }
            >
                <p
                    children={formatMessage({
                        defaultMessage:
                            'Install a widget someone gave you as a package file. Braiins Forge does not check these packages.',
                        description: 'Explains installing a widget from a file, above the button that starts it',
                    })}
                />
            </Section>
        </Page>
    );
}

function Catalog({ widgets }: { widgets: pb.InstallableWidget[] }) {
    const { formatMessage } = useIntl();
    const navigate = useNavigate();
    const [installing, setInstalling] = useState<null | string>(null);
    const [refusals, setRefusals] = useState<Record<string, string>>({});

    if (!widgets.length) {
        return (
            <Empty
                icon={CheckmarkOutline}
                iconSize={32}
                fullWidth
                message={formatMessage({
                    defaultMessage: 'Every widget in the catalog is installed.',
                    description: 'In place of the widget catalog when the Deck has all it offers',
                })}
            />
        );
    }

    const install = async (widget: pb.InstallableWidget) => {
        setInstalling(widget.packageName);
        setRefusals(({ [widget.packageName]: _, ...rest }) => rest);
        try {
            await pb.rpc.upgrade.installWidget({ value: widget.packageName });
            // Toasts render HTML and the name comes from the catalog.
            toast.success(
                formatMessage(
                    {
                        defaultMessage: '{name} is installed.',
                        description: 'Toast after a widget from the catalog was installed',
                    },
                    { name: escape(widget.displayName) },
                ),
            );
            await navigate(widget.uid ? URLS.pages.widgets.detail(widget.uid) : URLS.pages.widgets.list);
        } catch ($) {
            setInstalling(null);
            setRefusals(r => ({
                ...r,
                [widget.packageName]: pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The widget could not be installed.',
                        description: 'Notice under a catalog widget when installing it failed without saying why',
                    }),
                ),
            }));
        }
    };

    return (
        <ul
            className={css.catalog}
            aria-label={formatMessage({
                defaultMessage: 'Widget catalog',
                description: 'Screen-reader name of the list of widgets the online catalog offers',
            })}
        >
            {widgets.map(widget => (
                <li key={widget.packageName} className={css.entry}>
                    <div className={css.header}>
                        <WidgetPicture src={widget.icon} size="large" />
                        <div className={css.names}>
                            <span className={css.name} children={widget.displayName} />
                            {widget.subname ? <span className={css.meta} children={widget.subname} /> : null}
                            <span
                                className={css.meta}
                                children={formatMessage(
                                    {
                                        defaultMessage: 'Version {version}',
                                        description: 'Version of a widget the catalog offers; version is like 1.2.0',
                                    },
                                    { version: widget.version },
                                )}
                            />
                        </div>
                    </div>
                    {widget.description ? <p className={css.text} children={widget.description} /> : null}
                    {refusals[widget.packageName] ? (
                        <InlineNotification
                            kind="error"
                            lowContrast
                            stretch
                            hideCloseButton
                            children={refusals[widget.packageName]}
                        />
                    ) : null}
                    <Button
                        id={`widget-install-${widget.packageName}`}
                        className={css.action}
                        icon={Download}
                        loading={installing === widget.packageName}
                        disabled={installing != null}
                        onClick={() => void install(widget)}
                        aria-label={formatMessage(
                            {
                                defaultMessage: 'Install {name}',
                                description:
                                    'Screen-reader name of the Install button of a catalog widget; name is the widget’s',
                            },
                            { name: widget.displayName },
                        )}
                        children={formatMessage({
                            defaultMessage: 'Install',
                            description: 'Button installing a widget from the catalog',
                        })}
                    />
                </li>
            ))}
        </ul>
    );
}
