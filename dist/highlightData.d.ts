import type { Grammar, Rule } from "./highlightEngine.js";
export declare const shell: Grammar;
/** A terminal session: a line with a prompt is a command, any other is output. */
export declare const shellSession: Grammar;
export declare const json: Grammar;
export declare const yaml: Grammar;
export declare const toml: Grammar;
export declare const ini: Grammar;
export declare const dockerfile: Grammar;
export declare const sql: Grammar & {
    readonly root: {
        readonly rules: readonly Rule[];
    };
};
