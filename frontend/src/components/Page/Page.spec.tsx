import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render, screen } from '@testing-library/react/pure';
import { HelmetProvider } from '@dr.pogodin/react-helmet';
import { RawIntlProvider } from 'react-intl';
import { MemoryRouter } from 'react-router';

import { intlFor } from '@/lib/intl';
import { Page } from './Page';

afterEach(cleanup);

describe('Page', () => {
    test('heads its content with the title and the way back', () => {
        render(
            <HelmetProvider>
                <RawIntlProvider value={intlFor({ tag: 'en' })}>
                    <MemoryRouter>
                        <Page title="Network" parent={{ to: '/settings', title: 'Settings' }} children={<p>body</p>} />
                    </MemoryRouter>
                </RawIntlProvider>
            </HelmetProvider>,
        );

        expect(screen.getByRole('heading', { level: 1, name: 'Network' })).toBeTruthy();
        expect(screen.getByRole('link', { name: 'Back to Settings' })).toBeTruthy();
        expect(screen.getByText('body')).toBeTruthy();
    });
});
