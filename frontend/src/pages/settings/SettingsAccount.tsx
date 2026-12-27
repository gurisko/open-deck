import { useCallback, useContext, useState } from 'react';
import { FormattedMessage, type IntlShape, useIntl } from 'react-intl';
import { Link, useNavigate, useParams } from 'react-router';
import { TrashCan } from '@carbon/icons-react';
import { TextArea, TextInput } from '@carbon/react';
import { isEqual } from 'es-toolkit';

import {
    Button,
    type FieldValue,
    InlineNotification,
    InlineNotificationsGroup,
    LoadError,
    Loading,
    SaveBar,
    Section,
} from '@/components';
import { URLS } from '@/constants';
import AppContext from '@/context';
import { useLeaveGuard, useLoad } from '@/lib/react/hooks';
import { sceneWidgets } from '@/lib/scenes';
import { toast } from '@/lib/toast';
import * as pb from '@/proto';
import { usePageTitles } from '../titles';
import { CredentialTypeForm } from './CredentialTypeForm';
import { loadAccounts } from './SettingsAccounts';
import { ChoiceField, SettingsPage } from './SettingsPage';

import css from './SettingsAccount.scss';

interface Values {
    typeId: string;
    name: string;
    // The type's secrets, which the device never reads back: an empty one keeps what is saved.
    fieldValues: Record<string, FieldValue>;
    // One destination per line.
    allowHosts: string;
}

// The request's field paths, so that each refusal lands under its own control.
type Refusal = pb.FormErrors<{
    name: string;
    typeId: string;
    fieldValues: Record<string, string>;
    allowHosts: string;
}>;

interface Loaded {
    // `null` for a new account.
    account: null | pb.Account;
    types: pb.CredentialType[];
}

type Outcome = { kind: 'found'; data: Loaded } | { kind: 'missing' };

/** Whether a type pins where its secret may go, so that its account takes no destinations. */
const isEgressPinned = (type: undefined | pb.CredentialType): boolean => type?.egress?.pin.case !== undefined;

// The device refuses an empty entry, and a stray blank line is no reason to fail a save.
const splitAllowHosts = (text: string): string[] =>
    text
        .split('\n')
        .map(line => line.trim())
        .filter(Boolean);

async function loadAccount(id: null | string, signal: AbortSignal): Promise<Outcome> {
    const { accounts, types } = await loadAccounts(signal);
    const account = id === null ? null : accounts.find(a => a.id === id);
    if (account === undefined) return { kind: 'missing' };
    return { kind: 'found', data: { account, types: [...types.values()] } };
}

export default function SettingsAccount() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const { id = null } = useParams();
    const load = useCallback((signal: AbortSignal) => loadAccount(id, signal), [id]);
    const loaded = useLoad(load);

    if (loaded.state === 'done' && loaded.data.kind === 'found') {
        return <AccountForm key={id ?? 'new'} loaded={loaded.data.data} />;
    }
    if (loaded.state === 'loading') return <Loading active />;

    return (
        <SettingsPage
            title={id === null ? t.settingsAccountNew : t.settingsAccount}
            parent={{ to: URLS.pages.settings.section('accounts'), title: t.settingsAccounts }}
        >
            {loaded.state === 'failed' ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The account could not be loaded',
                        description: 'Notice in place of an account’s settings when the device did not answer',
                    })}
                    error={loaded.error}
                    onRetry={loaded.reload}
                />
            ) : (
                <InlineNotification
                    kind="info"
                    lowContrast
                    stretch
                    hideCloseButton
                    title={formatMessage({
                        defaultMessage: 'This account no longer exists',
                        description: 'Notice on the page of an account that was deleted',
                    })}
                    children={
                        <Link
                            to={URLS.pages.settings.section('accounts')}
                            children={formatMessage({
                                defaultMessage: 'See all accounts',
                                description:
                                    'Link under the notice that an account no longer exists, to the list of accounts',
                            })}
                        />
                    }
                />
            )}
        </SettingsPage>
    );
}

