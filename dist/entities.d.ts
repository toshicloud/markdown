/** The reference that starts at `at`, decoded, and where it ends. */
export declare function readEntity(text: string, at: number): {
    readonly text: string;
    readonly end: number;
} | undefined;
