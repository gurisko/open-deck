import type { RouteObject } from 'react-router';

import { URLS } from './constants';

import Root from './pages/Root';
import ContainerAuth from './pages/auth/Container';
import { LayoutApp } from './layouts/LayoutApp';

import PageInitSetup from './pages/init/InitSetup';
import PageNotFound from './pages/404';
import PageLogin from './pages/auth/Login';

import PageHome from './pages/home/Home';
import PageAlarm from './pages/alarms/AlarmEdit';
import PageAlarms from './pages/alarms/AlarmList';
import PageSceneAddWidget from './pages/scenes/SceneAddWidget';
import { sceneCurrentRoute } from './pages/scenes/SceneCurrentLink';
import PageScene from './pages/scenes/SceneDetail';
import PageScenes from './pages/scenes/SceneList';
import PageSceneNew from './pages/scenes/SceneNew';
import PageScenePlacement from './pages/scenes/ScenePlacement';
import PageSettingsAccount from './pages/settings/SettingsAccount';
import PageSettingsAccounts from './pages/settings/SettingsAccounts';
import PageSettingsNetwork from './pages/settings/SettingsNetwork';
import PageSettingsNetworkJoin from './pages/settings/SettingsNetworkJoin';
import PageSettingsUpdates from './pages/settings/SettingsUpdates';
import PageSettingsDevice from './pages/settings/SettingsDevice';
import PageSettingsDisplay from './pages/settings/SettingsDisplay';
import PageSettingsIndex from './pages/settings/SettingsIndex';
import PageSettingsSecurity from './pages/settings/SettingsSecurity';
import PageSettingsSound from './pages/settings/SettingsSound';
import PageSettingsTime from './pages/settings/SettingsTime';
import PageWidgetAdd from './pages/widgets/WidgetAdd';
import PageWidget from './pages/widgets/WidgetDetail';
import PageWidgetInstallFile from './pages/widgets/WidgetInstallFile';
import PageWidgetInstance from './pages/widgets/WidgetInstance';
import PageWidgets from './pages/widgets/WidgetList';
import { setupLinkRoute } from './pages/widgets/WidgetSetupLink';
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
                    setupLinkRoute,

                    { path: 'scenes', Component: PageScenes },
                    { path: 'scenes/new', Component: PageSceneNew },
                    sceneCurrentRoute,
                    { path: 'scenes/:id', Component: PageScene },
                    { path: 'scenes/:id/add', Component: PageSceneAddWidget },
                    { path: 'scenes/:id/widgets/:widgetId', Component: PageScenePlacement },

                    { path: 'alarms', Component: PageAlarms },
                    { path: 'alarms/new', Component: PageAlarm },
                    { path: 'alarms/:id', Component: PageAlarm },

                    { path: 'settings', Component: PageSettingsIndex },
                    { path: 'settings/time', Component: PageSettingsTime },
                    { path: 'settings/display', Component: PageSettingsDisplay },
                    { path: 'settings/sound', Component: PageSettingsSound },
                    { path: 'settings/network', Component: PageSettingsNetwork },
                    { path: 'settings/network/join', Component: PageSettingsNetworkJoin },
                    { path: 'settings/security', Component: PageSettingsSecurity },
                    { path: 'settings/accounts', Component: PageSettingsAccounts },
                    { path: 'settings/accounts/new', Component: PageSettingsAccount },
                    { path: 'settings/accounts/:id', Component: PageSettingsAccount },
                    { path: 'settings/updates', Component: PageSettingsUpdates },
                    { path: 'settings/device', Component: PageSettingsDevice },

                    { id: 'not-found', path: '*', Component: PageNotFound },
                ],
            },
        ],
    },

    ...legacyRedirects,
];
