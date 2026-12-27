import { useCallback, useContext, useEffect, useRef, useState } from 'react';
import { FormattedMessage, type IntlShape, useIntl } from 'react-intl';
import { Renew, Restart, Upgrade } from '@carbon/icons-react';

import {
    Button,
    Disclosure,
    Facts,
    InlineLoading,
    InlineNotification,
    Markdown,
    Overlay,
    Section,
    Tick,
    Toggle,
} from '@/components';
import AppContext from '@/context';
import { unloadGuard } from '@/lib/dom';
import { formatBytes, formatDuration } from '@/lib/format';
import { getTimestamp } from '@/lib/time';
import { assertUnreachable } from '@/lib/ts';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { useStore } from '@/store';
import { usePageTitles } from '../titles';
import { runWidgetUpdate, type UpdateProgress } from '../widgets/update';
import { hasUpdate } from '../widgets/widgets';
import { PackageChanges } from './PackageChanges';
import { LoadedSettingsPage } from './SettingsPage';
import { type RunView, runSystemUpgrade, UpgradeEndedEarly } from './systemUpgrade';
import { UpgradeStepper } from './UpgradeStepper';
import { releaseOf } from './versions';

import css from './SettingsUpdates.scss';

type Scope = 'system' | 'widgets';

type Check =
    | { kind: 'idle' }
    | { kind: 'checking' }
    | { kind: 'up-to-date' }
    | { kind: 'offer'; offer: pb.CheckForUpgradeResponse }
    | { kind: 'failed'; reason: string };

const IDLE: Check = { kind: 'idle' };

const loadMetadata = (signal: AbortSignal) => pb.rpc.meta.getMetadata({}, { signal });

// A rebuilt package keeps its version: the update still installs it, but only a moved version is worth a row.
const movedVersions = (offer: pb.CheckForUpgradeResponse) =>
    offer.packages?.changes.filter(x => x.versionFrom !== x.versionTo) ?? [];

const SYSTEM_PACKAGE = 'core';

// The planner sends a removal without its category.
const isWidgetChange = (change: pb.PackageChange) =>
    change.category === 'widget' || (change.versionTo == null && change.category == null);

type NameOf = (packageName: string) => string;

interface Packages {
    nameOf: NameOf;
    installed: pb.InstalledWidget[];
    reload(): void;
}

/**
 * The installed widgets, and a name for each package: as the Widgets page names it,
 * the core as the system, and anything unknown by its package name.
 */
function usePackages(): Packages {
    const { formatMessage } = useIntl();
    const [names, setNames] = useState<ReadonlyMap<string, string>>(new Map());
    const [installed, setInstalled] = useState<pb.InstalledWidget[]>([]);
    const [reads, setReads] = useState(0);
    // biome-ignore lint/correctness/useExhaustiveDependencies: each reload bumps `reads` to read the widgets anew
    useEffect(() => {
        const controller = new AbortController();
        const { signal } = controller;
        // Best effort: a name that fails to load falls back to the package name, which still identifies it.
        void Promise.allSettled([
            pb.rpc.upgrade.getInstallableWidgets({}, { signal }),
            pb.rpc.upgrade.listInstalledWidgets({}, { signal }),
        ]).then(results => {
            if (signal.aborted) return;
            const next = new Map<string, string>();
            // Installed names go last and win, as they are what the Widgets page shows.
            for (const result of results) {
                if (result.status !== 'fulfilled') continue;
                for (const widget of result.value.widgets) {
                    if (widget.displayName) next.set(widget.packageName, widget.displayName);
                }
            }
            setNames(next);
            if (results[1].status === 'fulfilled') setInstalled(results[1].value.widgets);
        });
        return () => controller.abort();
    }, [reads]);
    const system = formatMessage({
        defaultMessage: 'System',
        description: 'Name of the Deck’s core package in the list of what an update changes',
    });
    const nameOf = useCallback(
        (packageName: string) => (packageName === SYSTEM_PACKAGE ? system : (names.get(packageName) ?? packageName)),
        [names, system],
    );
    const reload = useCallback(() => setReads(n => n + 1), []);
    return { nameOf, installed, reload };
}

export default function SettingsUpdates() {
    const t = usePageTitles();
    return (
        <LoadedSettingsPage title={t.settingsUpdates} load={loadMetadata}>
            {metadata => <Updates loaded={metadata} />}
        </LoadedSettingsPage>
    );
}

