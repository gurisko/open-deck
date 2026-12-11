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

// Opens what a link points at, and runs the frame viewer.

/** @typedef {{ x: number, y: number }} Point */

/**
 * How the picture in the viewer is placed:
 * which point of it is in the middle of the stage, and its scale.
 * @typedef {Point & { zoom: number }} View
 */

/** What the page counts and filters by, as its classes name it. */
const STATUSES = /** @type {const} */ (['changed', 'missing', 'new', 'tolerated', 'matching', 'no-baseline']);
/** @typedef {(typeof STATUSES)[number]} Status */

/** A picture of a frame, as the page's `data-shot` names it. */
const SHOTS = /** @type {const} */ (['Baseline', 'Current', 'Diff']);

/**
 * What the viewer can show of a frame:
 * one picture, or the baseline beside the diff.
 */
const VERSIONS = /** @type {const} */ ([...SHOTS, 'Side by side']);
/** @typedef {(typeof VERSIONS)[number]} Version */

/**
 * Whether a picture starts at 100 %, or as large as the stage can show it whole.
 * @typedef {'actual' | 'fit'} Sizing
 */

/**
 * @typedef {object} Frame
 * @property {string} key What the page's address calls it.
 * @property {HTMLButtonElement} button
 * @property {HTMLElement} scenario
 * @property {string} path
 * @property {string} number
 * @property {Status} status
 * @property {string} note How much of it changed, if it did.
 * @property {Map<Version, HTMLImageElement[]>} versions The images that make up each version it has.
 */

/**
 * All that the page shows, which its address keeps over a reload.
 * @typedef {object} StateFields
 * @property {Status | undefined} filter What to show frames of, if not all.
 * @property {Frame | undefined} frame The one in the viewer, when that is open.
 * @property {Version} version The one wanted, kept over frames that lack it.
 * @property {Sizing} sizing
 * @property {View | undefined} view Where the picture was moved to, if it was.
 * @property {boolean} flickering
 */
/** @typedef {Readonly<StateFields>} State */

/** @type {State} */
const INITIAL_STATE = {
    filter: undefined,
    frame: undefined,
    version: 'Current',
    sizing: 'actual',
    view: undefined,
    flickering: false,
};

const FLICKER_MS = 400;
const ZOOM_STEP = 1.25;
const ZOOM_MIN = 0.05;
const ZOOM_MAX = 40;
const PAN_STEP = 40;
// Browsers limit how often a page may change its address.
const SAVE_MS = 200;

// Utilities

/**
 * @template {Element} T
 * @param {unknown} element
 * @param {new () => T} kind
 * @returns {T}
 */
function expectKind(element, kind) {
    if (!(element instanceof kind)) throw new Error(`BUG: the page lacks an expected ${kind.name}`);

    return element;
}

/**
 * The element `selector` finds in `root`, which the page always has.
 * @template {Element} T
 * @param {ParentNode} root
 * @param {string} selector
 * @param {new () => T} kind
 * @returns {T}
 */
function findIn(root, selector, kind) {
    return expectKind(root.querySelector(selector), kind);
}

/**
 * The one of `names` that the page spells as `name`.
 * @template {string} T
 * @param {readonly T[]} names
 * @param {string | undefined} name
 * @returns {T}
 */
function expectName(names, name) {
    const known = names.find(one => one === name);
    if (known === undefined) throw new Error(`BUG: the page says ${name}, which is none of ${names.join(', ')}`);

    return known;
}

/**
 * The item `by` places after `item`, going round at either end.
 * @template T
 * @param {readonly T[]} list
 * @param {T} item
 * @param {number} by
 * @returns {T | undefined}
 */
function around(list, item, by) {
    return list[(list.indexOf(item) + by + list.length) % list.length];
}

/**
 * @param {number} number
 * @param {number} min
 * @param {number} max
 * @returns {number}
 */
function clamp(number, min, max) {
    return Math.min(Math.max(number, min), max);
}

/**
 * @param {number} zoom
 * @returns {number}
 */
function clampZoom(zoom) {
    return clamp(zoom, ZOOM_MIN, ZOOM_MAX);
}

