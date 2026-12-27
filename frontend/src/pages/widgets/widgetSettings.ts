import { useEffect, useRef, useState } from 'react';
import { debounce } from 'es-toolkit';
import { type IntlShape, useIntl } from 'react-intl';

import { serial } from '@/lib/async';
import { toast } from '@/lib/toast';
import { uploads } from '@/lib/uploads';
import * as pb from '@/proto';
import * as fn from '@/lib/display';
import type { FormifiedParams, FormifiedValue, ParamsFormErrors } from '@/lib/display';
import type { PageAway } from '@/lib/react/hooks';

export interface WidgetSettingsSession {
    sceneId: string;
    widget: pb.Widget;
    manifest: pb.WidgetManifest;
    // `null` when they could not be loaded.
    accounts: null | pb.Account[];
}

export interface WidgetSettingsForm {
    params: FormifiedParams;
    // The bindings as edited; `undefined` until one is touched, which leaves the device's own in place.
    edited?: Record<string, string>;
    errors: null | ParamsFormErrors;
    // Why the last save was refused.
    refusal: null | string;
    dirty: boolean;
}

export interface WidgetSettings {
    form: WidgetSettingsForm;
    bindings: Record<string, string>;
    saving: boolean;
    changeParam(key: string, value: FormifiedValue): void;
    changeBinding(slotKey: string, accountId: string): void;
    save(): Promise<boolean>;
    // Puts the saved settings back on the device, if a preview changed them.
    rollback(): Promise<void>;
    away: PageAway;
}

interface Saved {
    params: pb.FieldValues;
    bindings: Record<string, string>;
}

const PREVIEW_DELAY_MS = 300;

type Write = () => { params: pb.FieldValues; bindings?: { bindings: Record<string, string> } };

/**
 * The settings of one placed widget, each change previewed on the device as it is made.
 * A preview is a real write, so leaving without saving has to `rollback`;
 * the device also puts one back by itself once the page's scene preview closes.
 */
