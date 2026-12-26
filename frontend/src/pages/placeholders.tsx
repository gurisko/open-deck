import invariant from 'invariant';
import { useParams } from 'react-router';

import { PageHeader } from '@/components';
import { URLS } from '@/constants';
import { usePageTitles } from './titles';

export function PageHome() {
    return <PageHeader title={usePageTitles().home} />;
}

export function PageWidgets() {
    return <PageHeader title={usePageTitles().widgets} />;
}

export function PageWidgetAdd() {
    const t = usePageTitles();
    return <PageHeader title={t.widgetAdd} parent={{ to: URLS.pages.widgets.list, title: t.widgets }} />;
}

export function PageWidget() {
    const t = usePageTitles();
    return <PageHeader title={t.widget} parent={{ to: URLS.pages.widgets.list, title: t.widgets }} />;
}

export function PageWidgetInstance() {
    const t = usePageTitles();
    const { uid } = useParams();
    invariant(uid, 'BUG: the widget instance route has a uid');
    return <PageHeader title={t.widgetInstance} parent={{ to: URLS.pages.widgets.detail(uid), title: t.widget }} />;
}

export function PageSceneNew() {
    const t = usePageTitles();
    return <PageHeader title={t.sceneNew} parent={{ to: URLS.pages.scenes.list, title: t.scenes }} />;
}

export function PageAlarmNew() {
    const t = usePageTitles();
    return <PageHeader title={t.alarmNew} parent={{ to: URLS.pages.alarms.list, title: t.alarms }} />;
}

export function PageAlarm() {
    const t = usePageTitles();
    return <PageHeader title={t.alarm} parent={{ to: URLS.pages.alarms.list, title: t.alarms }} />;
}
