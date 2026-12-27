import { useCallback, useEffect, useState } from 'react';
import { useIntl } from 'react-intl';
import { Add, Alarm, CloudOffline, Screen, Upgrade, WarningAlt, Wifi, WifiOff } from '@carbon/icons-react';

import {
    Button,
    Empty,
    LinkList,
    type LinkListItem,
    LinkRowControl,
    LoadError,
    Loading,
    Page,
    Section,
    Toggle,
} from '@/components';
import { URLS } from '@/constants';
import { joinFacts } from '@/lib/format';
import { alarmsAvailable, wifiConfigurable } from '@/lib/capabilities';
import { useLoad } from '@/lib/react/hooks';
import { lacksWidget, sceneLabels, sceneWidgets } from '@/lib/scenes';
import { timeOfDayLabel } from '@/lib/time';
import * as pb from '@/proto';
import { store, useStore } from '@/store';
import { SceneFacts } from '../scenes/SceneFacts';
import { loadMissingListings, useSceneSwitch, useSceneWrites } from '../scenes/scenes';
import { usePageTitles } from '../titles';
import { WidgetPicture } from '../widgets/WidgetPicture';
import { hasUpdate } from '../widgets/widgets';
import { deviceClock, nextAlarm } from './nextAlarm';

/** How often the page follows the Deck on to its next scene and moves the next alarm on with the clock. */
export const REFRESH_MS = 15_000;

// Each part loads on its own, so one the device cannot answer leaves the others showing.
type Part<T> = { ok: true; data: T } | { ok: false; error: unknown };

const settle = <T,>(promise: Promise<T>): Promise<Part<T>> =>
    promise.then(
        data => ({ ok: true, data }),
        (error: unknown) => ({ ok: false, error }),
    );

interface ScenesData {
    scenes: pb.Scene[];
    onScreen: OnScreen;
    cycling: boolean;
    defaultDurationSec: number;
    widgets: Map<string, pb.InstalledWidget>;
    // The catalog's listings of the widgets the scenes show but the Deck lacks.
    listed: Map<string, pb.InstallableWidget>;
    updates: pb.InstalledWidget[];
    // Updates that install only after a system update.
    held: pb.InstalledWidget[];
    catalogReachable: boolean;
}

interface OnScreen {
    activeSceneId: undefined | string;
    previewing: boolean;
}

interface AlarmsData {
    alarms: pb.Alarm[];
    timeZone: string;
}

interface Loaded {
    scenes: Part<ScenesData>;
    // `null` on a Deck without alarms or without Wi-Fi.
    alarms: null | Part<AlarmsData>;
    wifi: null | Part<undefined | pb.WifiNetwork>;
}

async function loadScenes(signal: AbortSignal): Promise<ScenesData> {
    const [{ scenes, activeSceneId, previewing }, { sceneCycling }, { widgets, catalogReachable }] = await Promise.all([
        pb.rpc.scenes.getScenes({}, { signal }),
        pb.rpc.scenes.getSceneCycling({}, { signal }),
        // Its available versions show the widget updates without an update check,
        // which would prepare an upgrade on the device.
        pb.rpc.upgrade.listInstalledWidgets({}, { signal }),
    ]);
    const installed = new Map(widgets.filter(w => w.uid).map(w => [w.uid, w]));
    return {
        scenes,
        onScreen: { activeSceneId, previewing },
        cycling: sceneCycling?.automaticCyclingEnabled ?? false,
        defaultDurationSec: sceneCycling?.automaticCyclingDefaultDurationSec ?? 0,
        widgets: installed,
        listed: await loadMissingListings(scenes, uid => installed.get(uid)?.displayName, signal),
        updates: widgets.filter(hasUpdate),
        held: widgets.filter(w => w.availableVersion != null && w.needsSystemUpdate),
        catalogReachable,
    };
}

async function loadAlarms(signal: AbortSignal): Promise<AlarmsData> {
    const [{ alarms }, { timezone }] = await Promise.all([
        pb.rpc.alarm.listAlarms({}, { signal }),
        pb.rpc.sys.getTimezone({}, { signal }),
        // The time is written on the device's 12 or 24-hour clock, which may have changed since sign-in.
        store.readGeneralSettings(),
    ]);
    return { alarms, timeZone: timezone?.id ?? 'UTC' };
}

