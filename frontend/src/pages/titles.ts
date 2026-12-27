import { type IntlShape, useIntl } from 'react-intl';

import { useStore } from '@/store';

/**
 * Each page's title, which its header shows and a child page's back link names.
 * `i18n` says whether the device offers languages to pick from.
 */
export function pageTitles(formatMessage: IntlShape['formatMessage'], i18n: boolean) {
    return {
        home: formatMessage({
            defaultMessage: 'Home',
            description: 'Title of the web home page, which shows what the Deck displays now',
        }),
        widgets: formatMessage({
            defaultMessage: 'Widgets',
            description: 'Title of the page listing the widgets installed on the Deck',
        }),
        widgetAdd: formatMessage({
            defaultMessage: 'Add a widget',
            description: 'Title of the page that installs a widget from the catalog or from a file',
        }),
        widgetInstallFile: formatMessage({
            defaultMessage: 'Install from a file',
            description: 'Title of the page that installs a widget from a package file',
        }),
        widget: formatMessage({
            defaultMessage: 'Widget',
            description: 'Title of the page about one installed widget, until it shows the widget’s name',
        }),
        widgetInstance: formatMessage({
            defaultMessage: 'Widget settings',
            description: 'Title of the page editing the settings of one widget placed on the display',
        }),
        scenes: formatMessage({
            defaultMessage: 'Scenes',
            description:
                'Title of the page listing the scenes the Deck cycles through; a scene is one screen of widgets',
        }),
        scene: formatMessage({
            defaultMessage: 'Scene',
            description: 'Title of the page editing the layout of one scene, a screen of widgets',
        }),
        sceneAdd: formatMessage({
            defaultMessage: 'Add a widget',
            description: 'Title of the page adding a widget to a free space on a scene, a screen of widgets',
        }),
        scenePlacement: formatMessage({
            defaultMessage: 'Size and place',
            description: 'Title of the page changing how big a widget is on a scene and where it sits',
        }),
        sceneNew: formatMessage({
            defaultMessage: 'New scene',
            description: 'Title of the page adding a scene, a screen of widgets, to the display',
        }),
        alarms: formatMessage({
            defaultMessage: 'Alarms',
            description: 'Title of the page listing the alarms',
        }),
        alarmNew: formatMessage({
            defaultMessage: 'New alarm',
            description: 'Title of the page adding an alarm',
        }),
        alarm: formatMessage({
            defaultMessage: 'Alarm',
            description: 'Title of the page editing one alarm',
        }),
        settings: formatMessage({
            defaultMessage: 'Settings',
            description: 'Title of the page listing the sections of the device settings',
        }),
        settingsTime: i18n
            ? formatMessage({
                  defaultMessage: 'Time and language',
                  description:
                      'Title of the settings section for the time zone, the language and the date and time formats',
              })
            : formatMessage({
                  defaultMessage: 'Time and units',
                  description:
                      'Title of the settings section for the time zone, the date and time formats and the units, on a Deck offering no languages',
              }),
        settingsDisplay: formatMessage({
            defaultMessage: 'Display',
            description: 'Title of the settings section for the screen: brightness, night mode and the like',
        }),
        settingsSound: formatMessage({
            defaultMessage: 'Sound and light',
            description: 'Title of the settings section for the volume and the LED',
        }),
        settingsNetwork: formatMessage({
            defaultMessage: 'Network',
            description: 'Title of the settings section for Wi-Fi and the network connection',
        }),
        settingsNetworkJoin: formatMessage({
            defaultMessage: 'Join a network',
            description: 'Title of the page joining the Deck to a Wi-Fi network',
        }),
        settingsSecurity: formatMessage({
            defaultMessage: 'Security',
            description: 'Title of the settings section for the web password',
        }),
        settingsAccounts: formatMessage({
            defaultMessage: 'Accounts',
            description: 'Title of the settings section for the online accounts widgets sign in with',
        }),
        settingsAccountNew: formatMessage({
            defaultMessage: 'New account',
            description: 'Title of the page adding an online account that widgets sign in with',
        }),
        settingsAccount: formatMessage({
            defaultMessage: 'Account',
            description: 'Title of the page editing one online account, until it shows the account’s name',
        }),
        settingsUpdates: formatMessage({
            defaultMessage: 'Updates',
            description: 'Title of the settings section for firmware and widget updates',
        }),
        settingsDevice: formatMessage({
            defaultMessage: 'Device',
            description: 'Title of the settings section to restart or reset the Deck and download a support archive',
        }),
    };
}

export type PageTitles = ReturnType<typeof pageTitles>;

export function usePageTitles(): PageTitles {
    return pageTitles(
        useIntl().formatMessage,
        useStore(x => x.i18n),
    );
}
