import { useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import invariant from 'invariant';
import { useIntl } from 'react-intl';
import { Link, useNavigate, useParams } from 'react-router';
import { Code, ConnectError } from '@connectrpc/connect';
import { TrashCan } from '@carbon/icons-react';
import { debounce } from 'es-toolkit';

import { Button, InlineNotification, LoadError, Loading, Page, SaveBar, Section } from '@/components';
import { BoundRadioGroup } from '@/components/ParamField';
import { URLS } from '@/constants';
import AppContext from '@/context';
import * as fn from '@/lib/display';
import { useLeaveGuard, useLoad } from '@/lib/react/hooks';
import { sceneLabel, sceneWidgets, uninstalledWidgetName, widgetSizeName } from '@/lib/scenes';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { useStore } from '@/store';
import { usePageTitles } from '../titles';
import { useScenePreview } from './preview';
import { SceneGrid } from './SceneGrid';
import { SIZES_BESIDE_OTHERS, useSceneWrites } from './scenes';
import { SceneMissing } from './SceneDetail';

import css from './ScenePlacement.scss';

interface Loaded {
    scene: pb.Scene;
    widget: pb.Widget;
    // `null` for a widget that is not installed, whose sizes the device cannot tell.
    manifest: null | pb.WidgetManifest;
    names: Map<string, string>;
}

type Outcome = { kind: 'found'; data: Loaded } | { kind: 'missing'; scene: boolean };

async function loadPlacement(sceneId: string, widgetId: string, signal: AbortSignal): Promise<Outcome> {
    try {
        const [{ scene }, { widgets }] = await Promise.all([
            pb.rpc.scenes.getScene({ value: sceneId }, { signal }),
            pb.rpc.upgrade.listInstalledWidgets({}, { signal }),
        ]);
        const widget = scene?.kind.case === 'combined' ? sceneWidgets(scene).find(w => w.id === widgetId) : undefined;
        if (!scene || !widget) return { kind: 'missing', scene: !!scene };
        const uid = widget.config?.widgetUid ?? '';
        const manifest = widgets.some(w => w.uid === uid)
            ? await pb.rpc.scenes.getWidgetManifest({ value: uid }, { signal })
            : null;
        const names = new Map(widgets.filter(w => w.uid).map(w => [w.uid, w.displayName]));
        return { kind: 'found', data: { scene, widget, manifest, names } };
    } catch ($) {
        if (ConnectError.from($).code === Code.NotFound) return { kind: 'missing', scene: false };
        throw $;
    }
}

export default function ScenePlacement() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const { id, widgetId } = useParams();
    invariant(id && widgetId, 'BUG: the placement route has a scene id and a widget id');
    const load = useCallback((signal: AbortSignal) => loadPlacement(id, widgetId, signal), [id, widgetId]);
    const loaded = useLoad(load);

    if (loaded.state === 'done' && loaded.data.kind === 'found') {
        return <Placement key={`${id}/${widgetId}`} loaded={loaded.data.data} />;
    }
    return (
        <Page title={t.scenePlacement} parent={{ to: URLS.pages.scenes.detail(id), title: t.scene }} narrow>
            {loaded.state === 'loading' ? <Loading active /> : null}
            {loaded.state === 'failed' ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The widget could not be loaded',
                        description:
                            'Notice in place of the size and place of a widget on a scene when the device did not answer',
                    })}
                    error={loaded.error}
                    onRetry={loaded.reload}
                />
            ) : null}
            {loaded.state === 'done' && loaded.data.kind === 'missing' ? (
                loaded.data.scene ? (
                    <WidgetMissing sceneId={id} />
                ) : (
                    <SceneMissing />
                )
            ) : null}
        </Page>
    );
}

function WidgetMissing({ sceneId }: { sceneId: string }) {
    const { formatMessage } = useIntl();
    return (
        <InlineNotification
            kind="info"
            lowContrast
            stretch
            hideCloseButton
            title={formatMessage({
                defaultMessage: 'This widget is no longer on the scene',
                description: 'Notice on the size and place page of a widget that was taken off its scene',
            })}
            children={
                <Link
                    to={URLS.pages.scenes.detail(sceneId)}
                    children={formatMessage({
                        defaultMessage: 'See the scene',
                        description: 'Link under the notice that a widget is no longer on a scene, to that scene',
                    })}
                />
            }
        />
    );
}

interface Spot {
    size: pb.WidgetSize;
    position: pb.WidgetPosition;
}

const sameSpot = (a: Spot, b: Spot) =>
    a.size === b.size && a.position.row === b.position.row && a.position.col === b.position.col;

