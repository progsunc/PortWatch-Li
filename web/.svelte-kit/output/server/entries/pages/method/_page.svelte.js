import { i as head, n as derived } from "../../../chunks/server.js";
import { n as LoadingState } from "../../../chunks/ErrorPanel.js";
// src/routes/method/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		const comparability = derived(() => ({}));
		const blocking = derived(() => comparability().blocking && typeof comparability().blocking === "object" ? comparability().blocking : {});
		const warningOnly = derived(() => comparability().warning_only && typeof comparability().warning_only === "object" ? comparability().warning_only : {});
		derived(() => Array.isArray(blocking().fields) ? blocking().fields : []);
		derived(() => Array.isArray(warningOnly().fields) ? warningOnly().fields : []);
		head("1srjk46", $$renderer, ($$renderer) => {
			$$renderer.title(($$renderer) => {
				$$renderer.push(`<title>Method · PortWatch</title>`);
			});
		});
		$$renderer.push(`<div class="page"><div class="page-header"><div><h1>Method</h1> <p class="page-subtitle">Published scoring, confidence and comparability rules from <code>GET /api/method</code>. The server builds this document from the same constants used by the scoring engine.</p></div></div> `);
		$$renderer.push("<!--[0-->");
		LoadingState($$renderer, { label: "Loading method document…" });
		$$renderer.push(`<!--]--></div>`);
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map