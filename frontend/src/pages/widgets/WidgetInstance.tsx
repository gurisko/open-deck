import { useCallback, useEffect, useState } from 'react';
import { escape } from 'es-toolkit';
import invariant from 'invariant';
import { useIntl } from 'react-intl';
import { useNavigate, useParams } from 'react-router';

import { Button, InlineNotification, Loading, LoadError, Page, SaveBar, Section } from '@/components';
import { URLS } from '@/constants';
import { useLeaveGuard, useLoad } from '@/lib/react/hooks';
import { sceneLabel, sceneWidgets, widgetCell } from '@/lib/scenes';
import { toast } from '@/lib/toast';
import { uploads, useUploadsVersion } from '@/lib/uploads';
import { ownValue } from '@/lib/ts';
import * as pb from '@/proto';
import * as fn from '@/pages/workspace/Display/fn';
import { WidgetManifestForm } from '@/pages/workspace/Display/components/FormWidgetManifest';
import { usePageTitles } from '../titles';
import { useWidgetSettings } from './widgetSettings';

interface Ready {
    kind: 'ready';
    name: string;
    // Every installed widget's name by its uid, for naming the scene.
    names: Map<string, string>;
    scene: pb.Scene;
    widget: pb.Widget;
    manifest: pb.WidgetManifest;
    accounts: null | pb.Account[];
    credentialTypes: pb.CredentialTypeLookup;
    timezones: pb.Timezone[];
}

type Instance =
    | Ready
    // No scene has this widget at this place any more.
    | { kind: 'missing' }
    | { kind: 'not-installed'; listing?: pb.InstallableWidget };

async function loadInstance(uid: string, widgetId: string, signal: AbortSignal): Promise<Instance> {
    const [{ widgets }, { scenes }] = await Promise.all([
        pb.rpc.upgrade.listInstalledWidgets({}, { signal }),
        pb.rpc.scenes.getScenes({}, { signal }),
    ]);
    const scene = scenes.find(s => sceneWidgets(s).some(w => w.id === widgetId && w.config?.widgetUid === uid));
    const widget = scene && sceneWidgets(scene).find(w => w.id === widgetId);
    if (!scene || !widget) return { kind: 'missing' };

    const installed = widgets.find(w => w.uid === uid);
    if (!installed) {
        // Only for the Install button: without the catalog the page still says what is wrong.
        const listing = await pb.rpc.upgrade
            .getInstallableWidgets({}, { signal })
            .then(r => r.widgets.find(w => w.uid === uid))
            .catch(() => undefined);
        return { kind: 'not-installed', listing };
    }

    const manifest = await pb.rpc.scenes.getWidgetManifest({ value: uid }, { signal });
    const takesAccounts = manifest.credentials.length > 0;
    // Each is a nicety the form copes without: no time zones to pick, accounts it says are not loaded.
    const [accounts, credentialTypes, timezones] = await Promise.all([
        takesAccounts
            ? pb.rpc.accounts
                  .getAllAccounts({}, { signal })
                  .then(r => r.accounts)
                  .catch(() => null)
            : [],
        takesAccounts
            ? pb.rpc.credentials
                  .getCredentialTypes({}, { signal })
                  .then(r => new Map(r.credentialTypes.map(t => [t.id, t])))
                  .catch(() => new Map())
            : new Map(),
        pb.rpc.sys
            .getTimezoneList({}, { signal })
            .then(r => r.timezones)
            .catch(() => []),
    ]);
    const names = new Map(widgets.filter(w => w.uid).map(w => [w.uid, w.displayName]));
    return {
        kind: 'ready',
        name: installed.displayName,
        names,
        scene,
        widget,
        manifest,
        accounts,
        credentialTypes,
        timezones,
    };
}

