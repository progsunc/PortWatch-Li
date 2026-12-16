import { i as head } from "../../../chunks/server.js";
import { n as LoadingState } from "../../../chunks/ErrorPanel.js";
import "../../../chunks/VerifiedBadge.js";
// src/routes/builds/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		head("1itx8h6", $$renderer, ($$renderer) => {
			$$renderer.title(($$renderer) => {
				$$renderer.push(`<title>Builds · PortWatch</title>`);
			});
		});
		$$renderer.push(`<div class="page"><div class="page-header"><div><h1>Builds</h1> <p class="page-subtitle">All builds across games and ports. Open a build for its score breakdown, representative run, revision history and verification state.</p></div> <div class="header-actions"><a class="btn" href="/compare">Compare</a> <a class="btn" href="/imports">Import log</a></div></div> `);
		$$renderer.push("<!--[0-->");
		LoadingState($$renderer, { label: "Loading builds…" });
		$$renderer.push(`<!--]--></div>`);
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map