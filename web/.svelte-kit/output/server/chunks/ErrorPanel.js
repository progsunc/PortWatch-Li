import { f as escape_html, r as ensure_array_like } from "./server.js";
// src/lib/format.ts
function formatNumber(value, maxFractionDigits = 2, minFractionDigits = 0) {
	if (value === null || value === void 0 || !Number.isFinite(value)) return "—";
	return new Intl.NumberFormat("en-US", {
		maximumFractionDigits: maxFractionDigits,
		minimumFractionDigits: minFractionDigits
	}).format(value);
}
function formatDateTime(ms) {
	if (ms === null || ms === void 0 || !Number.isFinite(ms)) return "—";
	const date = new Date(ms);
	if (Number.isNaN(date.getTime())) return "—";
	return date.toISOString().replace("T", " ").replace(/\.\d{3}Z$/, " UTC");
}
function formatBytes(value) {
	if (value === null || value === void 0 || !Number.isFinite(value)) return "—";
	if (value < 1024) return `${formatNumber(value, 0)} B`;
	if (value < 1048576) return `${formatNumber(value / 1024, 1)} KiB`;
	return `${formatNumber(value / 1048576, 1)} MiB`;
}
function confidenceLabel(level) {
	if (!level) return "unknown";
	return level.charAt(0).toUpperCase() + level.slice(1);
}
function statusLabel(status) {
	switch (status) {
		case "awaiting_details": return "awaiting_details";
		case "imported": return "imported";
		case "rejected": return "rejected";
		case "duplicate": return "duplicate";
		default: return status ?? "unknown";
	}
}
function formatIssueLocation(issue) {
	const parts = [];
	if (issue.line !== null && issue.line !== void 0) parts.push(`line ${issue.line}`);
	if (issue.column !== null && issue.column !== void 0) parts.push(`column ${issue.column}`);
	if (issue.field) parts.push(issue.field.startsWith("/") ? `pointer ${issue.field}` : `field ${issue.field}`);
	return parts.length > 0 ? parts.join(", ") : "file";
}
function formatIssue(issue) {
	return `${formatIssueLocation(issue)} [${issue.code}]: ${issue.message}`;
}
function metadataFields(metadata) {
	if (!metadata || typeof metadata !== "object") return {};
	const container = metadata;
	const source = container.fields && typeof container.fields === "object" ? container.fields : container;
	const out = {};
	for (const [key, value] of Object.entries(source)) {
		if (value === null || value === void 0) continue;
		if (typeof value === "string" || typeof value === "number" || typeof value === "boolean") out[key] = String(value);
	}
	return out;
}
function metadataWarnings(metadata) {
	if (!metadata || typeof metadata !== "object") return [];
	const warnings = metadata.warnings;
	return Array.isArray(warnings) ? warnings.map((item) => String(item)) : [];
}
function slugify(text) {
	return text.toLowerCase().normalize("NFKD").replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 80);
}
function formatCompareIds(refs) {
	return refs.map((ref) => `${ref.kind}:${String(ref.id).trim()}`).filter((item) => !item.endsWith(":")).join(",");
}
// src/lib/components/LoadingState.svelte
function LoadingState($$renderer, $$props) {
	let { label = "Loading…" } = $$props;
	$$renderer.push(`<div class="card card-body muted small" role="status" aria-live="polite">${escape_html(label)}</div>`);
}
// src/lib/components/ErrorPanel.svelte
function ErrorPanel($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { title = "Request failed", message = "", issues = [] } = $$props;
		$$renderer.push(`<div class="banner banner-bad" role="alert"><div class="banner-title">${escape_html(title)}</div> `);
		if (message) $$renderer.push(`<!--[0--><p class="small break" style="margin:0 0 0.25rem">${escape_html(message)}</p>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> `);
		if (issues.length > 0) {
			$$renderer.push(`<!--[0--><ul class="issue-list"><!--[-->`);
			const each_array = ensure_array_like(issues);
			for (let index = 0, $$length = each_array.length; index < $$length; index++) {
				let issue = each_array[index];
				$$renderer.push(`<li class="break">${escape_html(formatIssue(issue))}</li>`);
			}
			$$renderer.push(`<!--]--></ul>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div>`);
	});
}
export { formatCompareIds as a, formatNumber as c, slugify as d, statusLabel as f, formatBytes as i, metadataFields as l, LoadingState as n, formatDateTime as o, confidenceLabel as r, formatIssue as s, ErrorPanel as t, metadataWarnings as u };

//# sourceMappingURL=ErrorPanel.js.map