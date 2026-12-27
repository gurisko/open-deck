import type { ReactNode } from 'react';
import { Link } from 'react-router';
import cn from 'clsx';

import * as fn from '@/lib/display';
import * as pb from '@/proto';

import css from './SceneGrid.scss';

export interface SceneGridArea {
    key: string;
    position: pb.WidgetPosition;
    size: pb.WidgetSize;
    content: ReactNode;
    // Drawn apart from the rest, such as the widget a page edits.
    highlighted?: boolean;
}

export interface SceneGridProps {
    label: string;
    // The device screen's size, so the grid has its shape.
    screen: { width: number; height: number };
    areas: SceneGridArea[];
    // What a cell no area covers holds, such as a way to fill it.
    free?(position: pb.WidgetPosition): ReactNode;
}

const byReadingOrder = (a: { position: pb.WidgetPosition }, b: { position: pb.WidgetPosition }) =>
    a.position.row - b.position.row || a.position.col - b.position.col;

/** A combined scene's cells drawn in the shape of the device screen, in reading order for assistive tech. */
export function SceneGrid({ label, screen, areas, free }: SceneGridProps) {
    const occupied = fn.mapOccupiedSlots(areas.map(a => ({ id: a.key, position: a.position, size: a.size })));
    const freeCells = occupied.flatMap((row, r) =>
        row.flatMap((taken, c) => (taken ? [] : [{ key: `free-${r}-${c}`, position: fn.pos(r, c) }])),
    );
    const cells = [
        ...areas.map(area => ({ ...area, free: false })),
        ...freeCells.map(cell => ({
            ...cell,
            size: pb.WidgetSize.SMALL,
            content: free?.(cell.position),
            highlighted: false,
            free: true,
        })),
    ].sort(byReadingOrder);

    return (
        <div
            role="group"
            aria-label={label}
            className={css.root}
            style={{ aspectRatio: `${screen.width} / ${screen.height}` }}
        >
            {cells.map(cell => {
                const span = fn.WIDGET_SIZE_TO_SPAN[cell.size as fn.Size];
                return (
                    <div
                        key={cell.key}
                        className={cn(css.cell, cell.free && css.free, cell.highlighted && css.highlighted)}
                        style={{
                            gridRow: `${cell.position.row + 1} / span ${span.rows}`,
                            gridColumn: `${cell.position.col + 1} / span ${span.cols}`,
                        }}
                        children={cell.content}
                    />
                );
            })}
        </div>
    );
}

interface CellContentProps {
    // The cell's name for screen readers, which the drawn content may not spell out.
    label: string;
    children?: ReactNode;
}

/** A grid cell leading to a page, the whole cell its tap target. */
export function SceneGridLink({ to, label, children }: CellContentProps & { to: string }) {
    return <Link to={to} className={cn(css.content, css.action)} aria-label={label} children={children} />;
}

/** A grid cell doing something in place, the whole cell its tap target. */
export function SceneGridButton({ onClick, label, children }: CellContentProps & { onClick(): void }) {
    return (
        <button
            type="button"
            className={cn(css.content, css.action)}
            onClick={onClick}
            aria-label={label}
            children={children}
        />
    );
}

/** A widget's name drawn in its cell; `muted` for one the page is not about. */
export function SceneGridLabel({ children, muted }: { children: ReactNode; muted?: boolean }) {
    return (
        <span className={cn(css.content, muted && css.muted)}>
            <span className={css.name} children={children} />
        </span>
    );
}
