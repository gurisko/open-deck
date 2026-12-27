import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render, screen } from '@testing-library/react/pure';

import { FieldSet } from './FieldSet';

afterEach(cleanup);

describe('FieldSet', () => {
    test('titles its group one level below the page title', () => {
        render(<FieldSet title="Password" children={null} />);

        expect(screen.getByRole('heading', { level: 2, name: 'Password' })).toBeTruthy();
    });
});
