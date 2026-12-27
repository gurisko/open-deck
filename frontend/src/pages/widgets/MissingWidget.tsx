import { useState } from 'react';
import { useIntl } from 'react-intl';

import { Button, InlineNotification, Section } from '@/components';
import { URLS } from '@/constants';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';

export interface MissingWidgetProps {
    // Prefixes the ids of its buttons.
    id: string;
    kind: 'info' | 'warning';
    // The catalog's listing of the widget, which the Install button needs; `undefined` when it lists none.
    listing?: pb.InstallableWidget;
    title: string;
    text: string;
    onInstalled(): void;
}

/** Says a placed widget is not installed, with a button that installs it from the catalog, or finds it there. */
export function MissingWidget({ id, kind, listing, title, text, onInstalled }: MissingWidgetProps) {
    const { formatMessage } = useIntl();
    const [installing, setInstalling] = useState(false);
    const [refusal, setRefusal] = useState<null | string>(null);

    const install = async (widget: pb.InstallableWidget) => {
        setInstalling(true);
        setRefusal(null);
        try {
            await pb.rpc.upgrade.installWidget({ value: widget.packageName });
            toast.success(
                formatMessage(
                    {
                        defaultMessage: '{name} is installed.',
                        description:
                            'Toast after a widget a scene shows, but the Deck lacked, was installed from the catalog',
                    },
                    { name: widget.displayName },
                ),
            );
            onInstalled();
        } catch ($) {
            setInstalling(false);
            setRefusal(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The widget could not be installed.',
                        description:
                            'Notice when installing a widget a scene shows, but the Deck lacks, failed without saying why',
                    }),
                ),
            );
        }
    };

    return (
        <Section
            actions={
                listing ? (
                    <Button
                        id={`${id}-install`}
                        loading={installing}
                        onClick={() => void install(listing)}
                        children={formatMessage(
                            {
                                defaultMessage: 'Install {name}',
                                description:
                                    'Button installing from the catalog a widget a scene shows but the Deck lacks; name is the widget’s',
                            },
                            { name: listing.displayName },
                        )}
                    />
                ) : (
                    <Button
                        id={`${id}-catalog`}
                        kind="secondary"
                        to={URLS.pages.widgets.add}
                        children={formatMessage({
                            defaultMessage: 'Find it in the catalog',
                            description:
                                'Button opening the catalog, for a widget a scene shows but the Deck lacks and the catalog does not list',
                        })}
                    />
                )
            }
        >
            <InlineNotification kind={kind} lowContrast stretch hideCloseButton title={title} children={text} />
            {refusal ? (
                <InlineNotification kind="error" lowContrast stretch hideCloseButton children={refusal} />
            ) : null}
        </Section>
    );
}
