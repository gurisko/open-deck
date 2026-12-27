// Copyright (C) 2025  Braiins Systems s.r.o.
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

import { useEffect, useRef } from 'react';
import { useIntl } from 'react-intl';
import lottie from 'lottie-web';

import { Button, Page } from '@/components';
import { URLS } from '@/constants';
import l404 from './404.lottie.json';
import css from './404.scss';

export function NotFound() {
    const { formatMessage } = useIntl();
    const animation = useRef<HTMLDivElement>(null);

    useEffect(() => {
        const container = animation.current;
        if (!container) return;
        const played = lottie.loadAnimation({
            container,
            renderer: 'svg',
            loop: true,
            autoplay: true,
            animationData: l404,
        });
        return () => played.destroy();
    }, []);

    return (
        <Page
            title={formatMessage({
                defaultMessage: 'Page not found',
                description: 'Title of the page shown for an address the app has no page at',
            })}
            narrow
        >
            <div className={css.root}>
                <div ref={animation} className={css.animation} aria-hidden />
                <p
                    className={css.text}
                    children={formatMessage({
                        defaultMessage: 'We couldn’t find the page or\xa0file you’re looking for.',
                        description: 'Text on the page shown for an address the app has no page at',
                    })}
                />
                <Button
                    id="not-found-home"
                    to={URLS.home}
                    children={formatMessage({
                        defaultMessage: 'Go to the home page',
                        description: 'Button on the page shown for an unknown address, leading to the home page',
                    })}
                />
            </div>
        </Page>
    );
}
