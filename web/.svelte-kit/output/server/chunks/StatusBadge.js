import { f as escape_html, n as derived, t as attr_class } from "./server.js";
import { f as statusLabel } from "./ErrorPanel.js";
// src/lib/components/StatusBadge.svelte
function StatusBadge($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { status } = $$props;
		const tone = derived(() => status === "imported" ? "tag-good" : status === "rejected" ? "tag-bad" : status === "awaiting_details" ? "tag-warn" : status === "duplicate" ? "tag-info" : "tag-faint");
		$$renderer.push(`<span${attr_class(`tag ${tone()}`)} title="Import status">${escape_html(statusLabel(status))}</span>`);
	});
}
export { StatusBadge as t };

//# sourceMappingURL=StatusBadge.js.map