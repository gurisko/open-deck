import { Navigate, type RouteObject, useParams } from 'react-router';
import invariant from 'invariant';

import { URLS } from '@/constants';

function SceneRedirect() {
    const { id } = useParams();
    invariant(id, 'BUG: the old scene route has an id');
    return <Navigate to={URLS.pages.scenes.detail(id)} replace />;
}

/** The paths of the web UI before its rebuild, so old bookmarks and links still land. */
export const legacyRedirects: RouteObject[] = [
    { path: '/display', element: <Navigate to={URLS.pages.scenes.list} replace /> },
    { path: '/display/:id', Component: SceneRedirect },
    { path: '/network', element: <Navigate to={URLS.pages.settings.section('network')} replace /> },
    { path: '/accounts', element: <Navigate to={URLS.pages.settings.section('accounts')} replace /> },
];
