import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react/pure';
import { useState } from 'react';
import { RawIntlProvider } from 'react-intl';
import { createMemoryRouter, Link, RouterProvider, useNavigate } from 'react-router';

import AppContext, { getAppContextDefault } from '@/context';
import { unloadGuard } from '@/lib/dom';
import { intlFor } from '@/lib/intl';
import { type PageAway, useLeaveGuard } from './leaveGuard';

afterEach(cleanup);

function Editor({ onLeave, away }: { onLeave(): void; away: PageAway }) {
    const [dirty, setDirty] = useState(false);
    const navigate = useNavigate();
    const { markSaved } = useLeaveGuard(dirty, onLeave, away);
    return (
        <>
            <button type="button" onClick={() => setDirty(true)} children="Edit" />
            <button
                type="button"
                onClick={() => {
                    markSaved();
                    void navigate('/list');
                }}
                children="Save"
            />
            <Link to="/list" children="Away" />
            <Link to="/edit?tab=2" children="Same page" />
        </>
    );
}

function setup(answer: boolean) {
    const confirm = rstest.fn(() => Promise.resolve(answer));
    const onLeave = rstest.fn();
    const away = { hide: rstest.fn(), show: rstest.fn() };
    const router = createMemoryRouter(
        [
            { path: '/edit', element: <Editor onLeave={onLeave} away={away} /> },
            { path: '/list', element: <p children="the list" /> },
        ],
        { initialEntries: ['/list', '/edit'], initialIndex: 1 },
    );
    render(
        <RawIntlProvider value={intlFor({ tag: 'en' })}>
            <AppContext value={{ ...getAppContextDefault(), confirm }}>
                <RouterProvider router={router} />
            </AppContext>
        </RawIntlProvider>,
    );
    return { confirm, onLeave, away, router };
}

const edit = () => fireEvent.click(screen.getByRole('button', { name: 'Edit' }));

function setVisibility(state: DocumentVisibilityState) {
    Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => state });
    fireEvent(document, new Event('visibilitychange'));
}

describe('useLeaveGuard', () => {
    test('a page without changes is left without asking', async () => {
        const { confirm, onLeave } = setup(true);

        fireEvent.click(screen.getByRole('link', { name: 'Away' }));

        expect(await screen.findByText('the list')).toBeTruthy();
        expect(confirm).not.toHaveBeenCalled();
        expect(onLeave).not.toHaveBeenCalled();
    });

    // Cancel on the page leaves it, so the dialog's way to stay must not read Cancel too.
    test('asks with a way to keep editing', async () => {
        const { confirm } = setup(false);
        edit();

        fireEvent.click(screen.getByRole('link', { name: 'Away' }));

        await rstest.waitFor(() =>
            expect(confirm).toHaveBeenCalledWith(expect.objectContaining({ cancelLabel: 'Keep editing' })),
        );
    });

    test('staying keeps the page and asks again on the next try', async () => {
        const { confirm, onLeave, router } = setup(false);
        edit();

        fireEvent.click(screen.getByRole('link', { name: 'Away' }));
        await rstest.waitFor(() => expect(confirm).toHaveBeenCalledOnce());
        fireEvent.click(screen.getByRole('link', { name: 'Away' }));

        await rstest.waitFor(() => expect(confirm).toHaveBeenCalledTimes(2));
        expect(router.state.location.pathname).toBe('/edit');
        expect(onLeave).not.toHaveBeenCalled();
    });

    test('leaving rolls the changes back and goes on', async () => {
        const { onLeave } = setup(true);
        edit();

        fireEvent.click(screen.getByRole('link', { name: 'Away' }));

        expect(await screen.findByText('the list')).toBeTruthy();
        expect(onLeave).toHaveBeenCalledOnce();
    });

    test('Back asks too', async () => {
        const { confirm, router } = setup(false);
        edit();

        await act(() => router.navigate(-1));

        await rstest.waitFor(() => expect(confirm).toHaveBeenCalledOnce());
        expect(router.state.location.pathname).toBe('/edit');
    });

    test('a save lets its own navigation through', async () => {
        const { confirm, onLeave } = setup(true);
        edit();

        fireEvent.click(screen.getByRole('button', { name: 'Save' }));

        expect(await screen.findByText('the list')).toBeTruthy();
        expect(confirm).not.toHaveBeenCalled();
        expect(onLeave).not.toHaveBeenCalled();
    });

    test('a change of query on the same page does not ask', async () => {
        const { confirm, router } = setup(true);
        edit();

        fireEvent.click(screen.getByRole('link', { name: 'Same page' }));

        await rstest.waitFor(() => expect(router.state.location.search).toBe('?tab=2'));
        expect(confirm).not.toHaveBeenCalled();
    });

    test('closing the tab asks while there are changes', () => {
        setup(true);
        expect(unloadGuard.isEnabled).toBe(false);

        edit();

        expect(unloadGuard.isEnabled).toBe(true);
    });

    describe('when the page goes away unsaved', () => {
        afterEach(() => setVisibility('visible'));

        test('unloading it puts the preview back', () => {
            const { away } = setup(true);
            edit();

            fireEvent(window, new Event('pagehide'));

            expect(away.hide).toHaveBeenCalledOnce();
        });

        // A phone may discard a hidden tab without another event.
        test('hiding it puts the preview back, and showing it again shows the changes again', () => {
            const { away } = setup(true);
            edit();

            setVisibility('hidden');
            fireEvent(window, new Event('pagehide'));
            expect(away.hide).toHaveBeenCalledOnce();

            setVisibility('visible');
            expect(away.show).toHaveBeenCalledOnce();
        });

        test('coming back from the browser’s page cache shows the changes again', () => {
            const { away } = setup(true);
            edit();

            fireEvent(window, new Event('pagehide'));
            fireEvent(window, new Event('pageshow'));

            expect(away.show).toHaveBeenCalledOnce();
        });

        test('a page with no changes puts nothing back', () => {
            const { away } = setup(true);

            setVisibility('hidden');
            fireEvent(window, new Event('pagehide'));
            setVisibility('visible');

            expect(away.hide).not.toHaveBeenCalled();
            expect(away.show).not.toHaveBeenCalled();
        });
    });
});
