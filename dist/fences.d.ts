/** Fenced code: the lines that open and close a fence, and what its info string says. */
export interface FenceOpen {
    readonly indent: number;
    readonly marker: string;
    readonly info: string;
}
export interface FenceInfo {
    readonly language: string;
    readonly title: string | undefined;
}
export declare function openFence(line: string): FenceOpen | undefined;
export declare function closesFence(line: string, marker: string): boolean;
/** Whether `line` may be the first characters of the closing fence. */
export declare function startsFenceClose(line: string, marker: string): boolean;
/**
 * Language and title of an info string: ` ```ts title="src/app.ts" `, ` ```ts src/app.ts `,
 * ` ```ts:src/app.ts ` or a bare ` ```src/app.ts `.
 */
export declare function parseFenceInfo(info: string): FenceInfo;
