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

import type { DescService } from '@bufbuild/protobuf';
import { createClient, type Client, type Interceptor, type Transport } from '@connectrpc/connect';
import { createGrpcWebTransport, type GrpcWebTransportOptions } from '@connectrpc/connect-web';

import { SOURCE_LOCALE } from '@/lib/intl';
import { GrpcMockInterceptor } from '@/lib/proto';

export const mocks = new GrpcMockInterceptor();

let requestLanguage: string = SOURCE_LOCALE;

export function setRequestLanguage(tag: string): void {
    requestLanguage = tag;
}

export function getRequestLanguage(): string {
    return requestLanguage;
}

/** Has the device word its errors in the language the page speaks, not the browser's list. */
export const languageInterceptor: Interceptor = next => request => {
    request.header.set('Accept-Language', requestLanguage);
    return next(request);
};

const options = {
    baseUrl: '/',
    useBinaryFormat: true,
    interceptors: [languageInterceptor, mocks.interceptor],
    binaryOptions: {
        readUnknownFields: true,
        writeUnknownFields: true,
    },
    jsonOptions: {
        enumAsInteger: false,
        alwaysEmitImplicit: true,
        useProtoFieldName: true,
        ignoreUnknownFields: true,
    },
} satisfies GrpcWebTransportOptions;

export const transport = createGrpcWebTransport(options);

/** A fetch whose request the browser still sends once the page that made it is gone. */
export const keepaliveFetch: typeof fetch = (input, init) => globalThis.fetch(input, { ...init, keepalive: true });

const keepaliveTransport = createGrpcWebTransport({ ...options, fetch: keepaliveFetch });

export function getClient<T extends DescService>(service: T, over: Transport = transport): Client<T> {
    return createClient(service, over);
}

export function getKeepaliveClient<T extends DescService>(service: T): Client<T> {
    return getClient(service, keepaliveTransport);
}