function Placement({ loaded }: { loaded: Loaded }) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const navigate = useNavigate();
    const { confirm } = useContext(AppContext);
    const display = useStore(x => x.state.hardwareCapabilities.display);
    const write = useSceneWrites();
    const preview = useScenePreview(loaded.scene.id);
    const { scene, widget, manifest, names } = loaded;

    const saved = useRef<Spot>({ size: widget.size, position: widget.position ?? fn.pos(0, 0) });
    const [spot, setSpot] = useState<Spot>(saved.current);
    const [saving, setSaving] = useState(false);
    const [refusal, setRefusal] = useState<null | string>(null);
    // A write sent since the last save, which leaving without saving has to undo.
    const previewed = useRef(false);

    const others = sceneWidgets(scene).filter(w => w.id !== widget.id);
    const sceneName = sceneLabel(scene, uid => names.get(uid), formatMessage);
    const name = names.get(widget.config?.widgetUid ?? '') ?? uninstalledWidgetName(formatMessage);
    const dirty = !sameSpot(spot, saved.current);

    const send = useCallback(
        (to: Spot) =>
            write(options =>
                pb.rpc.scenes.updateWidget(
                    { id: widget.id, sceneId: scene.id, size: to.size, position: to.position },
                    options,
                ),
            ),
        [write, widget.id, scene.id],
    );

    const showOnDevice = useMemo(
        () =>
            debounce(async (to: Spot) => {
                previewed.current = true;
                try {
                    await send(to);
                    setRefusal(null);
                } catch ($) {
                    setRefusal(
                        pb.collectAllErrorsAsFormattedList(
                            $,
                            formatMessage({
                                defaultMessage: 'The Deck could not show the widget there.',
                                description:
                                    'Notice when the device refused to preview a widget at a new size or place',
                            }),
                        ),
                    );
                }
            }, 300),
        [send, formatMessage],
    );
    useEffect(() => () => showOnDevice.cancel(), [showOnDevice]);

    const rollback = async () => {
        showOnDevice.cancel();
        if (!previewed.current) return;
        try {
            await send(saved.current);
        } catch ($) {
            toast.error(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The widget could not be put back where it was.',
                        description:
                            'Toast when leaving a widget’s size and place unsaved failed to restore them on the device',
                    }),
                ),
            );
        }
    };
    const guard = useLeaveGuard(dirty, rollback);

    const move = (to: Spot) => {
        setSpot(to);
        if (!sameSpot(to, saved.current)) {
            showOnDevice(to);
            return;
        }
        // Back where it was saved: nothing is left to undo once the device has it again.
        showOnDevice.cancel();
        if (!previewed.current) return;
        previewed.current = false;
        void send(to).catch(() => {
            previewed.current = true;
        });
    };

    const pickSize = (size: pb.WidgetSize) => {
        const position =
            fn.getWidgetInsertionSlot(others, { id: widget.id, size, position: saved.current.position }) ??
            fn.getWidgetInsertionSlot(others, { id: widget.id, size, position: spot.position }) ??
            spot.position;
        move({ size, position });
    };

    const pickCell = (cell: pb.WidgetPosition) => {
        const position = fn.getWidgetInsertionSlot(others, { id: widget.id, size: spot.size, position: cell });
        if (position) move({ ...spot, position });
    };

    const save = async () => {
        showOnDevice.cancel();
        setSaving(true);
        try {
            await send(spot);
            saved.current = spot;
            previewed.current = false;
            setRefusal(null);
            toast.success(
                formatMessage({
                    defaultMessage: 'Size and place saved.',
                    description: 'Toast after a widget’s new size and place on a scene were saved',
                }),
            );
        } catch ($) {
            setRefusal(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The size and place could not be saved.',
                        description: 'Notice when the device refused a widget’s new size and place on a scene',
                    }),
                ),
            );
        } finally {
            setSaving(false);
        }
    };

    const remove = async () => {
        const sure = await confirm({
            size: 'sm',
            danger: true,
            title: formatMessage(
                {
                    defaultMessage: 'Remove {widget} from this scene?',
                    description: 'Title of the confirmation before taking a widget off a scene; widget is its name',
                },
                { widget: name },
            ),
            message: formatMessage({
                defaultMessage: 'Its settings on this scene are lost. The widget stays installed.',
                description: 'Confirmation before taking a widget off a scene',
            }),
            confirmLabel: formatMessage({
                defaultMessage: 'Remove',
                description: 'Button confirming that a widget is taken off a scene',
            }),
            cancelLabel: formatMessage({
                defaultMessage: 'Keep',
                description: 'Button keeping a widget on a scene, declining to remove it',
            }),
        });
        if (!sure) return;
        showOnDevice.cancel();
        try {
            await write(options => pb.rpc.scenes.removeWidget({ id: widget.id, sceneId: scene.id }, options));
            guard.markSaved();
            void navigate(URLS.pages.scenes.detail(scene.id), { replace: true });
        } catch ($) {
            setRefusal(
                pb.collectAllErrorsAsFormattedList(
                    $,
                    formatMessage({
                        defaultMessage: 'The widget could not be removed.',
                        description: 'Notice when the device refused to take a widget off a scene',
                    }),
                ),
            );
        }
    };

    const sizes = SIZES_BESIDE_OTHERS.filter(size => !manifest || manifest.supportedSizes.includes(size));
    // A size that fits nowhere on the scene cannot be picked; the current one always can.
    const fits = (size: pb.WidgetSize) =>
        size === saved.current.size ||
        fn.getValidDropSlots(others, { id: widget.id, size, position: spot.position }).size > 0;
    const targets = fn.getValidDropSlots(others, { id: widget.id, size: spot.size, position: spot.position });
    const cellOf = (position: pb.WidgetPosition) => ({ row: position.row + 1, column: position.col + 1 });

    return (
        <Page
            title={name}
            subtitle={formatMessage(
                {
                    defaultMessage: 'On {scene}',
                    description:
                        'Under a widget’s name on the page of its size and place: the scene it is on; scene names it by its widgets, like “Clock · Weather”',
                },
                { scene: sceneName },
            )}
            parent={{ to: URLS.pages.scenes.detail(scene.id), title: sceneName }}
            narrow
        >
            {preview.lost ? (
                <InlineNotification kind="warning" lowContrast stretch hideCloseButton title={preview.lost} />
            ) : null}
            <Section
                title={formatMessage({
                    defaultMessage: 'Size',
                    description: 'Heading above the choice of how many cells a widget takes on a scene',
                })}
            >
                <BoundRadioGroup<number>
                    id="placement-size"
                    labelText={formatMessage({
                        defaultMessage: 'Size',
                        description: 'Screen-reader name of the choice of how many cells a widget takes on a scene',
                    })}
                    hideLabel
                    items={sizes
                        .filter(fits)
                        .map(size => ({ value: size, label: widgetSizeName(size, formatMessage) }))}
                    value={spot.size}
                    onChange={size => pickSize(size)}
                />
            </Section>
            <Section
                title={formatMessage({
                    defaultMessage: 'Place',
                    description: 'Heading above the grid where a widget’s place on a scene is picked',
                })}
            >
                <p
                    children={formatMessage({
                        defaultMessage: 'Tap a free space to move the widget there.',
                        description: 'Above the grid where a widget’s place on a scene is picked',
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
                    areas={[
                        ...others.map(other => ({
                            key: other.id,
                            position: other.position ?? fn.pos(0, 0),
                            size: other.size,
                            content: (
                                <span className={css.other} children={names.get(other.config?.widgetUid ?? '') ?? ''} />
                            ),
                        })),
                        {
                            key: widget.id,
                            position: spot.position,
                            size: spot.size,
                            highlighted: true,
                            content: <span className={css.self} children={name} />,
                        },
                    ]}
                    free={position =>
                        targets.has(fn.dropSlotKey(position.row, position.col)) ? (
                            <button
                                type="button"
                                className={css.target}
                                onClick={() => pickCell(position)}
                                aria-label={formatMessage(
                                    {
                                        defaultMessage: 'Move {widget} to row {row}, column {column}',
                                        description:
                                            'Screen-reader name of a free space in a scene’s grid that the widget being placed fits; row and column count from 1',
                                    },
                                    { widget: name, ...cellOf(position) },
                                )}
                            />
                        ) : null
                    }
                />
            </Section>
            {refusal ? (
                <InlineNotification kind="error" lowContrast stretch hideCloseButton children={refusal} />
            ) : null}
            <Section
                actions={
                    <Button
                        id="placement-remove"
                        kind="danger--tertiary"
                        icon={TrashCan}
                        onClick={() => void remove()}
                        children={formatMessage({
                            defaultMessage: 'Remove from scene',
                            description: 'Button taking a widget off a scene, after a confirmation',
                        })}
                    />
                }
            />
            <SaveBar
                onSave={() => void save()}
                onCancel={() => void navigate(URLS.pages.scenes.detail(scene.id))}
                saveDisabled={!dirty}
                saving={saving}
            />
        </Page>
    );
}
