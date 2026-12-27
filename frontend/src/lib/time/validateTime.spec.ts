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

import { describe, test, expect } from '@rstest/core';

import { validateTime24 } from './validateTime';

// ─── validateTime24 ──────────────────────────────────────────────

describe('validateTime24', () => {
    test('accepts valid 24h times with two-digit hours', () => {
        expect(validateTime24('00:00')).toBe(true);
        expect(validateTime24('09:30')).toBe(true);
        expect(validateTime24('12:00')).toBe(true);
        expect(validateTime24('23:59')).toBe(true);
    });

    test('accepts single-digit hours', () => {
        expect(validateTime24('0:00')).toBe(true);
        expect(validateTime24('9:30')).toBe(true);
    });

    test('rejects hours out of range', () => {
        expect(validateTime24('24:00')).toBe(false);
        expect(validateTime24('25:00')).toBe(false);
        expect(validateTime24('99:00')).toBe(false);
    });

    test('rejects minutes out of range', () => {
        expect(validateTime24('12:60')).toBe(false);
        expect(validateTime24('12:99')).toBe(false);
    });

    test('rejects missing minutes', () => {
        expect(validateTime24('12')).toBe(false);
        expect(validateTime24('12:')).toBe(false);
    });

    test('rejects single-digit minutes', () => {
        expect(validateTime24('12:5')).toBe(false);
    });

    test('rejects three-digit hours', () => {
        expect(validateTime24('123:00')).toBe(false);
    });

    test('rejects empty and garbage strings', () => {
        expect(validateTime24('')).toBe(false);
        expect(validateTime24('abc')).toBe(false);
        expect(validateTime24('12:00 AM')).toBe(false);
        expect(validateTime24(' 12:00')).toBe(false);
        expect(validateTime24('12:00 ')).toBe(false);
    });
});
