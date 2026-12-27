import { useCallback, useContext, useEffect, useRef, useState } from 'react';
import { escape } from 'es-toolkit';
import invariant from 'invariant';
import { useIntl } from 'react-intl';
import { useNavigate, useParams } from 'react-router';
import { TrashCan, Upgrade } from '@carbon/icons-react';

import { Button, InlineNotification, LinkList, Loading, LoadError, Page } from '@/components';
import { URLS } from '@/constants';
import AppContext from '@/context';
import { unloadGuard } from '@/lib/dom';
import { useLoad } from '@/lib/react/hooks';
import { getTimestamp } from '@/lib/time';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { UpgradeStepper } from '@/pages/workspace/Settings/components/SectionUpgrade/UpgradeStepper';
import { usePageTitles } from '../titles';
import { type UpdateProgress, updateWidget } from './update';
import { hasUpdate } from './widgets';
import { WidgetStatus } from './WidgetStatus';

import css from './WidgetDetail.scss';

interface Detail {
    widget: pb.InstalledWidget | undefined;
    scenes: pb.Scene[];
    description: string | undefined;
}

async function loadDetail(key: string, signal: AbortSignal): Promise<Detail> {
    const [{ widgets }, { scenes }] = await Promise.all([
        pb.rpc.upgrade.listInstalledWidgets({}, { signal }),
        pb.rpc.scenes.getScenes({}, { signal }),
    ]);
    const widget = widgets.find(w => w.uid === key) ?? widgets.find(w => !w.uid && w.packageName === key);
    // The description is a nicety: a manifest that fails to load leaves the rest of the page.
    const description = widget?.uid
        ? await pb.rpc.scenes
              .getWidgetManifest({ value: widget.uid }, { signal })
              .then(manifest => manifest.description || undefined)
              .catch(() => undefined)
        : undefined;
    return { widget, scenes, description };
}

export default function WidgetDetail() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const { uid: key } = useParams();
    invariant(key, 'BUG: the widget route has a uid');
    const load = useCallback((signal: AbortSignal) => loadDetail(key, signal), [key]);
    const detail = useLoad(load);
    const parent = { to: URLS.pages.widgets.list, title: t.widgets };

    if (detail.state !== 'done' || !detail.data.widget) {
        return (
            <Page title={t.widget} parent={parent} narrow>
                {detail.state === 'loading' ? <Loading active /> : null}
                {detail.state === 'failed' ? (
                    <LoadError
                        title={formatMessage({
                            defaultMessage: 'The widget could not be loaded',
                            description: 'Notice in place of a widget’s page when the device did not answer for it',
                        })}
                        error={detail.error}
                        onRetry={detail.reload}
                    />
                ) : null}
                {detail.state === 'done' ? <NotInstalled /> : null}
            </Page>
        );
    }

    const { widget, scenes, description } = detail.data;
    return (
        <Page title={widget.displayName} parent={parent} narrow>
            <div className={css.root}>
                <div className={css.summary}>
                    {widget.icon ? <img src={widget.icon} alt="" className={css.icon} /> : null}
                    <div className={css.facts}>
                        <span
                            children={formatMessage(
                                {
                                    defaultMessage: 'Version {version}',
                                    description: 'Installed version of a widget, on its page; version is like 1.2.0',
                                },
                                { version: widget.version },
                            )}
                        />
                        <WidgetStatus widget={widget} />
                    </div>
                </div>
                {description ? <p className={css.description} children={description} /> : null}
                <UpdateSection widget={widget} onUpdated={detail.reload} />
                {widget.uid ? <Placements widget={widget} scenes={scenes} /> : null}
                {widget.removable ? <RemoveSection widget={widget} /> : null}
            </div>
        </Page>
    );
}

function NotInstalled() {
    const { formatMessage } = useIntl();
    return (
        <div className={css.root}>
            <InlineNotification
                kind="info"
                lowContrast
                stretch
                hideCloseButton
                title={formatMessage({
                    defaultMessage: 'This widget is not installed',
                    description: 'Notice on the page of a widget the Deck does not have, such as one just removed',
                })}
            />
            <LinkList
                label={formatMessage({
                    defaultMessage: 'Where to go instead',
                    description: 'Screen-reader name of the links shown on the page of a widget that is not installed',
                })}
                items={[
                    {
                        to: URLS.pages.widgets.list,
                        label: formatMessage({
                            defaultMessage: 'Installed widgets',
                            description: 'Link on the page of a widget that is not installed, to the installed ones',
                        }),
                    },
                    {
                        to: URLS.pages.widgets.add,
                        label: formatMessage({
                            defaultMessage: 'Add a widget',
                            description: 'Link on the page of a widget that is not installed, to the widget catalog',
                        }),
                    },
                ]}
            />
        </div>
    );
}

type UpdateState =
    | { kind: 'idle' }
    | { kind: 'running'; progress: UpdateProgress; startTime: number }
    | { kind: 'updated'; version: string }
    | { kind: 'up-to-date' }
    | { kind: 'failed'; reason: string };

