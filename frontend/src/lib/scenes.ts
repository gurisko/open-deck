import type { IntlShape } from 'react-intl';

import * as pb from '@/proto';
import { joinFacts } from '@/lib/format';
import { assertUnreachable } from '@/lib/ts';

const readingOrder = (a: pb.Widget, b: pb.Widget): number =>
    (a.position?.row ?? 0) - (b.position?.row ?? 0) || (a.position?.col ?? 0) - (b.position?.col ?? 0);

/** The widgets `scene` shows, in reading order: row by row, then left to right. */
export function sceneWidgets(scene: pb.Scene): pb.Widget[] {
    const { kind } = scene;
    switch (kind.case) {
        case 'fullscreen':
            return kind.value.widget ? [kind.value.widget] : [];
        case 'combined':
            return [...kind.value.widgets].sort(readingOrder);
        case undefined:
            return [];
        default:
            return assertUnreachable(kind, 'scene kind');
    }
}

/**
 * What to call `scene`, which has no name of its own: its widgets' names in reading order.
 * `widgetName` gives an installed widget's name by its uid.
 */
export function sceneLabel(
    scene: pb.Scene,
    widgetName: (uid: string) => string | undefined,
    formatMessage: IntlShape['formatMessage'],
): string {
    // Keyed by uid, as two widgets may share a name.
    const counts = new Map<string, { name: string; count: number }>();
    for (const widget of sceneWidgets(scene)) {
        const uid = widget.config?.widgetUid ?? '';
        const name = widgetName(uid) ?? uninstalledWidgetName(formatMessage);
        counts.set(uid, { name, count: (counts.get(uid)?.count ?? 0) + 1 });
    }
    if (!counts.size) {
        return formatMessage({
            defaultMessage: 'Empty scene',
            description: 'Name of a scene, a screen the Deck cycles through, that shows no widget yet',
        });
    }
    return joinFacts(
        formatMessage,
        [...counts.values()].map(({ name: widget, count }) =>
            count === 1
                ? widget
                : formatMessage(
                      {
                          defaultMessage: '{count} × {widget}',
                          description:
                              'Part of a scene’s name for a widget it shows more than once; count is how many times, widget is its name, like “2 × Clock”',
                      },
                      { count, widget },
                  ),
        ),
    );
}

/** Whether `scene` shows a widget whose package is not installed, which `widgetName` does not know. */
export function lacksWidget(scene: pb.Scene, widgetName: (uid: string) => string | undefined): boolean {
    return sceneWidgets(scene).some(widget => widgetName(widget.config?.widgetUid ?? '') == null);
}

/**
 * Each of `scenes`' labels by its id, as `sceneLabel` writes it,
 * those sharing a label told apart by their place in the order.
 */
export function sceneLabels(
    scenes: pb.Scene[],
    widgetName: (uid: string) => string | undefined,
    formatMessage: IntlShape['formatMessage'],
): Map<string, string> {
    const labels = scenes.map(scene => sceneLabel(scene, widgetName, formatMessage));
    return new Map(
        scenes.map((scene, index) => {
            const label = labels[index];
            if (labels.indexOf(label) === labels.lastIndexOf(label)) return [scene.id, label];
            return [
                scene.id,
                formatMessage(
                    {
                        defaultMessage: 'Scene {position}: {scene}',
                        description:
                            'Name of a scene that shares its name with another; position is its place in the order the Deck shows them, from 1, scene its name by its widgets',
                    },
                    { position: index + 1, scene: label },
                ),
            ];
        }),
    );
}

/** What to call a placed widget whose package is not installed, so its own name is unknown. */
export function uninstalledWidgetName(formatMessage: IntlShape['formatMessage']): string {
    return formatMessage({
        defaultMessage: 'Uninstalled widget',
        description: 'Stands for a widget that is not installed, in a scene named after the widgets it shows',
    });
}

export type Cell = { row: number; column: number };

/** A grid position as the page shows it, counted from 1. */
export function cellOfPosition(position: pb.WidgetPosition): Cell {
    return { row: position.row + 1, column: position.col + 1 };
}

/** Where `widget` sits among the others on `scene`, counted from 1; `null` when it fills the scene alone. */
export function widgetCell(scene: pb.Scene, widget: pb.Widget): null | Cell {
    if (scene.kind.case !== 'combined') return null;
    return cellOfPosition(widget.position ?? pb.create(pb.WidgetPositionSchema));
}

/** What a widget of `size` is called where its size is picked or shown. */
export function widgetSizeName(size: pb.WidgetSize, formatMessage: IntlShape['formatMessage']): string {
    switch (size) {
        case pb.WidgetSize.SMALL:
            return formatMessage({
                defaultMessage: 'Small',
                description: 'Size of a widget on a scene: one cell of the grid',
            });
        case pb.WidgetSize.MEDIUM:
            return formatMessage({
                defaultMessage: 'Medium',
                description: 'Size of a widget on a scene: two cells side by side',
            });
        case pb.WidgetSize.LARGE:
            return formatMessage({
                defaultMessage: 'Large',
                description: 'Size of a widget on a scene: two by two cells',
            });
        case pb.WidgetSize.FULL:
        case pb.WidgetSize.UNSPECIFIED:
            return formatMessage({
                defaultMessage: 'Full screen',
                description: 'Size of a widget that fills the whole screen alone',
            });
        default:
            return assertUnreachable(size, 'widget size');
    }
}

/**
 * Which placement of a widget a page is about: the scene, and where on it.
 * The cell tells apart two of the same widget on one scene, which share the scene's name.
 */
export function placementLabel(
    scene: pb.Scene,
    widget: pb.Widget,
    widgetName: (uid: string) => string | undefined,
    formatMessage: IntlShape['formatMessage'],
): string {
    const sceneName = sceneLabel(scene, widgetName, formatMessage);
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
}