/**
 * Whether a click on a link is for another tab or window.
 * @param {MouseEvent} event
 * @returns {boolean}
 */
function opensElsewhere(event) {
    return event.ctrlKey || event.metaKey || event.shiftKey;
}

/**
 * @param {() => void} act
 * @param {...(Node | string)} content
 * @returns {HTMLButtonElement}
 */
function makeButton(act, ...content) {
    const button = document.createElement('button');
    button.type = 'button';
    button.append(...content);
    button.addEventListener('click', act);
    return button;
}

/**
 * Put `buttons` in place of the parent's own,
 * the focus staying where it was among them.
 * @param {Element} parent
 * @param {readonly HTMLButtonElement[]} buttons
 * @returns {void}
 */
function replaceButtons(parent, buttons) {
    const { activeElement } = document;
    const focused = activeElement ? [...parent.children].indexOf(activeElement) : -1;
    parent.replaceChildren(...buttons);
    if (focused >= 0) buttons[Math.min(focused, buttons.length - 1)]?.focus({ preventScroll: true });
}

/**
 * @param {string} src
 * @param {string} alt
 * @returns {HTMLImageElement}
 */
function makeImage(src, alt) {
    return Object.assign(document.createElement('img'), { src, alt });
}

/**
 * Set `attribute` to true on the one child, and to false on the others.
 * @param {Element} parent
 * @param {'aria-pressed' | 'aria-current'} attribute
 * @param {number} chosen
 * @returns {void}
 */
function markChild(parent, attribute, chosen) {
    for (const [index, child] of [...parent.children].entries())
        child.setAttribute(attribute, String(index === chosen));
}

// Frames

/**
 * @param {Element} element
 * @returns {Frame}
 */
function readFrame(element) {
    const button = expectKind(element, HTMLButtonElement);
    /** @type {Frame['versions']} */
    const versions = new Map();
    for (const image of button.querySelectorAll('img')) versions.set(expectName(SHOTS, image.dataset.shot), [image]);

    const baseline = versions.get('Baseline');
    const diff = versions.get('Diff');
    if (baseline && diff) versions.set('Side by side', [...baseline, ...diff]);

    return {
        key: `${expectKind(button.closest('.widget'), HTMLElement).id}/${button.title}`,
        button,
        scenario: expectKind(button.closest('.scenario'), HTMLElement),
        path: button.title,
        number: button.dataset.number ?? '',
        status: expectName(STATUSES, button.dataset.status),
        note: button.dataset.note ?? '',
        versions,
    };
}

/**
 * @param {Frame | undefined} frame
 * @returns {boolean}
 */
function canFlicker(frame) {
    return Boolean(frame?.versions.has('Baseline') && frame.versions.has('Current'));
}

/**
 * The version to flicker to.
 * @param {Version} version
 * @returns {Version}
 */
function flickered(version) {
    return version === 'Baseline' ? 'Current' : 'Baseline';
}

// The state, as the address's hash spells it

/**
 * Whether the hash spells a state, rather than names an element.
 * @param {string} hash
 * @returns {boolean}
 */
function spellsState(hash) {
    return hash.includes('=');
}

/**
 * @param {string} hash
 * @returns {Element | null}
 */
function elementNamed(hash) {
    try {
        return document.getElementById(decodeURIComponent(hash.slice(1)));
    } catch {
        // A stray `%` in it.
        return null;
    }
}

/**
 * Nothing for the initial state.
 * @param {State} state
 * @returns {string}
 */
function formatState({ filter, frame, version, sizing, view, flickering }) {
    const fields = new URLSearchParams();
    if (filter) fields.set('show', filter);

    if (frame) {
        fields.set('frame', frame.key);
        // Without its version, or the address would flicker too.
        if (flickering) fields.set('flicker', 'on');
        else fields.set('version', version);

        fields.set('zoom', sizing);
        if (view) fields.set('view', [view.x, view.y, view.zoom].map(number => number.toFixed(3)).join(' '));
    }

    return fields.toString();
}