export default function WidgetInstance() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const { uid, widgetId } = useParams();
    invariant(uid && widgetId, 'BUG: the widget instance route has a uid and a widget id');
    const load = useCallback((signal: AbortSignal) => loadInstance(uid, widgetId, signal), [uid, widgetId]);
    const instance = useLoad(load);

    if (instance.state === 'done' && instance.data.kind === 'ready') {
        const ready = instance.data;
        return (
            <Editor
                key={`${ready.scene.id}/${ready.widget.id}`}
                instance={ready}
                parent={{ to: URLS.pages.widgets.detail(uid), title: ready.name }}
            />
        );
    }

    // Without a page header, which would name a page to go back to before the widget's name is known.
    if (instance.state === 'loading') return <Loading active />;

    const listing =
        instance.state === 'done' && instance.data.kind === 'not-installed' ? instance.data.listing : undefined;
    return (
        <Page
            title={listing?.displayName ?? t.widgetInstance}
            parent={{ to: URLS.pages.widgets.detail(uid), title: t.widget }}
            narrow
        >
            {instance.state === 'failed' ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The widget’s settings could not be loaded',
                        description: 'Notice in place of a placed widget’s settings when the device did not answer',
                    })}
                    error={instance.error}
                    onRetry={instance.reload}
                />
            ) : null}
            {instance.state === 'done' && instance.data.kind === 'missing' ? (
                <InlineNotification
                    kind="info"
                    lowContrast
                    stretch
                    hideCloseButton
                    title={formatMessage({
                        defaultMessage: 'This widget is no longer on that scene',
                        description:
                            'Notice on the settings page of a placed widget whose scene, a screen of widgets, no longer shows it',
                    })}
                />
            ) : null}
            {instance.state === 'done' && instance.data.kind === 'not-installed' ? (
                <NotInstalled listing={listing} onInstalled={instance.reload} />
            ) : null}
        </Page>
    );
}

