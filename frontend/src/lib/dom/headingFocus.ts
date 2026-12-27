// Long enough for a save to answer and its page to hand over to the next one.
const SAVE_LEAVES_WITHIN_MS = 5000;

let askedAt = Number.NEGATIVE_INFINITY;

const focusLost = () => !document.activeElement || document.activeElement === document.body;

/**
 * Hands the focus a Save button loses to a page heading:
 * to the heading on screen once the save is done, or to the next page's should the save leave it.
 */
export const headingFocus = {
    ask(): void {
        askedAt = performance.now();
    },
    /**
     * Whether a save just asked for the heading and the focus is lost, as it is once the save left its page.
     * Only the first heading to ask gets it.
     */
    take(): boolean {
        const asked = performance.now() - askedAt < SAVE_LEAVES_WITHIN_MS;
        askedAt = Number.NEGATIVE_INFINITY;
        return asked && focusLost();
    },
    /** Focuses the heading on screen if the focus was lost, which settles the request. */
    restore(): void {
        const heading = document.querySelector<HTMLElement>('main h1');
        if (!focusLost() || !heading) return;
        heading.focus();
        askedAt = Number.NEGATIVE_INFINITY;
    },
};
