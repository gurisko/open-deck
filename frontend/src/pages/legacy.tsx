import { Navigate } from 'react-router';

import { PageHeader } from '@/components';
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
    return (
        <>
            <PageHeader title={t.scenes} parent={{ to: URLS.home, title: t.home }} />
            <PageDisplayList />
        </>
    );
}

export function LegacyScene() {
    const t = usePageTitles();
    return (
        <>
            <PageHeader title={t.scene} parent={{ to: URLS.pages.scenes.list, title: t.scenes }} />
            <PageDisplayCombined />
        </>
    );
}

export function LegacyAlarms() {
    return (
        <>
            <PageHeader title={usePageTitles().alarms} />
            <PageAlarms />
        </>
    );
}

export function LegacyNetwork() {
    const t = usePageTitles();
    return (
        <>
            <PageHeader title={t.settingsNetwork} parent={{ to: URLS.pages.settings.index, title: t.settings }} />
            <PageNetwork />
        </>
    );
}

export function LegacyAccounts() {
    const t = usePageTitles();
    return (
        <>
            <PageHeader title={t.settingsAccounts} parent={{ to: URLS.pages.settings.index, title: t.settings }} />
            <PageAccounts />
        </>
    );
}

export function LegacySettings({ tab, title }: { tab: Tab; title: keyof PageTitles }) {
    const t = usePageTitles();
    const capabilities = useStore(x => x.state.hardwareCapabilities);
    if (!isTabAvailable(tab, capabilities)) return <Navigate to={URLS.pages.settings.index} replace />;
    return (
        <>
            <PageHeader title={t[title]} parent={{ to: URLS.pages.settings.index, title: t.settings }} />
            <PageSettings tab={tab} />
        </>
    );
}
