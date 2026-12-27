import { URLS } from '@/constants';

const NEXT_PARAM = 'next';
// Only the origin matters: a path that resolves anywhere else is refused.
const BASE = 'http://deck.invalid';

/**
 * The path in `raw` to go to after the login, or `null` unless it stays on this origin.
 * The WHATWG URL parser decides, so `//host` and `/\host` resolve to the host a browser would load.
 */
export function safeNextPath(raw: null | string): null | string {
    if (!raw?.startsWith('/')) return null;
    let url: URL;
    try {
        url = new URL(raw, BASE);
    } catch {
        return null;
    }
    if (url.origin !== BASE) return null;
    return url.pathname + url.search + url.hash;
}

/** The login page, returning to `next` once the session starts. */
export function loginHref(next?: string): string {
    if (!next || next === URLS.home) return URLS.auth.login;
    return `${URLS.auth.login}?${new URLSearchParams({ [NEXT_PARAM]: next })}`;
}

export function nextFromSearch(search: string): null | string {
    return safeNextPath(new URLSearchParams(search).get(NEXT_PARAM));
}
