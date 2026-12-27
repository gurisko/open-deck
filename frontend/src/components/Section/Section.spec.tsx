import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render, screen, within } from '@testing-library/react/pure';

import { Section } from './Section';

afterEach(cleanup);

describe('Section', () => {
    test('is a region named by its heading', () => {
        render(<Section title="Update" children={<p>Version 2 is out.</p>} />);

        const region = screen.getByRole('region', { name: 'Update' });
        expect(within(region).getByRole('heading', { level: 2, name: 'Update' })).toBeTruthy();
        expect(within(region).getByText('Version 2 is out.')).toBeTruthy();
    });

    test('puts its actions after the content', () => {
        render(<Section title="Update" actions={<button type="button">Update now</button>} children={<p>body</p>} />);

        const region = screen.getByRole('region', { name: 'Update' });
        expect(region.lastElementChild?.textContent).toBe('Update now');
    });

    test('an untitled section has no heading', () => {
        render(<Section actions={<button type="button">Remove</button>} />);

        expect(screen.queryByRole('heading')).toBeNull();
    });
});
