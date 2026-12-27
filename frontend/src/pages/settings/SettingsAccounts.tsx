import { useIntl } from 'react-intl';
import { Add, UserMultiple } from '@carbon/icons-react';

import { AccountIcon, Button, Empty, LinkList, LoadError, Loading } from '@/components';
import { URLS } from '@/constants';
import { joinFacts } from '@/lib/format';
import { useLoad } from '@/lib/react/hooks';
import * as pb from '@/proto';
import { usePageTitles } from '../titles';
import { SettingsPage } from './SettingsPage';

interface Loaded {
    accounts: pb.Account[];
    types: pb.CredentialTypeLookup;
}

export async function loadAccounts(signal: AbortSignal): Promise<Loaded> {
    const [{ accounts }, { credentialTypes }] = await Promise.all([
        pb.rpc.accounts.getAllAccounts({}, { signal }),
        pb.rpc.credentials.getCredentialTypes({}, { signal }),
    ]);
    return { accounts, types: new Map(credentialTypes.map(t => [t.id, t])) };
}

export default function SettingsAccounts() {
    const { formatMessage } = useIntl();
    const t = usePageTitles();
    const loaded = useLoad(loadAccounts);

    return (
        <SettingsPage
            title={t.settingsAccounts}
            actions={
                <Button
                    id="accounts-add"
                    icon={Add}
                    to={URLS.pages.settings.accountNew}
                    children={formatMessage({
                        defaultMessage: 'Add an account',
                        description: 'Button at the top of the accounts, opening the page that adds one',
                    })}
                />
            }
        >
            {loaded.state === 'loading' ? <Loading active /> : null}
            {loaded.state === 'failed' ? (
                <LoadError
                    title={formatMessage({
                        defaultMessage: 'The accounts could not be loaded',
                        description: 'Notice in place of the accounts when the device did not list them',
                    })}
                    error={loaded.error}
                    onRetry={loaded.reload}
                />
            ) : null}
            {loaded.state === 'done' ? <Accounts {...loaded.data} /> : null}
        </SettingsPage>
    );
}

function Accounts({ accounts, types }: Loaded) {
    const { formatMessage } = useIntl();

    if (!accounts.length) {
        return (
            <Empty
                icon={UserMultiple}
                iconSize={32}
                title={formatMessage({
                    defaultMessage: 'No accounts yet',
                    description: 'Shown in place of the accounts when there are none',
                })}
                message={formatMessage({
                    defaultMessage: 'Widgets that show your data from an online service sign in with an account.',
                    description: 'Under the notice that there are no accounts yet, saying what one is for',
                })}
            />
        );
    }

    return (
        <LinkList
            label={formatMessage({
                defaultMessage: 'Accounts',
                description: 'Screen-reader name of the list of accounts',
            })}
            items={accounts.map(account => {
                const type = types.get(account.typeId);
                const used = formatMessage(
                    {
                        defaultMessage:
                            '{count, plural, =0 {Not used by any widget} one {Used by {count} widget} other {Used by {count} widgets}}',
                        description: 'In the list of accounts: how many widgets sign in with an account',
                    },
                    { count: account.connectedWidgets.length },
                );
                return {
                    to: URLS.pages.settings.account(account.id),
                    label: account.name,
                    description: joinFacts(formatMessage, [type?.name ?? account.typeId, used]),
                    media: <AccountIcon size={24} icon={type?.icon} />,
                };
            })}
        />
    );
}