function NotInstalled({ listing, onInstalled }: { listing?: pb.InstallableWidget; onInstalled(): void }) {
    const { formatMessage } = useIntl();
    const [installing, setInstalling] = useState(false);
    const [refusal, setRefusal] = useState<null | string>(null);

    const install = async (widget: pb.InstallableWidget) => {
        setInstalling(true);
        setRefusal(null);
        try {
            await pb.rpc.upgrade.installWidget({ value: widget.packageName });
            // Toasts render HTML and the name comes from the catalog.
            toast.success(
                formatMessage(
                    {
                        defaultMessage: '{name} is installed.',
                        description: 'Toast after a widget missing from the Deck was installed from its settings page',
                    },
                    { name: escape(widget.displayName) },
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
                            'Notice on a placed widget’s settings page when installing it failed without saying why',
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
                        id="widget-instance-install"
                        loading={installing}
                        onClick={() => void install(listing)}
                        children={formatMessage(
                            {
                                defaultMessage: 'Install {name}',
                                description:
                                    'Button on the settings page of a placed widget the Deck lacks, installing it from the catalog',
                            },
                            { name: listing.displayName },
                        )}
                    />
                ) : (
                    <Button
                        id="widget-instance-catalog"
                        kind="secondary"
                        to={URLS.pages.widgets.add}
                        children={formatMessage({
                            defaultMessage: 'Find it in the catalog',
                            description:
                                'Button on the settings page of a placed widget the Deck lacks and the catalog does not list, opening the catalog',
                        })}
                    />
                )
            }
        >
            <InlineNotification
                kind="info"
                lowContrast
                stretch
                hideCloseButton
                title={formatMessage({
                    defaultMessage: 'This widget is not installed',
                    description:
                        'Notice on the settings page of a widget a scene still shows but the Deck no longer has',
                })}
                children={formatMessage({
                    defaultMessage: 'Install it to change its settings here.',
                    description: 'Under the notice that a placed widget is not installed',
                })}
            />
            {refusal ? (
                <InlineNotification kind="error" lowContrast stretch hideCloseButton children={refusal} />
            ) : null}
        </Section>
    );
}

/** Keeps the widget's scene on the device screen while the page is open; says so when the device stops. */
function useScenePreview(sceneId: string): null | string {
    const intl = useIntl();
    const [lost, setLost] = useState<null | string>(null);
    useEffect(() => {
        const controller = new AbortController();
        void (async () => {
            try {
                for await (const _ of pb.rpc.scenes.previewScene({ value: sceneId }, { signal: controller.signal })) {
                    setLost(null);
                }
            } catch ($) {
                if (pb.abort.is($)) return;
                setLost(
                    fn.runningWidgetLimitErrorMessage(intl, $) ??
                        intl.formatMessage({
                            defaultMessage: 'The Deck stopped showing the preview. Saving still works.',
                            description:
                                'Notice on a widget’s settings page when the device screen no longer shows the scene being edited',
                        }),
                );
            }
        })();
        return () => controller.abort();
    }, [sceneId, intl]);
    return lost;
}

/** A form's pictures: the uploads it waits on, kept from being dropped while it shows them. */
function useFormUploads(manifest: pb.WidgetManifest, params: fn.FormifiedParams): boolean {
    useUploadsVersion();
    useEffect(() => {
        uploads.forgetRefusals();
        // A picture still being read as the page closes would upload for a form no one saves.
        return () => uploads.abortAll();
    }, []);
    const named = fn.fileHashes(manifest, params).join(' ');
    useEffect(() => {
        const releases = named
            .split(' ')
            .filter(Boolean)
            .map(hash => uploads.want(hash));
        return () => {
            for (const release of releases) release();
        };
    }, [named]);
    return fn.uploadsPending(manifest, params);
}

function Editor({ instance, parent }: { instance: Ready; parent: { to: string; title: string } }) {
    const { formatMessage } = useIntl();
    const navigate = useNavigate();
    const { scene, widget, manifest, accounts } = instance;
    const settings = useWidgetSettings({ sceneId: scene.id, widget, manifest, accounts });
    const { form } = settings;
    useLeaveGuard(form.dirty, settings.rollback);
    const previewLost = useScenePreview(scene.id);
    const uploading = useFormUploads(manifest, form.params);

    const save = async () => {
        if (!(await settings.save())) return;
        toast.success(
            formatMessage({
                defaultMessage: 'Settings saved.',
                description: 'Toast after a widget’s settings on one scene were saved',
            }),
        );
    };

    // The cell tells apart two of the same widget on one scene, which share the scene's name.
    const placementSubtitle = () => {
        const sceneName = sceneLabel(scene, id => instance.names.get(id), formatMessage);
        const cell = widgetCell(scene, widget);
        if (!cell) {
            return formatMessage(
                {
                    defaultMessage: 'On {scene}',
                    description:
                        'Under a widget’s name on its settings page: the scene, filled by this widget alone, these settings are for; scene names it, like “Clock”',
                },
                { scene: sceneName },
            );
        }
        return formatMessage(
            {
                defaultMessage: 'On {scene}, row {row}, column {column}',
                description:
                    'Under a widget’s name on its settings page: the scene these settings are for and where the widget sits on it; scene names it by its widgets, like “Clock · Weather”; row and column count from 1',
            },
            { scene: sceneName, ...cell },
        );
    };

    // A binding that fits no account would only earn a refusal from the device.
    const misbound =
        !!accounts &&
        manifest.credentials.some(slot => fn.isMisbound(slot, accounts, ownValue(settings.bindings, slot.key) ?? ''));
    const blocked = fn.hasFieldErrors(form.errors, manifest) || misbound || uploading;

    return (
        <Page title={instance.name} subtitle={placementSubtitle()} parent={parent} narrow>
            {previewLost ? (
                <InlineNotification kind="warning" lowContrast stretch hideCloseButton title={previewLost} />
            ) : null}
            <WidgetManifestForm
                manifest={manifest}
                params={form.params}
                errors={form.errors}
                onParamChange={settings.changeParam}
                timezones={instance.timezones}
                accounts={accounts}
                credentialTypes={instance.credentialTypes}
                credentialBindings={settings.bindings}
                onCredentialBindingChange={settings.changeBinding}
            />
            {form.refusal ? (
                <InlineNotification kind="error" lowContrast stretch hideCloseButton children={form.refusal} />
            ) : null}
            <SaveBar
                onSave={() => void save()}
                onCancel={() => void navigate(parent.to)}
                saveDisabled={!form.dirty || blocked}
                saving={settings.saving}
            />
        </Page>
    );
}
