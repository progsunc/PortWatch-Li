import { f as escape_html, i as head, l as attr, n as derived, o as stringify, r as ensure_array_like } from "../../../../chunks/server.js";
import { t as page } from "../../../../chunks/state.js";
import { n as describeError, t as apiGet } from "../../../../chunks/api.js";
import { a as formatCompareIds, c as formatNumber, n as LoadingState, o as formatDateTime, t as ErrorPanel } from "../../../../chunks/ErrorPanel.js";
import { n as ConfidenceBadge, t as VerifiedBadge } from "../../../../chunks/VerifiedBadge.js";
import { n as NoteList, t as NoteForm } from "../../../../chunks/NoteForm.js";
// src/routes/ports/[id]/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let data = null;
		let loading = true;
		let error = null;
		const portParam = derived(() => page.params.id ?? "");
		async function loadPort(raw) {
			loading = true;
			error = null;
			try {
				const id = Number.parseInt(raw, 10);
				if (!Number.isInteger(id) || id <= 0 || String(id) !== raw) throw new Error("port id must be a positive integer");
				const [buildsResponse, rankingsResponse] = await Promise.all([apiGet("/api/builds"), apiGet("/api/rankings")]);
				const matching = buildsResponse.builds.filter((build) => build.port.id === id);
				const sorted = (await Promise.all(matching.map((build) => apiGet(`/api/builds/${build.id}`)))).sort((left, right) => left.id - right.id);
				const fallbackPort = matching[0]?.port ?? rankingsResponse.ports.find((entry) => entry.port.id === id)?.port;
				const fallbackGame = matching[0]?.game ?? rankingsResponse.ports.find((entry) => entry.port.id === id)?.game;
				if (!fallbackPort || !fallbackGame) throw new Error(`Port #${id} was not found or has no builds yet.`);
				const notes = sorted.flatMap((build) => build.notes.map((note) => ({
					note,
					buildId: build.id,
					buildVersion: build.latest_revision?.version ?? `build #${build.id}`
				})));
				notes.sort((left, right) => left.note.created_at_ms - right.note.created_at_ms || left.note.id - right.note.id);
				data = {
					builds: sorted,
					port: fallbackPort,
					game: fallbackGame,
					notes,
					ranking: rankingsResponse.ports.find((entry) => entry.port.id === id) ?? null
				};
			} catch (caught) {
				error = describeError(caught);
			} finally {
				loading = false;
			}
		}
		async function handleNoteCreated(_note) {
			await loadPort(portParam());
		}
		function buildLabel(build) {
			return `build #${build.id} · ${build.latest_revision?.version ?? "unversioned"}`;
		}
		const noteFormBuilds = derived(() => data ? data.builds.map((build) => ({
			id: build.id,
			label: buildLabel(build)
		})) : []);
		const noteList = derived(() => data ? data.notes.map((entry) => entry.note) : []);
		head("1gd0apr", $$renderer, ($$renderer) => {
			$$renderer.title(($$renderer) => {
				$$renderer.push(`<title>${escape_html(data ? data.port.name : "Port")} · PortWatch</title>`);
			});
		});
		$$renderer.push(`<div class="page">`);
		if (loading) {
			$$renderer.push("<!--[0-->");
			LoadingState($$renderer, { label: "Loading port…" });
		} else if (error) {
			$$renderer.push(`<!--[1--><div class="page-header"><div><h1>Port</h1></div> <div class="header-actions"><a class="btn" href="/games">All games</a></div></div> `);
			ErrorPanel($$renderer, {
				title: "Port could not be loaded",
				message: error
			});
			$$renderer.push(`<!---->`);
		} else if (data) {
			$$renderer.push(`<!--[2--><div class="page-header"><div><h1>${escape_html(data.port.name)}</h1> <p class="page-subtitle">${escape_html(data.game.title)} <span class="faint">(${escape_html(data.game.slug)})</span> · port slug ${escape_html(data.port.slug)} · port #${escape_html(data.port.id)}</p></div> <div class="header-actions"><a class="btn" href="/games">All games</a> `);
			if (data.builds.length >= 2) $$renderer.push(`<!--[0--><a class="btn"${attr("href", `/compare?ids=${stringify(encodeURIComponent(formatCompareIds(data.builds.slice(0, 4).map((build) => ({
				kind: "build",
				id: build.id
			})))))}`)}>Compare builds</a>`);
			else $$renderer.push(`<!--[-1--><a class="btn" href="/compare">Compare</a>`);
			$$renderer.push(`<!--]--> <a class="btn btn-primary" href="/imports">Import log</a></div></div> <section class="card"><div class="card-header"><h2 class="section-title">Measured build ranking</h2> <span class="tiny muted">same method · identical present leaf set · ranked by composite score</span></div> <div class="card-body stack">`);
			if (data.ranking && data.ranking.measured_groups.length > 0) {
				$$renderer.push(`<!--[0--><!--[-->`);
				const each_array = ensure_array_like(data.ranking.measured_groups);
				for (let groupIndex = 0, $$length = each_array.length; groupIndex < $$length; groupIndex++) {
					let group = each_array[groupIndex];
					$$renderer.push(`<div class="stack-sm"><div class="small muted">Group ${escape_html(groupIndex + 1)} · method <span class="tag">${escape_html(group.method)}</span> · present leaves:
								${escape_html(group.present_leaves.join(", ") || "none")}</div> <div class="table-wrap"><table class="data-table"><thead><tr><th class="numeric">Rank</th><th>Build</th><th class="numeric">Composite</th><th>Confidence</th><th>Verified</th><th>Run</th></tr></thead><tbody><!--[-->`);
					const each_array_1 = ensure_array_like(group.builds);
					for (let $$index = 0, $$length = each_array_1.length; $$index < $$length; $$index++) {
						let entry = each_array_1[$$index];
						$$renderer.push(`<tr><td class="numeric">${escape_html(entry.rank)}</td><td><a${attr("href", `/builds/${stringify(entry.build_id)}`)}>build #${escape_html(entry.build_id)}</a> <div class="small">${escape_html(entry.version ?? "—")}</div></td><td class="numeric">${escape_html(formatNumber(entry.composite_score, 2))}</td><td>`);
						ConfidenceBadge($$renderer, { level: entry.confidence });
						$$renderer.push(`<!----></td><td>`);
						VerifiedBadge($$renderer, { verified: entry.verified });
						$$renderer.push(`<!----></td><td><a${attr("href", `/runs/${stringify(entry.run_id)}`)}>run #${escape_html(entry.run_id)}</a></td></tr>`);
					}
					$$renderer.push(`<!--]--></tbody></table></div></div>`);
				}
				$$renderer.push(`<!--]-->`);
			} else $$renderer.push(`<!--[-1--><div class="empty">No measured builds are available to rank for this port.</div>`);
			$$renderer.push(`<!--]--></div></section> `);
			if (data.ranking && (data.ranking.reported_only_groups.length > 0 || data.ranking.other_groups.length > 0)) {
				$$renderer.push(`<!--[0--><section class="card"><div class="card-header"><h2 class="section-title">BuildWatch-reported-only builds (shown separately)</h2> <span class="tag tag-faint">never ranked above measured builds</span></div> <div class="card-body stack"><!--[-->`);
				const each_array_2 = ensure_array_like(data.ranking.reported_only_groups);
				for (let groupIndex = 0, $$length = each_array_2.length; groupIndex < $$length; groupIndex++) {
					let group = each_array_2[groupIndex];
					$$renderer.push(`<div class="stack-sm"><div class="small muted">Reported group ${escape_html(groupIndex + 1)} · method <span class="tag">${escape_html(group.method)}</span> · present leaves:
								${escape_html(group.present_leaves.join(", ") || "none")}</div> <div class="table-wrap"><table class="data-table"><thead><tr><th class="numeric">Rank</th><th>Build</th><th class="numeric">Reported composite</th><th>Confidence</th><th>Verified</th><th>Run</th></tr></thead><tbody><!--[-->`);
					const each_array_3 = ensure_array_like(group.builds);
					for (let $$index_2 = 0, $$length = each_array_3.length; $$index_2 < $$length; $$index_2++) {
						let entry = each_array_3[$$index_2];
						$$renderer.push(`<tr><td class="numeric">${escape_html(entry.rank)}</td><td><a${attr("href", `/builds/${stringify(entry.build_id)}`)}>build #${escape_html(entry.build_id)}</a> <div class="small">${escape_html(entry.version ?? "—")}</div></td><td class="numeric">${escape_html(formatNumber(entry.composite_score, 2))}</td><td>`);
						ConfidenceBadge($$renderer, { level: entry.confidence });
						$$renderer.push(`<!----></td><td>`);
						VerifiedBadge($$renderer, { verified: entry.verified });
						$$renderer.push(`<!----></td><td><a${attr("href", `/runs/${stringify(entry.run_id)}`)}>run #${escape_html(entry.run_id)}</a></td></tr>`);
					}
					$$renderer.push(`<!--]--></tbody></table></div></div>`);
				}
				$$renderer.push(`<!--]--> <!--[-->`);
				const each_array_4 = ensure_array_like(data.ranking.other_groups);
				for (let groupIndex = 0, $$length = each_array_4.length; groupIndex < $$length; groupIndex++) {
					let group = each_array_4[groupIndex];
					$$renderer.push(`<div class="stack-sm"><div class="small muted">Other group ${escape_html(groupIndex + 1)} · method <span class="tag">${escape_html(group.method)}</span></div> <div class="table-wrap"><table class="data-table"><thead><tr><th class="numeric">Rank</th><th>Build</th><th class="numeric">Composite</th><th>Confidence</th><th>Run</th></tr></thead><tbody><!--[-->`);
					const each_array_5 = ensure_array_like(group.builds);
					for (let $$index_4 = 0, $$length = each_array_5.length; $$index_4 < $$length; $$index_4++) {
						let entry = each_array_5[$$index_4];
						$$renderer.push(`<tr><td class="numeric">${escape_html(entry.rank)}</td><td><a${attr("href", `/builds/${stringify(entry.build_id)}`)}>build #${escape_html(entry.build_id)}</a></td><td class="numeric">${escape_html(formatNumber(entry.composite_score, 2))}</td><td>`);
						ConfidenceBadge($$renderer, { level: entry.confidence });
						$$renderer.push(`<!----></td><td><a${attr("href", `/runs/${stringify(entry.run_id)}`)}>run #${escape_html(entry.run_id)}</a></td></tr>`);
					}
					$$renderer.push(`<!--]--></tbody></table></div></div>`);
				}
				$$renderer.push(`<!--]--></div></section>`);
			} else $$renderer.push("<!--[-1-->");
			$$renderer.push(`<!--]--> <section class="card"><div class="card-header"><h2 class="section-title">All builds on this port</h2> <span class="tiny muted">${escape_html(formatNumber(data.builds.length, 0))} build(s)</span></div> <div class="card-body"><div class="table-wrap"><table class="data-table"><thead><tr><th>Build</th><th>Verified</th><th class="numeric">Runs</th><th class="numeric">Revisions</th><th>Created</th></tr></thead><tbody><!--[-->`);
			const each_array_6 = ensure_array_like(data.builds);
			for (let $$index_6 = 0, $$length = each_array_6.length; $$index_6 < $$length; $$index_6++) {
				let build = each_array_6[$$index_6];
				$$renderer.push(`<tr><td><a${attr("href", `/builds/${stringify(build.id)}`)}>build #${escape_html(build.id)}</a> <div class="small">${escape_html(build.latest_revision?.version ?? "—")}</div> `);
				if (build.latest_revision?.commit) $$renderer.push(`<!--[0--><div class="tiny faint">${escape_html(build.latest_revision.commit)}</div>`);
				else $$renderer.push("<!--[-1-->");
				$$renderer.push(`<!--]--></td><td>`);
				VerifiedBadge($$renderer, { verified: build.verified });
				$$renderer.push(`<!----></td><td class="numeric">${escape_html(formatNumber(build.run_count, 0))}</td><td class="numeric">${escape_html(formatNumber(build.revision_count, 0))}</td><td class="small muted">${escape_html(formatDateTime(build.created_at_ms))}</td></tr>`);
			}
			$$renderer.push(`<!--]--></tbody></table></div></div></section> <section class="card"><div class="card-header"><h2 class="section-title">Notes (append-only)</h2> <span class="tag tag-faint">append-only · no edit/delete</span></div> <div class="card-body stack">`);
			NoteList($$renderer, {
				notes: noteList(),
				emptyMessage: "No notes recorded for builds of this port."
			});
			$$renderer.push(`<!----> <div class="banner"><div class="banner-title">Add note to a build of ${escape_html(data.port.name)}</div> <p class="tiny muted" style="margin:0.2rem 0 0.6rem">Choose which build of this port the note belongs to. Notes are append-only and rendered server-side.</p> `);
			NoteForm($$renderer, {
				builds: noteFormBuilds(),
				onCreated: handleNoteCreated
			});
			$$renderer.push(`<!----></div></div></section>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div>`);
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map