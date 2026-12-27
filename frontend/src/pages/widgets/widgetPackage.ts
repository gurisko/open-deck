import { isPlainObject } from 'es-toolkit';
import type { IntlShape } from 'react-intl';

import { URLS } from '@/constants';
import { assertUnreachable } from '@/lib/ts';
import { getRequestLanguage } from '@/proto/transport';

// The backend accepts no other type: one outside the CORS safelist makes a
// cross-site page preflight, which the device never answers.
const WIDGET_PACKAGE_CONTENT_TYPE = 'application/x-nix-archive';

// Comfortably past the backend's upload deadline and profile-lock wait;
// the build and activation after them have no bound of their own.
const INSTALL_WIDGET_PACKAGE_TIMEOUT_MS = 8 * 60 * 1000;

export type InstalledWidgetPackage = { display_name: string; version: string } & (
    | { outcome: 'installed' | 'reinstalled' | 'already_installed' }
    | { outcome: 'replaced'; previous_version: string }
);

export type WidgetPackageUpload =
    // `installed` is null for a success answer of a shape this page does not know.
    | { kind: 'installed'; installed: InstalledWidgetPackage | null }
    | { kind: 'refused'; status: number; reason: string | null };

function installedWidgetPackage(body: unknown): InstalledWidgetPackage | null {
    if (!isPlainObject(body)) return null;
    const { display_name, version, outcome, previous_version } = body;
    if (typeof display_name !== 'string' || typeof version !== 'string') return null;
    switch (outcome) {
        case 'installed':
        case 'reinstalled':
        case 'already_installed':
            return { display_name, version, outcome };
        case 'replaced':
            return typeof previous_version === 'string' ? { display_name, version, outcome, previous_version } : null;
        default:
            return null;
    }
}

/**
 * Uploads a `.nar` widget package for the device to install.
 * Rejects when the device cannot be reached, and with a `TimeoutError` when it does not answer in time;
 * once the device has the whole upload it installs regardless, so a timeout is not a failure.
 */
export async function uploadWidgetPackage(file: File): Promise<WidgetPackageUpload> {
    const response = await fetch(URLS.api.installWidgetPackage, {
        method: 'POST',
        headers: {
            'Content-Type': WIDGET_PACKAGE_CONTENT_TYPE,
            'Accept-Language': getRequestLanguage(),
        },
        body: file,
        credentials: 'same-origin',
        signal: AbortSignal.timeout(INSTALL_WIDGET_PACKAGE_TIMEOUT_MS),
    });
    const body: unknown = await response.json().catch(() => null);
    if (response.ok) return { kind: 'installed', installed: installedWidgetPackage(body) };
    const reason = isPlainObject(body) && typeof body.error === 'string' ? body.error : null;
    return { kind: 'refused', status: response.status, reason };
}

/** What became of an installed package, as a sentence. */
export function installedPackageMessage(
    formatMessage: IntlShape['formatMessage'],
    installed: InstalledWidgetPackage | null,
): string {
    if (!installed) {
        return formatMessage({
            defaultMessage: 'The widget package was installed.',
            description: 'Notice after a widget package file was installed, when the device did not say which widget',
        });
    }
    const { display_name: name, version, outcome } = installed;
    switch (outcome) {
        case 'installed':
            return formatMessage(
                {
                    defaultMessage: '{name} {version} can now be added to a scene.',
                    description: 'Notice after a widget package file was installed; version is like 1.2.0',
                },
                { name, version },
            );
        case 'replaced':
            return formatMessage(
                {
                    defaultMessage: '{name} was upgraded from {previous} to {version}.',
                    description:
                        'Notice after a widget package file replaced an older version; previous and version are like 1.2.0',
                },
                { name, version, previous: installed.previous_version },
            );
        case 'reinstalled':
            return formatMessage(
                {
                    defaultMessage: '{name} {version} was reinstalled.',
                    description: 'Notice after a rebuilt widget package file of the installed version was installed',
                },
                { name, version },
            );
        case 'already_installed':
            return formatMessage(
                {
                    defaultMessage: '{name} {version} was already installed.',
                    description: 'Notice after a widget package file that was already installed was uploaded again',
                },
                { name, version },
            );
        default:
            return assertUnreachable(outcome, 'widget install outcome');
    }
}
