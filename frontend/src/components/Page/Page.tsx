import { PageHeader, type PageHeaderProps } from '../PageHeader';

import cn from 'clsx';

import css from './Page.scss';

export interface PageProps extends PageHeaderProps {
    children?: ReactNode;
    // For a page of rows or a form, which reads badly stretched across a wide screen.
    narrow?: boolean;
}

/** A page of the app: its top bar over its content, at the width every page shares. */
export function Page({ children, narrow, ...header }: PageProps) {
    return (
        <div className={cn(css.root, narrow && css.narrow)}>
            <PageHeader {...header} />
            <div className={css.content} children={children} />
        </div>
    );
}