function UpdateSection({ widget, onUpdated }: { widget: pb.InstalledWidget; onUpdated(): void }) {
    const { formatMessage } = useIntl();
    const [state, setState] = useState<UpdateState>({ kind: 'idle' });
    const running = useRef<AbortController>(null);
    useEffect(() => () => running.current?.abort(), []);

    const name = widget.displayName;
    const version = widget.availableVersion;
    if (version == null && (state.kind === 'idle' || state.kind === 'failed')) return null;

    const start = async (target: string) => {
        const controller = new AbortController();
        running.current = controller;
        const release = unloadGuard.enable();
        const startTime = getTimestamp();
        setState({ kind: 'running', progress: { packagePhase: null, download: null }, startTime });
        try {
            const outcome = await updateWidget(widget.packageName, controller.signal, progress =>
                setState({ kind: 'running', progress, startTime }),
            );
            setState(outcome === 'updated' ? { kind: 'updated', version: target } : { kind: 'up-to-date' });
            onUpdated();
        } catch ($) {
            if (pb.abort.is($)) return;
            setState({
                kind: 'failed',
                reason: pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The update did not finish.',
                        description: 'Notice on a widget’s page when its update failed without saying why',
                    }),
                ),
            });
        } finally {
            release();
        }
    };

    return (
        <section className={css.section}>
            <h2
                className={css.heading}
                children={formatMessage({
                    defaultMessage: 'Update',
                    description: 'Heading on a widget’s page above its update',
                })}
            />
            {state.kind === 'running' ? (
                <UpgradeStepper
                    shape="package"
                    firmwarePhase={null}
                    packagePhase={state.progress.packagePhase}
                    download={state.progress.download}
                    startTime={state.startTime}
                />
            ) : null}
            {state.kind === 'updated' ? (
                <InlineNotification
                    kind="success"
                    lowContrast
                    stretch
                    hideCloseButton
                    title={formatMessage(
                        {
                            defaultMessage: '{name} is updated to {version}.',
                            description: 'Notice on a widget’s page once its update finished; version is like 1.2.0',
                        },
                        { name, version: state.version },
                    )}
                />
            ) : null}
            {state.kind === 'up-to-date' ? (
                <InlineNotification
                    kind="info"
                    lowContrast
                    stretch
                    hideCloseButton
                    title={formatMessage(
                        {
                            defaultMessage: '{name} is already up to date.',
                            description: 'Notice on a widget’s page when the device found no update to install',
                        },
                        { name },
                    )}
                />
            ) : null}
            {state.kind === 'failed' ? (
                <InlineNotification kind="error" lowContrast stretch hideCloseButton children={state.reason} />
            ) : null}
            {version != null && state.kind !== 'running' ? (
                <UpdateOffer widget={widget} version={version} onStart={() => void start(version)} />
            ) : null}
        </section>
    );
}

function UpdateOffer({ widget, version, onStart }: { widget: pb.InstalledWidget; version: string; onStart(): void }) {
    const { formatMessage } = useIntl();
    if (hasUpdate(widget) && !widget.builtin) {
        return (
            <Button
                id="widget-update"
                className={css.action}
                icon={Upgrade}
                onClick={onStart}
                children={formatMessage(
                    {
                        defaultMessage: 'Update to {version}',
                        description: 'Button on a widget’s page installing its newer version; version is like 1.2.0',
                    },
                    { version },
                )}
            />
        );
    }
    const reason = widget.builtin
        ? formatMessage(
              {
                  defaultMessage: 'Version {version} comes with the next system update.',
                  description:
                      'On the page of a built-in widget, which only a system update updates; version is like 1.2.0',
              },
              { version },
          )
        : formatMessage(
              {
                  defaultMessage: 'Version {version} needs a newer system. Update the system first.',
                  description: 'On a widget’s page when its newer version needs a system update; version is like 1.2.0',
              },
              { version },
          );
    return (
        <div className={css.offer}>
            <p children={reason} />
            <Button
                id="widget-system-updates"
                className={css.action}
                kind="secondary"
                to={URLS.pages.settings.section('updates')}
                children={formatMessage({
                    defaultMessage: 'System updates',
                    description: 'Button on a widget’s page opening the settings section for system updates',
                })}
            />
        </div>
    );
}

interface Placement {
    scene: pb.Scene;
    number: number;
    widget: pb.Widget;
}

/** Every place `uid` is shown, with the scene's 1-based place in the scene list. */
function placementsOf(uid: string, scenes: pb.Scene[]): Placement[] {
    return scenes.flatMap((scene, index) => {
        const { kind } = scene;
        const widgets =
            kind.case === 'fullscreen'
                ? kind.value.widget
                    ? [kind.value.widget]
                    : []
                : kind.case === 'combined'
                  ? kind.value.widgets
                  : [];
        return widgets.filter(w => w.config?.widgetUid === uid).map(widget => ({ scene, number: index + 1, widget }));
    });
}

