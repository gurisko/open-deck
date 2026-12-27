import { useState } from 'react';
import { escape } from 'es-toolkit';
import { useIntl } from 'react-intl';
import { useNavigate, useSearchParams } from 'react-router';

import { Button, InlineNotification, LoadError, Loading, Page, Section } from '@/components';
import { BoundRadioGroup } from '@/components/ParamField';
import { URLS } from '@/constants';
import * as fn from '@/lib/display';
import { useLoad } from '@/lib/react/hooks';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { useStore } from '@/store';
import { usePageTitles } from '../titles';
import { CapacityWarning } from './CapacityWarning';
import { atCapacity, type Running, SIZES_BESIDE_OTHERS, useSceneWrites } from './scenes';
import { WidgetPicker } from './WidgetPicker';

type Layout = 'fullscreen' | 'combined';

interface Loaded {
    available: pb.WidgetManifest[];
    installed: pb.InstalledWidget[];
    catalog: pb.InstallableWidget[];
    running: Running;
}

async function loadNew(signal: AbortSignal): Promise<Loaded> {
    const [{ widgets: available }, { widgets: installed }, { runningWidgetCount, maxRunningWidgetCount }, catalog] =
        await Promise.all([
            pb.rpc.scenes.getAvailableWidgets({}, { signal }),
            pb.rpc.upgrade.listInstalledWidgets({}, { signal }),
            pb.rpc.scenes.getScenes({}, { signal }),
            // Only a hint at what else could be shown: without the catalog the page still adds.
            pb.rpc.upgrade
                .getInstallableWidgets({}, { signal })
                .then(r => r.widgets)
                .catch(() => []),
        ]);
    return { available, installed, catalog, running: { count: runningWidgetCount, max: maxRunningWidgetCount } };
}

export default function SceneNew() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const [params] = useSearchParams();
    const uid = params.get('widget');
    const loaded = useLoad(loadNew);
    const combinedSupported = useStore(x => x.state.hardwareCapabilities.combinedScenesSupported);
    const parent = { to: URLS.pages.scenes.list, title: t.scenes };

    const layoutsOf = (sizes: pb.WidgetSize[]): Layout[] => [
        ...(sizes.includes(pb.WidgetSize.FULL) ? ['fullscreen' as const] : []),
        ...(combinedSupported && SIZES_BESIDE_OTHERS.some(size => sizes.includes(size)) ? ['combined' as const] : []),
    ];

    if (loaded.state !== 'done') {
        return (
            <Page title={t.sceneNew} parent={parent} narrow>
                {loaded.state === 'loading' ? <Loading active /> : null}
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
            </Page>
        );
    }

    const { available, installed, catalog, running } = loaded.data;
    const manifest = uid ? available.find(m => m.uid === uid) : undefined;
    const layouts = manifest ? layoutsOf(manifest.supportedSizes) : [];
    // As the widgets page names it.
    const nameOf = (m: pb.WidgetManifest) => installed.find(w => w.uid === m.uid)?.displayName ?? m.name;
    if (manifest && layouts.length) {
        return (
            <Page title={t.sceneNew} subtitle={nameOf(manifest)} parent={parent} narrow>
                <CapacityWarning {...running} />
                <PickLayout manifest={manifest} name={nameOf(manifest)} layouts={layouts} full={atCapacity(running)} />
            </Page>
        );
    }

    const installedUids = new Set(available.map(m => m.uid));
    const manifestOf = (key: string) => available.find(m => m.uid === key);
    return (
        <Page title={t.sceneNew} parent={parent} narrow>
            <CapacityWarning {...running} />
            <Section>
                <p
                    children={formatMessage({
                        defaultMessage:
                            'Pick the widget the new scene shows. You can add more widgets beside it later.',
                        description:
                            'At the top of the page adding a scene, a screen of widgets, above the widgets to pick',
                    })}
                />
            </Section>
            <WidgetPicker
                installed={installed.filter(w => layoutsOf(manifestOf(w.uid)?.supportedSizes ?? []).length)}
                describe={key => manifestOf(key)?.description}
                hrefFor={URLS.pages.scenes.newWith}
                notInstalled={catalog.filter(w => !installedUids.has(w.uid) && layoutsOf(w.supportedSizes).length)}
            />
        </Page>
    );
}

