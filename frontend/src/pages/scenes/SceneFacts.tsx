import { useIntl } from 'react-intl';
import { Tag } from '@carbon/react';

import { joinFacts } from '@/lib/format';
import * as pb from '@/proto';
import css from './SceneFacts.scss';

export interface SceneFactsProps {
    scene: pb.Scene;
    /** The seconds it stays on screen, its own or the default. */
    duration: number;
    cycling: boolean;
    /** It shows a widget that is not installed. */
    lacksWidget: boolean;
}

/** A scene's layout and time on screen, as a row of the scenes list describes it, and a tag when a widget is missing. */
export function SceneFacts({ scene, duration, cycling, lacksWidget }: SceneFactsProps) {
    const intl = useIntl();
    const { formatMessage } = intl;

    const facts = [
        scene.kind.case === 'combined'
            ? formatMessage({
                  defaultMessage: 'Widgets side by side',
                  description: 'In the list of scenes: this scene shows several widgets in a grid',
              })
            : formatMessage({
                  defaultMessage: 'Full screen',
                  description: 'In the list of scenes: this scene shows one widget on the whole screen',
              }),
    ];
    if (!scene.enabled) {
        facts.push(
            formatMessage({
                defaultMessage: 'Turned off',
                description: 'In the list of scenes: the Deck skips this scene',
            }),
        );
    } else if (cycling) {
        facts.push(
            formatMessage(
                {
                    defaultMessage: 'On screen for {duration}',
                    description:
                        'In the list of scenes: how long the Deck shows this scene before the next; duration is like “30 seconds” or “1 minute, 30 seconds”',
                },
                { duration: pb.sceneCycleDurationToString(intl, duration) },
            ),
        );
    }

    return (
        <>
            <span children={joinFacts(formatMessage, facts)} />
            {lacksWidget ? (
                <Tag
                    as="span"
                    size="sm"
                    type="red"
                    className={css.tag}
                    children={formatMessage({
                        defaultMessage: 'A widget is not installed',
                        description:
                            'Tag on a scene in the list of scenes when it shows a widget the Deck no longer has, which leaves a gap on screen',
                    })}
                />
            ) : null}
        </>
    );
}
