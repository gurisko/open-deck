import { Page } from '@/components';
import { URLS } from '@/constants';
import PageAccounts from './workspace/Accounts';
import PageNetwork from './workspace/Network';
import PageSettings, { type Tab } from './workspace/Settings';
import { type PageTitles, usePageTitles } from './titles';

// Today's pages, mounted under the new paths so that none goes missing.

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
    return (
        <Page
            title={t[title]}
            parent={{ to: URLS.pages.settings.index, title: t.settings }}
            children={<PageSettings key={tab} tab={tab} />}
        />
    );
}