export default function Home() {
    const t = usePageTitles();
    const capabilities = useStore(x => x.state.hardwareCapabilities);
    const alarms = capabilities ? alarmsAvailable(capabilities) : false;
    const wifi = capabilities ? wifiConfigurable(capabilities) : false;

    const load = useCallback(
        async (signal: AbortSignal): Promise<Loaded> => {
            const [scenes, alarmsPart, wifiPart] = await Promise.all([
                settle(loadScenes(signal)),
                alarms ? settle(loadAlarms(signal)) : null,
                wifi ? settle(pb.rpc.net.getWifiStatus({}, { signal }).then(({ status }) => status?.network)) : null,
            ]);
            return { scenes, alarms: alarmsPart, wifi: wifiPart };
        },
        [alarms, wifi],
    );
    const loaded = useLoad(load);

    return (
        <Page title={t.home} narrow>
            {loaded.state === 'loading' ? <Loading active /> : null}
            {loaded.state === 'done' ? <Overview loaded={loaded.data} onRetry={loaded.reload} /> : null}
        </Page>
    );
}

function Overview({ loaded, onRetry }: { loaded: Loaded; onRetry(): void }) {
    const { formatMessage } = useIntl();
    const scenesTitle = useScenesTitle();
    const data = loaded.scenes.ok ? loaded.scenes.data : null;
    const turn = useSceneSwitch(useSceneWrites());
    // Reset during render rather than in an effect, so a switch flipped before an effect ran is kept.
    const [shown, setShown] = useState({ source: data, scenes: data?.scenes ?? [], onScreen: data?.onScreen });
    if (shown.source !== data) setShown({ source: data, scenes: data?.scenes ?? [], onScreen: data?.onScreen });
    const { scenes, onScreen } = shown;
    const [at, setAt] = useState(() => new Date());

    useEffect(() => {
        const controller = new AbortController();
        const timer = setInterval(() => {
            setAt(new Date());
            if (!data) return;
            pb.rpc.scenes.getScenes({}, { signal: controller.signal }).then(
                ({ activeSceneId, previewing }) =>
                    setShown(current => ({ ...current, onScreen: { activeSceneId, previewing } })),
                // A missed refresh keeps what the page last knew; the next one tries again.
                () => {},
            );
        }, REFRESH_MS);
        return () => {
            clearInterval(timer);
            controller.abort();
        };
    }, [data]);

    const show = async (scene: pb.Scene, enabled: boolean) => {
        const setEnabled = (value: boolean) =>
            setShown(current => ({
                ...current,
                scenes: current.scenes.map(s => (s.id === scene.id ? { ...s, enabled: value } : s)),
            }));
        setEnabled(enabled);
        if (!(await turn(scene, enabled))) setEnabled(!enabled);
    };

    const scenesPart = data && onScreen ? { ...data, scenes, onScreen } : null;

    if (!loaded.scenes.ok && loaded.alarms?.ok !== true && loaded.wifi?.ok !== true) {
        return (
            <LoadError
                title={formatMessage({
                    defaultMessage: 'The home page could not be loaded',
                    description: 'Notice on the home page when the device answered none of what the page asks it',
                })}
                error={loaded.scenes.error}
                onRetry={onRetry}
            />
        );
    }

    return (
        <>
            {scenesPart ? <NowShowing data={scenesPart} /> : null}
            {loaded.scenes.ok ? null : (
                <Section title={scenesTitle}>
                    <LoadError
                        title={formatMessage({
                            defaultMessage: 'The scenes could not be loaded',
                            description:
                                'Notice in place of the scenes, screens the Deck cycles through, when the device did not list them',
                        })}
                        error={loaded.scenes.error}
                        onRetry={onRetry}
                    />
                </Section>
            )}
            <Status
                updates={data?.updates ?? []}
                held={data?.held ?? []}
                catalogReachable={data?.catalogReachable ?? true}
                lacking={scenesPart ? lackingOnScreen(scenesPart) : undefined}
                wifi={loaded.wifi}
                onRetry={onRetry}
            />
            {loaded.alarms ? <NextAlarm part={loaded.alarms} at={at} onRetry={onRetry} /> : null}
            {scenesPart ? (
                <SceneSwitches data={scenesPart} onShow={(scene, enabled) => void show(scene, enabled)} />
            ) : null}
        </>
    );
}

