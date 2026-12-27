import { useCallback, useState } from 'react';
import { escape } from 'es-toolkit';
import invariant from 'invariant';
import { useIntl } from 'react-intl';
import { useNavigate, useParams, useSearchParams } from 'react-router';
import { Code, ConnectError } from '@connectrpc/connect';

import { Button, InlineNotification, LoadError, Loading, Page, Section } from '@/components';
import { BoundRadioGroup } from '@/components/ParamField';
import { URLS } from '@/constants';
import * as fn from '@/lib/display';
import { useLoad } from '@/lib/react/hooks';
import { cellOfPosition, sceneLabel, sceneWidgets, widgetSizeName } from '@/lib/scenes';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { usePageTitles } from '../titles';
import { SceneMissing } from './SceneDetail';
import { SIZES_BESIDE_OTHERS, useSceneWrites } from './scenes';
import { WidgetPicker } from './WidgetPicker';

interface Loaded {
    scene: pb.Scene;
    available: pb.WidgetManifest[];
    catalog: pb.InstallableWidget[];
    names: Map<string, string>;
    installed: pb.InstalledWidget[];
}

async function loadAdd(id: string, signal: AbortSignal): Promise<null | Loaded> {
    try {
        const [{ scene }, { widgets: available }, { widgets: installed }, catalog] = await Promise.all([
            pb.rpc.scenes.getScene({ value: id }, { signal }),
            pb.rpc.scenes.getAvailableWidgets({}, { signal }),
            pb.rpc.upgrade.listInstalledWidgets({}, { signal }),
            // Only a hint at what else could go here: without the catalog the page still adds.
            pb.rpc.upgrade
                .getInstallableWidgets({}, { signal })
                .then(r => r.widgets)
                .catch(() => []),
        ]);
        if (scene?.kind.case !== 'combined') return null;
        return {
            scene,
            available,
            catalog,
            names: new Map(installed.filter(w => w.uid).map(w => [w.uid, w.displayName])),
            installed,
        };
    } catch ($) {
        if (ConnectError.from($).code === Code.NotFound) return null;
        throw $;
    }
}

/** A cell as the address bar spells it, counted from 1; `null` for one off the grid. */
function cellFrom(params: URLSearchParams): null | pb.WidgetPosition {
    const row = Number(params.get('row'));
    const column = Number(params.get('column'));
    if (!Number.isInteger(row) || !Number.isInteger(column)) return null;
    if (row < 1 || row > 2 || column < 1 || column > 4) return null;
    return fn.pos(row - 1, column - 1);
}

export default function SceneAddWidget() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const { id } = useParams();
    invariant(id, 'BUG: the add-widget route has a scene id');
    const [params] = useSearchParams();
    const cell = cellFrom(params);
    const uid = params.get('widget');
    const load = useCallback((signal: AbortSignal) => loadAdd(id, signal), [id]);
    const loaded = useLoad(load);
    const sceneLink = URLS.pages.scenes.detail(id);

    if (loaded.state !== 'done' || !loaded.data) {
        // Without a page header, which would name the page to go back to before the scene's name is known.
        if (loaded.state === 'loading') return <Loading active />;
        return (
            <Page title={t.sceneAdd} parent={{ to: sceneLink, title: t.scene }} narrow>
                {loaded.state === 'failed' ? (
                    <LoadError
                        title={formatMessage({
                            defaultMessage: 'The widgets could not be loaded',
                            description:
                                'Notice in place of the widgets to add to a scene when the device did not answer',
                        })}
                        error={loaded.error}
                        onRetry={loaded.reload}
                    />
                ) : null}
                {loaded.state === 'done' ? <SceneMissing /> : null}
            </Page>
        );
    }

    const { scene, available, catalog, names, installed } = loaded.data;
    const sceneName = sceneLabel(scene, key => names.get(key), formatMessage);
    const taken = sceneWidgets(scene);
    // The sizes `sizes` offers that fit the cell, smallest first.
    const fitting = (sizes: pb.WidgetSize[]): fn.Size[] => {
        if (!cell) return [];
        const free = fn.getValidWidgetSizes(taken, { id: '', position: cell });
        return SIZES_BESIDE_OTHERS.filter(size => sizes.includes(size) && free.includes(size));
    };
    const header = {
        title: t.sceneAdd,
        subtitle: cell
            ? formatMessage(
                  {
                      defaultMessage: 'To {scene}, row {row}, column {column}',
                      description:
                          'Under the title of the page adding a widget to a scene: which scene and where; scene names it by its widgets; row and column count from 1',
                  },
                  { scene: sceneName, ...cellOfPosition(cell) },
              )
            : undefined,
        parent: { to: sceneLink, title: sceneName },
        narrow: true,
    };

    const manifest = uid ? available.find(m => m.uid === uid) : undefined;
    if (cell && manifest && fitting(manifest.supportedSizes).length) {
        const subtitle = formatMessage(
            {
                defaultMessage: '{widget} to {scene}, row {row}, column {column}',
                description:
                    'Under the title of the page adding a widget to a scene, once the widget is picked: the widget, then which scene and where; scene names it by its widgets; row and column count from 1',
            },
            { widget: names.get(manifest.uid) ?? manifest.name, scene: sceneName, ...cellOfPosition(cell) },
        );
        return (
            <Page {...header} subtitle={subtitle}>
                <PickSize
                    scene={scene}
                    cell={cell}
                    manifest={manifest}
                    name={names.get(manifest.uid) ?? manifest.name}
                    sizes={fitting(manifest.supportedSizes)}
                />
            </Page>
        );
    }

    const installedUids = new Set(available.map(m => m.uid));
    const manifestOf = (key: string) => available.find(m => m.uid === key);
    return (
        <Page {...header}>
            {cell ? (
                <WidgetPicker
                    installed={installed.filter(w => fitting(manifestOf(w.uid)?.supportedSizes ?? []).length)}
                    describe={key => manifestOf(key)?.description}
                    hrefFor={key => URLS.pages.scenes.add(scene.id, { row: cell.row + 1, column: cell.col + 1 }, key)}
                    notInstalled={catalog.filter(w => !installedUids.has(w.uid) && fitting(w.supportedSizes).length)}
                />
            ) : (
                <InlineNotification
                    kind="info"
                    lowContrast
                    stretch
                    hideCloseButton
                    title={formatMessage({
                        defaultMessage: 'That space is not on the scene',
                        description:
                            'Notice on the page adding a widget to a scene when its address names no free space',
                    })}
                />
            )}
        </Page>
    );
}

