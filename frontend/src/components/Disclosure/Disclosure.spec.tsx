import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, fireEvent, render, screen } from '@testing-library/react/pure';

import { Disclosure } from './Disclosure';

afterEach(cleanup);

describe('Disclosure', () => {
    test('opens on its summary to show what it holds', () => {
        render(<Disclosure summary="Build details" children={<p children="2026-05-21" />} />);

        fireEvent.click(screen.getByText('Build details'));

        expect(screen.getByRole('group').hasAttribute('open')).toBe(true);
    });
});
