import { useCallback, useContext, useEffect, useState } from 'react';
import invariant from 'invariant';
import { useIntl } from 'react-intl';
import { Link, useNavigate, useParams } from 'react-router';
import { Add, Copy, TrashCan } from '@carbon/icons-react';

import { Button, Dropdown, InlineNotification, LinkList, LoadError, Loading, Page, Section } from '@/components';
import { URLS } from '@/constants';
import AppContext from '@/context';
import * as fn from '@/lib/display';
import { useLoad } from '@/lib/react/hooks';
import {
    cellOfPosition,
    missingWidgets,
    sceneLabel,
    sceneLabels,
    sceneWidgets,
    uninstalledWidgetName,
    widgetCell,
    widgetSizeName,
} from '@/lib/scenes';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { useStore } from '@/store';
import { usePageTitles } from '../titles';
import { MissingWidget } from '../widgets/MissingWidget';
import { WidgetPicture } from '../widgets/WidgetPicture';
import { CapacityWarning } from './CapacityWarning';
import { useScenePreview } from './preview';
import { SceneGrid, SceneGridLabel, SceneGridLink } from './SceneGrid';
import { atCapacity, loadMissingListings, type Running, useSceneWrites } from './scenes';

interface Loaded {
    scene: pb.Scene;
    // Every scene, for naming this one as the list of scenes does.
    scenes: pb.Scene[];
    running: Running;
    defaultDuration: number;
    installed: Map<string, pb.InstalledWidget>;
    // The catalog's listings of the widgets the scenes show but the Deck lacks.
    listed: Map<string, pb.InstallableWidget>;
}

type Outcome = { kind: 'found'; data: Loaded } | { kind: 'missing' };

export async function loadScene(id: string, signal: AbortSignal): Promise<Outcome> {
    // All of them, as one id a stale link holds may not even be one the device can read.
    const [{ scenes, runningWidgetCount, maxRunningWidgetCount }, { sceneCycling }, { widgets }] = await Promise.all([
        pb.rpc.scenes.getScenes({}, { signal }),
        pb.rpc.scenes.getSceneCycling({}, { signal }),
        pb.rpc.upgrade.listInstalledWidgets({}, { signal }),
    ]);
    const scene = scenes.find(s => s.id === id);
    if (!scene) return { kind: 'missing' };
    const installed = new Map(widgets.filter(w => w.uid).map(w => [w.uid, w]));
    return {
        kind: 'found',
        data: {
            scene,
            scenes,
            running: { count: runningWidgetCount, max: maxRunningWidgetCount },
            defaultDuration: sceneCycling?.automaticCyclingDefaultDurationSec ?? 0,
            installed,
            listed: await loadMissingListings(scenes, uid => installed.get(uid)?.displayName, signal),
        },
    };
}

export default function SceneDetail() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const { id } = useParams();
    invariant(id, 'BUG: the scene route has an id');
    const load = useCallback((signal: AbortSignal) => loadScene(id, signal), [id]);
    const loaded = useLoad(load);
    const parent = { to: URLS.pages.scenes.list, title: t.scenes };

    if (loaded.state === 'done' && loaded.data.kind === 'found') {
        return <Scene key={id} loaded={loaded.data.data} onStale={loaded.reload} />;
    }
    // Without a page header, which would name the page before the scene's name is known.
    if (loaded.state === 'loading') return <Loading active />;

    return (
        <Page title={t.scene} parent={parent} narrow>
            {loaded.state === 'failed' ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The scene could not be loaded',
                        description:
                            'Notice in place of a scene, a screen of widgets, when the device did not answer for it',
                    })}
                    error={loaded.error}
                    onRetry={loaded.reload}
                />
            ) : null}
            {loaded.state === 'done' ? <SceneMissing /> : null}
        </Page>
    );
}

export function SceneMissing() {
    const { formatMessage } = useIntl();
    return (
        <InlineNotification
            kind="info"
            lowContrast
            stretch
            hideCloseButton
            title={formatMessage({
                defaultMessage: 'This scene no longer exists',
                description: 'Notice on the page of a scene, a screen of widgets, that was deleted',
            })}
            children={
                <Link
                    to={URLS.pages.scenes.list}
                    children={formatMessage({
                        defaultMessage: 'See all scenes',
                        description: 'Link under the notice that a scene no longer exists, to the list of scenes',
                    })}
                />
            }
        />
    );
}

