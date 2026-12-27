import { describe, expect, test } from '@rstest/core';

import { intlFor } from '@/lib/intl';
import * as pb from '@/proto';
import { cellOfPosition, lacksWidget, missingWidgets, sceneLabel, sceneLabels, widgetCell } from './scenes';

const { formatMessage } = intlFor({ tag: 'en' });
const NAMES = new Map([
    ['clock', 'Clock'],
    ['weather', 'Weather'],
]);
const name = (uid: string) => NAMES.get(uid);

const widget = (uid: string, row = 0, col = 0) =>
    pb.create(pb.WidgetSchema, { id: `${uid}-${row}-${col}`, position: { row, col }, config: { widgetUid: uid } });
const fullscreen = (uid: string) =>
    pb.create(pb.SceneSchema, { id: 's', kind: { case: 'fullscreen', value: { widget: widget(uid) } } });
const combined = (widgets: pb.Widget[]) =>
    pb.create(pb.SceneSchema, { id: 's', kind: { case: 'combined', value: { widgets } } });

describe('sceneLabel', () => {
    test('a full-screen scene is named after its widget', () => {
        expect(sceneLabel(fullscreen('clock'), name, formatMessage)).toBe('Clock');
    });

    test('a combined scene names its widgets row by row, left to right', () => {
        const scene = combined([widget('weather', 1, 0), widget('clock', 0, 2), widget('gone', 0, 1)]);

        expect(sceneLabel(scene, name, formatMessage)).toBe('Uninstalled widget · Clock · Weather');
    });

    test('a widget shown more than once is named once, with how many', () => {
        const scene = combined([widget('weather', 1, 0), widget('clock', 0, 2), widget('weather', 0, 1)]);

        expect(sceneLabel(scene, name, formatMessage)).toBe('2 × Weather · Clock');
    });

    test('a widget that is not installed is still counted', () => {
        expect(sceneLabel(combined([widget('clock'), widget('gone', 0, 1)]), name, formatMessage)).toBe(
            'Clock · Uninstalled widget',
        );
    });

    test('a widget that is not installed goes by the catalog’s name for it, if it lists one', () => {
        const listed = (uid: string) => (uid === 'gone' ? 'Weather' : undefined);

        expect(sceneLabel(combined([widget('clock'), widget('gone', 0, 1)]), name, formatMessage, listed)).toBe(
            'Clock · Weather (not installed)',
        );
    });

    test('two widgets of the same name are counted apart', () => {
        const twin = (uid: string) => (uid === 'clock2' ? 'Clock' : name(uid));

        expect(sceneLabel(combined([widget('clock'), widget('clock2', 0, 1)]), twin, formatMessage)).toBe(
            'Clock · Clock',
        );
    });

    test('a scene without widgets says it is empty', () => {
        expect(sceneLabel(combined([]), name, formatMessage)).toBe('Empty scene');
    });
});

describe('sceneLabels', () => {
    const scene = (id: string, uid: string) =>
        pb.create(pb.SceneSchema, { id, kind: { case: 'fullscreen', value: { widget: widget(uid) } } });

    test('names each scene by its widgets', () => {
        const labels = sceneLabels([scene('a', 'clock'), scene('b', 'weather')], name, formatMessage);

        expect([...labels]).toEqual([
            ['a', 'Clock'],
            ['b', 'Weather'],
        ]);
    });

    test('scenes of the same name are told apart by their place in the order', () => {
        const labels = sceneLabels([scene('a', 'gone'), scene('b', 'clock'), scene('c', 'other')], name, formatMessage);

        expect([...labels]).toEqual([
            ['a', 'Scene 1: Uninstalled widget'],
            ['b', 'Clock'],
            ['c', 'Scene 3: Uninstalled widget'],
        ]);
    });
});

describe('lacksWidget', () => {
    test('a scene whose widgets are all installed lacks none', () => {
        expect(lacksWidget(combined([widget('clock'), widget('weather', 0, 1)]), name)).toBe(false);
    });

    test('a scene with a widget that is not installed lacks it', () => {
        expect(lacksWidget(combined([widget('clock'), widget('gone', 0, 1)]), name)).toBe(true);
    });
});

describe('widgetCell', () => {
    test('a widget sharing its scene sits at a row and column counted from 1', () => {
        const placed = widget('weather', 1, 2);

        expect(widgetCell(combined([widget('clock'), placed]), placed)).toEqual({ row: 2, column: 3 });
    });

    test('a widget alone on its scene has no cell', () => {
        const scene = fullscreen('clock');

        expect(widgetCell(scene, widget('clock'))).toBeNull();
    });
});

describe('cellOfPosition', () => {
    test('counts the row and column from 1, as the page shows them', () => {
        expect(cellOfPosition(pb.create(pb.WidgetPositionSchema, { row: 1, col: 3 }))).toEqual({ row: 2, column: 4 });
    });
});

describe('missingWidgets', () => {
    test('names each widget the scenes show but the Deck lacks, once', () => {
        const scenes = [combined([widget('clock'), widget('gone', 0, 1)]), fullscreen('gone')];

        expect(missingWidgets(scenes, name)).toEqual(['gone']);
    });
});
