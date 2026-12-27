import type * as pb from '@/proto';

/** The path segment naming `widget`: its uid, else the package name for one the device cannot tell. */
export function widgetKey(widget: pb.InstalledWidget): string {
    return widget.uid || widget.packageName;
}

/** An update the user can apply now, which a held-back one is not. */
export function hasUpdate(widget: pb.InstalledWidget): boolean {
    return widget.availableVersion != null && !widget.needsSystemUpdate;
}
