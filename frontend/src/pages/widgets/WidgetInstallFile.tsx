import { useState } from 'react';
import { FormattedMessage, useIntl } from 'react-intl';

import { Button, FileUploader, InlineNotification, Link, Page, Section } from '@/components';
import { URLS } from '@/constants';
import { unloadGuard } from '@/lib/dom';
import { store } from '@/store';
import { usePageTitles } from '../titles';
import { installedPackageMessage, uploadWidgetPackage } from './widgetPackage';

type Install =
    | { kind: 'idle' }
    | { kind: 'installing' }
    | { kind: 'installed'; message: string }
    | { kind: 'failed'; reason: string };

export default function WidgetInstallFile() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const [file, setFile] = useState<null | File>(null);
    // A new key clears the chosen file after an install.
    const [uploaderKey, setUploaderKey] = useState(0);
    const [install, setInstall] = useState<Install>({ kind: 'idle' });
    const installing = install.kind === 'installing';

    const failed = (reason?: null | string): Install => ({
        kind: 'failed',
        reason:
            reason ||
            formatMessage({
                defaultMessage: 'The widget package could not be installed.',
                description: 'Notice when installing a widget package file failed without the device saying why',
            }),
    });

    const start = async (chosen: File) => {
        setInstall({ kind: 'installing' });
        const release = unloadGuard.enable();
        try {
            const upload = await uploadWidgetPackage(chosen);
            if (upload.kind === 'installed') {
                setInstall({ kind: 'installed', message: installedPackageMessage(formatMessage, upload.installed) });
                setFile(null);
                setUploaderKey(k => k + 1);
                return;
            }
            if (upload.status === 401) {
                // A lost session leaves the page; a renewed one shows the failure.
                await store.recheckSession();
                if (!store.state.sessionInfo.isAuthenticated) return;
            }
            setInstall(failed(upload.reason));
        } catch (error) {
            const timedOut = error instanceof DOMException && error.name === 'TimeoutError';
            setInstall(
                failed(
                    timedOut
                        ? formatMessage({
                              defaultMessage:
                                  'The device did not answer in time. The install may still finish; check the widget list in a moment.',
                              description: 'Notice when the device did not answer a widget package upload in time',
                          })
                        : null,
                ),
            );
        } finally {
            release();
        }
    };

    return (
        <Page title={t.widgetInstallFile} parent={{ to: URLS.pages.widgets.add, title: t.widgetAdd }} narrow>
            <Section
                actions={
                    <>
                        <Button
                            id="widget-package-install"
                            kind="danger"
                            disabled={!file}
                            loading={
                                installing &&
                                formatMessage({
                                    defaultMessage: 'Installing…',
                                    description: 'Status of a widget package file being uploaded and installed',
                                })
                            }
                            onClick={() => file && void start(file)}
                            children={formatMessage({
                                defaultMessage: 'Accept the risk and install',
                                description:
                                    'Button uploading the chosen widget package file, after the warning about its risk',
                            })}
                        />
                        {install.kind === 'installed' ? (
                            <Button
                                id="widget-package-list"
                                kind="secondary"
                                to={URLS.pages.widgets.list}
                                children={formatMessage({
                                    defaultMessage: 'Installed widgets',
                                    description:
                                        'Button after a widget package file was installed, opening the installed widgets',
                                })}
                            />
                        ) : null}
                    </>
                }
            >
                <InlineNotification
                    kind="warning"
                    lowContrast
                    stretch
                    hideCloseButton
                    title={formatMessage({
                        defaultMessage: 'Install only packages you trust',
                        description: 'Warning above the upload of a widget package file, which nobody has checked',
                    })}
                    children={formatMessage({
                        defaultMessage:
                            'Widget packages installed from a file are not checked by Braiins Forge. A malicious package can take over this device and anything it can reach on your network. Install only packages from a source you trust.',
                        description: 'Warning above the upload of a widget package file',
                    })}
                />
                <FormattedMessage
                    tagName="p"
                    defaultMessage="Upload the widget as a .nar archive of its package. See the <a>bmc-main repository</a> for instructions."
                    description="Above the upload of a widget package file; the tag is a link to the source repository and may move"
                    values={{ a: ch => <Link href={URLS.external.bmcMainRepository} external children={ch} /> }}
                />
                <div inert={installing}>
                    <FileUploader key={uploaderKey} id="widget-package-file" accept={['.nar']} onChange={setFile} />
                </div>
                {install.kind === 'failed' ? (
                    <InlineNotification kind="error" lowContrast stretch hideCloseButton children={install.reason} />
                ) : null}
                {install.kind === 'installed' ? (
                    <InlineNotification kind="success" lowContrast stretch hideCloseButton title={install.message} />
                ) : null}
            </Section>
        </Page>
    );
}