function AccountForm({ loaded }: { loaded: Loaded }) {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const navigate = useNavigate();
    const { confirm } = useContext(AppContext);
    const { account, types } = loaded;
    const list = URLS.pages.settings.section('accounts');

    const [initial] = useState<Values>(() => ({
        typeId: account?.typeId ?? types[0]?.id ?? '',
        name: account?.name ?? '',
        fieldValues: {},
        allowHosts: account?.allowHosts.join('\n') ?? '',
    }));
    const [values, setValues] = useState(initial);
    const [saving, setSaving] = useState(false);
    const [refusal, setRefusal] = useState<null | Refusal>(null);
    const dirty = !isEqual(values, initial);
    const guard = useLeaveGuard(dirty);

    const type = types.find(x => x.id === values.typeId);
    const pinned = isEgressPinned(type);
    const change = (next: Partial<Values>) => {
        setValues(current => ({ ...current, ...next }));
        setRefusal(null);
    };

    const save = async () => {
        // A hand-edited store may hold a list for a pinned type, which the form never showed.
        const hosts = pinned ? [] : splitAllowHosts(values.allowHosts);
        // The device numbers a refused destination by its line in what it was sent, so that is what shows.
        if (!pinned) setValues(current => ({ ...current, allowHosts: hosts.join('\n') }));
        setSaving(true);
        const fieldValues = Object.fromEntries(
            Object.entries(values.fieldValues)
                .map(([key, value]) => [key, value == null ? '' : String(value)] as const)
                .filter(([, text]) => text.length > 0),
        );
        try {
            await pb.rpc.accounts.upsertAccount({
                id: account?.id ?? '',
                typeId: account ? '' : values.typeId,
                name: values.name,
                fieldValues,
                allowHosts: hosts,
            });
            guard.markSaved();
            toast.success(
                formatMessage({
                    defaultMessage: 'Account saved.',
                    description: 'Toast after a new or changed account was saved on the device',
                }),
            );
            void navigate(list);
        } catch ($) {
            setRefusal(
                pb.parseFormErrors($, {
                    knownFields: ['name', 'typeId', 'fieldValues', 'allowHosts'],
                    fallback: formatMessage({
                        defaultMessage: 'The account could not be saved.',
                        description: 'Notice when the device refused a new or changed account, or did not answer',
                    }),
                }),
            );
        } finally {
            setSaving(false);
        }
    };

    const remove = async (target: pb.Account) => {
        const names = target.connectedWidgets.length
            ? await boundWidgetNames(target.connectedWidgets, formatMessage)
            : [];
        const sure = await confirm({
            size: 'sm',
            danger: true,
            title: formatMessage(
                {
                    defaultMessage: 'Delete the account {name}?',
                    description: 'Title of the confirmation before deleting an account; name is the account’s name',
                },
                { name: target.name },
            ),
            message: target.connectedWidgets.length ? (
                <>
                    <FormattedMessage
                        defaultMessage="{count, plural, one {{count} widget signs in with it and stops} other {{count} widgets sign in with it and stop}} showing your data until given another account."
                        description="Confirmation before deleting an account that widgets sign in with, above a list of their names"
                        values={{ count: target.connectedWidgets.length }}
                    />
                    {names.length ? (
                        <ul
                            className={css.affected}
                            // Indexed: two widgets of one type share a name.
                            children={names.map((name, i) => <li key={`${name}-${i}`} children={name} />)}
                        />
                    ) : null}
                </>
            ) : (
                formatMessage({
                    defaultMessage: 'No widget signs in with it.',
                    description: 'Confirmation before deleting an account that no widget uses',
                })
            ),
            confirmLabel: formatMessage({
                defaultMessage: 'Delete',
                description: 'Button confirming that an account is deleted',
            }),
        });
        if (!sure) return;
        try {
            await pb.rpc.accounts.removeAccount({ value: target.id });
            guard.markSaved();
            toast.success(
                formatMessage({
                    defaultMessage: 'Account deleted.',
                    description: 'Toast after an account was deleted',
                }),
            );
            void navigate(list, { replace: true });
        } catch ($) {
            setRefusal({
                global: pb.collectAllErrors(
                    $,
                    formatMessage({
                        defaultMessage: 'The account could not be deleted.',
                        description: 'Notice when the device refused to delete an account, or did not answer',
                    }),
                ),
                fields: {},
            });
        }
    };

    const fieldError = (field: 'name' | 'typeId' | 'allowHosts') => pb.renderFieldErrorsAsList(refusal?.fields[field]);

    return (
        <SettingsPage
            title={account?.name || t.settingsAccountNew}
            subtitle={account ? (type?.name ?? account.typeId) : undefined}
            parent={{ to: list, title: t.settingsAccounts }}
        >
            <Section
                title={formatMessage({
                    defaultMessage: 'Account',
                    description: 'Heading above an account’s type and name',
                })}
            >
                {account === null && type ? (
                    <ChoiceField<pb.CredentialType>
                        id="account-type"
                        labelText={formatMessage({ defaultMessage: 'Type' })}
                        items={types}
                        value={type}
                        itemToString={x => x.name}
                        // Its secrets and destinations belong to the type they were typed for.
                        onChange={x => change({ typeId: x.id, fieldValues: {}, allowHosts: '' })}
                    />
                ) : null}
                <TextInput
                    id="account-name"
                    size="lg"
                    labelText={formatMessage({
                        defaultMessage: 'Name',
                        description: 'Label of the field for an account’s name, which tells it apart in lists',
                    })}
                    value={values.name}
                    invalid={!!fieldError('name') || !!fieldError('typeId')}
                    invalidText={fieldError('name') ?? fieldError('typeId')}
                    onChange={e => change({ name: e.target.value })}
                />
            </Section>
            {type ? (
                <CredentialTypeForm
                    type={type}
                    values={values.fieldValues}
                    errors={refusal?.fields.fieldValues as undefined | Record<string, string[]>}
                    onChange={(key, value) => change({ fieldValues: { ...values.fieldValues, [key]: value } })}
                    hint={
                        account
                            ? formatMessage({
                                  defaultMessage: 'Leave a field empty to keep what is saved in it.',
                                  description:
                                      'Under the secret fields of a saved account, which the device never shows again',
                              })
                            : undefined
                    }
                />
            ) : null}
            {type && !pinned ? (
                <Section
                    title={formatMessage({
                        defaultMessage: 'Allowed destinations',
                        description: 'Heading above the list of servers an account’s secret may be sent to',
                    })}
                >
                    <TextArea
                        id="account-allow-hosts"
                        rows={3}
                        hideLabel
                        labelText={formatMessage({ defaultMessage: 'Allowed destinations (optional)' })}
                        helperText={formatMessage({
                            defaultMessage:
                                'One per line: a host, a wildcard such as *.example.com, or a CIDR range. Leave it empty to allow any destination.',
                            description: 'Hint under the list of servers an account’s secret may be sent to',
                        })}
                        placeholder={'api.example.com\n*.example.com\n10.0.0.0/8'}
                        value={values.allowHosts}
                        // Frozen while saving, so a refusal numbering a line cannot meet lines moved since.
                        disabled={saving}
                        invalid={!!fieldError('allowHosts')}
                        invalidText={fieldError('allowHosts')}
                        onChange={e => change({ allowHosts: e.target.value })}
                    />
                </Section>
            ) : null}
            <InlineNotificationsGroup
                items={refusal?.global.map(title => ({ title, lowContrast: true }))}
                kind="error"
                stretch
            />
            {account ? (
                <Section
                    actions={
                        <Button
                            id="account-delete"
                            kind="danger--tertiary"
                            icon={TrashCan}
                            onClick={() => void remove(account)}
                            children={formatMessage({
                                defaultMessage: 'Delete account',
                                description: 'Button deleting an account, after a confirmation',
                            })}
                        />
                    }
                />
            ) : null}
            <SaveBar
                onSave={() => void save()}
                onCancel={() => void navigate(list)}
                saveDisabled={account ? !dirty : !type}
                saving={saving}
            />
        </SettingsPage>
    );
}

/**
 * The names of the widgets bound to an account, from the scenes and the installed widgets.
 * Best effort: a failed lookup costs the list, which the count beside it still stands in for.
 */
async function boundWidgetNames(ids: string[], formatMessage: IntlShape['formatMessage']): Promise<string[]> {
    const bound = new Set(ids);
    try {
        const [{ scenes }, { widgets }] = await Promise.all([
            pb.rpc.scenes.getScenes({}),
            pb.rpc.scenes.getAvailableWidgets({}),
        ]);
        const names = new Map(widgets.map(w => [w.uid, w.name]));
        return scenes
            .flatMap(sceneWidgets)
            .filter(widget => bound.has(widget.id))
            .map(widget => names.get(widget.config?.widgetUid ?? '') || widget.config?.widgetUid || widget.id);
    } catch ($) {
        // Without a word, a missing list reads as nothing being affected.
        toast.error(
            pb.collectAllErrorsAsFormattedList(
                $,
                formatMessage({ defaultMessage: 'Could not list the widgets using this account.' }),
            ),
        );
        return [];
    }
}
