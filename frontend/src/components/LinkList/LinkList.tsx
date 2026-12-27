import { type CSSProperties, type Ref, useId } from 'react';
import { Link } from 'react-router';
import { ChevronRight, Launch } from '@carbon/icons-react';
import cn from 'clsx';

import type { CarbonIconType } from '@/lib/react';

import css from './LinkList.scss';

export interface LinkListItem {
    to: string;
    // Tells apart rows that lead to the same page.
    id?: string;
    label: string;
    description?: ReactNode;
    icon?: CarbonIconType;
    // Drawn in place of the icon, at the size it sets itself.
    media?: ReactNode;
    // Another site, opened in a new tab.
    external?: boolean;
    // A second page the row leads to, as a link at its end.
    secondary?: { to: string; label: string };
    // A control after the link, outside it, such as a switch.
    control?: ReactNode;
}

export interface LinkListProps {
    label: string;
    items: LinkListItem[];
    className?: string;
}

export interface LinkRowProps extends Omit<LinkListItem, 'id' | 'secondary' | 'control'> {
    // Controls beside the link, outside it, such as a drag handle before and a switch after.
    start?: ReactNode;
    end?: ReactNode;
    className?: string;
    ref?: Ref<HTMLDivElement>;
    style?: CSSProperties;
}

/** One LinkList row, for a list that renders its own items, such as a sortable one. */
export function LinkRow({ start, end, className, ref, style, ...link }: LinkRowProps) {
    return (
        <div role="listitem" ref={ref} style={style} className={cn(css.item, className)}>
            {start}
            <Row {...link} />
            {end}
        </div>
    );
}

/** A list of full-width link rows, each leading to a page of its own. */
export function LinkList({ label, items, className }: LinkListProps) {
    return (
        <ul className={cn(css.root, className)} aria-label={label}>
            {items.map(item => (
                <li key={item.id ?? item.to} className={css.item}>
                    <Row {...item} />
                    {item.secondary ? (
                        <Link to={item.secondary.to} className={css.secondary} children={item.secondary.label} />
                    ) : null}
                    {item.control ? <div className={css.control} children={item.control} /> : null}
                </li>
            ))}
        </ul>
    );
}

function Row({ to, label, description, icon: Icon, media, external }: Omit<LinkListItem, 'id' | 'control'>) {
    const descriptionId = useId();
    const a11y = { 'aria-label': label, 'aria-describedby': description ? descriptionId : undefined };
    const content = (
        <>
            {media ?? (Icon ? <Icon size={24} className={css.icon} aria-hidden /> : null)}
            <span className={css.text}>
                <span children={label} />
                {description ? <span id={descriptionId} className={css.description} children={description} /> : null}
            </span>
            {external ? (
                <Launch size={16} className={css.end} aria-hidden />
            ) : (
                <ChevronRight size={20} className={css.end} aria-hidden />
            )}
        </>
    );
    if (external) {
        return (
            <a href={to} target="_blank" rel="noopener noreferrer" className={css.row} {...a11y} children={content} />
        );
    }
    return <Link to={to} className={css.row} {...a11y} children={content} />;
}
