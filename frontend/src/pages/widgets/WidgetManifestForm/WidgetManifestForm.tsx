// Copyright (C) 2025  Braiins Systems s.r.o.
// Copyright (C) 2026  Braiins Forge s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

import { Fragment, useEffect } from 'react';
import { FormattedMessage, useIntl } from 'react-intl';
import { Calendar as IconCalendar, Screen as IconScreen } from '@carbon/react/icons';

import {
    AccountIcon,
    Date,
    Dropdown,
    InlineNotification,
    InlineNotificationsGroup,
    Link,
    Markdown,
} from '@/components';
import { ParamField } from '@/components/ParamField';
import { URLS } from '@/constants';
import type { FormifiedParams, FormifiedValue, ParamsFormErrors } from '@/lib/display';
import { fileHashes, formNotices, hasFieldErrors, isMisbound, itemErrorsOf, uploadsPending } from '@/lib/display';
import { Form, getID, type iField } from '@/lib/form';
import { ownValue } from '@/lib/ts';
import { uploads, useUploadsVersion } from '@/lib/uploads';
import * as pb from '@/proto';

import css from './WidgetManifestForm.scss';

const $ = getID('display').at('comp').at('manifest-form').get;

export interface WidgetManifestFormProps {
    manifest: null | pb.WidgetManifest;
    params: FormifiedParams;
    errors: null | ParamsFormErrors;
    onParamChange(key: string, value: FormifiedValue): void;

    timezones: pb.Timezone[];

    /** `null` until loaded, which is not the same as there being none. */
    accounts: null | pb.Account[];
    credentialTypes?: pb.CredentialTypeLookup;
    credentialBindings?: Record<string, string>;
    onCredentialBindingChange?(slotKey: string, accountId: string): void;
}

// The dropdown drops a null selection, so "no account" has to be a real item.
const UNBOUND = pb.create(pb.AccountSchema, { id: '', name: '' });

// Every option in one dropdown is filtered to the slot's type, so they share its artwork.
// `plainId` opts one out: the stand-in for a misbound slot needs an id to be selectable,
// and rendering it like a real account is what made it read as one.
function accountOption(icon: pb.Icon | undefined, plainId?: string) {
    return function renderAccountOption(account: pb.Account) {
        if (!account.id || account.id === plainId) return <span children={account.name} />;

        return (
            <div className={css.accountElement}>
                <div className={css.accountElementName}>
                    <AccountIcon icon={icon} size={18} />
                    <span children={account.name} />
                </div>
                <div className={css.accountElementDate}>
                    <IconCalendar size={16} />
                    <Date value={account.createdAt} />
                </div>
            </div>
        );
    };
}

interface CredentialSlotFieldProps {
    slot: pb.CredentialSlotDefinition;
    accounts: null | pb.Account[];
    credentialTypes: pb.CredentialTypeLookup;
    boundAccountId: string;
    error?: string;
    onChange(slotKey: string, accountId: string): void;
    /// False for a later slot of a type already covered,
    // so a widget declaring two of one type does not say
    // the same thing about it twice.
    firstOfType: boolean;
}

