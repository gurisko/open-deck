import { useEffect, useState } from 'react';
import { useIntl } from 'react-intl';
import { Add, Draggable, Screen } from '@carbon/icons-react';
import { OverflowMenuItem } from '@carbon/react';
import { arrayMove } from '@dnd-kit/sortable';
import cn from 'clsx';

import {
    Button,
    Dropdown,
    Empty,
    LinkRow,
    LinkRowControl,
    LoadError,
    Loading,
    OverflowMenu,
    Page,
    Section,
    Sortable,
    Toggle,
    type RenderSortableListItemProps,
} from '@/components';
import { URLS } from '@/constants';
import * as fn from '@/lib/display';
import { useLoad } from '@/lib/react/hooks';
import { sceneLabel } from '@/lib/scenes';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { usePageTitles } from '../titles';
import { CapacityWarning } from './CapacityWarning';
import { atCapacity, type Running, useSceneWrites } from './scenes';

import css from './SceneList.scss';

interface Loaded {
    scenes: pb.Scene[];
    running: Running;
    cycling: pb.SceneCycling;
    names: Map<string, string>;
}

async function loadScenes(signal: AbortSignal): Promise<Loaded> {
    const [{ scenes, runningWidgetCount, maxRunningWidgetCount }, { sceneCycling }, { widgets }] = await Promise.all([
        pb.rpc.scenes.getScenes({}, { signal }),
        pb.rpc.scenes.getSceneCycling({}, { signal }),
        pb.rpc.upgrade.listInstalledWidgets({}, { signal }),
    ]);
    return {
        scenes,
        running: { count: runningWidgetCount, max: maxRunningWidgetCount },
        cycling: sceneCycling ?? pb.create(pb.SceneCyclingSchema),
        names: new Map(widgets.filter(w => w.uid).map(w => [w.uid, w.displayName])),
    };
}

export default function SceneList() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const loaded = useLoad(loadScenes);
    const full = loaded.state === 'done' && atCapacity(loaded.data.running);

    const addLabel = formatMessage({
        defaultMessage: 'Add a scene',
        description: 'Button at the top of the scenes, screens the Deck cycles through, opening the page that adds one',
    });
    // A link cannot be turned off, and at capacity the device would refuse the new scene anyway.
    const add = full ? (
        <Button id="scenes-add" icon={Add} disabled children={addLabel} />
    ) : (
        <Button id="scenes-add" icon={Add} to={URLS.pages.scenes.new} children={addLabel} />
    );

    return (
        <Page title={t.scenes} parent={{ to: URLS.home, title: t.home }} narrow actions={add}>
            {loaded.state === 'loading' ? <Loading active /> : null}
            {loaded.state === 'failed' ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The scenes could not be loaded',
                        description:
                            'Notice in place of the scenes, screens the Deck cycles through, when the device did not list them',
                    })}
                    error={loaded.error}
                    onRetry={loaded.reload}
                />
            ) : null}
            {loaded.state === 'done' ? <Scenes loaded={loaded.data} onStale={loaded.reload} /> : null}
        </Page>
    );
}

