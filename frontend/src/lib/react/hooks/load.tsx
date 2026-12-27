import { useCallback, useEffect, useRef, useState } from 'react';

export type Loaded<T> = { state: 'loading' } | { state: 'done'; data: T } | { state: 'failed'; error: unknown };

/**
 * What `load` answered, loaded on mount and again on `reload`.
 * A reload keeps showing the previous answer until the next one arrives.
 * `load` must keep its identity between renders, or every render loads again.
 */
export function useLoad<T>(load: (signal: AbortSignal) => Promise<T>): Loaded<T> & { reload(): void } {
    const [loaded, setLoaded] = useState<Loaded<T>>({ state: 'loading' });
    const running = useRef<AbortController>(null);

    const reload = useCallback(() => {
        running.current?.abort();
        const controller = new AbortController();
        running.current = controller;
        load(controller.signal).then(
            data => {
                if (!controller.signal.aborted) setLoaded({ state: 'done', data });
            },
            (error: unknown) => {
                if (!controller.signal.aborted) setLoaded({ state: 'failed', error });
            },
        );
    }, [load]);

    useEffect(() => {
        reload();
        return () => running.current?.abort();
    }, [reload]);

    return { ...loaded, reload };
}
