import { describe, expect, test } from '@rstest/core';

import { releaseOf } from './versions';

describe('releaseOf', () => {
    test.each([
        ['2026-07-04-0-424f9a7f-26.07-plus', '26.07'],
        ['2026.09.18-39e9db98-26.10', '26.10'],
        ['26.02', '26.02'],
    ])('%s is release %s', (build, release) => {
        expect(releaseOf(build)).toBe(release);
    });

    test('a build without a release reads as itself', () => {
        expect(releaseOf('dev-build')).toBe('dev-build');
    });
});