/**
 * What the hash spells, and the initial state for whatever it does not.
 * @param {string} hash
 * @param {readonly Frame[]} frames
 * @param {readonly Status[]} filters
 * @returns {State}
 */
function parseState(hash, frames, filters) {
    const fields = new URLSearchParams(hash);
    return {
        filter: filters.find(filter => filter === fields.get('show')),
        frame: frames.find(({ key }) => key === fields.get('frame')),
        version: VERSIONS.find(version => version === fields.get('version')) ?? INITIAL_STATE.version,
        sizing: fields.get('zoom') === 'fit' ? 'fit' : INITIAL_STATE.sizing,
        view: parseView(fields.get('view')),
        flickering: fields.get('flicker') === 'on',
    };
}

/**
 * @param {string | null} text
 * @returns {View | undefined}
 */
function parseView(text) {
    const [x, y, zoom] = (text ?? '').split(' ').map(Number);
    if (x === undefined || y === undefined || !zoom || ![x, y, zoom].every(Number.isFinite)) return undefined;

    return { x, y, zoom: clampZoom(zoom) };
}

/** Where the viewer draws a picture, to be zoomed and moved about. */
class Stage {
    /** @readonly @type {HTMLElement} */
    #root;
    /** @readonly @type {HTMLElement} */
    #picture;
    /** @readonly @type {HTMLElement} */
    #zoomLabel;
    /** @readonly @type {(view: View | undefined) => void} */
    #onMove;

    /**
     * The images last asked for, so slow ones do not land over later ones.
     * @type {readonly HTMLImageElement[] | undefined}
     */
    #images;
    /**
     * The copies of them that make up the picture.
     * @type {readonly HTMLImageElement[]}
     */
    #drawn = [];
    #sizing = INITIAL_STATE.sizing;
    /**
     * The view asked for, if not the one a picture starts at.
     * @type {View | undefined}
     */
    #asked;
    /**
     * The view there is.
     * @type {View}
     */
    #view = { x: 0, y: 0, zoom: 1 };
    /**
     * Where in the window the spot being dragged is.
     * @type {Point | undefined}
     */
    #grip;

    /**
     * @param {HTMLElement} root
     * @param {HTMLElement} zoomLabel
     * @param {(view: View | undefined) => void} onMove Told the view to ask for next.
     */
    constructor(root, zoomLabel, onMove) {
        this.#root = root;
        this.#picture = findIn(root, '.picture', HTMLDivElement);
        this.#zoomLabel = zoomLabel;
        this.#onMove = onMove;
        this.#listen();
    }

    /**
     * @param {readonly HTMLImageElement[]} images
     * @param {Sizing} sizing
     * @param {View | undefined} view
     * @returns {void}
     */
    show(images, sizing, view) {
        this.#sizing = sizing;
        this.#asked = view;
        this.#place();
        if (images !== this.#images) {
            this.#images = images;
            void this.#draw(images);
        }
    }

    /** @returns {void} */
    clear() {
        this.#images = undefined;
        this.#grip = undefined;
        this.#drawn = [];
        this.#picture.replaceChildren();
    }

    /**
     * @param {number} x
     * @param {number} y
     * @returns {void}
     */
    panBy(x, y) {
        const { zoom } = this.#view;
        this.#move({ x: this.#view.x - x / zoom, y: this.#view.y - y / zoom, zoom });
    }

    /**
     * Zoom, what is in the middle staying there.
     * @param {number} factor
     * @returns {void}
     */
    zoomBy(factor) {
        this.#zoomAround({ x: 0, y: 0 }, factor);
    }

    /**
     * Zoom, what is at a point staying there. The point is from the middle of the stage.
     * @param {Point} point
     * @param {number} factor
     * @returns {void}
     */
    #zoomAround({ x, y }, factor) {
        const zoom = clampZoom(this.#view.zoom * factor);
        const shift = 1 / this.#view.zoom - 1 / zoom;
        this.#move({ x: this.#view.x + x * shift, y: this.#view.y + y * shift, zoom });
    }

