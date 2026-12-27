import { useIntl } from 'react-intl';
import { Outlet } from 'react-router';
import { SkipToContent } from '@carbon/react';
import { Alarm, Apps, Home, Settings } from '@carbon/icons-react';

import { NavBar, type NavBarItem } from '@/components';
import { URLS } from '@/constants';
import { alarmsAvailable } from '@/lib/capabilities';
import { useStore } from '@/store';

import css from './LayoutApp.scss';

const MAIN_ID = 'main-content';

/** The signed-in app: its navigation and the one main region the page renders into. */
export function LayoutApp() {
    const { formatMessage } = useIntl();
    const isAuthenticated = useStore(x => x.state.sessionInfo.isAuthenticated);
    const capabilities = useStore(x => x.state.hardwareCapabilities);

    const items: NavBarItem[] = [
        {
            to: URLS.home,
            activeFor: [URLS.pages.scenes.list],
            icon: Home,
            label: formatMessage({
                defaultMessage: 'Home',
                description: 'Main navigation link to the home page, which shows what the Deck displays now',
            }),
        },
        {
            to: URLS.pages.widgets.list,
            icon: Apps,
            label: formatMessage({
                defaultMessage: 'Widgets',
                description: 'Main navigation link to the widgets installed on the Deck',
            }),
        },
    ];
    if (alarmsAvailable(capabilities)) {
        items.push({
            to: URLS.pages.alarms.list,
            icon: Alarm,
            label: formatMessage({ defaultMessage: 'Alarms', description: 'Main navigation link to the alarms' }),
        });
    }
    items.push({
        to: URLS.pages.settings.index,
        icon: Settings,
        label: formatMessage({
            defaultMessage: 'Settings',
            description: 'Main navigation link to the device settings',
        }),
    });

    return (
        <div className={css.root}>
            <SkipToContent
                href={`#${MAIN_ID}`}
                children={formatMessage({
                    defaultMessage: 'Skip to main content',
                    description: 'Link shown on keyboard focus at the top of every page, jumping past the header',
                })}
            />
            <NavBar
                label={formatMessage({
                    defaultMessage: 'Main',
                    description:
                        'Screen-reader name of the app navigation, the links to Home, Widgets, Alarms and Settings',
                })}
                items={items}
            />
            {/* A page mounts only if the last session check said yes,
                so a visit without a session loads nothing the device would refuse. */}
            <main
                id={MAIN_ID}
                tabIndex={-1}
                className={css.main}
                children={isAuthenticated === true ? <Outlet /> : null}
            />
        </div>
    );
}