interface PickSizeProps {
    scene: pb.Scene;
    name: string;
    cell: pb.WidgetPosition;
    manifest: pb.WidgetManifest;
    sizes: fn.Size[];
}

function PickSize({ scene, cell, manifest, name, sizes }: PickSizeProps) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const navigate = useNavigate();
    const write = useSceneWrites();
    const [size, setSize] = useState<fn.Size>(sizes[0]);
    const [adding, setAdding] = useState(false);
    const [refusal, setRefusal] = useState<null | string>(null);

    const add = async () => {
        setAdding(true);
        setRefusal(null);
        const position = fn.getWidgetInsertionSlot(sceneWidgets(scene), { id: '', size, position: cell }) ?? cell;
        try {
            await write(options =>
                pb.rpc.scenes.addWidget(
                    {
                        sceneId: scene.id,
                        position,
                        size,
                        config: { widgetUid: manifest.uid, params: pb.create(pb.FieldValuesSchema) },
                    },
                    options,
                ),
            );
            toast.success(
                formatMessage(
                    {
                        defaultMessage: '{widget} is added to the scene.',
                        description: 'Toast after a widget was added to a scene; widget is its name',
                    },
                    // Toasts render HTML, and the name comes from the widget's package.
                    { widget: escape(name) },
                ),
            );
            void navigate(URLS.pages.scenes.detail(scene.id), { replace: true });
        } catch ($) {
            setAdding(false);
            setRefusal(
                fn.runningWidgetLimitErrorMessage(intl, $) ??
                    pb.collectAllErrorsAsFormattedList(
                        $,
                        formatMessage({
                            defaultMessage: 'The widget could not be added.',
                            description: 'Notice when the device refused to add a widget to a scene',
                        }),
                    ),
            );
        }
    };

    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Size',
                description: 'Heading above the choice of how many cells a widget being added to a scene takes',
            })}
            actions={
                <Button
                    id="scene-add-widget"
                    loading={adding}
                    onClick={() => void add()}
                    children={formatMessage({
                        defaultMessage: 'Add to scene',
                        description: 'Button adding the picked widget, at the picked size, to a scene',
                    })}
                />
            }
        >
            <BoundRadioGroup<number>
                id="scene-add-size"
                labelText={formatMessage({
                    defaultMessage: 'Size',
                    description: 'Label of the choice of how many cells a widget being added to a scene takes',
                })}
                hideLabel
                items={sizes.map(value => ({ value, label: widgetSizeName(value, formatMessage) }))}
                value={size}
                onChange={value => setSize(value as fn.Size)}
            />
            {refusal ? (
                <InlineNotification kind="error" lowContrast stretch hideCloseButton children={refusal} />
            ) : null}
        </Section>
    );
}
