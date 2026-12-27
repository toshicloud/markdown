/** One observer for every code block: a long transcript highlights only what is near the screen. */
let sharedObserver;
const observedElements = new WeakMap();
function getSharedIntersectionObserver() {
    if (typeof IntersectionObserver === "undefined")
        return undefined;
    sharedObserver ??= new IntersectionObserver((entries) => {
        for (const entry of entries) {
            if (!entry.isIntersecting)
                continue;
            const callback = observedElements.get(entry.target);
            if (callback !== undefined) {
                observedElements.delete(entry.target);
                sharedObserver?.unobserve(entry.target);
                callback();
            }
        }
    }, { rootMargin: "200px 0px" });
    return sharedObserver;
}
/**
 * Calls `onVisible` once, when `el` comes near the viewport, or at once where there is no
 * `IntersectionObserver`. Returns a cleanup function.
 */
export function observeCodeBlockVisibility(el, onVisible) {
    const observer = getSharedIntersectionObserver();
    if (observer === undefined) {
        onVisible();
        return () => { };
    }
    observedElements.set(el, onVisible);
    observer.observe(el);
    return () => {
        observedElements.delete(el);
        observer.unobserve(el);
    };
}