function Updates({ loaded }: { loaded: pb.Metadata }) {
    const { formatMessage } = useIntl();
    const [metadata, setMetadata] = useState(loaded);
    const [checks, setChecks] = useState<Record<Scope, Check>>({ system: IDLE, widgets: IDLE });
    const [running, setRunning] = useState<null | Scope>(null);
    const checking = useRef<null | AbortController>(null);
    useEffect(() => () => checking.current?.abort(), []);
    const packages = usePackages();
    const { nameOf } = packages;

    // A check prepares the one upgrade the device holds, replacing the other scope's offer.
    const check = useCallback(
        async (scope: Scope) => {
            checking.current?.abort();
            const controller = new AbortController();
            checking.current = controller;
            setChecks({ system: IDLE, widgets: IDLE, [scope]: { kind: 'checking' } });
            let result: Check;
            try {
                const offer = await pb.rpc.upgrade.checkForUpgrade(
                    { scope: scope === 'system' ? pb.UpgradeScope.SYSTEM : pb.UpgradeScope.WIDGETS },
                    { signal: controller.signal },
                );
                result = offer.upgradeId == null ? { kind: 'up-to-date' } : { kind: 'offer', offer };
            } catch ($) {
                if (pb.abort.is($)) return;
                result = {
                    kind: 'failed',
                    reason: pb.collectAllErrorsAsFormattedList(
                        $,
                        formatMessage({
                            defaultMessage: 'The Deck could not check for updates.',
                            description: 'Notice when checking for system or widget updates failed',
                        }),
                    ),
                };
            }
            setChecks(current => ({ ...current, [scope]: result }));
        },
        [formatMessage],
    );

    // The packages build on disk changed with the update, so none shows until it is read again.
    const refreshMetadata = async () => {
        setMetadata(current => ({ ...current, packagesVersion: undefined }));
        try {
            setMetadata(await pb.rpc.meta.getMetadata({}));
        } catch ($) {
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The installed versions could not be loaded.',
                        description:
                            'Settings page error when the system and packages versions cannot be re-read after a packages update, such as with the device unreachable',
                    }),
                ),
            );
        }
    };

    return (
        <>
            <SystemSection
                metadata={metadata}
                nameOf={nameOf}
                check={checks.system}
                busy={running === 'widgets'}
                onCheck={() => void check('system')}
                onRunning={on => setRunning(on ? 'system' : null)}
                onUpdated={() => {
                    void refreshMetadata();
                    packages.reload();
                    void check('system');
                }}
            />
            <WidgetsSection
                check={checks.widgets}
                nameOf={nameOf}
                installed={packages.installed}
                busy={running === 'system'}
                onCheck={() => void check('widgets')}
                onRunning={on => setRunning(on ? 'widgets' : null)}
                onUpdated={() => {
                    packages.reload();
                    void check('widgets');
                }}
            />
            <AutomaticSection />
        </>
    );
}

interface ScopeProps {
    check: Check;
    nameOf: NameOf;
    // The other scope runs an update, which the device takes one at a time.
    busy: boolean;
    onCheck(): void;
    onRunning(running: boolean): void;
    onUpdated(): void;
}

function CheckState({ check, upToDate }: { check: Check; upToDate: string }) {
    const { formatMessage } = useIntl();
    switch (check.kind) {
        case 'idle':
        case 'offer':
            return null;
        case 'checking':
            return (
                <InlineLoading
                    status="active"
                    description={formatMessage({ defaultMessage: 'Checking for updates…' })}
                />
            );
        case 'up-to-date':
            return <InlineNotification kind="success" lowContrast stretch hideCloseButton title={upToDate} />;
        case 'failed':
            return <InlineNotification kind="error" lowContrast stretch hideCloseButton title={check.reason} />;
        default:
            return assertUnreachable(check, 'update check');
    }
}

