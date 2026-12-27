import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render, screen, within } from '@testing-library/react/pure';
import { MemoryRouter } from 'react-router';
import { Alarm } from '@carbon/icons-react';

import { LinkList, type LinkListItem, LinkRow } from './LinkList';

afterEach(cleanup);

function renderList(items: LinkListItem[]) {
    render(
        <MemoryRouter>
            <LinkList label="Things" items={items} />
        </MemoryRouter>,
    );
    return within(screen.getByRole('list', { name: 'Things' }));
}

describe('LinkList', () => {
    test('each row is a real link to its page', () => {
        const list = renderList([
            { to: '/alarms', label: 'Alarms' },
            { to: '/settings', label: 'Settings' },
        ]);

        expect(list.getAllByRole('link').map(a => [a.textContent, a.getAttribute('href')])).toEqual([
            ['Alarms', '/alarms'],
            ['Settings', '/settings'],
        ]);
    });

    test('a row shows its description under the label', () => {
        const list = renderList([{ to: '/alarms', label: 'Alarms', description: 'Two set', icon: Alarm }]);

        const link = list.getByRole('link', { name: 'Alarms' });
        const description = document.getElementById(link.getAttribute('aria-describedby') ?? '');
        expect(description?.textContent).toBe('Two set');
    });

    test('a row may lead with a picture of its own in place of an icon', () => {
        const link = renderList([
            { to: '/widgets/clock', label: 'Clock', icon: Alarm, media: <img src="/widgets/clock/icon" alt="" /> },
        ]).getByRole('link');

        expect([link.querySelector('img')?.getAttribute('src'), link.querySelectorAll('svg').length]).toEqual([
            '/widgets/clock/icon',
            1,
        ]);
    });

    test('a row may carry a second link beside it, not inside it', () => {
        const list = renderList([
            {
                to: '/widgets/clock/instances/w1',
                label: 'Settings on scene 1',
                secondary: { to: '/scenes/s1', label: 'Open scene 1' },
            },
        ]);

        const primary = list.getByRole('link', { name: 'Settings on scene 1' });
        const secondary = list.getByRole('link', { name: 'Open scene 1' });
        expect([primary.getAttribute('href'), secondary.getAttribute('href')]).toEqual([
            '/widgets/clock/instances/w1',
            '/scenes/s1',
        ]);
        expect(primary.contains(secondary)).toBe(false);
    });

    test('a row may carry a control after its link, outside it', () => {
        const list = renderList([
            { to: '/alarms/a1', label: '07:00', control: <button type="button" aria-pressed="true" children="On" /> },
        ]);

        const item = list.getByRole('listitem');
        const control = within(item).getByRole('button', { name: 'On' });
        expect(within(item).getByRole('link', { name: '07:00' }).contains(control)).toBe(false);
        expect(item.lastElementChild?.contains(control)).toBe(true);
    });

    test('an external row opens in a new tab without handing over this page', () => {
        const link = renderList([{ to: 'https://example.com/', label: 'Docs', external: true }]).getByRole('link');

        expect([link.getAttribute('href'), link.getAttribute('target'), link.getAttribute('rel')]).toEqual([
            'https://example.com/',
            '_blank',
            'noopener noreferrer',
        ]);
    });
});

describe('LinkRow', () => {
    const renderRow = () =>
        render(
            <MemoryRouter>
                <div role="list">
                    <LinkRow
                        to="/scenes/s1"
                        label="Clock"
                        description="Full screen"
                        start={<button type="button" children="Drag" />}
                        end={<button type="button" children="Menu" />}
                    />
                </div>
            </MemoryRouter>,
        );

    test('is a list item around its link', () => {
        renderRow();
        const row = screen.getByRole('listitem');
        expect(within(row).getByRole('link', { name: 'Clock' }).getAttribute('href')).toBe('/scenes/s1');
    });

    test('puts its controls before and after the link, outside it', () => {
        renderRow();
        const row = screen.getByRole('listitem');
        const order = Array.from(row.children).map(el => el.textContent);
        expect(order).toEqual(['Drag', 'ClockFull screen', 'Menu']);
    });
});
