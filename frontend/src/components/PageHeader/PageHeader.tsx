import { useEffect, useRef } from 'react';
import { Helmet } from '@dr.pogodin/react-helmet';
import { useIntl } from 'react-intl';
import { Link } from 'react-router';
import { ArrowLeft } from '@carbon/icons-react';

import { headingFocus } from '@/lib/dom';
import css from './PageHeader.scss';

export interface PageHeaderProps {
    title: string;
    // What the title is about, such as the scene a widget's settings are for.
    subtitle?: string;
    // The page Back leads to; a top-level page has none.
    parent?: { to: string; title: string };
    // The page's own controls, at the end of the bar.
    actions?: ReactNode;
}

/** A page's top bar: its title, the way back up and its own controls. */
export function PageHeader({ title, subtitle, parent, actions }: PageHeaderProps) {
    const { formatMessage } = useIntl();
    const heading = useRef<HTMLHeadingElement>(null);
    useEffect(() => {
        if (headingFocus.take()) heading.current?.focus();
    }, []);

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
            <div className={css.heading}>
                <h1 ref={heading} tabIndex={-1} className={css.title} children={title} />
                {subtitle ? <p className={css.subtitle} children={subtitle} /> : null}
            </div>
            {actions ? <div className={css.actions} children={actions} /> : null}
        </header>
    );
}
