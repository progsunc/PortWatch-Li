import { f as escape_html, l as attr, n as derived, r as ensure_array_like } from "../../chunks/server.js";
import { t as page } from "../../chunks/state.js";
// src/routes/+layout.svelte
function _layout($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { children } = $$props;
		const navItems = [
			{
				href: "/",
				label: "Dashboard"
			},
			{
				href: "/games",
				label: "Games"
			},
			{
				href: "/builds",
				label: "Builds"
			},
			{
				href: "/compare",
				label: "Compare"
			},
			{
				href: "/imports",
				label: "Imports"
			},
			{
				href: "/export",
				label: "Export"
			},
			{
				href: "/backup",
				label: "Backup"
			},
			{
				href: "/method",
				label: "Method"
			}
		];
		const pathname = derived(() => page.url.pathname);
		const currentQuery = derived(() => page.url.searchParams.get("q") ?? "");
		function active(href) {
			if (href === "/") return pathname() === "/";
			return pathname() === href || pathname().startsWith(`${href}/`);
		}
		$$renderer.push(`<header class="topbar"><div class="topbar-inner"><a class="brand" href="/"><span class="brand-mark">■</span> PORTWATCH</a> <nav class="nav" aria-label="Primary"><!--[-->`);
		const each_array = ensure_array_like(navItems);
		for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
			let item = each_array[$$index];
			$$renderer.push(`<a${attr("href", item.href)}${attr("aria-current", active(item.href) ? "page" : void 0)}>${escape_html(item.label)}</a>`);
		}
		$$renderer.push(`<!--]--></nav> <form class="topbar-search" action="/search" method="get" role="search"><label class="sr-only" for="global-search">Search PortWatch</label> <input id="global-search" type="search" name="q" placeholder="Search notes, games, builds…"${attr("value", pathname() === "/search" ? currentQuery() : "")} minlength="2" maxlength="200"/> <button type="submit">Search</button></form> <div class="topbar-meta">local · offline · Phase 4</div></div></header> <main class="shell">`);
		children($$renderer);
		$$renderer.push(`<!----></main>`);
	});
}
export { _layout as default };

//# sourceMappingURL=_layout.svelte.js.map