import { afterEach, describe, expect, test } from '@rstest/core';
import { act, cleanup, render, screen } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';
import { IntlProvider } from 'react-intl';

import * as pb from '@/proto';
import { Toaster, toast } from '.';

afterEach(() => {
    act(() => toast.dismiss(null));
    cleanup();
});

function renderToaster() {
    render(
        <IntlProvider locale="en">
            <Toaster />
        </IntlProvider>,
    );
}

describe('a toast', () => {
    test('draws a string message as text, markup included', async () => {
        renderToaster();
        act(() => {
            toast.error('<a href=x>y</a>');
        });

        expect(await screen.findByText('<a href=x>y</a>')).toBeTruthy();
    });

    test('draws a device error as text, not as a link', async () => {
        renderToaster();
        const refused = new ConnectError('Cannot join <a href=x>y</a>', Code.InvalidArgument);
        act(() => {
            toast.error(pb.collectAllErrorsAsFormattedList(refused, 'The Deck could not join the network.'));
        });

        expect(await screen.findByText('Cannot join <a href=x>y</a>')).toBeTruthy();
        expect(screen.queryByRole('link', { name: 'y' })).toBeNull();
    });

    test('draws an element message as the element', async () => {
        renderToaster();
        act(() => {
            toast.success(<strong>Saved</strong>);
        });

        expect((await screen.findByText('Saved')).tagName).toBe('STRONG');
    });
});
