import { useEffect, useRef } from 'react';
import { useIntl } from 'react-intl';

import { headingFocus } from '@/lib/dom';
import { Button } from '../Button';

import css from './SaveBar.scss';

export interface SaveBarProps {
    onSave(): void;
    // Leaves the edit; a page with unsaved changes asks first through its leave guard.
    onCancel(): void;
    saveDisabled?: boolean;
    saving?: boolean;
    saveLabel?: string;
    cancelLabel?: string;
}

/** An edit page's Save and Cancel, kept in view at the bottom of the screen above the tab bar. */
export function SaveBar({ onSave, onCancel, saveDisabled, saving, saveLabel, cancelLabel }: SaveBarProps) {
    const { formatMessage } = useIntl();
    const wasSaving = useRef(false);
    // Save is off while it saves, and stays off once the page is clean, so it cannot keep the focus.
    // A save may outlast the hand-over window, so it is asked again as the save ends or leaves the page.
    useEffect(() => {
        if (wasSaving.current && !saving) {
            headingFocus.ask();
            headingFocus.restore();
        }
        wasSaving.current = !!saving;
    }, [saving]);
    useEffect(
        () => () => {
            if (wasSaving.current) headingFocus.ask();
        },
        [],
    );

    return (
        <div className={css.root}>
            <Button
                id="save-bar-cancel"
                kind="secondary"
                className={css.button}
                onClick={onCancel}
                children={
                    cancelLabel ??
                    formatMessage({
                        defaultMessage: 'Cancel',
                        description: 'Button at the bottom of an edit page leaving it without saving the changes',
                    })
                }
            />
            <Button
                id="save-bar-save"
                kind="primary"
                className={css.button}
                onClick={() => {
                    headingFocus.ask();
                    onSave();
                }}
                disabled={saveDisabled}
                loading={saving}
                children={
                    saveLabel ??
                    formatMessage({
                        defaultMessage: 'Save',
                        description: 'Button at the bottom of an edit page saving its changes',
                    })
                }
            />
        </div>
    );
}