function Placements({ widget, scenes }: { widget: pb.InstalledWidget; scenes: pb.Scene[] }) {
    const { formatMessage } = useIntl();
    const placements = placementsOf(widget.uid, scenes);
    const name = widget.displayName;

    return (
        <section className={css.section}>
            <h2
                className={css.heading}
                children={formatMessage({
                    defaultMessage: 'Scenes',
                    description:
                        'Heading on a widget’s page above the scenes, screens the Deck cycles through, showing it',
                })}
            />
            {placements.length ? (
                <LinkList
                    label={formatMessage(
                        {
                            defaultMessage: 'Scenes showing {name}',
                            description:
                                'Screen-reader name of the list of scenes showing a widget; name is the widget’s',
                        },
                        { name },
                    )}
                    items={placements.map(({ scene, number, widget: placed }) => ({
                        to: URLS.pages.widgets.instance(widget.uid, placed.id),
                        label: formatMessage(
                            {
                                defaultMessage: 'Settings on scene {number}',
                                description:
                                    'Link to the settings a widget has on one scene; number is the scene’s place in the scene list',
                            },
                            { number },
                        ),
                        description: <PlacementFacts scene={scene} widget={placed} />,
                        secondary: {
                            to: URLS.pages.scenes.detail(scene.id),
                            label: formatMessage(
                                {
                                    defaultMessage: 'Open scene {number}',
                                    description:
                                        'Link beside a widget’s settings on a scene, opening that scene’s layout; number is its place in the scene list',
                                },
                                { number },
                            ),
                        },
                    }))}
                />
            ) : (
                <p
                    children={formatMessage(
                        {
                            defaultMessage: '{name} is not on any scene yet.',
                            description: 'On a widget’s page when no scene, a screen the Deck cycles through, shows it',
                        },
                        { name },
                    )}
                />
            )}
        </section>
    );
}

function PlacementFacts({ scene, widget }: { scene: pb.Scene; widget: pb.Widget }) {
    const { formatMessage } = useIntl();
    const position = widget.position ?? { row: 0, col: 0 };
    return (
        <>
            <span
                className={css.line}
                children={
                    scene.kind.case === 'combined'
                        ? formatMessage(
                              {
                                  defaultMessage: 'With other widgets, in row {row}, column {column}',
                                  description:
                                      'Under a widget’s settings link: its scene shows other widgets beside it, and where this one sits; row and column count from 1',
                              },
                              { row: position.row + 1, column: position.col + 1 },
                          )
                        : formatMessage({
                              defaultMessage: 'Full screen',
                              description: 'Under a widget’s settings link: the widget fills its scene alone',
                          })
                }
            />
            {scene.enabled ? null : (
                <span
                    className={css.line}
                    children={formatMessage({
                        defaultMessage: 'Turned off',
                        description: 'Under a widget’s settings link: its scene is left out of the cycle',
                    })}
                />
            )}
        </>
    );
}

function RemoveSection({ widget }: { widget: pb.InstalledWidget }) {
    const { formatMessage } = useIntl();
    const { confirm } = useContext(AppContext);
    const navigate = useNavigate();
    const [removing, setRemoving] = useState(false);
    const [reason, setReason] = useState<null | string>(null);
    const name = widget.displayName;

    const remove = async () => {
        const confirmed = await confirm({
            danger: true,
            title: formatMessage(
                { defaultMessage: 'Remove {name}?', description: 'Title of the confirmation before removing a widget' },
                { name },
            ),
            message: formatMessage({
                defaultMessage: 'It comes off every scene that shows it and is deleted from the Deck.',
                description: 'Confirmation before removing a widget, after its title names the widget',
            }),
            confirmLabel: formatMessage({
                defaultMessage: 'Remove',
                description: 'Button confirming that a widget is removed from the Deck',
            }),
            cancelLabel: formatMessage({
                defaultMessage: 'Cancel',
                description: 'Button closing the confirmation before removing a widget, keeping it',
            }),
        });
        if (!confirmed) return;

        setRemoving(true);
        setReason(null);
        try {
            await pb.rpc.upgrade.removeWidgetPackage({ value: widget.packageName });
            // Toasts render HTML and the name comes from the package.
            toast.success(
                formatMessage(
                    {
                        defaultMessage: '{name} was removed.',
                        description: 'Toast after a widget was removed from the Deck',
                    },
                    { name: escape(name) },
                ),
            );
            await navigate(URLS.pages.widgets.list, { replace: true });
        } catch ($) {
            setRemoving(false);
            setReason(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The widget could not be removed.',
                        description: 'Notice on a widget’s page when removing it failed without saying why',
                    }),
                ),
            );
        }
    };

    return (
        <section className={css.section}>
            {reason ? <InlineNotification kind="error" lowContrast stretch hideCloseButton children={reason} /> : null}
            <Button
                id="widget-remove"
                className={css.action}
                kind="danger--tertiary"
                icon={TrashCan}
                loading={removing}
                onClick={() => void remove()}
                children={formatMessage({
                    defaultMessage: 'Remove',
                    description: 'Button at the end of a widget’s page removing it from the Deck, after a confirmation',
                })}
            />
        </section>
    );
}
