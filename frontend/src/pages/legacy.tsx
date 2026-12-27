import { Navigate } from 'react-router';

import { Page } from '@/components';
import { URLS } from '@/constants';
import { useStore } from '@/store';
import PageAccounts from './workspace/Accounts';
import PageAlarms from './workspace/Alarms';
import PageDisplayCombined from './workspace/Display/DisplayCombined';
import PageDisplayList from './workspace/Display/DisplayList';
import PageNetwork from './workspace/Network';
import PageSettings, { isTabAvailable, Tab } from './workspace/Settings';
import { type PageTitles, usePageTitles } from './titles';

// Today's pages, mounted under the new paths so that none goes missing.

export function LegacyScenes() {
    const t = usePageTitles();
    return <Page title={t.scenes} parent={{ to: URLS.home, title: t.home }} children={<PageDisplayList />} />;
}

export function LegacyScene() {
    const t = usePageTitles();
    return (
        <Page
            title={t.scene}
            parent={{ to: URLS.pages.scenes.list, title: t.scenes }}
            children={<PageDisplayCombined />}
        />
    );
}

export function LegacyAlarms() {
    return <Page title={usePageTitles().alarms} children={<PageAlarms />} />;
}

export function LegacyNetwork() {
    const t = usePageTitles();
    return (
        <Page
            title={t.settingsNetwork}
            parent={{ to: URLS.pages.settings.index, title: t.settings }}
            children={<PageNetwork />}
        />
    );
}

export function LegacyAccounts() {
    const t = usePageTitles();
    return (
        <Page
            title={t.settingsAccounts}
            parent={{ to: URLS.pages.settings.index, title: t.settings }}
            children={<PageAccounts />}
        />
    );
}

export function LegacySettings({ tab, title }: { tab: Tab; title: keyof PageTitles }) {
    const t = usePageTitles();
    const capabilities = useStore(x => x.state.hardwareCapabilities);
    if (!isTabAvailable(tab, capabilities)) return <Navigate to={URLS.pages.settings.index} replace />;
    return (
        <Page
            title={t[title]}
            parent={{ to: URLS.pages.settings.index, title: t.settings }}
            children={<PageSettings key={tab} tab={tab} />}
        />
    );
}
