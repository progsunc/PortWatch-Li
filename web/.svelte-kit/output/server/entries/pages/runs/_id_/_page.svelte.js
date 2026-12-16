import { f as escape_html, i as head, n as derived } from "../../../../chunks/server.js";
import { t as page } from "../../../../chunks/state.js";
import { n as LoadingState } from "../../../../chunks/ErrorPanel.js";
import "../../../../chunks/VerifiedBadge.js";
import "../../../../chunks/FrametimeChart.js";
import "../../../../chunks/ScoreBreakdown.js";
// src/routes/runs/[id]/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		derived(() => page.params.id ?? "");
		derived(() => {
			return [];
		});
		derived(() => ({}));
		derived(() => []);
		head("1eidjaf", $$renderer, ($$renderer) => {
			$$renderer.title(($$renderer) => {
				$$renderer.push(`<title>${escape_html("Run")} · PortWatch</title>`);
			});
		});
		$$renderer.push(`<div class="page">`);
		$$renderer.push("<!--[0-->");
		LoadingState($$renderer, { label: "Loading run…" });
		$$renderer.push(`<!--]--></div>`);
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map