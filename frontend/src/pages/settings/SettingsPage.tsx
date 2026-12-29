import { useIntl } from 'react-intl';

import { Dropdown, LoadError, Loading, Page } from '@/components';
import { URLS } from '@/constants';
import { useLoad } from '@/lib/react/hooks';
import { usePageTitles } from '../titles';

export interface SettingsPageProps {
    title: string;
    subtitle?: string;
    // The page Back leads to, when not the list of sections.
    parent?: { to: string; title: string };
    actions?: ReactNode;
    children?: ReactNode;
}

/** A section of the settings, under a back link to their list. */
export function SettingsPage({ parent, ...page }: SettingsPageProps) {
    const t = usePageTitles();
    return <Page parent={parent ?? { to: URLS.pages.settings.index, title: t.settings }} narrow {...page} />;
}

export interface LoadedSettingsPageProps<T> {
    title: string;
    // Must keep its identity between renders, or every render loads again.
    load(signal: AbortSignal): Promise<T>;
    children(data: T, reload: () => void): ReactNode;
}

/** A settings section drawn from what the device answered, with a notice and a retry when it did not. */
export function LoadedSettingsPage<T>({ title, load, children }: LoadedSettingsPageProps<T>) {
    const { formatMessage } = useIntl();
    const loaded = useLoad(load);
    if (loaded.state === 'loading') return <Loading active />;
    return (
        <SettingsPage title={title}>
            {loaded.state === 'done' ? (
                children(loaded.data, loaded.reload)
            ) : (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The settings could not be loaded',
                        description: 'Notice in place of a page of the device settings when the device did not answer',
                    })}
                    error={loaded.error}
                    onRetry={loaded.reload}
                />
            )}
        </SettingsPage>
    );
}

export interface ChoiceFieldProps<T> {
    id: string;
    labelText: string;
    // What the choice does, shown under it.
    helperText?: string;
    items: readonly T[];
    value: T;
    itemToString(item: T): string;
    onChange(item: T): void;
}

/** One value picked from a short list, labelled above. */
export function ChoiceField<T>({
    id,
    labelText,
    helperText,
    items,
    value,
    itemToString,
    onChange,
}: ChoiceFieldProps<T>) {
    return (
        <Dropdown<T>
            id={id}
            size="lg"
            titleText={labelText}
            helperText={helperText}
            // Carbon takes a selected 0 for none, and shows this in its place.
            label={itemToString(value)}
            items={[...items]}
            selectedItem={value}
            itemToString={item => (item == null ? '' : itemToString(item))}
            onChange={({ selectedItem }) => selectedItem != null && onChange(selectedItem)}
        />
    );
}
