import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render, screen } from '@testing-library/react/pure';
import { HelmetProvider } from '@dr.pogodin/react-helmet';
import { RawIntlProvider } from 'react-intl';
import { MemoryRouter } from 'react-router';

import { intlFor } from '@/lib/intl';
import { PageHeader, type PageHeaderProps } from './PageHeader';

afterEach(cleanup);

function renderHeader(props: PageHeaderProps) {
    render(
        <HelmetProvider>
            <RawIntlProvider value={intlFor({ tag: 'en' })}>
                <MemoryRouter>
                    <PageHeader {...props} />
                </MemoryRouter>
            </RawIntlProvider>
        </HelmetProvider>,
    );
}

describe('PageHeader', () => {
    test('a detail page links back to its parent', () => {
        renderHeader({ title: 'Network', parent: { to: '/settings', title: 'Settings' } });

        expect(screen.getByRole('link', { name: 'Back to Settings' }).getAttribute('href')).toBe('/settings');
    });

    test('a top-level page has no back link', () => {
        renderHeader({ title: 'Home' });

        expect(screen.queryByRole('link')).toBeNull();
    });

    test('shows the page’s actions beside its title', () => {
        renderHeader({ title: 'Alarms', actions: <button type="button" children="Add" /> });

        expect(screen.getByRole('button', { name: 'Add' })).toBeTruthy();
    });

    test('a subtitle says what the title is about without joining the heading', () => {
        renderHeader({ title: 'Weather', subtitle: 'On Clock · Weather' });

        expect([
            screen.getByRole('heading', { level: 1 }).textContent,
            screen.getByText('On Clock · Weather').tagName,
        ]).toEqual(['Weather', 'P']);
    });
});
