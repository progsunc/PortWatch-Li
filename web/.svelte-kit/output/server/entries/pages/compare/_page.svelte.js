import { c as attr, d as escape_html, i as head, n as derived, o as stringify, r as ensure_array_like } from "../../../chunks/server.js";
import "../../../chunks/navigation.js";
import { t as page } from "../../../chunks/state.js";
import "../../../chunks/ErrorPanel.js";
import "../../../chunks/VerifiedBadge.js";
import "../../../chunks/EvidenceTag.js";
import "../../../chunks/FrametimeChart.js";
// src/routes/compare/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let slotInputs = [{
			kind: "run",
			id: ""
		}, {
			kind: "run",
			id: ""
		}];
		const idsParam = derived(() => page.url.searchParams.get("ids") ?? "");
		derived(() => {
			return [];
		});
		derived(() => {
			return [];
		});
		derived(() => {
			return [];
		});
		head("1ez3k3s", $$renderer, ($$renderer) => {
			$$renderer.title(($$renderer) => {
				$$renderer.push(`<title>Compare · PortWatch</title>`);
			});
		});
		$$renderer.push(`<div class="page"><div class="page-header"><div><h1>Compare</h1> <p class="page-subtitle">Two to four runs or builds. Curves overlay on elapsed time; metric and score deltas are shown only when methods match. Deltas are never computed across different methods.</p></div> <div class="header-actions"><a class="btn" href="/">Dashboard</a></div></div> <section class="card"><div class="card-header"><h2 class="section-title">Slots</h2> <span class="tiny muted">query format: /compare?ids=run:1,build:2</span></div> <div class="card-body stack-sm"><form><div class="stack-sm"><!--[-->`);
		const each_array = ensure_array_like(slotInputs);
		for (let index = 0, $$length = each_array.length; index < $$length; index++) {
			let slot = each_array[index];
			$$renderer.push(`<div class="row" style="align-items:flex-end"><div class="field" style="width:108px"><span class="field-label">Slot ${escape_html(index + 1)}</span> `);
			$$renderer.select({
				value: slot.kind,
				"aria-label": `Slot ${stringify(index + 1)} type`
			}, ($$renderer) => {
				$$renderer.option({ value: "run" }, ($$renderer) => {
					$$renderer.push(`run`);
				});
				$$renderer.option({ value: "build" }, ($$renderer) => {
					$$renderer.push(`build`);
				});
			});
			$$renderer.push(`</div> <div class="field" style="width:130px"><label${attr("for", `compare-slot-${stringify(index)}`)}>ID</label> <input${attr("id", `compare-slot-${stringify(index)}`)} type="number" min="1" step="1" placeholder="1"${attr("value", slot.id)}/></div> <button type="button"${attr("disabled", slotInputs.length <= 2, true)}>Remove</button></div>`);
		}
		$$renderer.push(`<!--]--> <div class="row"><button type="button"${attr("disabled", slotInputs.length >= 4, true)}>Add slot</button> <button type="submit" class="btn-primary">Load comparison</button></div></div></form> `);
		$$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div></section> `);
		if (!idsParam().trim()) $$renderer.push(`<!--[2--><div class="empty">Choose two to four slots above, or open a run/build page and use its compare link.</div>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div>`);
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map