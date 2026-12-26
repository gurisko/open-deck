import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render, screen, within } from '@testing-library/react/pure';
import { MemoryRouter } from 'react-router';
import { Alarm, Home } from '@carbon/icons-react';

import { NavBar, type NavBarItem } from './NavBar';

afterEach(cleanup);

const items: NavBarItem[] = [
    { to: '/', label: 'Home', icon: Home, activeFor: ['/scenes'] },
    { to: '/alarms', label: 'Alarms', icon: Alarm },
];

function renderAt(path: string) {
    render(
        <MemoryRouter initialEntries={[path]}>
            <NavBar label="Main" items={items} />
        </MemoryRouter>,
    );
    return within(screen.getByRole('navigation', { name: 'Main' }));
}

const current = (nav: ReturnType<typeof renderAt>) =>
    nav
        .getAllByRole('link')
        .filter(a => a.hasAttribute('aria-current'))
        .map(a => [a.textContent, a.getAttribute('aria-current')]);

describe('NavBar', () => {
    test('each destination is a real link with its label', () => {
        const nav = renderAt('/');

        expect(nav.getAllByRole('link').map(a => [a.textContent, a.getAttribute('href')])).toEqual([
            ['Home', '/'],
            ['Alarms', '/alarms'],
        ]);
    });

    test('marks the destination of the page shown', () => {
        expect(current(renderAt('/alarms'))).toEqual([['Alarms', 'page']]);
    });

    test('keeps a destination marked on the pages under it', () => {
        expect(current(renderAt('/alarms/a1'))).toEqual([['Alarms', 'true']]);
    });

    test('marks a destination on the pages it names as its own', () => {
        expect(current(renderAt('/scenes/s1'))).toEqual([['Home', 'true']]);
    });

    test('the root destination is not marked under every path', () => {
        expect(current(renderAt('/alarms'))).not.toContainEqual(['Home', expect.anything()]);
    });
});