function SystemSection({
    metadata,
    check,
    nameOf,
    busy,
    onCheck,
    onRunning,
    onUpdated,
}: ScopeProps & { metadata: pb.Metadata }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const { confirm } = useContext(AppContext);
    const formats = useStore(x => x.formats);
    const [view, setView] = useState<null | RunView>(null);
    const [failure, setFailure] = useState<null | string>(null);
    const run = useRef<null | AbortController>(null);
    useEffect(() => () => run.current?.abort(), []);

    const offer = check.kind === 'offer' ? check.offer : null;

    const start = async (target: pb.CheckForUpgradeResponse) => {
        // A double tap must not ask twice, nor start a second run that would abort the first.
        if (run.current) return;
        const controller = new AbortController();
        run.current = controller;
        // Held from the question on, as the device takes one update at a time.
        onRunning(true);
        const rebooting = target.firmware != null;
        const sure = await confirm({
            size: 'sm',
            danger: rebooting,
            title: formatMessage({
                defaultMessage: 'Update the system?',
                description: 'Title of the confirmation before a system update starts',
            }),
            message: rebooting
                ? formatMessage({
                      defaultMessage: 'The Deck restarts to finish, and is unavailable for a few minutes.',
                      description: 'Confirmation before a system update that restarts the Deck',
                  })
                : formatMessage({
                      defaultMessage: 'The Deck’s app may restart to finish.',
                      description: 'Confirmation before a system update that may restart the Deck’s app',
                  }),
            confirmLabel: rebooting
                ? formatMessage({
                      defaultMessage: 'Update and restart',
                      description: 'Button starting a system update that restarts the Deck',
                  })
                : formatMessage({
                      defaultMessage: 'Update',
                      description: 'Button starting a system update',
                  }),
        });
        if (!sure) {
            run.current = null;
            onRunning(false);
            return;
        }
        setFailure(null);
        // The update ends in a failure or a restart, and leaving the page in between would lose sight of it.
        const release = unloadGuard.enable();
        try {
            const outcome = await runSystemUpgrade(target, controller.signal, setView);
            if (outcome === 'packages-updated') {
                toast.success(
                    formatMessage({
                        defaultMessage: 'The system is updated.',
                        description: 'Toast once a system update finished without restarting the Deck',
                    }),
                );
                onUpdated();
            }
            if (outcome === 'did-not-return') {
                setFailure(
                    formatMessage({
                        defaultMessage:
                            'The Deck did not come back after the update. It may still be restarting; reload the page to check.',
                        description:
                            'Notice when the Deck stayed unreachable for minutes after a system update restarted it',
                    }),
                );
            }
        } catch ($) {
            if (pb.abort.is($)) return;
            setFailure(
                $ instanceof UpgradeEndedEarly
                    ? formatMessage({
                          defaultMessage: 'The update stopped before it finished.',
                          description: 'Notice when a system update’s progress ended without saying it finished',
                      })
                    : pb.collectAllErrorsAsFormattedList(
                          $,
                          formatMessage({
                              defaultMessage: 'The system could not be updated.',
                              description: 'Notice when a system update failed without a reason of its own',
                          }),
                      ),
            );
            onCheck();
        } finally {
            release();
            run.current = null;
            setView(null);
            onRunning(false);
        }
    };

    const size = offer ? (offer.firmware?.fileSizeBytes ?? 0n) + (offer.packages?.downloadSizeBytes ?? 0n) : 0n;
    const moved = offer ? movedVersions(offer) : [];
    const newRelease = offer?.firmware?.version ?? offer?.packages?.bmcVersion;

    return (
        <Section
            title={formatMessage({
                defaultMessage: 'System',
                description: 'Heading above the Deck’s system version and its updates',
            })}
            actions={
                offer && !view ? (
                    <Button
                        id="updates-system-start"
                        icon={Upgrade}
                        disabled={busy}
                        onClick={() => void start(offer)}
                        children={formatMessage({
                            defaultMessage: 'Update the system',
                            description: 'Button starting the system update that was found, after a confirmation',
                        })}
                    />
                ) : (
                    <Button
                        id="updates-system-check"
                        kind="tertiary"
                        icon={Renew}
                        disabled={busy || !!view || check.kind === 'checking'}
                        onClick={onCheck}
                        children={formatMessage({
                            defaultMessage: 'Check for system updates',
                            description: 'Button asking the update server whether a newer system exists',
                        })}
                    />
                )
            }
        >
            <Facts
                items={[
                    {
                        term: formatMessage({
                            defaultMessage: 'Version',
                            description: 'Label of the release of the system the Deck runs, such as 26.07',
                        }),
                        value: releaseOf(metadata.version),
                    },
                ]}
            />
            <Disclosure
                summary={formatMessage({
                    defaultMessage: 'Build details',
                    description: 'Opens the full build ids of the Deck’s system, below its version',
                })}
            >
                <Facts
                    items={[
                        {
                            term: formatMessage({
                                defaultMessage: 'System build',
                                description: 'Label of the full build id of the Deck’s firmware',
                            }),
                            value: metadata.version || pb.notAvailable(intl),
                        },
                        {
                            term: formatMessage({
                                defaultMessage: 'Packages build',
                                description: 'Label of the full build id of the packages the Deck’s system runs',
                            }),
                            value: metadata.packagesVersion ?? pb.notAvailable(intl),
                        },
                    ]}
                />
            </Disclosure>
            {failure ? <InlineNotification kind="error" lowContrast stretch hideCloseButton title={failure} /> : null}
            <CheckState
                check={check}
                upToDate={formatMessage({
                    defaultMessage: 'The system is up to date.',
                    description: 'Notice when the update server offers no newer system',
                })}
            />
            {offer && !view ? (
                <>
                    <InlineNotification
                        kind="info"
                        lowContrast
                        stretch
                        hideCloseButton
                        title={
                            newRelease
                                ? formatMessage(
                                      {
                                          defaultMessage: 'System {version} is available.',
                                          description:
                                              'Notice of a system update; version is its release, such as 26.07',
                                      },
                                      { version: releaseOf(newRelease) },
                                  )
                                : formatMessage({
                                      defaultMessage: 'A system update is available.',
                                      description: 'Notice of a system update that names no release',
                                  })
                        }
                    />
                    {size > 0n ? (
                        <Facts
                            items={[
                                {
                                    term: formatMessage({
                                        defaultMessage: 'Download size',
                                        description: 'Label of how much a system update downloads',
                                    }),
                                    value: formatBytes(size, formats.number, formats.language),
                                },
                            ]}
                        />
                    ) : null}
                    {moved.length ? (
                        <PackageChanges
                            label={formatMessage({
                                defaultMessage: 'Packages the update changes',
                                description: 'Screen-reader name of the list of packages a system update changes',
                            })}
                            changes={moved}
                            nameOf={nameOf}
                        />
                    ) : null}
                    <ReleaseNotes offer={offer} />
                </>
            ) : null}
            <Overlay inPortal isOpen={!!view} children={view ? <RunOverlay view={view} /> : null} />
        </Section>
    );
}

