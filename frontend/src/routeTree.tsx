import type { RouteObject } from 'react-router';

import { URLS } from './constants';

import Root from './pages/Root';
import ContainerAuth from './pages/auth/Container';
import { LayoutApp } from './layouts/LayoutApp';

import PageInitSetup from './pages/init/InitSetup';
import PageNotFound from './pages/404';
import PageLogin from './pages/auth/Login';

import { PageHome } from './pages/placeholders';
import PageAlarm from './pages/alarms/AlarmEdit';
import PageAlarms from './pages/alarms/AlarmList';
import { LegacyAccounts, LegacyNetwork, LegacySettings } from './pages/legacy';
import PageSceneAddWidget from './pages/scenes/SceneAddWidget';
import PageScene from './pages/scenes/SceneDetail';
import PageScenes from './pages/scenes/SceneList';
import PageSceneNew from './pages/scenes/SceneNew';
import PageScenePlacement from './pages/scenes/ScenePlacement';
import { Tab } from './pages/workspace/Settings';
import PageSettingsIndex from './pages/settings/SettingsIndex';
import PageWidgetAdd from './pages/widgets/WidgetAdd';
import PageWidget from './pages/widgets/WidgetDetail';
import PageWidgetInstallFile from './pages/widgets/WidgetInstallFile';
import PageWidgetInstance from './pages/widgets/WidgetInstance';
import PageWidgets from './pages/widgets/WidgetList';
import { legacyRedirects } from './pages/redirects';

export const routes: RouteObject[] = [
    // Outside Root, which would send a visitor without a session to the login.
    { id: 'init-setup', path: URLS.pages.initSetup, Component: PageInitSetup },

    {
        path: '/',
        Component: Root,
        children: [
            {
                Component: ContainerAuth,
                children: [{ path: URLS.auth.login, Component: PageLogin }],
            },
            {
                Component: LayoutApp,
                children: [
                    { index: true, Component: PageHome },

                    { path: 'widgets', Component: PageWidgets },
                    { path: 'widgets/add', Component: PageWidgetAdd },
                    { path: 'widgets/add/file', Component: PageWidgetInstallFile },
                    { path: 'widgets/:uid', Component: PageWidget },
                    { path: 'widgets/:uid/instances/:widgetId', Component: PageWidgetInstance },

                    { path: 'scenes', Component: PageScenes },
                    { path: 'scenes/new', Component: PageSceneNew },
                    { path: 'scenes/:id', Component: PageScene },
                    { path: 'scenes/:id/add', Component: PageSceneAddWidget },
                    { path: 'scenes/:id/widgets/:widgetId', Component: PageScenePlacement },

                    { path: 'alarms', Component: PageAlarms },
                    { path: 'alarms/new', Component: PageAlarm },
                    { path: 'alarms/:id', Component: PageAlarm },

                    { path: 'settings', Component: PageSettingsIndex },
                    {
                        id: 'legacy-settings-time',
                        path: 'settings/time',
                        element: <LegacySettings tab={Tab.general} title="settingsTime" />,
                    },
                    {
                        id: 'legacy-settings-display',
                        path: 'settings/display',
                        element: <LegacySettings tab={Tab.display} title="settingsDisplay" />,
                    },
                    {
                        id: 'legacy-settings-sound',
                        path: 'settings/sound',
                        element: <LegacySettings tab={Tab.soundAndLight} title="settingsSound" />,
                    },
                    { id: 'legacy-network', path: 'settings/network', Component: LegacyNetwork },
                    {
                        id: 'legacy-settings-security',
                        path: 'settings/security',
                        element: <LegacySettings tab={Tab.security} title="settingsSecurity" />,
                    },
                    { id: 'legacy-accounts', path: 'settings/accounts', Component: LegacyAccounts },
                    {
                        id: 'legacy-settings-updates',
                        path: 'settings/updates',
                        element: <LegacySettings tab={Tab.updates} title="settingsUpdates" />,
                    },
                    // Today's General tab also holds the restart, the reset and the support archive.
                    {
                        id: 'legacy-settings-device',
                        path: 'settings/device',
                        element: <LegacySettings tab={Tab.general} title="settingsDevice" />,
                    },
                ],
            },
        ],
    },

    ...legacyRedirects,

    { id: 'not-found', path: '*', Component: PageNotFound },
];
