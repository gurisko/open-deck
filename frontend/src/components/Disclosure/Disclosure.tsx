import cn from 'clsx';
import { ChevronDown } from '@carbon/icons-react';

import css from './Disclosure.scss';

export interface DisclosureProps {
    summary: string;
    children: ReactNode;
    className?: string;
}

/** More detail behind a line that opens it, its chevron turning to show which way it goes. */
export function Disclosure({ summary, children, className }: DisclosureProps) {
    return (
        <details className={cn(css.root, className)}>
            <summary className={css.summary}>
                <span children={summary} />
                <ChevronDown className={css.chevron} aria-hidden />
            </summary>
            {children}
        </details>
    );
}