function ReleaseNotes({ offer }: { offer: pb.CheckForUpgradeResponse }) {
    const { formatMessage } = useIntl();
    const { firmware, packages } = offer;
    // The firmware's notes lead; an update of packages alone has the core's changelog.
    const primary = firmware
        ? { version: firmware.version, description: firmware.description }
        : packages?.bmcChangelog
          ? { version: packages.bmcVersion ?? '', description: packages.bmcChangelog }
          : null;
    if (!primary) return null;
    const earlier = firmware?.previousReleases ?? [];
    const note = ({ version, description }: { version: string; description: string }) => (
        <div key={version} className={css.notes}>
            <h3 children={releaseOf(version)} />
            <Markdown container="div" source={description} />
        </div>
    );
    return (
        <>
            {note(primary)}
            {earlier.length ? (
                <Disclosure
                    summary={formatMessage(
                        {
                            defaultMessage:
                                '{count, plural, one {{count} earlier release} other {{count} earlier releases}}',
                            description: 'Opens the notes of the releases before the offered system update',
                        },
                        { count: earlier.length },
                    )}
                >
                    {earlier.map(note)}
                </Disclosure>
            ) : null}
        </>
    );
}

function RunOverlay({ view }: { view: RunView }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    if (view.kind === 'upgrading') {
        return (
            <div className={css.overlay}>
                <h2
                    className={css.overlayTitle}
                    children={formatMessage({
                        defaultMessage: 'Updating the system',
                        description: 'Heading over the progress of a running system update',
                    })}
                />
                <UpgradeStepper {...view.progress} />
            </div>
        );
    }
    const reboot = view.disruption !== pb.UpgradeDisruption.APP_RESTART;
    return (
        <div className={css.overlay}>
            <h2 className={css.overlayTitle}>
                <Restart size={32} className={css.restartIcon} />
                <span
                    children={
                        reboot
                            ? formatMessage({
                                  defaultMessage: 'The Deck is restarting…',
                                  description: 'Heading over the screen shown while a system update restarts the Deck',
                              })
                            : formatMessage({
                                  defaultMessage: 'The Deck’s app is restarting…',
                                  description:
                                      'Heading over the screen shown while a system update restarts the Deck’s app',
                              })
                    }
                />
            </h2>
            <p>
                {reboot ? (
                    <FormattedMessage
                        defaultMessage="This page comes back once the Deck has restarted."
                        description="Under the heading while a system update restarts the Deck"
                    />
                ) : (
                    <FormattedMessage
                        defaultMessage="This page comes back once the app has restarted."
                        description="Under the heading while a system update restarts the Deck’s app"
                    />
                )}
                <br />
                <Tick
                    intervalMs={1_000}
                    render={() => (
                        <FormattedMessage
                            defaultMessage="Time elapsed: {time}"
                            values={{ time: formatDuration(intl, Math.abs(getTimestamp() - view.startTime)) }}
                        />
                    )}
                />
            </p>
        </div>
    );
}

