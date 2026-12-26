import { PageHeader, type PageHeaderProps } from '../PageHeader';

import css from './Page.scss';

export interface PageProps extends PageHeaderProps {
    children?: ReactNode;
}

/** A page of the app: its top bar over its content, at the width every page shares. */
export function Page({ children, ...header }: PageProps) {
    return (
        <div className={css.root}>
            <PageHeader {...header} />
            {children}
        </div>
    );
}
