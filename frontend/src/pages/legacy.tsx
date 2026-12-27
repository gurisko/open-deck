import { Page } from '@/components';
import { URLS } from '@/constants';
import PageSettings from './workspace/Settings';
import { usePageTitles } from './titles';

// Today's pages, mounted under the new paths so that none goes missing.

export function LegacyUpdates() {
    const t = usePageTitles();
    return (
        <Page
            title={t.settingsUpdates}
            parent={{ to: URLS.pages.settings.index, title: t.settings }}
            children={<PageSettings />}
        />
    );
}
