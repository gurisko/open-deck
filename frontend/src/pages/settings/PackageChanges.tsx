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

import { useIntl } from 'react-intl';

import type * as pb from '@/proto';
import { Markdown } from '@/components';
import css from './PackageChanges.scss';

export interface PackageChangesProps {
    label: string;
    changes: pb.PackageChange[];
    /** The name a person knows a package by. */
    nameOf(packageName: string): string;
}

/** The packages an update changes, each with its versions and its changelog when it has one, stacked to fit a phone. */
export function PackageChanges({ label, changes, nameOf }: PackageChangesProps) {
    const { formatMessage } = useIntl();

    // A missing `from` is a fresh install and a missing `to` a removal, neither a muted "no data".
    const newLabel = <span className={css.operation} children={formatMessage({ defaultMessage: 'new' })} />;
    const removedLabel = <span className={css.operation} children={formatMessage({ defaultMessage: 'removed' })} />;

    return (
        <ul aria-label={label} className={css.root}>
            {changes
                // Like kinds cluster by category, uncategorized last, then by name.
                .map(change => ({ change, name: nameOf(change.name) }))
                .toSorted(
                    (a, b) =>
                        (a.change.category ?? '\uffff').localeCompare(b.change.category ?? '\uffff') ||
                        a.name.localeCompare(b.name),
                )
                .map(({ change, name }) => (
                    <li key={change.name} className={css.item}>
                        <span className={css.name} children={name} />
                        <div className={css.versions}>
                            {change.versionFrom ?? newLabel} → {change.versionTo ?? removedLabel}
                        </div>
                        {change.changelog ? (
                            <details className={css.changelog}>
                                <summary
                                    children={formatMessage({
                                        defaultMessage: 'What’s new',
                                        description:
                                            'Opens the changelog of one package in the list of an update’s changes',
                                    })}
                                />
                                <Markdown source={change.changelog} />
                            </details>
                        ) : null}
                    </li>
                ))}
        </ul>
    );
}
