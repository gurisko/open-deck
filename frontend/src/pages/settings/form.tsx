import { useState } from 'react';
import { useIntl } from 'react-intl';
import { useNavigate } from 'react-router';
import { isEqual } from 'es-toolkit';

import { InlineNotificationsGroup, SaveBar } from '@/components';
import { URLS } from '@/constants';
import { useLeaveGuard } from '@/lib/react/hooks';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { store } from '@/store';

export interface SettingsFormState<V> {
    values: V;
    dirty: boolean;
    saving: boolean;
    refusal: string[];
    change(next: Partial<V>): void;
    save(): Promise<void>;
}

/**
 * A settings page's values against what the device holds.
 * `save` gets only the fields that differ, and the page stays open once they are saved.
 */
export function useSettingsForm<V extends object>(
    held: V,
    save: (changed: Partial<V>, values: V) => Promise<void>,
): SettingsFormState<V> {
    const { formatMessage } = useIntl();
    const [saved, setSaved] = useState(held);
    const [values, setValues] = useState(held);
    const [saving, setSaving] = useState(false);
    const [refusal, setRefusal] = useState<string[]>([]);
    const changed = Object.fromEntries(
        Object.entries(values).filter(([key, value]) => !isEqual(value, saved[key as keyof V])),
    ) as Partial<V>;
    const dirty = Object.keys(changed).length > 0;
    useLeaveGuard(dirty);

    return {
        values,
        dirty,
        saving,
        refusal,
        change: next => {
            setValues(current => ({ ...current, ...next }));
            setRefusal([]);
        },
        save: async () => {
            setSaving(true);
            try {
                await save(changed, values);
                setSaved(values);
                // The store's, which a language saved here has already switched.
                toast.success(
                    store.intl().formatMessage({
                        defaultMessage: 'Settings saved.',
                        description: 'Toast after the changes on a page of the device settings were saved',
                    }),
                );
            } catch ($) {
                setRefusal(
                    pb.collectAllErrors(
                        $,
                        formatMessage({
                            defaultMessage: 'The settings could not be saved.',
                            description: 'Notice when the device refused a settings change, or did not answer',
                        }),
                    ),
                );
            } finally {
                setSaving(false);
            }
        },
    };
}

export interface SettingsFormProps<V> {
    form: SettingsFormState<V>;
    children: ReactNode;
    // A value the page itself refuses, shown under its field.
    invalid?: boolean;
}

/** A settings page's fields, then why the device refused them, then the Save bar. */
export function SettingsForm<V>({ form, children, invalid }: SettingsFormProps<V>) {
    const navigate = useNavigate();
    return (
        <>
            {children}
            <InlineNotificationsGroup
                items={form.refusal.map(title => ({ title, lowContrast: true }))}
                kind="error"
                stretch
            />
            <SaveBar
                onSave={() => void form.save()}
                onCancel={() => void navigate(URLS.pages.settings.index)}
                saveDisabled={!form.dirty || invalid}
                saving={form.saving}
            />
        </>
    );
}
