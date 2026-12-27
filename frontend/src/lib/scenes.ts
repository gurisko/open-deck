import type { IntlShape } from 'react-intl';

import type * as pb from '@/proto';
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
    const names = sceneWidgets(scene).map(
        widget =>
            widgetName(widget.config?.widgetUid ?? '') ??
            formatMessage({
                defaultMessage: 'Uninstalled widget',
                description: 'Stands for a widget that is not installed, in a scene named after the widgets it shows',
            }),
    );
    if (!names.length) {
        return formatMessage({
            defaultMessage: 'Empty scene',
            description: 'Name of a scene, a screen the Deck cycles through, that shows no widget yet',
        });
    }
    return names.join(' · ');
}

/** Where `widget` sits among the others on `scene`, counted from 1; `null` when it fills the scene alone. */
export function widgetCell(scene: pb.Scene, widget: pb.Widget): null | { row: number; column: number } {
    if (scene.kind.case !== 'combined') return null;
    return { row: (widget.position?.row ?? 0) + 1, column: (widget.position?.col ?? 0) + 1 };
}