function Scene({ loaded, onStale }: { loaded: Loaded; onStale(): void }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const t = usePageTitles();
    const navigate = useNavigate();
    const { confirm } = useContext(AppContext);
    const write = useSceneWrites();
    const preview = useScenePreview(loaded.scene.id);
    const { scene, installed, listed } = loaded;
    const widgetName = (uid: string) => installed.get(uid)?.displayName;
    const listedName = (uid: string) => listed.get(uid)?.displayName;
    const name =
        sceneLabels(loaded.scenes, widgetName, formatMessage, listedName).get(scene.id) ??
        sceneLabel(scene, widgetName, formatMessage, listedName);
    const nameOf = (widget: pb.Widget) => {
        const uid = widget.config?.widgetUid ?? '';
        return widgetName(uid) ?? uninstalledWidgetName(formatMessage, listedName(uid));
    };
    const [busy, setBusy] = useState<null | 'clone' | 'delete'>(null);

    const clone = async () => {
        setBusy('clone');
        try {
            const { value } = await write(options => pb.rpc.scenes.cloneScene({ value: scene.id }, options));
            toast.success(
                formatMessage(
                    {
                        defaultMessage: 'A copy of {scene} is added.',
                        description:
                            'Toast after a scene, a screen of widgets, was duplicated; scene names it by its widgets',
                    },
                    { scene: name },
                ),
            );
            void navigate(URLS.pages.scenes.detail(value));
        } catch ($) {
            setBusy(null);
            toast.error(
                fn.runningWidgetLimitErrorMessage(intl, $) ??
                    pb.collectAllErrorsAsFormattedList(
                        $,
                        formatMessage({
                            defaultMessage: 'The scene could not be duplicated.',
                            description: 'Toast when the device refused to duplicate a scene, a screen of widgets',
                        }),
                    ),
            );
        }
    };

    const remove = async () => {
        const sure = await confirm({
            size: 'sm',
            danger: true,
            title: formatMessage(
                {
                    defaultMessage: 'Delete the scene {scene}?',
                    description: 'Title of the confirmation before deleting a scene; scene names it by its widgets',
                },
                { scene: name },
            ),
            message: formatMessage({
                defaultMessage: 'The Deck stops showing it. Its widgets stay installed.',
                description: 'Confirmation before deleting a scene, a screen of widgets',
            }),
            confirmLabel: formatMessage({
                defaultMessage: 'Delete',
                description: 'Button confirming that a scene is deleted',
            }),
        });
        if (!sure) return;
        setBusy('delete');
        try {
            // The device refuses to delete the scene it previews.
            await preview.stop();
            await write(options => pb.rpc.scenes.removeScene({ value: scene.id }, options));
            toast.success(
                formatMessage({
                    defaultMessage: 'The scene is deleted.',
                    description: 'Toast after a scene, a screen of widgets, was deleted',
                }),
            );
            void navigate(URLS.pages.scenes.list, { replace: true });
        } catch ($) {
            setBusy(null);
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The scene could not be deleted.',
                        description: 'Toast when the device refused to delete a scene, a screen of widgets',
                    }),
                ),
            );
        }
    };

    return (
        <Page title={name} parent={{ to: URLS.pages.scenes.list, title: t.scenes }} narrow>
            {preview.lost ? (
                <InlineNotification kind="warning" lowContrast stretch hideCloseButton title={preview.lost} />
            ) : null}
            {missingWidgets([scene], widgetName).map(uid => (
                <MissingWidget
                    key={uid}
                    id={`scene-missing-${uid}`}
                    kind="warning"
                    listing={listed.get(uid)}
                    title={
                        listedName(uid)
                            ? formatMessage(
                                  {
                                      defaultMessage: '{widget} is not installed',
                                      description:
                                          'Notice on a scene showing a widget the Deck does not have; widget is its name in the catalog, like “Weather”',
                                  },
                                  { widget: listedName(uid) },
                              )
                            : formatMessage({
                                  defaultMessage: 'A widget on this scene is not installed',
                                  description:
                                      'Notice on a scene showing a widget the Deck does not have, which the catalog does not name',
                              })
                    }
                    text={formatMessage({
                        defaultMessage: 'Install it to show it here, or remove it from the scene.',
                        description: 'Under the notice that a widget on a scene is not installed',
                    })}
                    onInstalled={onStale}
                />
            ))}
            {scene.kind.case === 'combined' ? (
                <Layout
                    scene={scene}
                    running={loaded.running}
                    nameOf={nameOf}
                    iconOf={uid => installed.get(uid)?.icon}
                    sceneName={name}
                />
            ) : (
                <FullScreen scene={scene} nameOf={nameOf} iconOf={uid => installed.get(uid)?.icon} />
            )}
            <Duration scene={scene} defaultDuration={loaded.defaultDuration} onStale={onStale} />
            <Section
                actions={
                    <>
                        <Button
                            id="scene-clone"
                            kind="secondary"
                            icon={Copy}
                            loading={busy === 'clone'}
                            disabled={busy !== null || atCapacity(loaded.running)}
                            onClick={() => void clone()}
                            children={formatMessage({
                                defaultMessage: 'Duplicate scene',
                                description: 'Button adding a copy of a scene, a screen of widgets, after it',
                            })}
                        />
                        <Button
                            id="scene-delete"
                            kind="danger--tertiary"
                            icon={TrashCan}
                            loading={busy === 'delete'}
                            disabled={busy !== null}
                            onClick={() => void remove()}
                            children={formatMessage({
                                defaultMessage: 'Delete scene',
                                description: 'Button deleting a scene, a screen of widgets, after a confirmation',
                            })}
                        />
                    </>
                }
            />
        </Page>
    );
}

