import { useIntl } from 'react-intl';

import * as pb from '@/proto';
import { InlineNotification } from '../InlineNotification';

export interface LoadErrorProps {
    // What could not be loaded, as a sentence.
    title: string;
    error: unknown;
    onRetry(): void;
}

/** In place of what a page could not load: why, and a way to try again. */
export function LoadError({ title, error, onRetry }: LoadErrorProps) {
    const { formatMessage } = useIntl();
    return (
        <InlineNotification
            kind="error"
            lowContrast
            stretch
            hideCloseButton
            title={title}
            action={{
                label: formatMessage({
                    defaultMessage: 'Retry',
                    description: 'Button in a notice that a page could not load its content, loading it again',
                }),
                onClick: onRetry,
            }}
            children={pb.errorMessage(error)}
        />
    );
}
