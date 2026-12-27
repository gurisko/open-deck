import { afterEach, describe, expect, test } from '@rstest/core';
import { cleanup, render } from '@testing-library/react/pure';

import { WidgetPicture } from './WidgetPicture';

afterEach(cleanup);

describe('WidgetPicture', () => {
    test('draws the widget’s picture, which screen readers skip', () => {
        const { container } = render(<WidgetPicture src="/widgets/clock/icon" size="row" />);

        const image = container.querySelector('img');
        expect([image?.getAttribute('src'), image?.getAttribute('alt')]).toEqual(['/widgets/clock/icon', '']);
    });

    test('a widget without a picture gets a stand-in icon', () => {
        const { container } = render(<WidgetPicture src={undefined} size="large" />);

        expect([container.querySelector('img'), container.querySelector('svg[aria-hidden="true"]')]).toEqual([
            null,
            expect.anything(),
        ]);
    });
});