interface FullScreenProps {
    scene: pb.Scene;
    nameOf(widget: pb.Widget): string;
    iconOf(uid: string): string | undefined;
}

function FullScreen({ scene, nameOf, iconOf }: FullScreenProps) {
    const { formatMessage } = useIntl();
    const [widget] = sceneWidgets(scene);
    if (!widget) return null;
    const uid = widget.config?.widgetUid ?? '';
    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Widget',
                description: 'Heading above the one widget a full-screen scene shows',
            })}
        >
            <LinkList
                label={formatMessage({
                    defaultMessage: 'Widget on this scene',
                    description: 'Screen-reader name of the list holding the one widget a full-screen scene shows',
                })}
                items={[
                    {
                        to: URLS.pages.widgets.instance(uid, widget.id),
                        label: nameOf(widget),
                        media: <WidgetPicture src={iconOf(uid)} size="row" />,
                        description: formatMessage({
                            defaultMessage: 'Change its settings',
                            description: 'Under the widget of a scene: the row opens the widget’s settings',
                        }),
                    },
                ]}
            />
        </Section>
    );
}

interface LayoutProps {
    scene: pb.Scene;
    running: Running;
    sceneName: string;
    nameOf(widget: pb.Widget): string;
    iconOf(uid: string): string | undefined;
}

