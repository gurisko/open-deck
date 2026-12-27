import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react/pure';

import { URLS } from '@/constants';
import { deferred } from '@/lib/async';
import { SOURCE_LOCALE } from '@/lib/intl';
import * as pb from '@/proto';
import { mocks, setRequestLanguage } from '@/proto/transport';
import { store } from '@/store';
import WidgetInstallFile from './WidgetInstallFile';
import { Landed, registerMocks, renderAt } from './widgets.fixture';

rstest.mock('@/routes', () => ({ default: { navigate: rstest.fn() } }));

const REAL_FETCH = globalThis.fetch;
const INSTALLED = { package_name: 'widget-hello', display_name: 'Hello', version: '1.2.0', outcome: 'installed' };

afterEach(() => {
    cleanup();
    mocks.clear();
    globalThis.fetch = REAL_FETCH;
    rstest.restoreAllMocks();
    setRequestLanguage(SOURCE_LOCALE);
});

// The RPC transport shares global fetch, so only the upload URL is intercepted.
function answerUpload(answer: (init?: RequestInit) => Promise<Response>): ReturnType<typeof rstest.fn> {
    const upload = rstest.fn(answer);
    globalThis.fetch = ((input: RequestInfo | URL, init?: RequestInit) =>
        input === URLS.api.installWidgetPackage ? upload(init) : REAL_FETCH(input, init)) as typeof globalThis.fetch;
    return upload;
}

function stubUpload(status: number, body: unknown): ReturnType<typeof rstest.fn> {
    return answerUpload(async () => new Response(JSON.stringify(body), { status }));
}

function renderPage() {
    return renderAt('/widgets/add/file', [
        { path: '/widgets/add/file', Component: WidgetInstallFile },
        { path: '*', Component: Landed },
    ]);
}

const installButton = () => screen.getByRole('button', { name: /Accept the risk and install/ });

function pick(file: File): void {
    const input = document.getElementById('widget-package-file-input');
    if (!input) throw new Error('no file input rendered');
    fireEvent.change(input, { target: { files: [file] } });
}

function choose(file: File): void {
    pick(file);
    fireEvent.click(installButton());
}

describe('WidgetInstallFile', () => {
    test('states the risk before anything is chosen', () => {
        renderPage();

        expect(document.body.textContent).toContain('not checked by Braiins Forge');
        expect(screen.getByRole('link', { name: /bmc-main repository/ }).getAttribute('href')).toBe(
            URLS.external.bmcMainRepository,
        );
        expect(installButton().hasAttribute('disabled')).toBe(true);
    });

    test('a file that is not a .nar archive cannot be installed', () => {
        const upload = stubUpload(200, INSTALLED);
        renderPage();

        pick(new File(['zip'], 'hello.zip'));

        expect(installButton().hasAttribute('disabled')).toBe(true);
        expect(upload).not.toHaveBeenCalled();
    });

    test('uploads the package in the language the page speaks and announces the install', async () => {
        setRequestLanguage('en-XA');
        const upload = stubUpload(200, INSTALLED);
        renderPage();

        const file = new File(['nar'], 'hello.nar');
        choose(file);

        expect(await screen.findByText('Hello 1.2.0 can now be added to a scene.')).toBeTruthy();
        expect(upload).toHaveBeenCalledWith(
            expect.objectContaining({
                method: 'POST',
                body: file,
                headers: { 'Content-Type': 'application/x-nix-archive', 'Accept-Language': 'en-XA' },
            }),
        );
        expect(screen.getByRole('link', { name: 'Installed widgets' }).getAttribute('href')).toBe('/widgets');
    });

    test.each([
        [{ outcome: 'replaced', previous_version: '1.1.0' }, 'Hello was upgraded from 1.1.0 to 1.2.0.'],
        [{ outcome: 'reinstalled' }, 'Hello 1.2.0 was reinstalled.'],
        [{ outcome: 'already_installed' }, 'Hello 1.2.0 was already installed.'],
        [{ outcome: 'replaced' }, 'The widget package was installed.'],
    ])('an answer of %o reads “%s”', async (answer, message) => {
        stubUpload(200, { ...INSTALLED, ...answer });
        renderPage();

        choose(new File(['nar'], 'hello.nar'));

        expect(await screen.findByText(message)).toBeTruthy();
    });

    test('a package-controlled display name is shown as text, not markup', async () => {
        stubUpload(200, { ...INSTALLED, display_name: '<a href="https://example.invalid">Hello</a>' });
        renderPage();

        choose(new File(['nar'], 'hello.nar'));

        expect(await screen.findByText(/can now be added/)).toBeTruthy();
        expect(document.querySelector('a[href="https://example.invalid"]')).toBeNull();
    });

    test('shows the install in progress and asks before the tab closes until it answers', async () => {
        const answer = deferred<Response>();
        answerUpload(() => answer);
        const leave = (): boolean => !window.dispatchEvent(new Event('beforeunload', { cancelable: true }));
        renderPage();

        choose(new File(['nar'], 'hello.nar'));

        await waitFor(() => expect(installButton().getAttribute('aria-busy')).toBe('true'));
        expect(leave()).toBe(true);
        await answer.resolve(new Response(JSON.stringify(INSTALLED), { status: 200 }));

        expect(await screen.findByText('Hello 1.2.0 can now be added to a scene.')).toBeTruthy();
        expect(leave()).toBe(false);
    });

    test('an install the device does not answer in time may still finish', async () => {
        answerUpload(() => Promise.reject(new DOMException('signal timed out', 'TimeoutError')));
        renderPage();

        choose(new File(['nar'], 'slow.nar'));

        expect(await screen.findByText(/The install may still finish/)).toBeTruthy();
    });

    test('a rejected package shows the backend reason as text', async () => {
        stubUpload(400, { error: 'package path <img src=x onerror=alert(1)> is invalid' });
        renderPage();

        choose(new File(['nar'], 'broken.nar'));

        expect(await screen.findByText('package path <img src=x onerror=alert(1)> is invalid')).toBeTruthy();
        expect(document.querySelector('img[src="x"]')).toBeNull();
    });

    test('a body without a string reason falls back to the generic message', async () => {
        stubUpload(400, { error: { nested: 'object' } });
        renderPage();

        choose(new File(['nar'], 'broken.nar'));

        expect(await screen.findByText('The widget package could not be installed.')).toBeTruthy();
    });

    describe('an expired session', () => {
        function answerSessionCheck(isAuthenticated: boolean): ReturnType<typeof rstest.fn> {
            const check = rstest.fn(() => ({ value: isAuthenticated }));
            registerMocks(pb.services.AuthenticationService, { isAuthenticated: check });
            registerMocks(pb.services.SystemService, { hasPassword: () => ({ value: true }) });
            rstest.spyOn(store, 'loadFormats').mockResolvedValue();
            return check;
        }

        test('is checked again and, found lost, shows no failure', async () => {
            const check = answerSessionCheck(false);
            stubUpload(401, { error: 'no session' });
            renderPage();

            choose(new File(['nar'], 'hello.nar'));

            await waitFor(() => expect(check).toHaveBeenCalledOnce());
            expect(document.body.textContent).not.toContain('no session');
        });

        test('that another tab renewed shows the failed install', async () => {
            answerSessionCheck(true);
            stubUpload(401, {});
            renderPage();

            choose(new File(['nar'], 'hello.nar'));

            expect(await screen.findByText('The widget package could not be installed.')).toBeTruthy();
        });
    });
});
