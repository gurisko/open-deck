import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen } from '@testing-library/react/pure';
import { createMemoryRouter, RouterProvider } from 'react-router';

import { Button } from './Button';

afterEach(cleanup);

describe('Button', () => {
    test('a button given a route is a link the router follows', async () => {
        const router = createMemoryRouter([
            { path: '/', element: <Button id="add" to="/widgets/add" children="Add" /> },
            { path: '/widgets/add', element: <p children="adding" /> },
        ]);
        render(<RouterProvider router={router} />);

        const link = screen.getByRole('link', { name: 'Add' });
        expect(link.getAttribute('href')).toBe('/widgets/add');
        fireEvent.click(link);

        expect(await screen.findByText('adding')).toBeTruthy();
    });
});