function WidgetsSection({
    check,
    nameOf,
    installed,
    busy,
    onCheck,
    onRunning,
    onUpdated,
}: ScopeProps & { installed: pb.InstalledWidget[] }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const [progress, setProgress] = useState<null | (UpdateProgress & { startTime: number })>(null);
    const [failure, setFailure] = useState<null | string>(null);
    const run = useRef<null | AbortController>(null);
    useEffect(() => () => run.current?.abort(), []);

    const offer = check.kind === 'offer' ? check.offer : null;
    const moved = offer ? movedVersions(offer).filter(isWidgetChange) : [];
    const updated = moved.filter(x => x.versionTo != null);
    const removed = moved.length > updated.length;
    const added = updated.filter(x => x.versionFrom == null).length;
    const held = offer?.packages?.widgetsNeedSystemUpdate ?? [];

    const start = async (upgradeId: string) => {
        if (run.current) return;
        const controller = new AbortController();
        run.current = controller;
        const startTime = getTimestamp();
        setFailure(null);
        setProgress({ packagePhase: null, download: null, startTime });
        onRunning(true);
        const release = unloadGuard.enable();
        try {
            await runWidgetUpdate(upgradeId, controller.signal, next => setProgress({ ...next, startTime }));
            toast.success(
                formatMessage({
                    defaultMessage: 'The widgets are updated.',
                    description: 'Toast once a widget update finished',
                }),
            );
            onUpdated();
        } catch ($) {
            if (pb.abort.is($)) return;
            setFailure(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The update did not finish.',
                        description: 'Notice on a widget’s page when its update failed without saying why',
                    }),
                ),
            );
            onCheck();
        } finally {
            release();
            run.current = null;
            setProgress(null);
            onRunning(false);
        }
    };

    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Widgets',
                description: 'Heading above the updates of the widgets the owner installed',
            })}
            actions={
                offer?.upgradeId && !progress ? (
                    <Button
                        id="updates-widgets-start"
                        icon={Upgrade}
                        disabled={busy}
                        onClick={() => offer.upgradeId && void start(offer.upgradeId)}
                        children={formatMessage({
                            defaultMessage: 'Update the widgets',
                            description: 'Button installing the widget updates that were found',
                        })}
                    />
                ) : (
                    <Button
                        id="updates-widgets-check"
                        kind="tertiary"
                        icon={Renew}
                        disabled={busy || !!progress || check.kind === 'checking'}
                        onClick={onCheck}
                        children={formatMessage({
                            defaultMessage: 'Check for widget updates',
                            description:
                                'Button asking the widget catalog whether newer versions of the installed widgets exist',
                        })}
                    />
                )
            }
        >
            <p
                children={formatMessage({
                    defaultMessage: 'The widgets you installed update apart from the system.',
                    description: 'Text above the check for widget updates',
                })}
            />
            {failure ? <InlineNotification kind="error" lowContrast stretch hideCloseButton title={failure} /> : null}
            <CheckState
                check={check}
                upToDate={formatMessage({
                    defaultMessage: 'The widgets are up to date.',
                    description: 'Notice when the widget catalog offers no newer version of any installed widget',
                })}
            />
            {check.kind === 'idle' && !progress ? <KnownWidgetUpdates installed={installed} nameOf={nameOf} /> : null}
            {offer && !progress ? (
                <>
                    <InlineNotification
                        kind="info"
                        lowContrast
                        stretch
                        hideCloseButton
                        title={
                            added || removed
                                ? widgetChangesReady(intl, {
                                      updates: updated.length - added,
                                      added,
                                      removals: moved.length - updated.length,
                                  })
                                : formatMessage(
                                      {
                                          defaultMessage:
                                              '{count, plural, =0 {A widget update is available.} one {{count} widget update is available.} other {{count} widget updates are available.}}',
                                          description:
                                              'Notice of widget updates; count is how many widgets get a new version',
                                      },
                                      { count: updated.length },
                                  )
                        }
                    />
                    {moved.length ? (
                        <PackageChanges
                            label={formatMessage({
                                defaultMessage: 'Widgets the update changes',
                                description: 'Screen-reader name of the list of widgets an update changes',
                            })}
                            changes={moved}
                            nameOf={nameOf}
                        />
                    ) : null}
                    {removed ? (
                        <p
                            children={formatMessage({
                                defaultMessage: 'A removed widget leaves the Deck and the scenes it was on.',
                                description:
                                    'Under the widget updates when one of them removes a widget, which the list marks as removed',
                            })}
                        />
                    ) : null}
                    {held.length ? (
                        <p
                            children={formatMessage(
                                {
                                    defaultMessage: 'These need a system update first: {names}.',
                                    description:
                                        'Under the widget updates: widgets whose new version waits for a system update; names is a list of widget names',
                                },
                                { names: intl.formatList(held.map(nameOf), { type: 'conjunction' }) },
                            )}
                        />
                    ) : null}
                </>
            ) : null}
            {progress ? (
                <UpgradeStepper
                    shape="package"
                    firmwarePhase={null}
                    packagePhase={progress.packagePhase}
                    download={progress.download}
                    startTime={progress.startTime}
                />
            ) : null}
        </Section>
    );
}

