import { afterEach, describe, expect, rstest, test } from '@rstest/core';

import { keepaliveFetch } from './transport';

afterEach(() => {
    rstest.restoreAllMocks();
});

describe('keepaliveFetch', () => {
    test('asks the browser to finish the request after the page is gone', async () => {
        const fetch = rstest.spyOn(globalThis, 'fetch').mockResolvedValue(new Response());

        await keepaliveFetch('/rpc', { method: 'POST' });

        expect(fetch).toHaveBeenCalledWith('/rpc', { method: 'POST', keepalive: true });
    });
});
