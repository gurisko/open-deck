import { useContext, useState } from 'react';
import { useIntl } from 'react-intl';
import { useNavigate } from 'react-router';
import { TrashCan } from '@carbon/icons-react';

import { Button, InlineNotification, InlineNotificationsGroup, PasswordInput, SaveBar, Section } from '@/components';
import { URLS } from '@/constants';
import AppContext from '@/context';
import { useLeaveGuard } from '@/lib/react/hooks';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { store, useStore } from '@/store';
import { usePageTitles } from '../titles';
import { SettingsPage } from './SettingsPage';

interface Values {
    current: string;
    next: string;
    confirm: string;
}
type Field = keyof Values;
type Errors = { global: string[]; fields: Partial<Record<Field, string[]>> };

const EMPTY: Values = { current: '', next: '', confirm: '' };
const NO_ERRORS: Errors = { global: [], fields: {} };

export default function SettingsSecurity() {
    const { formatMessage } = useIntl();
    const hasPassword = useStore(x => x.state.sessionInfo.hasPassword);

    return (
        <SettingsPage title={usePageTitles().settingsSecurity}>
            {hasPassword === null ? (
                <InlineNotification
                    kind="error"
                    lowContrast
                    stretch
                    hideCloseButton
                    title={formatMessage({
                        defaultMessage: 'The Deck did not say whether it has a password',
                        description: 'Notice in place of the password settings when the device did not answer',
                    })}
                    action={{
                        label: formatMessage({
                            defaultMessage: 'Retry',
                            description: 'Button in a notice that a page could not load its content, loading it again',
                        }),
                        onClick: () => void store.fetchSessionInfo(),
                    }}
                />
            ) : (
                <PasswordForm key={String(hasPassword)} hasPassword={hasPassword} />
            )}
        </SettingsPage>
    );
}