/** What a widget update brings, each kind counted apart, as in “Ready to install: 1 widget update and 1 removal.” */
function widgetChangesReady(intl: IntlShape, counts: { updates: number; added: number; removals: number }): string {
    const { formatMessage } = intl;
    const parts = [
        counts.updates
            ? formatMessage(
                  {
                      defaultMessage: '{count, plural, one {{count} widget update} other {{count} widget updates}}',
                      description:
                          'Part of the notice of what a widget update brings: how many widgets get a new version',
                  },
                  { count: counts.updates },
              )
            : null,
        counts.added
            ? formatMessage(
                  {
                      defaultMessage: '{count, plural, one {{count} new widget} other {{count} new widgets}}',
                      description: 'Part of the notice of what a widget update brings: how many widgets it adds',
                  },
                  { count: counts.added },
              )
            : null,
        counts.removals
            ? formatMessage(
                  {
                      defaultMessage: '{count, plural, one {{count} removal} other {{count} removals}}',
                      description: 'Part of the notice of what a widget update brings: how many widgets it removes',
                  },
                  { count: counts.removals },
              )
            : null,
    ].filter(part => part !== null);
    return formatMessage(
        {
            defaultMessage: 'Ready to install: {changes}.',
            description:
                'Notice of what a widget update brings; changes is a list like “1 widget update and 1 new widget”',
        },
        { changes: intl.formatList(parts, { type: 'conjunction' }) },
    );
}

