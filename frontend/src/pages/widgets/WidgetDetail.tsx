import { useCallback, useContext, useEffect, useRef, useState } from 'react';
import { escape } from 'es-toolkit';
import invariant from 'invariant';
import { type IntlShape, useIntl } from 'react-intl';
import { useNavigate, useParams } from 'react-router';
import { Screen, TrashCan, Upgrade } from '@carbon/icons-react';

import { Button, Empty, InlineNotification, LinkList, Loading, LoadError, Page, Section } from '@/components';
import { URLS } from '@/constants';
import AppContext from '@/context';
import { unloadGuard } from '@/lib/dom';
import { useLoad } from '@/lib/react/hooks';
import { sceneLabel, sceneWidgets } from '@/lib/scenes';
import { getTimestamp } from '@/lib/time';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { UpgradeStepper } from '@/pages/workspace/Settings/components/SectionUpgrade/UpgradeStepper';
import { usePageTitles } from '../titles';
import { type UpdateProgress, updateWidget } from './update';
import { hasUpdate } from './widgets';
import { WidgetPicture } from './WidgetPicture';
import { WidgetStatus } from './WidgetStatus';

import css from './WidgetDetail.scss';

interface Detail {
    widget: pb.InstalledWidget | undefined;
    // Every installed widget's name by its uid, for naming the scenes.
    names: Map<string, string>;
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
    const names = new Map(widgets.filter(w => w.uid).map(w => [w.uid, w.displayName]));
    return { widget, names, scenes, description };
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

    const { widget, names, scenes, description } = detail.data;
    return (
        <Page title={widget.displayName} parent={parent} narrow>
            <div className={css.summary}>
                <WidgetPicture src={widget.icon} size="large" />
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
            {widget.uid ? <Placements widget={widget} names={names} scenes={scenes} /> : null}
            {widget.removable ? <RemoveSection widget={widget} /> : null}
        </Page>
    );
}

function NotInstalled() {
    const { formatMessage } = useIntl();
    return (
        <>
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
        </>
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

    const offer =
        version != null && state.kind !== 'running'
            ? updateOffer(widget, version, formatMessage, () => void start(version))
            : null;
    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Update',
                description: 'Heading on a widget’s page above its update',
            })}
            actions={offer?.action}
        >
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
            {offer?.reason ? <p children={offer.reason} /> : null}
        </Section>
    );
}

interface UpdateOffer {
    // Why the widget cannot update from here, when it cannot.
    reason?: string;
    action: ReactNode;
}

function updateOffer(
    widget: pb.InstalledWidget,
    version: string,
    formatMessage: IntlShape['formatMessage'],
    onStart: () => void,
): UpdateOffer {
    if (hasUpdate(widget) && !widget.builtin) {
        return {
            action: (
                <Button
                    id="widget-update"
                    icon={Upgrade}
                    onClick={onStart}
                    children={formatMessage(
                        {
                            defaultMessage: 'Update to {version}',
                            description:
                                'Button on a widget’s page installing its newer version; version is like 1.2.0',
                        },
                        { version },
                    )}
                />
            ),
        };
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
    return {
        reason,
        action: (
            <Button
                id="widget-system-updates"
                kind="secondary"
                to={URLS.pages.settings.section('updates')}
                children={formatMessage({
                    defaultMessage: 'System updates',
                    description: 'Button on a widget’s page opening the settings section for system updates',
                })}
            />
        ),
    };
}

interface Placement {
    scene: pb.Scene;
    widget: pb.Widget;
}

/** Every place `uid` is shown. */
function placementsOf(uid: string, scenes: pb.Scene[]): Placement[] {
    return scenes.flatMap(scene =>
        sceneWidgets(scene)
            .filter(w => w.config?.widgetUid === uid)
            .map(widget => ({ scene, widget })),
    );
}

function Placements({
    widget,
    names,
    scenes,
}: {
    widget: pb.InstalledWidget;
    names: Map<string, string>;
    scenes: pb.Scene[];
}) {
    const { formatMessage } = useIntl();
    const placements = placementsOf(widget.uid, scenes);
    const name = widget.displayName;
    const label = (scene: pb.Scene) => sceneLabel(scene, uid => names.get(uid), formatMessage);

    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Scenes',
                description: 'Heading on a widget’s page above the scenes, screens the Deck cycles through, showing it',
            })}
        >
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
                    items={placements.map(({ scene, widget: placed }) => ({
                        to: URLS.pages.widgets.instance(widget.uid, placed.id),
                        label: formatMessage(
                            {
                                defaultMessage: 'Settings on {scene}',
                                description:
                                    'Link to the settings a widget has on one scene; scene names it by its widgets, like “Clock · Weather”',
                            },
                            { scene: label(scene) },
                        ),
                        description: <PlacementFacts scene={scene} widget={placed} />,
                        secondary: {
                            to: URLS.pages.scenes.detail(scene.id),
                            label: formatMessage(
                                {
                                    defaultMessage: 'Open {scene}',
                                    description:
                                        'Link beside a widget’s settings on a scene, opening that scene’s layout; scene names it by its widgets, like “Clock · Weather”',
                                },
                                { scene: label(scene) },
                            ),
                        },
                    }))}
                />
            ) : (
                <Empty
                    icon={Screen}
                    iconSize={32}
                    fullWidth
                    message={formatMessage(
                        {
                            defaultMessage: '{name} is not on any scene yet.',
                            description: 'On a widget’s page when no scene, a screen the Deck cycles through, shows it',
                        },
                        { name },
                    )}
                />
            )}
        </Section>
    );
}

function PlacementFacts({ scene, widget }: { scene: pb.Scene; widget: pb.Widget }) {
    const { formatMessage } = useIntl();
    const position = widget.position ?? { row: 0, col: 0 };
    return (
        <>
            <span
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
        <Section
            actions={
                <Button
                    id="widget-remove"
                    kind="danger--tertiary"
                    icon={TrashCan}
                    loading={removing}
                    onClick={() => void remove()}
                    children={formatMessage({
                        defaultMessage: 'Remove',
                        description:
                            'Button at the end of a widget’s page removing it from the Deck, after a confirmation',
                    })}
                />
            }
        >
            {reason ? <InlineNotification kind="error" lowContrast stretch hideCloseButton children={reason} /> : null}
        </Section>
    );
}