    /**
     * @param {View} view
     * @returns {void}
     */
    #move(view) {
        if (this.#isDrawn()) this.#onMove(view);
    }

    /** @returns {boolean} */
    #isDrawn() {
        return this.#picture.offsetWidth > 0 && this.#picture.offsetHeight > 0;
    }

    /**
     * What is in the middle of the stage: which of the images, and where on it.
     * @returns {{ nth: number, image: HTMLImageElement, view: View } | undefined}
     */
    #spot() {
        const { x, y, zoom } = this.#view;
        const nth = this.#drawn.findLastIndex(({ offsetLeft, offsetTop }) => offsetLeft <= x && offsetTop <= y);
        const image = this.#drawn[nth];
        return image && { nth, image, view: { x: x - image.offsetLeft, y: y - image.offsetTop, zoom } };
    }

    /**
     * The view a picture starts at: centred, at the sizing chosen.
     * @returns {View}
     */
    #home() {
        const { clientWidth, clientHeight } = this.#root;
        const { offsetWidth, offsetHeight } = this.#picture;
        const zoom = this.#sizing === 'fit' ? Math.min(clientWidth / offsetWidth, clientHeight / offsetHeight) : 1;
        return { x: offsetWidth / 2, y: offsetHeight / 2, zoom };
    }

    /** @returns {void} */
    #place() {
        if (!this.#isDrawn()) return;

        const { x: wantedX, y: wantedY, zoom } = this.#asked ?? this.#home();
        // The middle of the stage stays on the picture, which so never gets lost.
        const x = clamp(wantedX, 0, this.#picture.offsetWidth);
        const y = clamp(wantedY, 0, this.#picture.offsetHeight);
        this.#view = { x, y, zoom };
        // Whole pixels, or a picture at 100 % would blur.
        const left = Math.round(this.#root.clientWidth / 2 - x * zoom);
        const top = Math.round(this.#root.clientHeight / 2 - y * zoom);
        this.#picture.style.transform = `translate(${left}px, ${top}px) scale(${zoom})`;
        this.#picture.classList.toggle('close-up', zoom >= 2);
        this.#zoomLabel.textContent = `${Math.round(zoom * 100)} %`;
    }

    /**
     * Draw the images, what is in the middle staying there unless they are of another size.
     * @param {readonly HTMLImageElement[]} images
     * @returns {Promise<void>}
     */
    async #draw(images) {
        const copies = images.map(({ src, dataset }) => makeImage(src, dataset.shot ?? ''));
        // Decoded before they replace the last ones,
        // so that flickering leaves no gap.
        await Promise.all(copies.map(copy => copy.decode().catch(() => {})));
        if (images !== this.#images) return;

        const spot = this.#spot();
        this.#drawn = copies;
        this.#picture.replaceChildren(...copies);
        this.#picture.classList.toggle(
            'wide',
            copies.every(copy => copy.naturalWidth > copy.naturalHeight),
        );
        const image = spot && copies[Math.min(spot.nth, copies.length - 1)];
        if (this.#asked && spot && image) {
            const { x, y, zoom } = spot.view;
            const isSameSize =
                image.naturalWidth === spot.image.naturalWidth && image.naturalHeight === spot.image.naturalHeight;
            this.#onMove(isSameSize ? { x: x + image.offsetLeft, y: y + image.offsetTop, zoom } : undefined);
        }
        this.#place();
    }

    /** @returns {void} */
    #listen() {
        const root = this.#root;
        root.addEventListener(
            'wheel',
            event => {
                event.preventDefault();
                // Sideways only.
                if (event.deltaY === 0) return;

                const { left, top, width, height } = root.getBoundingClientRect();
                const pointer = { x: event.clientX - left - width / 2, y: event.clientY - top - height / 2 };
                this.#zoomAround(pointer, 1.0015 ** -event.deltaY);
            },
            { passive: false },
        );
        root.addEventListener('pointerdown', event => {
            if (!event.isPrimary || event.button !== 0) return;

            event.preventDefault();
            root.setPointerCapture(event.pointerId);
            this.#grip = { x: event.clientX, y: event.clientY };
        });
        root.addEventListener('pointermove', event => {
            if (!this.#grip || !event.isPrimary) return;

            const grip = this.#grip;
            const { x, y, zoom } = this.#view;
            this.panBy(event.clientX - grip.x, event.clientY - grip.y);
            // As far as the picture moved, which at its edge is less than the pointer did.
            this.#grip = { x: grip.x + (x - this.#view.x) * zoom, y: grip.y + (y - this.#view.y) * zoom };
        });
        root.addEventListener('dragstart', event => event.preventDefault());
        root.addEventListener('lostpointercapture', () => {
            this.#grip = undefined;
        });
    }
}

/** @typedef {Readonly<Record<string, () => void>>} Keys */

/** The page, which shows what its state says. */
class App {
    #state = INITIAL_STATE;

    /** @readonly */
    #frames = [...document.querySelectorAll('.frame')].map(readFrame);
    /** @readonly */
    #filters = [...document.querySelectorAll('input[name="show"]')].map(radio => expectKind(radio, HTMLInputElement));
    /** @readonly */
    #header = findIn(document, 'header', HTMLElement);
    /**
     * The widgets, and whether each is unfolded when all are shown.
     * @readonly
     */
    #widgets = new Map(
        [...document.querySelectorAll('.widget')].map(element => {
            const widget = expectKind(element, HTMLDetailsElement);
            return /** @type {const} */ ([widget, widget.open]);
        }),
    );

    /** @readonly */
    #lightbox = findIn(document, '#lightbox', HTMLDialogElement);
    /** @readonly */
    #versionButtons = findIn(this.#lightbox, '.versions', HTMLFieldSetElement);
    /** @readonly */
    #film = findIn(this.#lightbox, '.film', HTMLDivElement);
    /** @readonly */
    #flickerButton = findIn(this.#lightbox, '.flicker', HTMLButtonElement);
    /** @readonly */
    #fitButton = findIn(this.#lightbox, '.fit', HTMLButtonElement);
    /** @readonly */
    #resetButton = findIn(this.#lightbox, '.reset', HTMLButtonElement);
    /** @readonly */
    #closeButton = findIn(this.#lightbox, '.close', HTMLButtonElement);
    /** @readonly */
    #where = findIn(this.#lightbox, '.where', HTMLElement);
    /** @readonly */
    #scene = findIn(this.#lightbox, '.scene', HTMLElement);
    /** @readonly */
    #nth = findIn(this.#lightbox, '.nth', HTMLElement);
    /** @readonly */
    #verdict = findIn(this.#lightbox, '.verdict', HTMLElement);
    /** @readonly */
    #note = findIn(this.#lightbox, '.note', HTMLElement);
    /** @readonly */
    #path = findIn(this.#lightbox, '.path', HTMLElement);

    /** @readonly */
    #stage = new Stage(
        findIn(this.#lightbox, '.stage', HTMLDivElement),
        findIn(this.#lightbox, '.zoom', HTMLElement),
        view => {
            this.view = view;
        },
    );

    /** @type {ReturnType<typeof setTimeout> | undefined} */
    #saving;
    /** @type {ReturnType<typeof setInterval> | undefined} */
    #flicker;

    /** @readonly @type {Keys} */
    #keys = {
        ArrowLeft: () => this.stepFrame(-1),
        ArrowRight: () => this.stepFrame(1),
        ArrowUp: () => this.stepVersion(-1),
        ArrowDown: () => this.stepVersion(1),
        '+': () => this.#stage.zoomBy(ZOOM_STEP),
        '=': () => this.#stage.zoomBy(ZOOM_STEP),
        '-': () => this.#stage.zoomBy(1 / ZOOM_STEP),
        0: () => this.resetView(),
        z: () => this.toggleFit(),
        f: () => this.toggleFlicker(),
    };

    /** @readonly @type {Keys} */
    #shiftKeys = {
        ArrowLeft: () => this.#stage.panBy(PAN_STEP, 0),
        ArrowRight: () => this.#stage.panBy(-PAN_STEP, 0),
        ArrowUp: () => this.#stage.panBy(0, PAN_STEP),
        ArrowDown: () => this.#stage.panBy(0, -PAN_STEP),
    };

    /** @returns {void} */
    start() {
        this.#listen();
        this.#load();
    }

    // State

    /** @returns {Status | undefined} */
    get filter() {
        return this.#state.filter;
    }

    /** @param {Status | undefined} filter */
    set filter(filter) {
        this.#update({ filter });
    }

    /** @returns {Frame | undefined} */
    get frame() {
        return this.#state.frame;
    }

    /** @param {Frame | undefined} frame */
    set frame(frame) {
        this.#update({ frame });
    }

    /**
     * The version wanted, or the first that the frame has instead.
     * @returns {Version}
     */
    get version() {
        const { frame, version } = this.#state;
        const [first] = frame?.versions.keys() ?? [];
        return frame?.versions.has(version) ? version : (first ?? version);
    }

    /** @param {Version} version */
    set version(version) {
        this.#update({ version, flickering: false });
    }

    /** @returns {Sizing} */
    get sizing() {
        return this.#state.sizing;
    }

    /** @param {Sizing} sizing */
    set sizing(sizing) {
        this.#update({ sizing, view: undefined });
    }

    /**
     * Whether the picture fits the stage, which it no longer does once moved.
     * @returns {boolean}
     */
    get isFitted() {
        return this.sizing === 'fit' && !this.view;
    }

    /** @returns {View | undefined} */
    get view() {
        return this.#state.view;
    }

    /** @param {View | undefined} view */
    set view(view) {
        this.#update({ view });
    }

    /** @returns {boolean} */
    get flickering() {
        return this.#state.flickering;
    }

    /** @param {boolean} flickering */
    set flickering(flickering) {
        if (flickering && canFlicker(this.frame)) this.#update({ flickering, version: flickered(this.version) });
        else this.#update({ flickering: false });
    }

    /**
     * The frames there are to step through, in the page's order.
     * @returns {Frame[]}
     */
    get sequence() {
        const { filter } = this;
        return this.#frames.filter(({ button }) => !filter || button.classList.contains(filter));
    }

    /**
     * The one place the state changes.
     * @param {Partial<State>} change
     * @returns {void}
     */
    #update(change) {
        const last = this.#state;
        const next = { ...last, ...change };
        this.#state = { ...next, flickering: next.flickering && canFlicker(next.frame) };
        this.#render(last);
        this.#save();
    }

    /**
     * Take up what the address says.
     * @returns {void}
     */
    #load() {
        if (!spellsState(location.hash)) {
            this.#update({ frame: undefined, view: undefined });
            this.#openTarget();
            return;
        }
        // So that the picture there is takes no part in placing the next.
        this.#stage.clear();
        const filters = STATUSES.filter(status => this.#filters.some(({ value }) => value === status));
        this.#update(parseState(location.hash.slice(1), this.#frames, filters));
        if (this.frame) this.#reveal(this.frame.button);
    }

    /**
     * Put the state in the address, once it settles.
     * @returns {void}
     */
    #save() {
        clearTimeout(this.#saving);
        this.#saving = setTimeout(() => {
            const hash = formatState(this.#state);
            // A link to a widget stays as it is when there is nothing else to say.
            if (hash !== location.hash.slice(1) && (hash || spellsState(location.hash))) {
                const [page] = location.href.split('#');
                history.replaceState(null, '', hash ? `${page}#${hash}` : page);
            }
        }, SAVE_MS);
    }

    // Actions

    /**
     * Open the viewer on a frame.
     * @param {Frame} frame
     * @param {Version} [version]
     * @returns {void}
     */
    look(frame, version = this.version) {
        this.#update({ frame, version, view: undefined });
    }

    /**
     * @param {number} by
     * @returns {void}
     */
    stepFrame(by) {
        this.frame = this.frame && around(this.sequence, this.frame, by);
    }

    /**
     * @param {number} by
     * @returns {void}
     */
    stepVersion(by) {
        this.version = around([...(this.frame?.versions.keys() ?? [])], this.version, by) ?? this.version;
    }

    /** @returns {void} */
    resetView() {
        this.view = undefined;
    }

    /** @returns {void} */
    toggleFit() {
        this.sizing = this.isFitted ? 'actual' : 'fit';
    }

    /** @returns {void} */
    toggleFlicker() {
        this.flickering = !this.flickering;
    }

    /**
     * Unfold the widget `element` is in, and drop a filter that hides it.
     * @param {Element} element
     * @returns {void}
     */
    #reveal(element) {
        const unfold = () => element.closest('details')?.setAttribute('open', '');
        unfold();
        if (!element.checkVisibility()) {
            this.filter = undefined;
            // Dropping the filter folds what it unfolded.
            unfold();
        }
    }

    /** @returns {void} */
    #openTarget() {
        const target = elementNamed(location.hash);
        if (target) {
            this.#reveal(target);
            target.scrollIntoView();
        }
    }

    // Rendering

    /**
     * @param {State} last What the page showed until now.
     * @returns {void}
     */
    #render(last) {
        const { filter, frame, sizing, view, flickering } = this.#state;
        if (filter !== last.filter) this.#renderFilter();

        this.#renderFlicker();
        if (!frame) {
            this.#stage.clear();
            this.#lightbox.close();
            return;
        }
        if (!this.#lightbox.open) this.#lightbox.showModal();
        if (frame !== last.frame || filter !== last.filter) this.#renderFrame(frame, last);

        markChild(this.#versionButtons, 'aria-pressed', [...frame.versions.keys()].indexOf(this.version));
        this.#flickerButton.disabled = !canFlicker(frame);
        this.#flickerButton.setAttribute('aria-pressed', String(flickering));
        this.#fitButton.setAttribute('aria-pressed', String(this.isFitted));
        this.#resetButton.disabled = !view;
        this.#stage.show(frame.versions.get(this.version) ?? [], sizing, view);
    }

    /** @returns {void} */
    #renderFilter() {
        const { filter } = this;

        for (const radio of this.#filters) radio.checked = radio.value === (filter ?? '');

        for (const [widget, unfolded] of this.#widgets)
            widget.open = filter ? widget.classList.contains(filter) : unfolded;
    }

    /** @returns {void} */
    #renderFlicker() {
        if (!this.flickering) {
            clearInterval(this.#flicker);
            this.#flicker = undefined;
        } else if (this.#flicker === undefined) {
            this.#flicker = setInterval(() => this.#update({ version: flickered(this.version) }), FLICKER_MS);
        }
    }

    /**
     * @param {Frame} frame
     * @param {State} last
     * @returns {void}
     */
    #renderFrame(frame, last) {
        const { scenario, status, note, path } = frame;
        const run = this.sequence.filter(other => other.scenario === scenario);
        const nth = run.indexOf(frame);
        if (scenario !== last.frame?.scenario || this.filter !== last.filter) {
            replaceButtons(
                this.#film,
                run.map(other => this.#filmButton(other)),
            );
        }
        markChild(this.#film, 'aria-current', nth);
        this.#placeTabStop(nth);
        this.#centreFilm();

        this.#where.textContent = scenario.dataset.widget ?? '';
        this.#scene.textContent = scenario.dataset.name ?? '';
        this.#nth.textContent = `${nth + 1}/${run.length}`;
        this.#verdict.className = `verdict ${status}`;
        this.#verdict.textContent = status;
        this.#note.textContent = note;
        this.#path.textContent = path;

        const versions = [...frame.versions.keys()];
        if (String(versions) !== String([...(last.frame?.versions.keys() ?? [])])) {
            replaceButtons(
                this.#versionButtons,
                versions.map((version, index) => this.#versionButton(version, index)),
            );
        }
    }

    /**
     * The film is one stop for the Tab key, as the arrows go along it.
     * @param {number} nth
     * @returns {void}
     */
    #placeTabStop(nth) {
        const buttons = [...this.#film.children].map(child => expectKind(child, HTMLButtonElement));
        for (const [index, button] of buttons.entries()) button.tabIndex = index === nth ? 0 : -1;

        if (this.#film.contains(document.activeElement)) buttons[nth]?.focus({ preventScroll: true });
    }

    /** @returns {void} */
    #centreFilm() {
        this.#film.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest', inline: 'center' });
    }

    /**
     * @param {Frame} frame
     * @returns {HTMLButtonElement}
     */
    #filmButton(frame) {
        const [image] = frame.versions.get('Current') ?? [...frame.versions.values()].flat();
        const thumb = makeImage(image?.src ?? '', `frame ${frame.number}`);
        return makeButton(() => {
            this.frame = frame;
        }, thumb);
    }

    /**
     * @param {Version} version
     * @param {number} index
     * @returns {HTMLButtonElement}
     */
    #versionButton(version, index) {
        const key = document.createElement('kbd');
        key.textContent = String(index + 1);
        return makeButton(
            () => {
                this.version = version;
            },
            `${version} `,
            key,
        );
    }

    // Input

    /** @returns {void} */
    #listen() {
        addEventListener('hashchange', () => this.#load());
        addEventListener('click', event => {
            // A link to what is the target already changes no hash.
            if (event.target instanceof Element && event.target.closest('a[href^="#"]') && !opensElsewhere(event))
                setTimeout(() => this.#openTarget());
        });
        addEventListener('resize', () => {
            this.#render(this.#state);
            this.#centreFilm();
        });
        // On the window, as disabling a focused button leaves the focus outside the viewer.
        addEventListener('keydown', event => this.#onKey(event));
        // The thumbnails take up no room until they load.
        this.#film.addEventListener('load', () => this.#centreFilm(), { capture: true });
        // It is as tall as its wrapping makes it.
        new ResizeObserver(() => {
            document.documentElement.style.setProperty('--header-height', `${this.#header.offsetHeight}px`);
        }).observe(this.#header);

        for (const radio of this.#filters) {
            radio.addEventListener('change', () => {
                this.filter = radio.value ? expectName(STATUSES, radio.value) : undefined;
            });
        }
        for (const frame of this.#frames) frame.button.addEventListener('click', () => this.look(frame));

        for (const link of document.querySelectorAll('.comparison')) {
            const anchor = expectKind(link, HTMLAnchorElement);
            anchor.addEventListener('click', event => this.#onComparison(anchor, event));
        }

        this.#flickerButton.addEventListener('click', () => this.toggleFlicker());
        this.#fitButton.addEventListener('click', () => this.toggleFit());
        this.#resetButton.addEventListener('click', () => this.resetView());
        this.#closeButton.addEventListener('click', () => this.#lightbox.close());
        this.#lightbox.addEventListener('close', () => this.#onClose());
    }

    /** @returns {void} */
    #onClose() {
        const { frame } = this;
        if (!frame) return;

        this.frame = undefined;
        this.#reveal(frame.button);
        frame.button.focus({ preventScroll: true });
        frame.button.scrollIntoView({ block: 'nearest' });
    }

    /**
     * @param {HTMLAnchorElement} link To a scenario's baseline beside its diff.
     * @param {MouseEvent} event
     * @returns {void}
     */
    #onComparison(link, event) {
        // Which gets the file itself.
        if (opensElsewhere(event)) return;

        const scenario = link.closest('.scenario');
        const frame = this.#frames.find(other => other.scenario === scenario && other.status === 'changed');
        if (!frame) return;

        event.preventDefault();
        if (!this.sequence.includes(frame)) this.filter = undefined;

        this.look(frame, 'Side by side');
    }

    /**
     * @param {KeyboardEvent} event
     * @returns {void}
     */
    #onKey(event) {
        // The browser's own shortcuts.
        if (!this.frame || event.ctrlKey || event.metaKey || event.altKey) return;

        // Caps Lock makes a letter a capital.
        const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
        const version = [...this.frame.versions.keys()][Number(key) - 1];
        const act = (event.shiftKey ? this.#shiftKeys[key] : undefined) ?? this.#keys[key];

        if (version) this.version = version;
        else if (act) act();
        else return;

        event.preventDefault();
    }
}

new App().start();
