import { describe, expect, test } from '@rstest/core';

import { loginHref, safeNextPath } from './next';

describe('safeNextPath', () => {
    test.each([
        ['/settings/updates', '/settings/updates'],
        ['/widgets/clock?tab=1#about', '/widgets/clock?tab=1#about'],
        ['/settings#updates', '/settings#updates'],
    ])('keeps the same-origin path %s', (raw, path) => {
        expect(safeNextPath(raw)).toBe(path);
    });

    test.each([
        null,
        '',
        'settings',
        'https://evil.example/',
        '//evil.example/',
        '/\\evil.example/',
        '\\\\evil.example/',
        '/\t/evil.example/',
        'javascript:alert(1)',
    ])('refuses %j, which could lead off the Deck', raw => {
        expect(safeNextPath(raw)).toBeNull();
    });
});

describe('loginHref', () => {
    test('carries the page to return to', () => {
        expect(loginHref('/settings/updates?x=1')).toBe('/login?next=%2Fsettings%2Fupdates%3Fx%3D1');
    });

    test('leaves out a return to Home, where a login lands anyway', () => {
        expect(loginHref('/')).toBe('/login');
        expect(loginHref()).toBe('/login');
    });
});
