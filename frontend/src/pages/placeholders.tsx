import { Page } from '@/components';
import { URLS } from '@/constants';
import { usePageTitles } from './titles';

export function PageHome() {
    return <Page title={usePageTitles().home} />;
}

export function PageSceneNew() {
    const t = usePageTitles();
    return <Page title={t.sceneNew} parent={{ to: URLS.pages.scenes.list, title: t.scenes }} />;
}

export function PageAlarmNew() {
    const t = usePageTitles();
    return <Page title={t.alarmNew} parent={{ to: URLS.pages.alarms.list, title: t.alarms }} />;
}

export function PageAlarm() {
    const t = usePageTitles();
    return <Page title={t.alarm} parent={{ to: URLS.pages.alarms.list, title: t.alarms }} />;
}
