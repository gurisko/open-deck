import cn from 'clsx';

import css from './Facts.scss';

export interface Fact {
    term: string;
    value: ReactNode;
}

export interface FactsProps {
    items: Fact[];
    className?: string;
}

/** Read-only values, each beside what it is, such as the Deck's address. */
export function Facts({ items, className }: FactsProps) {
    return (
        <dl className={cn(css.root, className)}>
            {items.map(({ term, value }) => (
                <div key={term} className={css.row}>
                    <dt className={css.term} children={term} />
                    <dd className={css.value} children={value} />
                </div>
            ))}
        </dl>
    );
}