function PasswordForm({ hasPassword }: { hasPassword: boolean }) {
    const { formatMessage } = useIntl();
    const navigate = useNavigate();
    const { confirm } = useContext(AppContext);
    const [values, setValues] = useState(EMPTY);
    const [errors, setErrors] = useState(NO_ERRORS);
    const [saving, setSaving] = useState(false);
    const dirty = Object.values(values).some(Boolean);
    const guard = useLeaveGuard(dirty);

    const change = (next: Partial<Values>) => {
        setValues(current => ({ ...current, ...next }));
        setErrors(NO_ERRORS);
    };
    const fieldError = (field: Field) => pb.renderFieldErrorsAsList(errors.fields[field]);

    const required = formatMessage({
        defaultMessage: 'Enter a password.',
        description: 'Error under an empty password field',
    });
    const check = (): null | Errors => {
        const fields: Errors['fields'] = {};
        if (hasPassword && !values.current) fields.current = [required];
        if (!values.next) fields.next = [required];
        if (values.next !== values.confirm)
            fields.confirm = [
                formatMessage({
                    defaultMessage: 'The passwords do not match.',
                    description: 'Error under the repeated new password when it differs from the new password',
                }),
            ];
        return Object.keys(fields).length > 0 ? { global: [], fields } : null;
    };

    // Each request names its passwords its own way; `wire` maps them onto this form's fields.
    const refused = ($: unknown, wire: Record<string, Field>, fallback: string): Errors => {
        const parsed = pb.parseFormErrors<Record<string, string>>($, { knownFields: Object.keys(wire), fallback });
        const fields: Errors['fields'] = {};
        for (const [name, field] of Object.entries(wire)) fields[field] = parsed.fields[name];
        return { global: parsed.global, fields };
    };

    const finish = async (message: string) => {
        guard.markSaved();
        setValues(EMPTY);
        toast.success(message);
        await store.fetchSessionInfo();
    };

    const save = async () => {
        const invalid = check();
        if (invalid) return setErrors(invalid);
        setSaving(true);
        try {
            if (hasPassword) {
                await pb.rpc.sys.changePassword({ currentPassword: values.current, newPassword: values.next });
                await finish(
                    formatMessage({
                        defaultMessage: 'Password changed.',
                        description: 'Toast after the web password was changed',
                    }),
                );
            } else {
                await pb.rpc.sys.createPassword({ password: values.next });
                await finish(
                    formatMessage({
                        defaultMessage: 'Password set.',
                        description: 'Toast after a web password was set on a Deck that had none',
                    }),
                );
            }
        } catch ($) {
            setErrors(
                refused(
                    $,
                    hasPassword ? { currentPassword: 'current', newPassword: 'next' } : { password: 'next' },
                    formatMessage({
                        defaultMessage: 'The password could not be saved.',
                        description: 'Notice when the device refused a new password, or did not answer',
                    }),
                ),
            );
        } finally {
            setSaving(false);
        }
    };

    const remove = async () => {
        if (!values.current) {
            setErrors({
                global: [],
                fields: {
                    current: [
                        formatMessage({
                            defaultMessage: 'Enter the current password to remove it.',
                            description: 'Error under the current password when removing the password without it',
                        }),
                    ],
                },
            });
            return;
        }
        const sure = await confirm({
            size: 'sm',
            danger: true,
            title: formatMessage({
                defaultMessage: 'Remove the password?',
                description: 'Title of the confirmation before removing the web password',
            }),
            message: formatMessage({
                defaultMessage: 'Anyone on your network can then change the Deck’s settings.',
                description: 'Confirmation before removing the web password',
            }),
            confirmLabel: formatMessage({
                defaultMessage: 'Remove',
                description: 'Button confirming that the web password is removed',
            }),
        });
        if (!sure) return;
        try {
            await pb.rpc.sys.removePassword({ password: values.current });
            await finish(
                formatMessage({
                    defaultMessage: 'Password removed.',
                    description: 'Toast after the web password was removed',
                }),
            );
        } catch ($) {
            setErrors(
                refused(
                    $,
                    { password: 'current' },
                    formatMessage({
                        defaultMessage: 'The password could not be removed.',
                        description: 'Notice when the device refused to remove the web password, or did not answer',
                    }),
                ),
            );
        }
    };

    const field = (name: Field, labelText: string, autoComplete: 'current-password' | 'new-password') => (
        <PasswordInput
            id={`settings-password-${name}`}
            size="lg"
            labelText={labelText}
            autoComplete={autoComplete}
            value={values[name]}
            invalid={!!fieldError(name)}
            invalidText={fieldError(name)}
            onChange={e => change({ [name]: e.target.value })}
        />
    );

    return (
        <>
            <Section
                title={
                    hasPassword
                        ? formatMessage({
                              defaultMessage: 'Change the password',
                              description: 'Heading above the fields changing the web password',
                          })
                        : formatMessage({
                              defaultMessage: 'Set a password',
                              description: 'Heading above the fields setting a web password on a Deck that has none',
                          })
                }
            >
                <p
                    children={
                        hasPassword
                            ? formatMessage({
                                  defaultMessage: 'The password is asked for when these settings are opened.',
                                  description: 'Text above the fields changing the web password',
                              })
                            : formatMessage({
                                  defaultMessage:
                                      'Without a password, anyone on your network can change the Deck’s settings.',
                                  description: 'Text above the fields setting a web password on a Deck that has none',
                              })
                    }
                />
                {hasPassword
                    ? field(
                          'current',
                          formatMessage({
                              defaultMessage: 'Current password',
                              description: 'Label of the field for the web password in use',
                          }),
                          'current-password',
                      )
                    : null}
                {field(
                    'next',
                    formatMessage({
                        defaultMessage: 'New password',
                        description: 'Label of the field for the new web password',
                    }),
                    'new-password',
                )}
                {field(
                    'confirm',
                    formatMessage({
                        defaultMessage: 'Repeat the new password',
                        description: 'Label of the field repeating the new web password, to catch a typo',
                    }),
                    'new-password',
                )}
            </Section>
            <InlineNotificationsGroup
                items={errors.global.map(title => ({ title, lowContrast: true }))}
                kind="error"
                stretch
            />
            {hasPassword ? (
                <Section
                    actions={
                        <Button
                            id="settings-password-remove"
                            kind="danger--tertiary"
                            icon={TrashCan}
                            onClick={() => void remove()}
                            children={formatMessage({
                                defaultMessage: 'Remove the password',
                                description: 'Button removing the web password, after a confirmation',
                            })}
                        />
                    }
                    children={
                        <p
                            children={formatMessage({
                                defaultMessage: 'To remove the password, enter it as the current password above.',
                                description: 'Text above the button removing the web password',
                            })}
                        />
                    }
                />
            ) : null}
            <SaveBar
                onSave={() => void save()}
                onCancel={() => void navigate(URLS.pages.settings.index)}
                saveDisabled={!dirty}
                saving={saving}
            />
        </>
    );
}
