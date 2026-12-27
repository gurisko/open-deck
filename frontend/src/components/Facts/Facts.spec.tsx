import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render, screen } from '@testing-library/react/pure';

import { Facts } from './Facts';

afterEach(cleanup);

describe('Facts', () => {
    test('pairs each value with its term', () => {
        render(<Facts items={[{ term: 'Hostname', value: 'deck' }]} />);

        expect(screen.getByRole('definition').textContent).toBe('deck');
    });
});
