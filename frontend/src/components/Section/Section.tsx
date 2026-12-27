import { useId } from 'react';

import css from './Section.scss';

export interface SectionProps {
    // Its heading; an untitled section is a page's closing block, such as a danger action.
    title?: string;
    children?: ReactNode;
    // Buttons after the content, kept at their own width.
    actions?: ReactNode;
}

/** A block of a page under its own heading, spaced like every other page's. */
export function Section({ title, children, actions }: SectionProps) {
    const headingId = useId();
    return (
        <section className={css.root} aria-labelledby={title ? headingId : undefined}>
            {title ? <h2 id={headingId} className={css.heading} children={title} /> : null}
            {children}
            {actions ? <div className={css.actions} children={actions} /> : null}
        </section>
    );
}
