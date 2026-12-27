import { Page } from '@/components';
import { usePageTitles } from './titles';

export function PageHome() {
    return <Page title={usePageTitles().home} />;
}
