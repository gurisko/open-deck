import { useEffect, useRef, useState } from 'react';
import { useIntl } from 'react-intl';
import { useNavigate } from 'react-router';
import { debounce, isEqual } from 'es-toolkit';

import { InlineNotificationsGroup, SaveBar } from '@/components';
import { URLS } from '@/constants';
import { serial } from '@/lib/async';
import { type PageAway, useLeaveGuard } from '@/lib/react/hooks';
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
 * Writes that show a field's value on the device before it is saved, such as the brightness,
 * each sent through `rpc`, which is the keepalive one as the page goes away.
 */
export type SettingsPreviews<V> = { [K in keyof V]?: (value: V[K], rpc: pb.PreviewRpc) => Promise<void> };

const PREVIEW_DELAY_MS = 300;

/**
 * A settings page's values against what the device holds.
 * `save` gets only the fields that differ, and the page stays open once they are saved.
 * A field with a preview is written as it changes, and put back when the page is left unsaved.
 */
export function useSettingsForm<V extends object>(
    held: V,
    save: (changed: Partial<V>, values: V) => Promise<void>,
    previews: SettingsPreviews<V> = {},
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

    const live = useRef({ saved, values, previews, formatMessage });
    useEffect(() => {
        live.current = { saved, values, previews, formatMessage };
    });
    const [preview] = useState(() => {
        // Queued, so a rollback or a save never lands before a preview still in flight.
        const writes = serial();
        let pending: Partial<V> = {};
        // Fields previewed since the last save, which leaving has to put back, each with the save it followed.
        const shown = new Map<keyof V, number>();
        let saves = 0;
        const write = <K extends keyof V>(key: K, value: V[K]) => {
            const send = live.current.previews[key];
            return send ? writes(() => send(value, pb.rpc)) : Promise.resolve();
        };
        const failed = ($: unknown) =>
            toast.error(
                pb.collectAllErrors(
                    $,
                    live.current.formatMessage({
                        defaultMessage: 'The Deck could not show the change.',
                        description: 'Toast when the device refused to try out a setting before it is saved',
                    }),
                )[0],
            );
        const flush = debounce(() => {
            const batch = pending;
            pending = {};
            for (const key of Object.keys(batch) as Array<keyof V>) {
                shown.set(key, saves);
                write(key, batch[key] as V[keyof V]).catch(failed);
            }
        }, PREVIEW_DELAY_MS);
        const drop = () => {
            flush.cancel();
            pending = {};
        };
        return {
            change(next: Partial<V>) {
                for (const key of Object.keys(next) as Array<keyof V>) {
                    if (live.current.previews[key]) pending[key] = next[key];
                }
                if (Object.keys(pending).length > 0) flush();
            },
            async rollback() {
                drop();
                const keys = [...shown.keys()];
                shown.clear();
                for (const key of keys) await write(key, live.current.saved[key]).catch(failed);
            },
            away: {
                hide() {
                    drop();
                    const putBack = () =>
                        Promise.all(
                            [...shown.keys()].map(key =>
                                live.current.previews[key]?.(live.current.saved[key], pb.keepaliveRpc),
                            ),
                        );
                    // At once, as the page may be gone before the queue reaches it,
                    // and again in turn, should a preview still on its way land after the first.
                    putBack().catch(failed);
                    writes(putBack).catch(failed);
                },
                show() {
                    const { values, saved } = live.current;
                    for (const key of Object.keys(live.current.previews) as Array<keyof V>) {
                        if (isEqual(values[key], saved[key])) continue;
                        shown.set(key, saves);
                        write(key, values[key]).catch(failed);
                    }
                },
            } satisfies PageAway,
            // Runs `task` once every preview sent has landed; the values it saves replace them,
            // but not a preview sent while it was on its way.
            async saving<T>(task: () => Promise<T>): Promise<T> {
                drop();
                const save = ++saves;
                const result = await writes(task);
                for (const [key, after] of shown) if (after < save) shown.delete(key);
                return result;
            },
        };
    });
    useLeaveGuard(dirty, preview.rollback, preview.away);

    return {
        values,
        dirty,
        saving,
        refusal,
        change: next => {
            setValues(current => ({ ...current, ...next }));
            setRefusal([]);
            preview.change(next);
        },
        save: async () => {
            setSaving(true);
            try {
                await preview.saving(() => save(changed, values));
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

/** What the Save bar needs of a form, which a page keeping its own state can give too. */
export type SettingsFormBar = Pick<SettingsFormState<unknown>, 'dirty' | 'saving' | 'refusal' | 'save'>;

export interface SettingsFormProps {
    form: SettingsFormBar;
    children: ReactNode;
    // A value the page itself refuses, shown under its field.
    invalid?: boolean;
}

/** A settings page's fields, then why the device refused them, then the Save bar. */
export function SettingsForm({ form, children, invalid }: SettingsFormProps) {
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