interface PickLayoutProps {
    manifest: pb.WidgetManifest;
    name: string;
    layouts: Layout[];
    // At the running-widget limit, where the device would refuse the scene.
    full: boolean;
}

function PickLayout({ manifest, name, layouts, full }: PickLayoutProps) {
    const intl = useIntl();
    const { formatMessage } = intl;
    const navigate = useNavigate();
    const write = useSceneWrites();
    const [layout, setLayout] = useState<Layout>(layouts[0]);
    const [adding, setAdding] = useState(false);
    const [refusal, setRefusal] = useState<null | string>(null);
    const config = { widgetUid: manifest.uid, params: pb.create(pb.FieldValuesSchema) };

    const addCombined = async (): Promise<string> => {
        const { value: sceneId } = await write(options => pb.rpc.scenes.addCombinedScene({}, options));
        // The smallest it has leaves the most room for the widgets added beside it.
        const size = SIZES_BESIDE_OTHERS.find(s => manifest.supportedSizes.includes(s)) ?? pb.WidgetSize.SMALL;
        try {
            await write(options => pb.rpc.scenes.addWidget({ sceneId, position: fn.pos(0, 0), size, config }, options));
        } catch ($) {
            // An empty scene nobody asked for would stay behind.
            await write(options => pb.rpc.scenes.removeScene({ value: sceneId }, options)).catch(() => undefined);
            throw $;
        }
        return sceneId;
    };

    const add = async () => {
        setAdding(true);
        setRefusal(null);
        try {
            const sceneId =
                layout === 'combined'
                    ? await addCombined()
                    : (await write(options => pb.rpc.scenes.addFullscreenScene({ config }, options))).value;
            toast.success(
                formatMessage(
                    {
                        defaultMessage: 'A scene with {widget} is added.',
                        description: 'Toast after a scene, a screen of widgets, was added; widget is its widget’s name',
                    },
                    // Toasts render HTML, and the name comes from the widget's package.
                    { widget: escape(name) },
                ),
            );
            void navigate(URLS.pages.scenes.detail(sceneId), { replace: true });
        } catch ($) {
            setAdding(false);
            setRefusal(
                fn.runningWidgetLimitErrorMessage(intl, $) ??
                    pb.collectAllErrorsAsFormattedList(
                        $,
                        formatMessage({
                            defaultMessage: 'The scene could not be added.',
                            description: 'Notice when the device refused to add a scene, a screen of widgets',
                        }),
                    ),
            );
        }
    };

    const label = (value: Layout) =>
        value === 'fullscreen'
            ? formatMessage({
                  defaultMessage: 'Full screen: the widget fills the screen',
                  description:
                      'Choice on the page adding a scene: the scene shows only this widget, on the whole screen',
              })
            : formatMessage({
                  defaultMessage: 'Beside other widgets: start a grid you can add more to',
                  description:
                      'Choice on the page adding a scene: the scene puts this widget in a grid of cells that more widgets can join',
              });

    return (
        <Section
            title={formatMessage({
                defaultMessage: 'Layout',
                description: 'Heading above the choice of how a new scene shows its widget',
            })}
            actions={
                <Button
                    id="scene-new-add"
                    loading={adding}
                    disabled={full}
                    onClick={() => void add()}
                    children={formatMessage({
                        defaultMessage: 'Add scene',
                        description:
                            'Button adding the new scene, a screen of widgets, with the picked widget and layout',
                    })}
                />
            }
        >
            <BoundRadioGroup<Layout>
                id="scene-new-layout"
                orientation="vertical"
                labelText={formatMessage({
                    defaultMessage: 'Layout',
                    description: 'Screen-reader name of the choice of how a new scene shows its widget',
                })}
                hideLabel
                items={layouts.map(value => ({ value, label: label(value) }))}
                value={layout}
                onChange={setLayout}
            />
            {refusal ? (
                <InlineNotification kind="error" lowContrast stretch hideCloseButton children={refusal} />
            ) : null}
        </Section>
    );
}
