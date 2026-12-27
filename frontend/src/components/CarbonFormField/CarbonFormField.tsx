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

import { type HTMLAttributes, useId } from 'react';

import cn from 'clsx';
import css from './CarbonFormField.scss';

type Text = string | ReactElement;
export interface CarbonFormFieldProps extends HTMLAttributes<HTMLElement> {
    labelText?: null | Text;
    helperText?: null | Text;
    error?: null | Text;
    // A fieldset named by its label, for a field made of several controls.
    group?: boolean;
}

export function CarbonFormField(props: CarbonFormFieldProps) {
    const { labelText, helperText, error, group, children, className, ...rest } = props;
    const belowId = useId();
    const Root = group ? 'fieldset' : 'div';
    const Label = group ? 'legend' : 'div';

    let below: ReactNode = null;
    if (error != null) {
        below = (
            <div
                id={belowId}
                role="alert"
                dir="auto"
                className={cn('cds--form-requirement', css.error)}
                children={error}
            />
        );
    } else if (helperText != null) {
        below ||= <div id={belowId} dir="auto" className="cds--form__helper-text" children={helperText} />;
    }

    return (
        <Root
            aria-describedby={group && below ? belowId : undefined}
            {...rest}
            className={cn(css.root, group && css.group, error != null && css.invalid, className)}
        >
            {labelText != null && <Label className="cds--label" children={labelText} />}
            {children}
            {below}
        </Root>
    );
}
