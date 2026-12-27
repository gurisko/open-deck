import { afterEach, describe, expect, rstest, test } from '@rstest/core';
import { cleanup, fireEvent, screen, within } from '@testing-library/react/pure';
import { Code, ConnectError } from '@connectrpc/connect';

import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';
import WidgetAdd from './WidgetAdd';
import { Landed, registerMocks, renderAt, WEATHER_UID } from './widgets.fixture';

rstest.mock('@/routes', () => ({ default: { navigate: rstest.fn() } }));

afterEach(() => {
    cleanup();
    mocks.clear();
    rstest.restoreAllMocks();
});

const weather = pb.create(pb.InstallableWidgetSchema, {
    packageName: 'widget-weather',
    uid: WEATHER_UID,
    version: '0.1.0',
    displayName: 'Weather',
    description: 'Current conditions and forecast for a chosen location',
});

function setup(methods: Parameters<typeof registerMocks<typeof pb.services.UpgradeService>>[1]) {
    registerMocks(pb.services.UpgradeService, methods);
    return renderAt('/widgets/add', [
        { path: '/widgets/add', Component: WidgetAdd },
        { path: '*', Component: Landed },
    ]);
}

const catalog = async () => within(await screen.findByRole('list', { name: 'Widget catalog' }));

describe('WidgetAdd', () => {
    test('lists what the catalog offers with its description and version', async () => {
        setup({ getInstallableWidgets: () => ({ widgets: [weather] }) });

        const list = await catalog();
        expect(list.getByText('Weather')).toBeTruthy();
        expect(list.getByText('Current conditions and forecast for a chosen location')).toBeTruthy();
        expect(list.getByText('Version 0.1.0')).toBeTruthy();
    });

    test('installs a widget and opens its page', async () => {
        const installWidget = rstest.fn((_: { req: { value: string } }) => ({}));
        setup({ getInstallableWidgets: () => ({ widgets: [weather] }), installWidget });

        fireEvent.click((await catalog()).getByRole('button', { name: 'Install Weather' }));

        expect(await screen.findByText(`at /widgets/${WEATHER_UID}`)).toBeTruthy();
        expect(installWidget.mock.lastCall?.[0].req.value).toBe('widget-weather');
    });

    test('names the installed widget as the catalog writes it', async () => {
        const success = rstest.spyOn(toast, 'success');
        const ampersand = pb.create(pb.InstallableWidgetSchema, { ...weather, displayName: 'Sun & <Rain>' });
        setup({ getInstallableWidgets: () => ({ widgets: [ampersand] }), installWidget: () => ({}) });

        fireEvent.click((await catalog()).getByRole('button', { name: 'Install Sun & <Rain>' }));

        await screen.findByText(`at /widgets/${WEATHER_UID}`);
        expect(success.mock.lastCall?.[0]).toBe('Sun & <Rain> is installed.');
    });

    test('a refused install shows the device’s reason by the widget and can be tried again', async () => {
        setup({
            getInstallableWidgets: () => ({ widgets: [weather] }),
            installWidget: () => {
                throw new ConnectError(
                    'Weather needs a newer system. Update the system first.',
                    Code.FailedPrecondition,
                );
            },
        });

        fireEvent.click((await catalog()).getByRole('button', { name: 'Install Weather' }));

        expect(await screen.findByText('Weather needs a newer system. Update the system first.')).toBeTruthy();
        expect((await catalog()).getByRole('button', { name: 'Install Weather' })).toBeTruthy();
    });

    test('a catalog that cannot be loaded explains itself and loads again on Retry', async () => {
        let fail = true;
        setup({
            getInstallableWidgets: () => {
                if (fail) throw new ConnectError('The catalog is unreachable.', Code.Unavailable);
                return { widgets: [weather] };
            },
        });

        expect(await screen.findByText('The catalog is unreachable.')).toBeTruthy();
        fail = false;
        fireEvent.click(screen.getByRole('button', { name: 'Retry' }));

        expect((await catalog()).getByText('Weather')).toBeTruthy();
    });

    test('a catalog with nothing left to install says so', async () => {
        setup({ getInstallableWidgets: () => ({ widgets: [] }) });

        expect(await screen.findByText('Every widget in the catalog is installed.')).toBeTruthy();
    });

    test('a widget package file is installed on a page of its own', async () => {
        setup({ getInstallableWidgets: () => ({ widgets: [] }) });

        fireEvent.click(await screen.findByRole('link', { name: 'Install from a file' }));

        expect(await screen.findByText('at /widgets/add/file')).toBeTruthy();
    });
});
