import { Helmet } from '@dr.pogodin/react-helmet';
import { useIntl } from 'react-intl';
import { Link } from 'react-router';
import { ArrowLeft } from '@carbon/icons-react';

import css from './PageHeader.scss';

export interface PageHeaderProps {
    title: string;
    // The page Back leads to; a top-level page has none.
    parent?: { to: string; title: string };
}

export function PageHeader({ title, parent }: PageHeaderProps) {
    const { formatMessage } = useIntl();

    return (
        <header className={css.root}>
            <Helmet title={title} />
            {parent ? (
                <Link
                    to={parent.to}
                    className={css.back}
                    aria-label={formatMessage(
                        {
                            defaultMessage: 'Back to {page}',
                            description:
                                'Screen-reader name of the arrow link at the top of a page leading up a level; page is the title of the page it leads to, such as Widgets',
                        },
                        { page: parent.title },
                    )}
                    children={<ArrowLeft size={20} />}
                />
            ) : null}
            <h1 className={css.title} children={title} />
        </header>
    );
}
