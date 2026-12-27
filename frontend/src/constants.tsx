// Copyright (C) 2025  Braiins Systems s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

export type SettingsSection = 'time' | 'display' | 'sound' | 'network' | 'security' | 'accounts' | 'updates' | 'device';

export const URLS = {
    home: '/',

    auth: {
        login: '/login',
    },

    pages: {
        initSetup: '/init_setup',

        widgets: {
            list: '/widgets',
            add: '/widgets/add',
            addFile: '/widgets/add/file',
            detail: (uid: string) => `/widgets/${encodeURIComponent(uid)}`,
            instance: (uid: string, widgetId: string) =>
                `/widgets/${encodeURIComponent(uid)}/instances/${encodeURIComponent(widgetId)}`,
        },
        scenes: {
            list: '/scenes',
            new: '/scenes/new',
            newWith: (uid: string) => `/scenes/new?${new URLSearchParams({ widget: uid })}`,
            detail: (id: string) => `/scenes/${encodeURIComponent(id)}`,
            // `cell` counts from 1, as the page shows it.
            add: (id: string, cell: { row: number; column: number }, uid?: string) =>
                `/scenes/${encodeURIComponent(id)}/add?${new URLSearchParams({
                    row: String(cell.row),
                    column: String(cell.column),
                    ...(uid ? { widget: uid } : {}),
                })}`,
            placement: (id: string, widgetId: string) =>
                `/scenes/${encodeURIComponent(id)}/widgets/${encodeURIComponent(widgetId)}`,
        },
        alarms: {
            list: '/alarms',
            new: '/alarms/new',
            detail: (id: string) => `/alarms/${encodeURIComponent(id)}`,
        },
        settings: {
            index: '/settings',
            section: (section: SettingsSection) => `/settings/${section}`,
            accountNew: '/settings/accounts/new',
            account: (id: string) => `/settings/accounts/${encodeURIComponent(id)}`,
            // A network the Deck found, else one joined by its name.
            networkJoin: (network?: { ssid: string; encryptionType: number }) =>
                network
                    ? `/settings/network/join?${new URLSearchParams({ ssid: network.ssid, security: String(network.encryptionType) })}`
                    : '/settings/network/join',
        },
    },

    api: {
        supportArchive: '/api/get_support_archive',
        installWidgetPackage: '/api/install_widget_package',
        uploads: '/api/uploads',
    },

    external: {
        academy: 'https://academy.braiins.com/',
        bmcMainRepository: 'https://github.com/BraiinsForge/bmc-main',
        pool: { accessProfiles: 'https://pool.braiins.com/settings/access' },
        widgetsDirectory: 'https://braiins.com/hardware/braiins-deck-widgets',
    },
} as const;
