import { i as head } from "../../../chunks/server.js";
import { n as LoadingState } from "../../../chunks/ErrorPanel.js";
// src/routes/games/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		head("6rw1dw", $$renderer, ($$renderer) => {
			$$renderer.title(($$renderer) => {
				$$renderer.push(`<title>Games · PortWatch</title>`);
			});
		});
		$$renderer.push(`<div class="page"><div class="page-header"><div><h1>Games</h1> <p class="page-subtitle">Games and their ports. Open a port to see its builds, scores and read-only notes.</p></div> <div class="header-actions"><a class="btn" href="/imports">Import log</a></div></div> `);
		$$renderer.push("<!--[0-->");
		LoadingState($$renderer, { label: "Loading games…" });
		$$renderer.push(`<!--]--></div>`);
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map