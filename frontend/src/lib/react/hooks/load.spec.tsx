import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { act, cleanup, render, screen } from '@testing-library/react/pure';

import { type Loaded, useLoad } from './load';

afterEach(cleanup);

function Show<T>({ loaded }: { loaded: Loaded<T> }) {
    switch (loaded.state) {
        case 'loading':
            return <p children="loading" />;
        case 'done':
            return <p children={`done ${String(loaded.data)}`} />;
        case 'failed':
            return <p children={`failed ${String(loaded.error)}`} />;
    }
}

let reload: () => void = () => {};
function Probe({ load }: { load(signal: AbortSignal): Promise<string> }) {
    const loaded = useLoad(load);
    reload = loaded.reload;
    return <Show loaded={loaded} />;
}

describe('useLoad', () => {
    test('shows the loaded data', async () => {
        render(<Probe load={() => Promise.resolve('a')} />);

        expect(screen.getByText('loading')).toBeTruthy();
        expect(await screen.findByText('done a')).toBeTruthy();
    });

    test('shows the failure', async () => {
        render(<Probe load={() => Promise.reject(new Error('down'))} />);

        expect(await screen.findByText('failed Error: down')).toBeTruthy();
    });

    test('a reload keeps the old data until the new arrives', async () => {
        const answers = ['a', 'b'];
        let resolveSecond: () => void = () => {};
        const load = rstest.fn(() =>
            answers.length === 2
                ? Promise.resolve(answers.shift())
                : new Promise<string>(resolve => {
                      resolveSecond = () => resolve(answers.shift() ?? '');
                  }),
        );
        render(<Probe load={load as (signal: AbortSignal) => Promise<string>} />);
        await screen.findByText('done a');

        act(reload);
        expect(screen.getByText('done a')).toBeTruthy();
        await act(async () => resolveSecond());

        expect(screen.getByText('done b')).toBeTruthy();
    });

    test('leaving the page aborts the load in flight', async () => {
        let signal: AbortSignal | undefined;
        render(
            <Probe
                load={s => {
                    signal = s;
                    return new Promise(() => {});
                }}
            />,
        );

        cleanup();

        expect(signal?.aborted).toBe(true);
    });
});
