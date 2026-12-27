import { useContext } from 'react';
import { useIntl } from 'react-intl';
import { Download, Reset, Restart } from '@carbon/icons-react';

import { Button, Section } from '@/components';
import { URLS } from '@/constants';
import AppContext from '@/context';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { usePageTitles } from '../titles';
import { SettingsPage } from './SettingsPage';

export default function SettingsDevice() {
    const { formatMessage } = useIntl();
    const { confirm } = useContext(AppContext);

    const restart = async () => {
        const sure = await confirm({
            size: 'sm',
            title: formatMessage({
                defaultMessage: 'Restart the Deck?',
                description: 'Title of the confirmation before restarting the Deck',
            }),
            message: formatMessage({
                defaultMessage: 'It is unavailable until it has started again, which takes about a minute.',
                description: 'Confirmation before restarting the Deck',
            }),
            confirmLabel: formatMessage({
                defaultMessage: 'Restart',
                description: 'Button confirming that the Deck restarts',
            }),
        });
        if (!sure) return;
        try {
            await pb.rpc.sys.reboot({});
            toast.success(
                formatMessage({
                    defaultMessage: 'The Deck is restarting.',
                    description: 'Toast after the Deck was asked to restart',
                }),
            );
        } catch ($) {
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The Deck could not be restarted.',
                        description: 'Toast when the Deck refused to restart, or did not answer',
                    }),
                ),
            );
        }
    };

    const reset = async () => {
        const sure = await confirm({
            size: 'sm',
            danger: true,
            title: formatMessage({
                defaultMessage: 'Reset the Deck to factory settings?',
                description: 'Title of the confirmation before a factory reset of the Deck',
            }),
            message: formatMessage({
                defaultMessage: 'Your settings and scenes are deleted. This cannot be undone.',
                description: 'Confirmation before a factory reset of the Deck',
            }),
            confirmLabel: formatMessage({
                defaultMessage: 'Reset',
                description: 'Button confirming a factory reset of the Deck',
            }),
        });
        if (!sure) return;
        try {
            await pb.rpc.sys.factoryReset({});
            toast.success(
                formatMessage({
                    defaultMessage: 'The Deck was reset to factory settings.',
                    description: 'Toast after a factory reset of the Deck',
                }),
            );
        } catch ($) {
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The Deck could not be reset.',
                        description: 'Toast when the Deck refused a factory reset, or did not answer',
                    }),
                ),
            );
        }
    };

    return (
        <SettingsPage title={usePageTitles().settingsDevice}>
            <Section
                title={formatMessage({
                    defaultMessage: 'Support archive',
                    description: 'Heading above the download of the Deck’s logs and diagnostics for troubleshooting',
                })}
                actions={
                    <Button
                        id="settings-support-archive"
                        kind="tertiary"
                        icon={Download}
                        href={URLS.api.supportArchive}
                        download
                        children={formatMessage({
                            defaultMessage: 'Download the support archive',
                            description: 'Button downloading a file of the Deck’s logs and diagnostics',
                        })}
                    />
                }
                children={
                    <p
                        children={formatMessage({
                            defaultMessage: 'A file of the Deck’s logs and diagnostics, for troubleshooting.',
                            description: 'Text above the button downloading the support archive',
                        })}
                    />
                }
            />
            <Section
                title={formatMessage({
                    defaultMessage: 'Restart',
                    description: 'Heading above the button restarting the Deck',
                })}
                actions={
                    <Button
                        id="settings-restart"
                        kind="tertiary"
                        icon={Restart}
                        onClick={() => void restart()}
                        children={formatMessage({
                            defaultMessage: 'Restart the Deck',
                            description: 'Button restarting the Deck, after a confirmation',
                        })}
                    />
                }
                children={
                    <p
                        children={formatMessage({
                            defaultMessage: 'The Deck is unavailable for about a minute while it restarts.',
                            description: 'Text above the button restarting the Deck',
                        })}
                    />
                }
            />
            <Section
                title={formatMessage({
                    defaultMessage: 'Factory reset',
                    description: 'Heading above the button resetting the Deck to its factory settings',
                })}
                actions={
                    <Button
                        id="settings-factory-reset"
                        kind="danger--tertiary"
                        icon={Reset}
                        onClick={() => void reset()}
                        children={formatMessage({
                            defaultMessage: 'Reset to factory settings',
                            description: 'Button resetting the Deck to its factory settings, after a confirmation',
                        })}
                    />
                }
                children={
                    <p
                        children={formatMessage({
                            defaultMessage: 'Deletes your settings and scenes, and starts the Deck as new.',
                            description: 'Text above the button resetting the Deck to its factory settings',
                        })}
                    />
                }
            />
        </SettingsPage>
    );
}