export function useWidgetSettings({ sceneId, widget, manifest, accounts }: WidgetSettingsSession): WidgetSettings {
    const intl = useIntl();
    const live = useRef<{ intl: IntlShape; accounts: null | pb.Account[] }>({ intl, accounts });
    useEffect(() => {
        live.current = { intl, accounts };
    });

    const saved = useRef<Saved>({
        params: widget.config?.params ?? pb.create(pb.FieldValuesSchema),
        bindings: widget.config?.credentialBindings?.bindings ?? {},
    });
    const [form, setForm] = useState<WidgetSettingsForm>(() => ({
        params: fn.widgetParamsToFormifiedState(manifest, widget.config?.params),
        errors: null,
        refusal: null,
        dirty: false,
    }));
    const current = useRef(form);
    const [saving, setSaving] = useState(false);

    const [session] = useState(() => {
        const writes = serial();
        // A preview sent since the last save, which leaving has to put back.
        let previewWritten = false;
        let previewHeld = false;

        const update = (change: (form: WidgetSettingsForm) => WidgetSettingsForm) => {
            current.current = change(current.current);
            setForm(current.current);
        };
        const unchangedSince = (sent: WidgetSettingsForm) =>
            current.current.params === sent.params && current.current.edited === sent.edited;
        const bindingsFor = (write: fn.CredentialBindingsWrite) =>
            fn.credentialBindingsFor(write, {
                manifest,
                accounts: live.current.accounts ?? [],
                original: saved.current.bindings,
                edited: current.current.edited,
            });

        // An account deleted since the page loaded is already unbound on the device,
        // and naming it again would fail the whole write.
        const withoutDeletedAccounts = async (sent?: { bindings: Record<string, string> }) => {
            if (!sent) return undefined;
            const fresh = await pb.rpc.accounts
                .getAllAccounts({}, { timeoutMs: fn.SCENE_WRITE_TIMEOUT_MS })
                .then(r => r.accounts)
                .catch(() => live.current.accounts);
            return fresh ? { bindings: fn.withoutDeletedAccounts(sent.bindings, fresh) } : sent;
        };

        const request = (
            params: pb.FieldValues,
            preview: boolean,
            bindings?: { bindings: Record<string, string> },
        ) => ({
            id: widget.id,
            sceneId,
            position: widget.position ?? pb.create(pb.WidgetPositionSchema),
            size: widget.size,
            params,
            credentialBindings: bindings,
            preview,
        });
        const savedParams = () => fn.fitStoredParams(live.current.intl, manifest, saved.current.params);

        // Queued, so no write overtakes one still in flight, and read when its turn comes.
        const send = (write: Write, final: boolean) =>
            writes(async () => {
                const { params, bindings } = write();
                try {
                    await pb.rpc.scenes.updateWidget(
                        request(params, !final, final ? await withoutDeletedAccounts(bindings) : bindings),
                        { timeoutMs: fn.SCENE_WRITE_TIMEOUT_MS },
                    );
                } catch ($) {
                    throw fn.explainTimeout(live.current.intl, $);
                }
            });

        const preview = debounce(async () => {
            const sent = current.current;
            previewHeld = fn.uploadsPending(manifest, sent.params);
            if (previewHeld) return;
            const built = fn.buildFieldValues(live.current.intl, manifest, sent.params);
            if (!built.ok) {
                update(f => ({ ...f, errors: fn.withLocalErrors(built.errors, f.errors) }));
                return;
            }
            const bindings = bindingsFor('preview');
            previewWritten = true;
            try {
                await send(() => ({ params: built.value, bindings }), false);
            } catch ($) {
                if (!unchangedSince(sent)) return;
                const errors = fn.mapManifestUpdateError($);
                update(f => ({ ...f, errors }));
                return;
            }
            if (unchangedSince(sent)) update(f => (f.errors ? { ...f, errors: null } : f));
        }, PREVIEW_DELAY_MS);

        const stopPreview = () => {
            preview.cancel();
            previewHeld = false;
        };

        return {
            preview,
            stopPreview,
            resumeHeldPreview: () => {
                if (previewHeld) void preview();
            },

            changeParam(key: string, value: FormifiedValue) {
                const def = manifest.params.find(p => p.key === key);
                update(f => ({
                    ...f,
                    params: { ...f.params, [key]: value },
                    errors: def
                        ? fn.revalidateField(live.current.intl, f.errors, def, value)
                        : fn.clearFieldError(f.errors, key),
                    refusal: null,
                    dirty: true,
                }));
                void preview();
            },

            changeBinding(slotKey: string, accountId: string) {
                update(f => {
                    const edited = { ...(f.edited ?? saved.current.bindings) };
                    if (accountId) edited[slotKey] = accountId;
                    else delete edited[slotKey];
                    return { ...f, edited, errors: fn.clearSlotError(f.errors, slotKey), refusal: null, dirty: true };
                });
                void preview();
            },

            async save(): Promise<boolean> {
                stopPreview();
                const { formatMessage } = live.current.intl;
                const sent = current.current;
                const built = fn.buildFieldValues(live.current.intl, manifest, sent.params);
                if (!built.ok) {
                    update(f => ({ ...f, errors: fn.withLocalErrors(built.errors, f.errors) }));
                    return false;
                }
                const bindings = bindingsFor('done');
                previewWritten = true;
                setSaving(true);
                try {
                    await send(() => ({ params: built.value, bindings }), true);
                } catch ($) {
                    const errors = fn.mapManifestUpdateError($);
                    // The form shows its own notices; this says what it leaves out, so a save never fails silently.
                    const shown = fn.formNotices(errors, manifest);
                    const unshown = fn.saveNotices(errors, manifest).filter(notice => !shown.includes(notice));
                    const refusal =
                        pb.renderFieldErrorsAsList(unshown) ||
                        (shown.length
                            ? null
                            : formatMessage({
                                  defaultMessage: 'The settings could not be saved.',
                                  description:
                                      'Notice on a widget’s settings page when saving failed without saying why',
                              }));
                    // Errors about values changed since would sit on fields that no longer hold them.
                    update(f => (unchangedSince(sent) ? { ...f, errors, refusal } : { ...f, refusal }));
                    return false;
                } finally {
                    setSaving(false);
                }
                saved.current = { params: built.value, bindings: sent.edited ?? saved.current.bindings };
                if (unchangedSince(sent)) {
                    previewWritten = false;
                    update(f => ({ ...f, edited: undefined, errors: null, refusal: null, dirty: false }));
                }
                return true;
            },

            async rollback(): Promise<void> {
                stopPreview();
                if (!previewWritten) return;
                const { formatMessage } = live.current.intl;
                try {
                    await send(() => ({ params: savedParams(), bindings: bindingsFor('cancel') }), true);
                    previewWritten = false;
                } catch ($) {
                    toast.error(
                        pb.collectAllErrorsAsFormattedList(
                            $,
                            formatMessage({
                                defaultMessage: 'The Deck could not go back to the saved settings.',
                                description:
                                    'Toast after leaving a widget’s settings unsaved, when the device kept the previewed change',
                            }),
                        ),
                    );
                }
            },

            away: {
                hide() {
                    stopPreview();
                    if (!previewWritten) return;
                    previewWritten = false;
                    // Should both fail, the device puts the settings back itself as the scene preview closes.
                    const putBack = () =>
                        pb.keepaliveRpc.scenes
                            .updateWidget(request(savedParams(), false, bindingsFor('cancel')))
                            .catch(() => undefined);
                    // At once, as the page may be gone before the queue reaches it,
                    // and again in turn, should a preview still on its way land after the first.
                    void putBack();
                    void writes(putBack);
                },
                show() {
                    void preview();
                },
            },
        };
    });

    useEffect(() => uploads.subscribe(session.resumeHeldPreview), [session]);
    useEffect(() => session.stopPreview, [session]);

    return {
        form,
        bindings: form.edited ?? saved.current.bindings,
        saving,
        changeParam: session.changeParam,
        changeBinding: session.changeBinding,
        save: session.save,
        rollback: session.rollback,
        away: session.away,
    };
}