/** The widget updates the installed list already knows of, which a check would only prepare. */
function KnownWidgetUpdates({ installed, nameOf }: { installed: pb.InstalledWidget[]; nameOf: NameOf }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const ready = installed.filter(hasUpdate);
    const held = installed.filter(w => w.availableVersion != null && w.needsSystemUpdate);
    if (!ready.length && !held.length) return null;
    return (
        <>
            {ready.length ? (
                <>
                    <InlineNotification
                        kind="info"
                        lowContrast
                        stretch
                        hideCloseButton
                        title={formatMessage(
                            {
                                defaultMessage:
                                    '{count, plural, =0 {A widget update is available.} one {{count} widget update is available.} other {{count} widget updates are available.}}',
                                description: 'Notice of widget updates; count is how many widgets get a new version',
                            },
                            { count: ready.length },
                        )}
                        children={formatMessage({
                            defaultMessage: 'Check for widget updates to install them.',
                            description:
                                'Under the widget updates already known on arriving at the updates page, before a check prepares them',
                        })}
                    />
                    <PackageChanges
                        label={formatMessage({
                            defaultMessage: 'Widgets with an update',
                            description:
                                'Screen-reader name of the list of installed widgets with a newer version, before a check',
                        })}
                        changes={ready.map(widget =>
                            pb.create(pb.PackageChangeSchema, {
                                name: widget.packageName,
                                versionFrom: widget.version,
                                versionTo: widget.availableVersion,
                                category: 'widget',
                            }),
                        )}
                        nameOf={nameOf}
                    />
                </>
            ) : null}
            {held.length ? (
                <p
                    children={formatMessage(
                        {
                            defaultMessage: 'These need a system update first: {names}.',
                            description:
                                'Under the widget updates: widgets whose new version waits for a system update; names is a list of widget names',
                        },
                        {
                            names: intl.formatList(
                                held.map(w => nameOf(w.packageName)),
                                { type: 'conjunction' },
                            ),
                        },
                    )}
                />
            ) : null}
        </>
    );
}

type Automatic = { state: 'loading' } | { state: 'known'; enabled: boolean; saving: boolean } | { state: 'unknown' };

/** Automatic system updates, which may be turned back on here but never off. */
function AutomaticSection() {
    const { formatMessage } = useIntl();
    const [automatic, setAutomatic] = useState<Automatic>({ state: 'loading' });
    const live = useRef<null | AbortController>(null);

    const read = useCallback(
        async (signal: AbortSignal) => {
            try {
                const { enabled } = await pb.rpc.upgrade.getAutoUpgrade({}, { signal });
                setAutomatic({ state: 'known', enabled, saving: false });
            } catch ($) {
                if (pb.abort.is($)) return;
                setAutomatic({ state: 'unknown' });
                toast.error(
                    pb.collectAllErrorsAsFormattedList(
                        $,
                        formatMessage({
                            defaultMessage: 'The automatic updates setting could not be loaded.',
                            description: 'Toast when the Deck did not say whether it installs system updates itself',
                        }),
                    ),
                );
            }
        },
        [formatMessage],
    );
    useEffect(() => {
        const controller = new AbortController();
        live.current = controller;
        void read(controller.signal);
        return () => controller.abort();
    }, [read]);

    const enable = async () => {
        const signal = live.current?.signal;
        if (!signal) return;
        setAutomatic({ state: 'known', enabled: true, saving: true });
        try {
            await pb.rpc.upgrade.setAutoUpgrade({ enabled: true }, { signal });
            toast.success(
                formatMessage({
                    defaultMessage: 'Automatic updates are on.',
                    description: 'Toast once automatic system updates were turned on',
                }),
            );
        } catch ($) {
            if (pb.abort.is($)) return;
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'Automatic updates could not be turned on.',
                        description:
                            'Toast when turning on automatic system updates failed without a reason of its own',
                    }),
                ),
            );
        }
        await read(signal);
    };

    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Automatic updates',
                description: 'Heading above the switch installing system updates without being asked',
            })}
        >
            {automatic.state === 'known' ? (
                <Toggle
                    id="updates-automatic"
                    labelText={formatMessage({
                        defaultMessage: 'Install system updates automatically',
                        description: 'Switch: the Deck installs system updates as they come out',
                    })}
                    toggled={automatic.enabled}
                    readOnly={automatic.enabled}
                    aria-readonly={automatic.enabled}
                    disabled={automatic.saving}
                    onToggle={on => on && void enable()}
                />
            ) : null}
            {automatic.state === 'known' && automatic.enabled ? (
                <p
                    children={formatMessage({
                        defaultMessage: 'Only a developer can turn them off again.',
                        description: 'Under the automatic updates switch when it is on, which this page cannot undo',
                    })}
                />
            ) : null}
            {automatic.state === 'loading' ? <InlineLoading status="active" /> : null}
            {automatic.state === 'unknown' ? (
                <p
                    children={formatMessage({
                        defaultMessage: 'Whether the Deck updates itself is unknown.',
                        description: 'In place of the automatic updates switch when the device did not say its state',
                    })}
                />
            ) : null}
        </Section>
    );
}
