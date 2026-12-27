import { Application } from '@carbon/icons-react';
import cn from 'clsx';

import css from './WidgetPicture.scss';

export interface WidgetPictureProps {
    // The picture's URL; a widget without one gets a stand-in icon.
    src: string | undefined;
    // `row` beside a list label, `large` heading a card or a widget's page.
    size: 'row' | 'large';
}

/** A widget's picture, the same size and stand-in wherever a widget is shown. */
export function WidgetPicture({ src, size }: WidgetPictureProps) {
    const className = cn(css.root, css[size]);
    if (src) return <img src={src} alt="" className={className} />;
    return <Application className={className} aria-hidden />;
}
