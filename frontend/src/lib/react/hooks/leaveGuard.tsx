import { use, useCallback, useEffect, useLayoutEffect, useRef } from 'react';
import { useIntl } from 'react-intl';
import { type BlockerFunction, useBlocker } from 'react-router';

import AppContext from '@/context';
import { unloadGuard } from '@/lib/dom';

/** What a page with a previewed edit does while the person is away from it unsaved. */
export interface PageAway {
    /**
     * Puts the saved values back at once, as the page is hidden or unloaded:
     * a request still queued then would never be sent.
     */
    hide(): void;
    /** Previews the edit again when the page comes back. */
    show(): void;
}

export interface LeaveGuard {
    /** Lets the next navigation through without asking, such as the one after a save. */
    markSaved(): void;
}

/**
 * Asks before leaving the page while `dirty`, and runs `onLeave` once the person chooses to leave,
 * so a previewed edit is rolled back; the route is left whether or not `onLeave` succeeds.
 * Closing or reloading the tab gets the browser's own question, and `away` rolls the preview back
 * whenever the page is hidden, which is the last a phone may tell before it discards the tab.
 */
export function useLeaveGuard(dirty: boolean, onLeave?: () => void | Promise<void>, away?: PageAway): LeaveGuard {
    const { confirm } = use(AppContext);
    const { formatMessage } = useIntl();

    const dirtyRef = useRef(dirty);
    const onLeaveRef = useRef(onLeave);
    const awayRef = useRef(away);
    // A passive effect can run after the clean form is on screen, when a tap may already be leaving.
    useLayoutEffect(() => {
        dirtyRef.current = dirty;
        onLeaveRef.current = onLeave;
        awayRef.current = away;
    });

    const shouldBlock = useCallback<BlockerFunction>(
        ({ currentLocation, nextLocation }) => dirtyRef.current && currentLocation.pathname !== nextLocation.pathname,
        [],
    );
    const blocker = useBlocker(shouldBlock);

    // The navigation being asked about: a re-run of the effect must not ask twice.
    const asking = useRef<null | string>(null);
    useEffect(() => {
        if (blocker.state !== 'blocked' || asking.current === blocker.location.key) return;
        asking.current = blocker.location.key;
        void (async () => {
            const leave = await confirm({
                title: formatMessage({
                    defaultMessage: 'Leave without saving?',
                    description: 'Title of the dialog asking before leaving a page with unsaved changes',
                }),
                message: formatMessage({
                    defaultMessage: 'Your changes will be lost.',
                    description: 'Text of the dialog asking before leaving a page with unsaved changes',
                }),
                confirmLabel: formatMessage({
                    defaultMessage: 'Leave',
                    description: 'Button of the unsaved-changes dialog that leaves the page and drops the changes',
                }),
                cancelLabel: formatMessage({
                    defaultMessage: 'Keep editing',
                    description: 'Button of the unsaved-changes dialog that stays on the page with the changes',
                }),
                danger: true,
            });
            asking.current = null;
            if (!leave) {
                blocker.reset();
                return;
            }
            dirtyRef.current = false;
            try {
                await onLeaveRef.current?.();
            } finally {
                blocker.proceed();
            }
        })();
    }, [blocker, confirm, formatMessage]);

    useEffect(() => (dirty ? unloadGuard.enable() : undefined), [dirty]);

    useEffect(() => {
        let hidden = false;
        const hide = () => {
            if (hidden || !dirtyRef.current) return;
            hidden = true;
            awayRef.current?.hide();
        };
        const show = () => {
            if (!hidden) return;
            hidden = false;
            if (dirtyRef.current) awayRef.current?.show();
        };
        const visibilityChanged = () => (document.visibilityState === 'hidden' ? hide() : show());
        document.addEventListener('visibilitychange', visibilityChanged);
        window.addEventListener('pagehide', hide);
        window.addEventListener('pageshow', show);
        return () => {
            document.removeEventListener('visibilitychange', visibilityChanged);
            window.removeEventListener('pagehide', hide);
            window.removeEventListener('pageshow', show);
        };
    }, []);

    return {
        markSaved: useCallback(() => {
            dirtyRef.current = false;
        }, []),
    };
}
