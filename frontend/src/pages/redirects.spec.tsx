import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render, screen } from '@testing-library/react/pure';
import { createMemoryRouter, RouterProvider, useLocation } from 'react-router';

import { legacyRedirects } from './redirects';

afterEach(cleanup);

function Landed() {
    const { pathname } = useLocation();
    return <p children={`at ${pathname}`} />;
}

function renderAt(path: string) {
    const router = createMemoryRouter([...legacyRedirects, { path: '*', Component: Landed }], {
        initialEntries: ['/before', path],
        initialIndex: 1,
    });
    render(<RouterProvider router={router} />);
    return router;
}

describe('legacy redirects', () => {
    test.each([
        ['/display', '/scenes'],
        ['/display/scene-1', '/scenes/scene-1'],
        ['/display/a%20b', '/scenes/a%20b'],
        ['/network', '/settings/network'],
        ['/accounts', '/settings/accounts'],
    ])('%s leads to %s', async (from, to) => {
        renderAt(from);

        expect(await screen.findByText(`at ${to}`)).toBeTruthy();
    });

    test('the old path does not stay in the history', async () => {
        const router = renderAt('/display');
        await screen.findByText('at /scenes');

        await router.navigate(-1);

        expect(await screen.findByText('at /before')).toBeTruthy();
    });
});
