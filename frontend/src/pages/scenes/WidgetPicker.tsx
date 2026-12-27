import { useIntl } from 'react-intl';
import { Application } from '@carbon/icons-react';

import { Empty, LinkList, Section } from '@/components';
import { URLS } from '@/constants';
import type * as pb from '@/proto';
import { WidgetPicture } from '../widgets/WidgetPicture';

export interface WidgetPickerProps {
    // The installed widgets to offer, each leading to `hrefFor` its uid.
    installed: pb.WidgetManifest[];
    hrefFor(uid: string): string;
    // Widgets the catalog offers that are not installed, which the catalog page installs.
    notInstalled: pb.InstallableWidget[];
}

/** The widgets a scene can take, installed ones first, then those that need installing. */
export function WidgetPicker({ installed, hrefFor, notInstalled }: WidgetPickerProps) {
    const { formatMessage } = useIntl();
    return (
        <>
            <Section
                title={formatMessage({
                    defaultMessage: 'Installed',
                    description: 'Heading above the installed widgets offered for a scene',
                })}
            >
                {installed.length ? (
                    <LinkList
                        label={formatMessage({
                            defaultMessage: 'Installed widgets',
                            description: 'Screen-reader name of the installed widgets offered for a scene',
                        })}
                        items={installed.map(manifest => ({
                            to: hrefFor(manifest.uid),
                            label: manifest.subname ? `${manifest.name} ${manifest.subname}` : manifest.name,
                            media: <WidgetPicture src={manifest.iconUrl} size="row" />,
                            description: manifest.description || undefined,
                        }))}
                    />
                ) : (
                    <Empty
                        icon={Application}
                        iconSize={32}
                        title={formatMessage({
                            defaultMessage: 'No installed widget fits here',
                            description: 'Shown in place of the installed widgets offered for a scene when none fits',
                        })}
                    />
                )}
            </Section>
            {notInstalled.length ? (
                <Section
                    title={formatMessage({
                        defaultMessage: 'Not installed yet',
                        description: 'Heading above catalog widgets offered for a scene that must be installed first',
                    })}
                >
                    <LinkList
                        label={formatMessage({
                            defaultMessage: 'Widgets to install',
                            description:
                                'Screen-reader name of the catalog widgets that must be installed before a scene can show them',
                        })}
                        items={notInstalled.map(widget => ({
                            id: widget.uid,
                            to: URLS.pages.widgets.add,
                            label: widget.displayName,
                            media: <WidgetPicture src={widget.icon} size="row" />,
                            description: formatMessage({
                                defaultMessage: 'Install it from the catalog first',
                                description:
                                    'Under a widget offered for a scene that is not installed; the row opens the catalog',
                            }),
                        }))}
                    />
                </Section>
            ) : null}
        </>
    );
}
