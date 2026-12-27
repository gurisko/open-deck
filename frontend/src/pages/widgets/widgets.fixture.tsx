import { rstest } from '@rstest/core';
import { render } from '@testing-library/react/pure';
import { HelmetProvider } from '@dr.pogodin/react-helmet';
import { StrictMode } from 'react';
import { RawIntlProvider } from 'react-intl';
import { createMemoryRouter, type RouteObject, RouterProvider, useLocation } from 'react-router';

import AppContext, { getAppContextDefault } from '@/context';
import { intlFor } from '@/lib/intl';
import type { ServiceMocks } from '@/lib/proto';
import * as pb from '@/proto';
import { mocks } from '@/proto/transport';

type AnyService = Parameters<typeof mocks.service>[0];
export function registerMocks<S extends AnyService>(service: S, methods: Partial<ServiceMocks<S>>): void {
    mocks.service(service, methods as ServiceMocks<S>);
}

export const CLOCK_UID = 'fbc867c9-b722-4bdb-8738-c15d20fe2b88';
export const WEATHER_UID = '2379712a-e573-46db-8e9c-94f6ed75d92c';

export function installedWidget(
    init: Partial<Omit<pb.InstalledWidget, '$typeName' | '$unknown'>> = {},
): pb.InstalledWidget {
    return pb.create(pb.InstalledWidgetSchema, {
        packageName: 'widget-weather',
        uid: WEATHER_UID,
        displayName: 'Weather',
        version: '1.0.0',
        ...init,
    });
}

export function installedList(widgets: pb.InstalledWidget[], catalogReachable = true) {
    return pb.create(pb.ListInstalledWidgetsResponseSchema, { widgets, catalogReachable });
}

/** A widget placed on a scene, `uid` naming what it shows. */
export function placedWidget(id: string, uid: string, position = { row: 0, col: 0 }): pb.Widget {
    return pb.create(pb.WidgetSchema, { id, position, config: { widgetUid: uid } });
}

export function fullscreenScene(id: string, widget: pb.Widget, enabled = true): pb.Scene {
    return pb.create(pb.SceneSchema, { id, enabled, kind: { case: 'fullscreen', value: { widget } } });
}

export function combinedScene(id: string, widgets: pb.Widget[], enabled = true): pb.Scene {
    return pb.create(pb.SceneSchema, { id, enabled, kind: { case: 'combined', value: { widgets } } });
}

/** Prints where the router landed, for routes a spec leaves. */
export function Landed() {
    const { pathname } = useLocation();
    return <p children={`at ${pathname}`} />;
}

/**
 * Renders `routes` at `path` with what a page needs around it, answering confirmations with `answer`.
 * A list of paths is the history, the last one open.
 */
export function renderAt(path: string | string[], routes: RouteObject[], answer = true, strict = false) {
    const confirm = rstest.fn(() => Promise.resolve(answer));
    const initialEntries = Array.isArray(path) ? path : [path];
    const router = createMemoryRouter(routes, { initialEntries, initialIndex: initialEntries.length - 1 });
    const app = (
        <HelmetProvider>
            <RawIntlProvider value={intlFor({ tag: 'en' })}>
                <AppContext value={{ ...getAppContextDefault(), confirm }}>
                    <RouterProvider router={router} />
                </AppContext>
            </RawIntlProvider>
        </HelmetProvider>
    );
    // The app runs in StrictMode, whose second mount catches an effect that cannot run twice.
    render(strict ? <StrictMode children={app} /> : app);
    return { confirm, router };
}