const lackingOnScreen = (data: ScenesData) => {
    const now = data.scenes.find(s => s.id === data.onScreen.activeSceneId);
    return now && lacksWidget(now, uid => data.widgets.get(uid)?.displayName) ? now : undefined;
};

/** What to call a scene, and its first widget's picture to draw beside it. */
function useSceneNaming(data: ScenesData) {
    const { formatMessage } = useIntl();
    const labels = sceneLabels(
        data.scenes,
        uid => data.widgets.get(uid)?.displayName,
        formatMessage,
        uid => data.listed.get(uid)?.displayName,
    );
    return {
        name: (scene: pb.Scene) => labels.get(scene.id) ?? '',
        picture: (scene: pb.Scene) => {
            const uid = sceneWidgets(scene)[0]?.config?.widgetUid ?? '';
            return <WidgetPicture src={data.widgets.get(uid)?.icon} size="row" />;
        },
    };
}

function NowShowing({ data }: { data: ScenesData }) {
    const { formatMessage } = useIntl();
    const { name, picture } = useSceneNaming(data);
    const { scenes } = data;
    if (!scenes.length) return null;

    const { activeSceneId, previewing } = data.onScreen;
    const now = scenes.find(s => s.id === activeSceneId);
    // A preview holds the screen alone, so nothing comes next while it lasts.
    const next = now && data.cycling && !previewing ? nextScene(scenes, now) : undefined;
    // While the Deck has not said which scene it shows, there is nothing true to say here.
    if (!now && scenes.some(s => s.enabled)) return null;

    const title = formatMessage({
        defaultMessage: 'Now showing',
        description: 'Heading on the home page above the scene the Deck shows at the moment and the one after it',
    });
    if (!now) {
        return (
            <Section title={title}>
                <Empty
                    icon={Screen}
                    iconSize={32}
                    title={formatMessage({
                        defaultMessage: 'No scene is on',
                        description:
                            'On the home page, in place of the scene on screen, when every scene is turned off',
                    })}
                    message={formatMessage({
                        defaultMessage: 'Turn a scene on to show it on the Deck.',
                        description: 'On the home page, under “No scene is on”',
                    })}
                />
            </Section>
        );
    }

    const onScreenNote = formatMessage({
        defaultMessage: 'On screen now',
        description: 'On the home page, under the scene the Deck shows at the moment; a scene is a screen of widgets',
    });
    const previewNote = data.cycling
        ? formatMessage({
              defaultMessage: 'Previewing · the scenes cycle again once the preview closes',
              description:
                  'On the home page, under the scene on screen while someone edits it with a live preview, which holds it on screen and stops the scenes taking turns',
          })
        : formatMessage({
              defaultMessage: 'Previewing',
              description:
                  'On the home page, under the scene on screen while someone edits it with a live preview, the scenes not taking turns anyway',
          });
    const rows: LinkListItem[] = [
        {
            to: URLS.pages.scenes.detail(now.id),
            label: name(now),
            media: picture(now),
            description: previewing ? previewNote : onScreenNote,
        },
    ];
    if (next) {
        rows.push({
            to: URLS.pages.scenes.detail(next.id),
            label: name(next),
            media: picture(next),
            description: formatMessage({
                defaultMessage: 'Next',
                description: 'On the home page, under the scene the Deck moves on to after the one on screen now',
            }),
        });
    }
    return (
        <Section title={title}>
            <LinkList label={title} items={rows} />
        </Section>
    );
}

const useScenesTitle = () =>
    useIntl().formatMessage({
        defaultMessage: 'Scenes',
        description:
            'Heading on the home page above the scenes, the screens the Deck cycles through, with their switches',
    });

