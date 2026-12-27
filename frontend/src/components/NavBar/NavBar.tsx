import { Link, useLocation } from 'react-router';

import type { CarbonIconType } from '@/lib/react';

import css from './NavBar.scss';

export interface NavBarItem {
    to: string;
    label: string;
    icon: CarbonIconType;
    // Other paths whose pages belong to this destination, beyond those under `to`.
    activeFor?: string[];
}

export interface NavBarProps {
    label: string;
    items: NavBarItem[];
}

const isUnder = (pathname: string, path: string): boolean =>
    path === '/' ? pathname === '/' : pathname === path || pathname.startsWith(`${path}/`);

/** The app's top-level destinations: a tab bar at the bottom of a phone, a rail at the side of a wide screen. */
export function NavBar({ label, items }: NavBarProps) {
    const { pathname } = useLocation();

    return (
        <nav className={css.root} aria-label={label}>
            <ul className={css.list}>
                {items.map(({ to, label, icon: Icon, activeFor = [] }) => {
                    let current: undefined | 'page' | 'true';
                    if (pathname === to) current = 'page';
                    else if ([to, ...activeFor].some(path => isUnder(pathname, path))) current = 'true';
                    return (
                        <li key={to}>
                            <Link to={to} className={css.link} aria-current={current}>
                                <Icon size={20} aria-hidden />
                                <span className={css.label} children={label} />
                            </Link>
                        </li>
                    );
                })}
            </ul>
        </nav>
    );
}