function Layout({ scene, running, sceneName, nameOf, iconOf }: LayoutProps) {
    const { formatMessage } = useIntl();
    const display = useStore(x => x.state.hardwareCapabilities.display);
    const full = atCapacity(running);
    const widgets = sceneWidgets(scene);

    return (
        <>
            <CapacityWarning {...running} />
            <Section
                title={formatMessage({
                    defaultMessage: 'Layout',
                    description: 'Heading above the grid of widgets a scene shows, drawn in the shape of the screen',
                })}
            >
                <p
                    children={formatMessage({
                        defaultMessage: 'Tap a widget to change its settings, or a free space to add one.',
                        description: 'Above the grid of a scene’s widgets',
                    })}
                />
                <SceneGrid
                    label={formatMessage(
                        {
                            defaultMessage: 'Layout of {scene}',
                            description:
                                'Screen-reader name of the grid of a scene’s widgets; scene names it by its widgets',
                        },
                        { scene: sceneName },
                    )}
                    screen={display}
                    areas={widgets.map(widget => ({
                        key: widget.id,
                        position: widget.position ?? fn.pos(0, 0),
                        size: widget.size,
                        content: (
                            <SceneGridLink
                                to={URLS.pages.widgets.instance(widget.config?.widgetUid ?? '', widget.id)}
                                label={formatMessage(
                                    {
                                        defaultMessage: '{widget} settings, row {row}, column {column}',
                                        description:
                                            'Screen-reader name of a widget in the grid of a scene, opening its settings; row and column count from 1',
                                    },
                                    { widget: nameOf(widget), ...cellOfPosition(widget.position ?? fn.pos(0, 0)) },
                                )}
                                children={<SceneGridLabel children={nameOf(widget)} />}
                            />
                        ),
                    }))}
                    free={position =>
                        full ? null : (
                            <SceneGridLink
                                to={URLS.pages.scenes.add(scene.id, cellOfPosition(position))}
                                label={formatMessage(
                                    {
                                        defaultMessage: 'Add a widget at row {row}, column {column}',
                                        description:
                                            'Screen-reader name of a free space in the grid of a scene; row and column count from 1',
                                    },
                                    cellOfPosition(position),
                                )}
                                children={<Add size={20} aria-hidden />}
                            />
                        )
                    }
                />
            </Section>
            {widgets.length ? (
                <Section
                    title={formatMessage({
                        defaultMessage: 'Widgets',
                        description: 'Heading above the list of the widgets a scene shows',
                    })}
                >
                    <LinkList
                        label={formatMessage({
                            defaultMessage: 'Widgets on this scene',
                            description: 'Screen-reader name of the list of the widgets a scene shows',
                        })}
                        items={widgets.map(widget => {
                            const cell = widgetCell(scene, widget) ?? { row: 1, column: 1 };
                            return {
                                to: URLS.pages.widgets.instance(widget.config?.widgetUid ?? '', widget.id),
                                label: nameOf(widget),
                                media: <WidgetPicture src={iconOf(widget.config?.widgetUid ?? '')} size="row" />,
                                description: formatMessage(
                                    {
                                        defaultMessage: '{size}, row {row}, column {column}',
                                        description:
                                            'Under a widget in the list of a scene’s widgets: its size, like “Small”, and where it sits; row and column count from 1',
                                    },
                                    { size: widgetSizeName(widget.size, formatMessage), ...cell },
                                ),
                                secondary: {
                                    to: URLS.pages.scenes.placement(scene.id, widget.id),
                                    label: formatMessage({
                                        defaultMessage: 'Size and place',
                                        description:
                                            'Link beside a widget in the list of a scene’s widgets, to change its size and where it sits, or remove it',
                                    }),
                                },
                            };
                        })}
                    />
                </Section>
            ) : null}
        </>
    );
}

// Carbon draws no label for a falsy selection, so the default cannot be `0` or `null`.
const DEFAULT = 'default';
type DurationChoice = typeof DEFAULT | number;

function Duration({ scene, defaultDuration, onStale }: { scene: pb.Scene; defaultDuration: number; onStale(): void }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const write = useSceneWrites();
    const [own, setOwn] = useState<number | undefined>(scene.cycleDurationSec);
    useEffect(() => setOwn(scene.cycleDurationSec), [scene.cycleDurationSec]);
    const change = async (next: DurationChoice) => {
        const cycleDurationSec = next === DEFAULT ? undefined : next;
        const before = own;
        setOwn(cycleDurationSec);
        try {
            await write(options =>
                pb.rpc.scenes.updateScene({ id: scene.id, enabled: scene.enabled, cycleDurationSec }, options),
            );
        } catch ($) {
            setOwn(before);
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The time on screen could not be changed.',
                        description: 'Toast when the device refused a new time on screen for a scene',
                    }),
                ),
            );
            onStale();
        }
    };

    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Time on screen',
                description: 'Heading above how long the Deck shows this scene before the next',
            })}
        >
            <Dropdown<DurationChoice>
                id="scene-duration"
                size="lg"
                titleText={formatMessage({
                    defaultMessage: 'Show this scene for',
                    description: 'Label of the choice of how long the Deck shows this scene before moving to the next',
                })}
                label=""
                items={[DEFAULT, ...pb.sceneCycleDurationOptions]}
                selectedItem={own ?? DEFAULT}
                itemToString={x =>
                    x === DEFAULT
                        ? formatMessage(
                              {
                                  defaultMessage: 'Default ({duration})',
                                  description:
                                      'Choice of time on screen: the time every scene without its own gets; duration is like “30 seconds”',
                              },
                              { duration: pb.sceneCycleDurationToString(intl, defaultDuration) },
                          )
                        : pb.sceneCycleDurationToString(intl, x)
                }
                onChange={({ selectedItem }) => selectedItem != null && void change(selectedItem)}
            />
        </Section>
    );
}