function SceneSwitches({ data, onShow }: { data: ScenesData; onShow(scene: pb.Scene, enabled: boolean): void }) {
    const { formatMessage } = useIntl();
    const { name, picture } = useSceneNaming(data);
    const title = useScenesTitle();

    if (!data.scenes.length) {
        return (
            <Section title={title}>
                <Empty
                    icon={Screen}
                    iconSize={32}
                    title={formatMessage({
                        defaultMessage: 'No scenes yet',
                        description:
                            'Shown in place of the scenes, screens the Deck cycles through, when there are none',
                    })}
                    controls={
                        <Button
                            id="home-scene-add"
                            kind="tertiary"
                            icon={Add}
                            to={URLS.pages.scenes.new}
                            children={formatMessage({
                                defaultMessage: 'Add a scene',
                                description:
                                    'Button on the home page, while there are no scenes, opening the page that adds one',
                            })}
                        />
                    }
                />
            </Section>
        );
    }

    return (
        <Section
            title={title}
            actions={
                <Button
                    id="home-scenes"
                    kind="tertiary"
                    to={URLS.pages.scenes.list}
                    children={formatMessage({
                        defaultMessage: 'See all scenes',
                        description:
                            'Button under the scenes on the home page, opening the scenes page to order, add and cycle them',
                    })}
                />
            }
        >
            <LinkList
                label={title}
                items={data.scenes.map(scene => ({
                    to: URLS.pages.scenes.detail(scene.id),
                    label: name(scene),
                    media: picture(scene),
                    description: (
                        <SceneFacts
                            scene={scene}
                            duration={scene.cycleDurationSec ?? data.defaultDurationSec}
                            cycling={data.cycling}
                            lacksWidget={lacksWidget(scene, uid => data.widgets.get(uid)?.displayName)}
                        />
                    ),
                    end: (
                        <LinkRowControl>
                            <Toggle
                                id={`home-scene-shown-${scene.id}`}
                                size="sm"
                                hideLabel
                                labelText={formatMessage(
                                    {
                                        defaultMessage: 'Show {scene}',
                                        description:
                                            'Screen-reader name of the switch turning a scene on or off in the list of scenes; scene names it by its widgets',
                                    },
                                    { scene: name(scene) },
                                )}
                                toggled={scene.enabled}
                                onToggle={enabled => onShow(scene, enabled)}
                            />
                        </LinkRowControl>
                    ),
                }))}
            />
        </Section>
    );
}

/** The scene that is on after `now`, going round to the start; `undefined` when no other is on. */
function nextScene(scenes: pb.Scene[], now: pb.Scene): undefined | pb.Scene {
    const at = scenes.indexOf(now);
    const after = [...scenes.slice(at + 1), ...scenes.slice(0, at)];
    return after.find(s => s.enabled);
}

interface StatusProps {
    updates: pb.InstalledWidget[];
    held: pb.InstalledWidget[];
    catalogReachable: boolean;
    // The scene on screen, when it shows a widget that is not installed.
    lacking: undefined | pb.Scene;
    wifi: Loaded['wifi'];
    onRetry(): void;
}

function Status({ updates, held, catalogReachable, lacking, wifi, onRetry }: StatusProps) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const rows: LinkListItem[] = [];
    if (lacking) {
        rows.push({
            to: URLS.pages.scenes.detail(lacking.id),
            label: formatMessage({
                defaultMessage: 'The scene on screen is missing a widget',
                description:
                    'Row on the home page when the scene the Deck shows has a widget that is no longer installed, leading to that scene',
            }),
            description: formatMessage({
                defaultMessage: 'Install the widget again, or take it off the scene',
                description: 'Under “The scene on screen is missing a widget” on the home page, saying how to fix it',
            }),
            icon: WarningAlt,
        });
    }
    if (updates.length) {
        rows.push({
            to: URLS.pages.settings.section('updates'),
            label: formatMessage(
                {
                    defaultMessage:
                        '{count, plural, one {{count} widget update is available} other {{count} widget updates are available}}',
                    description:
                        'Row on the home page leading to the updates page, saying how many widgets have a newer version',
                },
                { count: updates.length },
            ),
            description: intl.formatList(updates.map(w => w.displayName)),
            icon: Upgrade,
        });
    } else if (held.length) {
        rows.push({
            to: URLS.pages.settings.section('updates'),
            label: formatMessage(
                {
                    defaultMessage:
                        '{count, plural, one {{count} widget update waits for a system update} other {{count} widget updates wait for a system update}}',
                    description:
                        'Row on the home page leading to the updates page, when every widget with a newer version needs the Deck’s system updated first',
                },
                { count: held.length },
            ),
            description: intl.formatList(held.map(w => w.displayName)),
            icon: Upgrade,
        });
    } else if (!catalogReachable) {
        rows.push({
            to: URLS.pages.settings.section('updates'),
            label: formatMessage({
                defaultMessage: 'Widget updates cannot be checked',
                description:
                    'Row on the home page leading to the updates page, when the Deck cannot reach the online widget catalog to learn of newer versions',
            }),
            description: formatMessage({
                defaultMessage: 'The widget catalog cannot be reached',
                description: 'Under “Widget updates cannot be checked” on the home page, saying why',
            }),
            icon: CloudOffline,
        });
    }
    if (wifi?.ok) {
        rows.push({
            to: URLS.pages.settings.section('network'),
            label:
                wifi.data?.ssid ||
                formatMessage({
                    defaultMessage: 'Not connected',
                    description: 'Row on the home page, in place of the Wi-Fi network’s name, when the Deck is on none',
                }),
            description: wifi.data?.ssid
                ? formatMessage({
                      defaultMessage: 'Wi-Fi',
                      description: 'Under the Wi-Fi network’s name on the home page, saying what the name is of',
                  })
                : formatMessage({
                      defaultMessage: 'Wi-Fi · Join a network',
                      description:
                          'Under “Not connected” on the home page, leading to the network settings to join one',
                  }),
            icon: wifi.data?.ssid ? Wifi : WifiOff,
        });
    }
    if (!rows.length && wifi?.ok !== false) return null;

    const title = formatMessage({
        defaultMessage: 'Status',
        description:
            'Heading on the home page above the Wi-Fi network, any updates waiting and any trouble with the scene on screen',
    });
    return (
        <Section title={title}>
            {wifi && !wifi.ok ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The Wi-Fi status could not be loaded',
                        description: 'Notice on the home page when the device did not say which Wi-Fi network it is on',
                    })}
                    error={wifi.error}
                    onRetry={onRetry}
                />
            ) : null}
            {rows.length ? <LinkList label={title} items={rows} /> : null}
        </Section>
    );
}

