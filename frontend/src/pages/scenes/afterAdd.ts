import { URLS } from '@/constants';
import { sceneWidgets } from '@/lib/scenes';
import * as pb from '@/proto';

/**
 * The page to open once a widget is added to the scene `sceneId`: the widget's settings
 * while it waits for one, as the Deck shows a setup card in its place, the scene otherwise.
 * `widgetId` names the widget added; a new full screen scene holds only that one.
 */
export async function pageAfterAdding(sceneId: string, widgetId?: string): Promise<string> {
    const sceneDetail = URLS.pages.scenes.detail(sceneId);
    const { scene } = await pb.rpc.scenes.getScene({ value: sceneId }).catch(() => ({ scene: undefined }));
    const widgets = scene ? sceneWidgets(scene) : [];
    const added = widgetId === undefined ? widgets[0] : widgets.find(w => w.id === widgetId);
    const uid = added?.config?.widgetUid;
    return added?.needsSetup && uid ? URLS.pages.widgets.instance(uid, added.id) : sceneDetail;
}