function CredentialSlotField(props: CredentialSlotFieldProps) {
    const { slot, accounts, credentialTypes, boundAccountId, error, onChange, firstOfType } = props;
    const { formatMessage } = useIntl();

    const labelText = slot.required
        ? formatMessage(
              {
                  defaultMessage: '{label} (required)',
                  description:
                      "Label of an account picker in the widget settings dialog when the widget needs that account to work; label is the account picker's name, given by the widget",
              },
              { label: slot.label },
          )
        : slot.label;

    // Judged against a list that has not arrived, every bound slot would read as invalid.
    if (!accounts) {
        return (
            <Fragment>
                <BoundDropdown<pb.Account>
                    id={$(`credential-${slot.key}`)}
                    labelText={labelText}
                    placeholderText={formatMessage({
                        defaultMessage: 'Accounts not loaded',
                        description:
                            'Placeholder of an account picker in the widget settings dialog when the list of accounts could not be loaded',
                    })}
                    helperText={slot.description}
                    items={[]}
                    value={null}
                    itemToString={a => a?.name ?? ''}
                    disabled
                />

                {/* A disabled dropdown hides its error text, yet the error still blocks saving. */}
                {error ? (
                    <InlineNotification kind="error" theme="inverse" stretch hideCloseButton title={error} />
                ) : null}
            </Fragment>
        );
    }

    const none = {
        ...UNBOUND,
        name: formatMessage({
            defaultMessage: '— None —',
            description: 'Option of an account picker in the widget settings dialog: bind no account',
        }),
    };
    const eligible = accounts.filter(a => a.typeId === slot.typeId);
    const icon = credentialTypes.get(slot.typeId)?.icon;
    const typeName = credentialTypes.get(slot.typeId)?.name ?? slot.typeId;

    const bound = boundAccountId ? eligible.find(a => a.id === boundAccountId) : undefined;
    const isMismatched = isMisbound(slot, accounts, boundAccountId);

    // The mismatched id needs an item of its own, or selecting `— None —`
    // would re-select the object already showing, onChange would never fire,
    // and the stale id would save — which the server then rejects.
    const mismatched = {
        ...UNBOUND,
        id: boundAccountId,
        name: formatMessage({
            defaultMessage: '— Invalid —',
            description:
                'Option of an account picker in the widget settings dialog standing for a bound account that no longer exists or is of the wrong type',
        }),
    };
    const items = isMismatched ? [none, mismatched, ...eligible] : [none, ...eligible];

    // On the control rather than in a notification below it:
    // the value shown *is* the error, and saving stays blocked until it is fixed.
    const mismatchError = isMismatched
        ? formatMessage({ defaultMessage: 'Takes a {type} account — pick another, or clear it.' }, { type: typeName })
        : undefined;

    return (
        <Fragment>
            <BoundDropdown<pb.Account>
                id={$(`credential-${slot.key}`)}
                labelText={labelText}
                placeholderText={none.name}
                helperText={slot.description}
                items={items}
                value={bound ?? (isMismatched ? mismatched : none)}
                error={error ?? mismatchError}
                onChange={account => onChange(slot.key, account.id)}
                itemToString={a => a?.name ?? ''}
                itemToElement={accountOption(icon, isMismatched ? boundAccountId : undefined)}
            />

            {eligible.length === 0 && firstOfType ? (
                // Outranks the required-but-unbound warning: telling the operator
                // to bind one is no use while the only control is an empty dropdown.
                <InlineNotification
                    kind="info"
                    theme="inverse"
                    stretch
                    hideCloseButton
                    title={formatMessage({ defaultMessage: 'No matching account' })}
                    children={
                        <FormattedMessage
                            defaultMessage="No {type} account exists yet — <a>add one in Accounts</a>."
                            values={{
                                type: typeName,
                                a: ch => <Link href={URLS.pages.settings.section('accounts')} children={ch} />,
                            }}
                        />
                    }
                />
            ) : slot.required && !boundAccountId && eligible.length > 0 ? (
                <InlineNotification
                    kind="warning"
                    theme="inverse"
                    stretch
                    hideCloseButton
                    title={formatMessage({
                        defaultMessage: 'No account bound',
                        description:
                            'Warning title in the widget settings dialog when an account picker the widget needs is left empty',
                    })}
                    children={formatMessage(
                        { defaultMessage: 'Bind a {label} for this widget to work.' },
                        { label: slot.label },
                    )}
                />
            ) : null}
        </Fragment>
    );
}

