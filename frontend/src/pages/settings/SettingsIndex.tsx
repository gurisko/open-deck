import { useIntl } from 'react-intl';
import { Navigate, useLocation } from 'react-router';
import { Launch, Logout } from '@carbon/icons-react';

import { Button, LinkList, Page } from '@/components';
import { type SettingsSection, URLS } from '@/constants';
import { networkConfigurable, soundOrLightConfigurable } from '@/lib/capabilities';
import { store, useStore } from '@/store';
import { usePageTitles } from '../titles';

import css from './SettingsIndex.scss';

// Today's settings tabs, which old links name in the hash.
const LEGACY_TABS = new Map<string, SettingsSection>([
    ['general', 'time'],
    ['display', 'display'],
    ['sound-and-light', 'sound'],
    ['network', 'network'],
    ['security', 'security'],
    ['accounts', 'accounts'],
    ['updates', 'updates'],
]);

export default function SettingsIndex() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const capabilities = useStore(x => x.state.hardwareCapabilities);
    const hasPassword = useStore(x => x.state.sessionInfo.hasPassword);
    const legacyTab = LEGACY_TABS.get(useLocation().hash.slice(1));

    const sections: [SettingsSection, string, boolean][] = [
        ['time', t.settingsTime, true],
        ['display', t.settingsDisplay, true],
        ['sound', t.settingsSound, soundOrLightConfigurable(capabilities)],
        ['network', t.settingsNetwork, networkConfigurable(capabilities)],
        ['security', t.settingsSecurity, true],
        ['accounts', t.settingsAccounts, true],
        ['updates', t.settingsUpdates, true],
        ['device', t.settingsDevice, true],
    ];

    if (legacyTab) return <Navigate to={URLS.pages.settings.section(legacyTab)} replace />;

    return (
        <Page title={t.settings} narrow>
            <LinkList
                label={formatMessage({
                    defaultMessage: 'Settings sections',
                    description: 'Screen-reader name of the list of links to each section of the settings',
                })}
                items={sections
                    .filter(([, , shown]) => shown)
                    .map(([section, label]) => ({ to: URLS.pages.settings.section(section), label }))}
            />
            <div className={css.footer}>
                <Button
                    id="settings-documentation"
                    kind="ghost"
                    href={URLS.external.academy}
                    target="_blank"
                    rel="noopener noreferrer"
                    icon={Launch}
                    children={formatMessage({
                        defaultMessage: 'Documentation',
                        description:
                            'Link below the settings sections to the Deck documentation, which opens in a new tab',
                    })}
                />
                {hasPassword ? (
                    <Button
                        id="settings-logout"
                        kind="secondary"
                        icon={Logout}
                        onClick={store.logout}
                        children={formatMessage({
                            defaultMessage: 'Log out',
                            description: 'Button below the settings sections ending the web session',
                        })}
                    />
                ) : null}
            </div>
        </Page>
    );
}
