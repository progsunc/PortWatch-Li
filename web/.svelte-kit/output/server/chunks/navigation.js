import { n as noop, t as disallow_on_server } from "./functions.js";
// node_modules/.pnpm/@sveltejs+kit@3.5.3_@sveltejs+vite-plugin-svelte@7.3.3_svelte@5.61.0_vite@8.4.3_@types+_b492d3520430cd349d037afabbe719ce/node_modules/@sveltejs/kit/src/runtime/app/navigation/server.js
var afterNavigate = noop;
disallow_on_server("disableScrollHandling", "()");
disallow_on_server("goto");
disallow_on_server("invalidate");
disallow_on_server("invalidateAll", "()");
disallow_on_server("refreshAll", "()");
disallow_on_server("preloadCode");
disallow_on_server("preloadData");
disallow_on_server("pushState");
disallow_on_server("replaceState");
export { afterNavigate as t };

//# sourceMappingURL=navigation.js.map