export function WidgetManifestForm(props: WidgetManifestFormProps) {
    const {
        manifest,
        params,
        errors,
        onParamChange,
        timezones,
        accounts,
        credentialTypes = new Map(),
        credentialBindings = {},
        onCredentialBindingChange,
    } = props;

    if (!manifest) return null;

    const fieldErrors = errors?.fields ?? {};
    const notices = formNotices(errors, manifest);

    return (
        <Form className={css.form}>
            {manifest.configHelp ? <Markdown source={manifest.configHelp} className={css.configHelp} /> : null}

            {onCredentialBindingChange
                ? manifest.credentials.map((slot, i) => (
                      <CredentialSlotField
                          key={slot.key}
                          slot={slot}
                          accounts={accounts}
                          credentialTypes={credentialTypes}
                          boundAccountId={ownValue(credentialBindings, slot.key) ?? ''}
                          error={pb.renderFieldErrorsAsList(ownValue(errors?.credentials, slot.key)) ?? undefined}
                          onChange={onCredentialBindingChange}
                          firstOfType={manifest.credentials.findIndex(s => s.typeId === slot.typeId) === i}
                      />
                  ))
                : null}

            {manifest.params.map(def => (
                <ParamField
                    key={def.key}
                    id={$(`param-${def.key}`)}
                    definition={def}
                    value={params[def.key] ?? null}
                    error={pb.renderFieldErrorsAsList(fieldErrors[def.key]) ?? undefined}
                    itemErrors={itemErrorsOf(errors, def.key)}
                    onChange={onParamChange}
                    timezones={timezones}
                />
            ))}

            <CheckYourScreenForPreview />

            <InlineNotificationsGroup items={notices} kind="error" theme="inverse" stretch />
        </Form>
    );
}

export interface BoundDropdownProps<T> extends iField<T> {
    id: string;
    labelText: string;
    placeholderText: string;
    decorator?: ReactNode;
    helperText?: ReactNode;

    items: T[];
    itemToString(item: null | T): string;
    itemToElement?(item: T): NonNullable<ReactNode>;
}
export function BoundDropdown<T>(props: BoundDropdownProps<T>) {
    const {
        id,

        // Labels
        labelText,
        placeholderText,
        helperText,
        decorator,

        // Value
        value,
        items,
        onChange,
        itemToString,
        itemToElement,

        // State
        disabled,
        error,
    } = props;

    return (
        <Dropdown<T>
            size="lg"
            id={id}
            autoAlign
            // className={css.dropdown}
            onChange={x => {
                const v = x.selectedItem;
                if (v != null) onChange?.(v);
            }}
            itemToString={itemToString}
            itemToElement={itemToElement}
            renderSelectedItem={itemToElement}
            items={items}
            // `null`, not `undefined`: an undefined selectedItem goes uncontrolled
            // and keeps the previous selection when the editor switches
            // to a widget whose slot is unbound. Carbon's prop type omits null,
            // but downshift defines it as the controlled empty selection.
            selectedItem={(value ?? null) as T | undefined}
            titleText={labelText}
            label={placeholderText}
            decorator={decorator}
            helperText={helperText}
            invalid={!!error}
            invalidText={error}
            disabled={disabled}
        />
    );
}

export function CheckYourScreenForPreview() {
    return (
        <div className={css.note}>
            <IconScreen size={16} />
            <FormattedMessage
                tagName="span"
                defaultMessage="<b>Note</b>: the Deck’s screen shows a live preview"
                values={{ b: ch => <strong key="b">{ch}</strong> }}
            />
        </div>
    );
}

/**
 * Whether the form holds something the device would refuse: a field error, or a binding that fits no account.
 * An unbound slot still saves, deliberately: the operator may configure the rest and go find the credentials.
 */
export function settingsBlocked(
    manifest: pb.WidgetManifest,
    errors: null | ParamsFormErrors,
    accounts: null | pb.Account[],
    bindings: Record<string, string>,
): boolean {
    const misbound =
        !!accounts && manifest.credentials.some(slot => isMisbound(slot, accounts, ownValue(bindings, slot.key) ?? ''));
    return hasFieldErrors(errors, manifest) || misbound;
}

/** A form's pictures: the uploads it waits on, kept from being dropped while it shows them. */
export function useFormUploads(manifest: pb.WidgetManifest, params: FormifiedParams): boolean {
    // Read on every change of an upload, since the answer judges the store, not the props.
    useUploadsVersion();
    useEffect(() => {
        // A picture read as an earlier form closed would upload for settings no one saves.
        uploads.abortAll();
        uploads.forgetRefusals();
        return () => uploads.abortAll();
    }, []);
    const named = fileHashes(manifest, params).join(' ');
    useEffect(() => {
        const releases = named
            .split(' ')
            .filter(Boolean)
            .map(hash => uploads.want(hash));
        return () => {
            for (const release of releases) release();
        };
    }, [named]);
    return uploadsPending(manifest, params);
}
