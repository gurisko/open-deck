import { useIntl } from 'react-intl';
import { Link } from 'react-router';
import { ChevronRight } from '@carbon/icons-react';

import { PageHeader } from '@/components';
import { type SettingsSection, URLS } from '@/constants';
import { networkConfigurable, soundOrLightConfigurable } from '@/lib/capabilities';
import { useStore } from '@/store';
import { usePageTitles } from '../titles';

import css from './SettingsIndex.scss';

export default function SettingsIndex() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const capabilities = useStore(x => x.state.hardwareCapabilities);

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

    return (
        <>
            <PageHeader title={t.settings} />
            <ul
                className={css.list}
                aria-label={formatMessage({
                    defaultMessage: 'Settings sections',
                    description: 'Screen-reader name of the list of links to each section of the settings',
                })}
            >
                {sections
                    .filter(([, , shown]) => shown)
                    .map(([section, title]) => (
                        <li key={section}>
                            <Link to={URLS.pages.settings.section(section)} className={css.link}>
                                <span children={title} />
                                <ChevronRight size={20} aria-hidden />
                            </Link>
                        </li>
                    ))}
            </ul>
        </>
    );
}
