import { f as escape_html, n as derived, t as attr_class } from "./server.js";
import { r as confidenceLabel } from "./ErrorPanel.js";
// src/lib/components/ConfidenceBadge.svelte
function ConfidenceBadge($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { level } = $$props;
		const tone = derived(() => level === "high" ? "tag-good" : level === "medium" ? "tag-warn" : "tag-bad");
		$$renderer.push(`<span${attr_class(`tag ${tone()}`)} title="Confidence level">${escape_html(confidenceLabel(level))} confidence</span>`);
	});
}
// src/lib/components/VerifiedBadge.svelte
function VerifiedBadge($$renderer, $$props) {
	let { verified } = $$props;
	if (verified) $$renderer.push(`<!--[0--><span class="tag tag-good" title="Verified build">verified</span>`);
	else $$renderer.push(`<!--[-1--><span class="tag tag-warn" title="Not verified">not verified</span>`);
	$$renderer.push(`<!--]-->`);
}
export { ConfidenceBadge as n, VerifiedBadge as t };

//# sourceMappingURL=VerifiedBadge.js.map