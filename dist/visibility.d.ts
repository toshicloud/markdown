type VisibilityCallback = () => void;
/**
 * Calls `onVisible` once, when `el` comes near the viewport, or at once where there is no
 * `IntersectionObserver`. Returns a cleanup function.
 */
export declare function observeCodeBlockVisibility(el: Element, onVisible: VisibilityCallback): () => void;
export {};
