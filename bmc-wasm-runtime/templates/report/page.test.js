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

// How the page's address spells its state.

const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { test } = require('node:test');
const vm = require('node:vm');

// The page's own script, short of starting it, which takes a page.
const START = 'new App().start();';
const source = readFileSync(join(__dirname, 'page.js'), 'utf8');
assert.ok(source.includes(START), 'the script starts the page as this test expects');
const { INITIAL_STATE, around, flickered, formatState, parseState } = vm.runInThisContext(
    `${source.replace(START, '')}; ({ INITIAL_STATE, around, flickered, formatState, parseState })`,
);

const FRAME = { key: 'widgets.clock/bmc100/full/day/frame_0001.png' };
const FILTERS = ['changed', 'tolerated'];
const parse = hash => parseState(hash, [FRAME], FILTERS);

test('a state survives a reload', () => {
    const state = {
        filter: 'tolerated',
        frame: FRAME,
        version: 'Side by side',
        sizing: 'fit',
        view: { x: 12.5, y: -3, zoom: 2.25 },
        flickering: false,
    };
    assert.deepEqual(parse(formatState(state)), state);
});

test('the initial state needs no address', () => {
    assert.equal(formatState(INITIAL_STATE), '');
    assert.deepEqual(parse(''), INITIAL_STATE);
});

test('flickering leaves the address alone', () => {
    const at = version => formatState({ ...INITIAL_STATE, frame: FRAME, version, flickering: true });
    assert.equal(at('Baseline'), at(flickered('Baseline')));
    assert.equal(parse(at('Baseline')).flickering, true);
});

test('what the page does not know counts as unsaid', () => {
    const hash = 'show=matching&frame=gone.png&version=x&zoom=y&view=a+b+c&flicker=z';
    assert.deepEqual(parse(hash), INITIAL_STATE);
});

test('a view beyond the zoom limits is brought within them', () => {
    assert.equal(parse('view=0+0+9000').view.zoom, 40);
    assert.equal(parse('view=0+0+-1').view.zoom, 0.05);
});

test('stepping goes round at either end', () => {
    assert.equal(around(['a', 'b', 'c'], 'c', 1), 'a');
    assert.equal(around(['a', 'b', 'c'], 'a', -1), 'c');
});
