import { useIntl } from 'react-intl';
import { Tag } from '@carbon/react';

import type * as pb from '@/proto';
import { hasUpdate } from './widgets';

import css from './WidgetStatus.scss';

/** Tags for what sets `widget` apart: built in, an update, or one waiting for the system. */
export function WidgetStatus({ widget }: { widget: pb.InstalledWidget }) {
    const { formatMessage } = useIntl();
    const tags: [string, string, 'cool-gray' | 'purple' | 'warm-gray'][] = [];
    if (widget.builtin) {
        tags.push([
            'builtin',
            formatMessage({
                defaultMessage: 'Built in',
                description: 'Tag on a widget installed with the system, which cannot be removed',
            }),
            'cool-gray',
        ]);
    }
    if (hasUpdate(widget)) {
        tags.push([
            'update',
            formatMessage(
                {
                    defaultMessage: 'Update available: {version}',
                    description: 'Tag on a widget with a newer version to install; version is like 1.2.0',
                },
                { version: widget.availableVersion },
            ),
            'purple',
        ]);
    }
    if (widget.availableVersion != null && widget.needsSystemUpdate) {
        tags.push([
            'system',
            formatMessage({
                defaultMessage: 'Needs a system update',
                description: 'Tag on a widget whose newer version installs only after the Deck’s system is updated',
            }),
            'warm-gray',
        ]);
    }
    if (!tags.length) return null;
    return (
        <span className={css.root}>
            {tags.map(([key, label, type]) => (
                <Tag key={key} as="span" size="sm" type={type} className={css.tag} children={label} />
            ))}
        </span>
    );
}
