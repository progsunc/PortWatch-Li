import { i as head, n as derived } from "../../chunks/server.js";
import { n as LoadingState } from "../../chunks/ErrorPanel.js";
import "../../chunks/StatusBadge.js";
import "../../chunks/VerifiedBadge.js";
// src/routes/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		derived(() => {
			return {
				byGame: [],
				bestVerified: null
			};
		});
		head("1uha8ag", $$renderer, ($$renderer) => {
			$$renderer.title(($$renderer) => {
				$$renderer.push(`<title>Dashboard · PortWatch</title>`);
			});
		});
		$$renderer.push(`<div class="page"><div class="page-header"><div><h1>Dashboard</h1> <p class="page-subtitle">Local performance port database. Every metric and score is read from the PortWatch API; this UI only formats API values.</p></div> <div class="header-actions"><a class="btn btn-primary" href="/imports">Import log</a> <a class="btn" href="/compare">Open compare</a> <a class="btn" href="/method">How scoring works</a></div></div> `);
		$$renderer.push("<!--[0-->");
		LoadingState($$renderer, { label: "Loading dashboard…" });
		$$renderer.push(`<!--]--></div>`);
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map