function NextAlarm({ part, at, onRetry }: { part: Part<AlarmsData>; at: Date; onRetry(): void }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const formats = useStore(x => x.formats);
    const title = formatMessage({
        defaultMessage: 'Next alarm',
        description: 'Heading on the home page above the alarm that rings first',
    });

    if (!part.ok) {
        return (
            <Section title={title}>
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The alarms could not be loaded',
                        description: 'Notice in place of the alarms when the device did not list them',
                    })}
                    error={part.error}
                    onRetry={onRetry}
                />
            </Section>
        );
    }

    const { alarms, timeZone } = part.data;
    const next = nextAlarm(alarms, deviceClock(at, timeZone));
    if (!next) {
        const none = !alarms.length;
        return (
            <Section title={title}>
                <Empty
                    icon={Alarm}
                    iconSize={32}
                    title={
                        none
                            ? formatMessage({
                                  defaultMessage: 'No alarms yet',
                                  description: 'Shown in place of the alarms when there are none',
                              })
                            : formatMessage({
                                  defaultMessage: 'No alarm is on',
                                  description: 'On the home page, in place of the next alarm, when every alarm is off',
                              })
                    }
                    controls={
                        none ? (
                            <Button
                                id="home-alarm-add"
                                kind="tertiary"
                                icon={Add}
                                to={URLS.pages.alarms.new}
                                children={formatMessage({
                                    defaultMessage: 'Add an alarm',
                                    description:
                                        'Button on the home page, while there are no alarms, opening the page that adds one',
                                })}
                            />
                        ) : (
                            <Button
                                id="home-alarms"
                                kind="tertiary"
                                to={URLS.pages.alarms.list}
                                children={formatMessage({
                                    defaultMessage: 'See all alarms',
                                    description: 'Button on the home page, when every alarm is off, opening the alarms',
                                })}
                            />
                        )
                    }
                />
            </Section>
        );
    }

    const { alarm, inDays, weekday } = next;
    const day =
        inDays === 0
            ? formatMessage({
                  defaultMessage: 'Today',
                  description: 'On the home page, under the next alarm’s time: it rings later today',
              })
            : inDays === 1
              ? formatMessage({
                    defaultMessage: 'Tomorrow',
                    description: 'On the home page, under the next alarm’s time: it rings tomorrow',
                })
              : pb.weekdayToString(intl, weekday, true);
    return (
        <Section title={title}>
            <LinkList
                label={title}
                items={[
                    {
                        to: URLS.pages.alarms.detail(alarm.id),
                        label: timeOfDayLabel(alarm.time, formats.language, formats.time),
                        description: joinFacts(formatMessage, [day, alarm.name].filter(Boolean)),
                        icon: Alarm,
                    },
                ]}
            />
        </Section>
    );
}
