// A build ends in its release, year and month, before an optional edition: `…-424f9a7f-26.07-plus`.
const RELEASE = /(\d{2}\.\d{2})(?:-[a-z]+)?$/;

/** The release a build belongs to, such as 26.07, which reads better than the whole build id. */
export function releaseOf(build: string): string {
    return RELEASE.exec(build)?.[1] ?? build;
}
