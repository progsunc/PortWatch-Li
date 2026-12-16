import { f as escape_html } from "../../chunks/server.js";
import { t as page } from "../../chunks/state.js";
// src/routes/+error.svelte
function _error($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		$$renderer.push(`<div class="page"><div class="page-header"><div><h1>Page not found</h1> <p class="page-subtitle">The requested route could not be opened.</p></div></div> <div class="banner banner-warn"><div class="banner-title">${escape_html(page.status)} ${escape_html(page.error?.message ?? "Unknown error")}</div> <p class="small"><a href="/">Return to the dashboard</a></p></div></div>`);
	});
}
export { _error as default };

//# sourceMappingURL=_error.svelte.js.map