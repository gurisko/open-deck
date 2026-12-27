import { describe, expect, test } from '@rstest/core';

import { intlFor } from '@/lib/intl';
import * as pb from '@/proto';
import { cellOfPosition, sceneLabel, widgetCell } from './scenes';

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
        const scene = combined([widget('weather', 1, 0), widget('clock', 0, 2), widget('weather', 0, 1)]);

        expect(sceneLabel(scene, name, formatMessage)).toBe('Weather · Clock · Weather');
    });

    test('a widget that is not installed is still counted', () => {
        expect(sceneLabel(combined([widget('clock'), widget('gone', 0, 1)]), name, formatMessage)).toBe(
            'Clock · Uninstalled widget',
        );
    });

    test('a scene without widgets says it is empty', () => {
        expect(sceneLabel(combined([]), name, formatMessage)).toBe('Empty scene');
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