function Scenes({ loaded, onStale }: { loaded: Loaded; onStale(): void }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const [scenes, setScenes] = useState(loaded.scenes);
    useEffect(() => setScenes(loaded.scenes), [loaded.scenes]);
    const write = useSceneWrites();
    const name = (scene: pb.Scene) => sceneLabel(scene, uid => loaded.names.get(uid), formatMessage);
    const night = scenes.find(s => s.enabled);

    const move = async (id: string, into: number) => {
        setScenes(current => {
            const from = current.findIndex(s => s.id === id);
            return from === -1 ? current : arrayMove(current, from, into);
        });
        try {
            await write(options => pb.rpc.scenes.moveScene({ id, index: into }, options));
        } catch ($) {
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The scene could not be moved.',
                        description: 'Toast when the device refused to move a scene, a screen of widgets, in the order',
                    }),
                ),
            );
            onStale();
        }
    };

    const show = async (scene: pb.Scene, enabled: boolean) => {
        const setEnabled = (value: boolean) =>
            setScenes(current => current.map(s => (s.id === scene.id ? { ...s, enabled: value } : s)));
        setEnabled(enabled);
        try {
            // The device takes the whole scene, so its own time on screen goes along unchanged.
            await write(options =>
                pb.rpc.scenes.updateScene({ id: scene.id, enabled, cycleDurationSec: scene.cycleDurationSec }, options),
            );
        } catch ($) {
            setEnabled(!enabled);
            toast.error(
                fn.runningWidgetLimitErrorMessage(intl, $) ??
                    pb.collectAllErrorsAsFormattedList(
                        $,
                        formatMessage({
                            defaultMessage: 'The scene could not be turned on or off.',
                            description:
                                'Toast when the device refused to turn a scene, a screen of widgets, on or off',
                        }),
                    ),
            );
        }
    };

    return (
        <>
            <CapacityWarning {...loaded.running} />
            {scenes.length ? (
                <Sortable<pb.Scene>
                    className={css.list}
                    label={formatMessage({
                        defaultMessage: 'Scenes',
                        description: 'Screen-reader name of the list of scenes, the screens the Deck cycles through',
                    })}
                    items={scenes}
                    getItemLabel={name}
                    onChange={(_, { id, into }) => void move(String(id), into)}
                    renderItem={props => (
                        <SceneRow
                            {...props}
                            name={name(props.item)}
                            last={props.index === scenes.length - 1}
                            duration={props.item.cycleDurationSec ?? loaded.cycling.automaticCyclingDefaultDurationSec}
                            cycling={loaded.cycling.automaticCyclingEnabled}
                            onShow={enabled => void show(props.item, enabled)}
                            onMove={into => void move(props.item.id, into)}
                        />
                    )}
                />
            ) : (
                <Empty
                    icon={Screen}
                    iconSize={32}
                    title={formatMessage({
                        defaultMessage: 'No scenes yet',
                        description:
                            'Shown in place of the scenes, screens the Deck cycles through, when there are none',
                    })}
                />
            )}
            <Cycling initial={loaded.cycling} />
            <NightMode scene={night ? name(night) : null} />
        </>
    );
}

interface SceneRowProps extends RenderSortableListItemProps<pb.Scene> {
    name: string;
    last: boolean;
    // Its own, or the default one.
    duration: number;
    cycling: boolean;
    onShow(enabled: boolean): void;
    onMove(into: number): void;
}

function SceneRow({ item, index, state, rootProps, dragHandleProps, ...row }: SceneRowProps) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const { name, last, duration, cycling, onShow, onMove } = row;

    const facts = [
        item.kind.case === 'combined'
            ? formatMessage({
                  defaultMessage: 'Widgets side by side',
                  description: 'In the list of scenes: this scene shows several widgets in a grid',
              })
            : formatMessage({
                  defaultMessage: 'Full screen',
                  description: 'In the list of scenes: this scene shows one widget on the whole screen',
              }),
    ];
    if (!item.enabled) {
        facts.push(
            formatMessage({
                defaultMessage: 'Turned off',
                description: 'In the list of scenes: the Deck skips this scene',
            }),
        );
    } else if (cycling) {
        facts.push(
            formatMessage(
                {
                    defaultMessage: 'On screen for {duration}',
                    description:
                        'In the list of scenes: how long the Deck shows this scene before the next; duration is like “30 seconds” or “1 minute, 30 seconds”',
                },
                { duration: pb.sceneCycleDurationToString(intl, duration) },
            ),
        );
    }

    return (
        <LinkRow
            ref={rootProps?.ref}
            style={rootProps?.style}
            className={cn(css.row, state.isDragging && css.dragging)}
            to={URLS.pages.scenes.detail(item.id)}
            label={name}
            description={facts.join(' · ')}
            start={
                dragHandleProps ? (
                    <span
                        {...dragHandleProps}
                        role="button"
                        tabIndex={0}
                        className={css.handle}
                        aria-label={formatMessage(
                            {
                                defaultMessage: 'Reorder {scene}',
                                description:
                                    'Screen-reader name of the drag handle of a scene in the list of scenes; scene names it by its widgets',
                            },
                            { scene: name },
                        )}
                        children={<Draggable size={20} aria-hidden />}
                    />
                ) : null
            }
            end={
                <>
                    <LinkRowControl>
                        <Toggle
                            id={`scene-shown-${item.id}`}
                            size="sm"
                            hideLabel
                            labelText={formatMessage(
                                {
                                    defaultMessage: 'Show {scene}',
                                    description:
                                        'Screen-reader name of the switch turning a scene on or off in the list of scenes; scene names it by its widgets',
                                },
                                { scene: name },
                            )}
                            toggled={item.enabled}
                            onToggle={onShow}
                        />
                    </LinkRowControl>
                    <OverflowMenu
                        size="lg"
                        flipped
                        iconDescription={formatMessage(
                            {
                                defaultMessage: 'Move {scene}',
                                description:
                                    'Screen-reader name of the menu button with Move up and Move down for a scene; scene names it by its widgets',
                            },
                            { scene: name },
                        )}
                    >
                        <OverflowMenuItem
                            itemText={formatMessage({
                                defaultMessage: 'Move up',
                                description:
                                    'Menu item moving a scene one place earlier in the order the Deck shows them',
                            })}
                            disabled={index === 0}
                            onClick={() => onMove(index - 1)}
                        />
                        <OverflowMenuItem
                            itemText={formatMessage({
                                defaultMessage: 'Move down',
                                description:
                                    'Menu item moving a scene one place later in the order the Deck shows them',
                            })}
                            disabled={last}
                            onClick={() => onMove(index + 1)}
                        />
                    </OverflowMenu>
                </>
            }
        />
    );
}

