import type { Grammar, Rule } from "./highlightEngine.js";
export declare const typescript: Grammar;
export declare const tsx: Grammar;
export declare const javascript: Grammar;
export declare const python: Grammar;
export declare const rust: Grammar & {
    readonly root: {
        readonly rules: readonly Rule[];
    };
};
export declare const go: Grammar & {
    readonly root: {
        readonly rules: readonly Rule[];
    };
};
export declare const c: Grammar & {
    readonly root: {
        readonly rules: readonly Rule[];
    };
};
export declare const cpp: Grammar & {
    readonly root: {
        readonly rules: readonly Rule[];
    };
};
export declare const java: Grammar & {
    readonly root: {
        readonly rules: readonly Rule[];
    };
};
export declare const csharp: Grammar & {
    readonly root: {
        readonly rules: readonly Rule[];
    };
};
export declare const php: Grammar & {
    readonly root: {
        readonly rules: readonly Rule[];
    };
};
export declare const ruby: Grammar;