function Cycling({ initial }: { initial: pb.SceneCycling }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const [cycling, setCycling] = useState(initial);
    const write = useSceneWrites();

    const change = async (next: Partial<pb.SceneCycling>) => {
        const before = cycling;
        const after = { ...cycling, ...next };
        setCycling(after);
        try {
            await write(options => pb.rpc.scenes.setSceneCycling({ sceneCycling: after }, options));
        } catch ($) {
            setCycling(before);
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The cycling could not be changed.',
                        description: 'Toast when the device refused a change to how it cycles through the scenes',
                    }),
                ),
            );
        }
    };

    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Cycling',
                description: 'Heading above the settings for how the Deck moves from one scene to the next on its own',
            })}
        >
            <Toggle
                id="scenes-cycling"
                labelText={formatMessage({
                    defaultMessage: 'Cycle through the scenes',
                    description: 'Switch: the Deck moves to the next scene on its own after a while',
                })}
                toggled={cycling.automaticCyclingEnabled}
                onToggle={enabled => void change({ automaticCyclingEnabled: enabled })}
            />
            <Dropdown<number>
                id="scenes-cycling-duration"
                size="lg"
                titleText={formatMessage({
                    defaultMessage: 'Time on each scene',
                    description:
                        'Label of the choice of how long the Deck shows a scene that has no time of its own before the next',
                })}
                label=""
                items={pb.sceneCycleDurationOptions}
                selectedItem={cycling.automaticCyclingDefaultDurationSec}
                itemToString={x => pb.sceneCycleDurationToString(intl, x)}
                disabled={!cycling.automaticCyclingEnabled}
                onChange={({ selectedItem }) =>
                    selectedItem != null && void change({ automaticCyclingDefaultDurationSec: selectedItem })
                }
            />
            <Dropdown<Exclude<pb.SceneCyclingTransition, 0>>
                id="scenes-cycling-transition"
                size="lg"
                titleText={formatMessage({
                    defaultMessage: 'Transition',
                    description: 'Label of the choice of how one scene gives way to the next, such as Slide or Fade',
                })}
                label=""
                items={pb.sceneCyclingEffectOptions}
                selectedItem={cycling.transition || undefined}
                itemToString={x => pb.sceneCyclingEffectToString(intl, x) ?? ''}
                disabled={!cycling.automaticCyclingEnabled}
                onChange={({ selectedItem }) => selectedItem && void change({ transition: selectedItem })}
            />
        </Section>
    );
}

function NightMode({ scene }: { scene: null | string }) {
    const { formatMessage } = useIntl();
    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Night mode',
                description: 'Heading above what the Deck shows during night mode, its dimmed red night-time look',
            })}
            actions={
                <Button
                    id="scenes-night-settings"
                    kind="secondary"
                    to={URLS.pages.settings.section('display')}
                    children={formatMessage({
                        defaultMessage: 'Night mode settings',
                        description:
                            'Button on the scenes page opening the display settings, where night mode is set up',
                    })}
                />
            }
        >
            <p
                children={
                    scene
                        ? formatMessage(
                              {
                                  defaultMessage:
                                      'At night the Deck stops cycling and shows the first scene that is on: {scene}. Move another scene to the top to show that one instead.',
                                  description:
                                      'On the scenes page: what night mode shows; scene names the first scene turned on by its widgets, like “Clock · Weather”',
                              },
                              { scene },
                          )
                        : formatMessage({
                              defaultMessage: 'At night the Deck stops cycling and shows the first scene that is on.',
                              description: 'On the scenes page, while no scene is turned on: what night mode shows',
                          })
                }
            />
        </Section>
    );
}
