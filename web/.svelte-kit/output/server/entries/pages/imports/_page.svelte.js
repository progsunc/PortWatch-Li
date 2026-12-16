import { c as attr, d as escape_html, i as head, l as clsx, o as stringify, r as ensure_array_like, t as attr_class, u as run } from "../../../chunks/server.js";
import { a as formatIssue, c as metadataWarnings, i as formatDateTime, l as slugify, n as LoadingState, o as formatNumber, r as formatBytes, s as metadataFields, t as ErrorPanel } from "../../../chunks/ErrorPanel.js";
import { t as StatusBadge } from "../../../chunks/StatusBadge.js";
import "../../../chunks/index-server.js";
// src/lib/api.ts
var ApiError = class extends Error {
	status;
	code;
	issues;
	body;
	constructor(status, code, message, issues = [], body = null) {
		super(message);
		this.name = "ApiError";
		this.status = status;
		this.code = code;
		this.issues = issues;
		this.body = body;
	}
};
async function parseResponse(response) {
	const text = await response.text();
	let body = null;
	if (text.length > 0) try {
		body = JSON.parse(text);
	} catch {
		body = text;
	}
	if (!response.ok) {
		const errorBody = body;
		const error = errorBody && typeof errorBody === "object" ? errorBody.error : null;
		const message = error && typeof error.message === "string" ? error.message : `Request failed with status ${response.status}`;
		throw new ApiError(response.status, error && typeof error.code === "string" ? error.code : "request_failed", message, Array.isArray(error?.issues) ? error.issues : [], body);
	}
	return body;
}
async function apiGet(path, signal) {
	return parseResponse(await fetch(path, {
		method: "GET",
		headers: { Accept: "application/json" },
		signal
	}));
}
function describeError(error) {
	if (error instanceof ApiError) return error.message;
	if (error instanceof Error) return error.message;
	return "Unexpected error";
}
// src/lib/importForm.ts
function text(value) {
	if (value === null || value === void 0) return "";
	return String(value);
}
function firstField(fields, keys) {
	const lower = /* @__PURE__ */ new Map();
	for (const [key, value] of Object.entries(fields)) lower.set(key.toLowerCase(), value);
	for (const key of keys) {
		const value = lower.get(key.toLowerCase());
		if (value !== void 0 && value.trim() !== "") return value.trim();
	}
	return "";
}
function initialImportForm(record) {
	const prefill = record.prefill;
	const fields = metadataFields(record.metadata);
	const gameTitle = firstField(fields, [
		"game_title",
		"game",
		"title"
	]);
	const gameSlug = firstField(fields, ["game_slug"]) || (gameTitle ? slugify(gameTitle) : "");
	const portName = firstField(fields, [
		"port_name",
		"port",
		"port_title"
	]);
	return {
		gameId: "",
		gameSlug,
		gameTitle,
		portId: "",
		portSlug: firstField(fields, ["port_slug"]) || (portName ? slugify(portName) : ""),
		portName,
		buildId: "",
		buildVersion: firstField(fields, [
			"build_version",
			"version",
			"build"
		]),
		buildCommit: firstField(fields, [
			"build_commit",
			"commit",
			"commit_ref"
		]),
		buildDate: firstField(fields, [
			"build_date",
			"built_on",
			"date"
		]),
		gpu: text(prefill?.gpu),
		cpu: text(prefill?.cpu),
		driver: text(prefill?.driver),
		mesa: text(prefill?.mesa),
		kernel: text(prefill?.kernel),
		runtime: text(prefill?.runtime),
		resolutionWidth: text(prefill?.resolution?.width),
		resolutionHeight: text(prefill?.resolution?.height),
		graphicsPreset: text(prefill?.graphics_preset),
		upscaler: text(prefill?.upscaler),
		frameGeneration: text(prefill?.frame_generation),
		rayTracing: text(prefill?.ray_tracing),
		scene: text(prefill?.scene),
		targetFps: text(prefill?.target_fps),
		testerNotes: text(prefill?.tester_notes),
		crashes: "",
		hangs: "",
		artifactEvents: "",
		fidelity: "",
		reason: "",
		source: ""
	};
}
// src/lib/components/ImportCompletionForm.svelte
function ImportCompletionForm($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let { record, oncompleted } = $$props;
		let form = run(() => initialImportForm(record));
		let submitting = false;
		let fieldErrors = {};
		function fieldErrorsFor(path) {
			return fieldErrors[path] ?? [];
		}
		function fieldClass(path) {
			return fieldErrorsFor(path).length > 0 ? "field has-error" : "field";
		}
		$$renderer.push(`<form class="stack" novalidate="">`);
		$$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> <div class="form-section"><div class="form-section-title">Game</div> <div class="form-grid-3"><div${attr_class(clsx(fieldClass("/game/id")))}><label${attr("for", `game-id-${stringify(record.id)}`)}>Existing game ID (optional)</label> <input${attr("id", `game-id-${stringify(record.id)}`)} type="text" inputmode="numeric" placeholder="leave blank to create or match by slug"${attr("value", form.gameId)}/> <!--[-->`);
		const each_array = ensure_array_like(fieldErrorsFor("/game/id"));
		for (let index = 0, $$length = each_array.length; index < $$length; index++) {
			let message = each_array[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/game/slug")))}><label${attr("for", `game-slug-${stringify(record.id)}`)}>Game slug</label> <input${attr("id", `game-slug-${stringify(record.id)}`)} type="text" placeholder="test-game-slug"${attr("value", form.gameSlug)}/> <!--[-->`);
		const each_array_1 = ensure_array_like(fieldErrorsFor("/game/slug"));
		for (let index = 0, $$length = each_array_1.length; index < $$length; index++) {
			let message = each_array_1[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/game/title")))}><label${attr("for", `game-title-${stringify(record.id)}`)}>Game title</label> <input${attr("id", `game-title-${stringify(record.id)}`)} type="text" placeholder="TEST game title"${attr("value", form.gameTitle)}/> <!--[-->`);
		const each_array_2 = ensure_array_like(fieldErrorsFor("/game/title"));
		for (let index = 0, $$length = each_array_2.length; index < $$length; index++) {
			let message = each_array_2[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div></div> <!--[-->`);
		const each_array_3 = ensure_array_like(fieldErrorsFor("/game"));
		for (let index = 0, $$length = each_array_3.length; index < $$length; index++) {
			let message = each_array_3[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--> <div class="field-hint">If an existing ID is provided, slug and title are ignored. Otherwise an existing game with the slug is reused.</div></div> <div class="form-section"><div class="form-section-title">Port</div> <div class="form-grid-3"><div${attr_class(clsx(fieldClass("/port/id")))}><label${attr("for", `port-id-${stringify(record.id)}`)}>Existing port ID (optional)</label> <input${attr("id", `port-id-${stringify(record.id)}`)} type="text" inputmode="numeric" placeholder="leave blank to create or match by slug"${attr("value", form.portId)}/> <!--[-->`);
		const each_array_4 = ensure_array_like(fieldErrorsFor("/port/id"));
		for (let index = 0, $$length = each_array_4.length; index < $$length; index++) {
			let message = each_array_4[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/port/slug")))}><label${attr("for", `port-slug-${stringify(record.id)}`)}>Port slug</label> <input${attr("id", `port-slug-${stringify(record.id)}`)} type="text" placeholder="test-port-slug"${attr("value", form.portSlug)}/> <!--[-->`);
		const each_array_5 = ensure_array_like(fieldErrorsFor("/port/slug"));
		for (let index = 0, $$length = each_array_5.length; index < $$length; index++) {
			let message = each_array_5[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/port/name")))}><label${attr("for", `port-name-${stringify(record.id)}`)}>Port name</label> <input${attr("id", `port-name-${stringify(record.id)}`)} type="text" placeholder="TEST port name"${attr("value", form.portName)}/> <!--[-->`);
		const each_array_6 = ensure_array_like(fieldErrorsFor("/port/name"));
		for (let index = 0, $$length = each_array_6.length; index < $$length; index++) {
			let message = each_array_6[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div></div> <!--[-->`);
		const each_array_7 = ensure_array_like(fieldErrorsFor("/port"));
		for (let index = 0, $$length = each_array_7.length; index < $$length; index++) {
			let message = each_array_7[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div class="form-section"><div class="form-section-title">Build</div> <div class="form-grid-3"><div${attr_class(clsx(fieldClass("/build/id")))}><label${attr("for", `build-id-${stringify(record.id)}`)}>Existing build ID (optional)</label> <input${attr("id", `build-id-${stringify(record.id)}`)} type="text" inputmode="numeric" placeholder="leave blank to create snapshot"${attr("value", form.buildId)}/> <!--[-->`);
		const each_array_8 = ensure_array_like(fieldErrorsFor("/build/id"));
		for (let index = 0, $$length = each_array_8.length; index < $$length; index++) {
			let message = each_array_8[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/build/version")))}><label${attr("for", `build-version-${stringify(record.id)}`)}>Build version</label> <input${attr("id", `build-version-${stringify(record.id)}`)} type="text" placeholder="TEST-build-001"${attr("value", form.buildVersion)}/> <!--[-->`);
		const each_array_9 = ensure_array_like(fieldErrorsFor("/build/version"));
		for (let index = 0, $$length = each_array_9.length; index < $$length; index++) {
			let message = each_array_9[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/build/date")))}><label${attr("for", `build-date-${stringify(record.id)}`)}>Built on (YYYY-MM-DD)</label> <input${attr("id", `build-date-${stringify(record.id)}`)} type="text" placeholder="2026-01-01"${attr("value", form.buildDate)}/> <!--[-->`);
		const each_array_10 = ensure_array_like(fieldErrorsFor("/build/date"));
		for (let index = 0, $$length = each_array_10.length; index < $$length; index++) {
			let message = each_array_10[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/build/commit")))}><label${attr("for", `build-commit-${stringify(record.id)}`)}>Commit (optional)</label> <input${attr("id", `build-commit-${stringify(record.id)}`)} type="text" placeholder="deadbeef"${attr("value", form.buildCommit)}/> <!--[-->`);
		const each_array_11 = ensure_array_like(fieldErrorsFor("/build/commit"));
		for (let index = 0, $$length = each_array_11.length; index < $$length; index++) {
			let message = each_array_11[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div></div> <!--[-->`);
		const each_array_12 = ensure_array_like(fieldErrorsFor("/build"));
		for (let index = 0, $$length = each_array_12.length; index < $$length; index++) {
			let message = each_array_12[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div class="form-section"><div class="form-section-title">Run metadata (prefilled from parser metadata when available)</div> <div class="form-grid-3"><div${attr_class(clsx(fieldClass("/run/gpu")))}><label${attr("for", `run-gpu-${stringify(record.id)}`)}>GPU</label> <input${attr("id", `run-gpu-${stringify(record.id)}`)} type="text"${attr("value", form.gpu)}/> <!--[-->`);
		const each_array_13 = ensure_array_like(fieldErrorsFor("/run/gpu"));
		for (let index = 0, $$length = each_array_13.length; index < $$length; index++) {
			let message = each_array_13[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/cpu")))}><label${attr("for", `run-cpu-${stringify(record.id)}`)}>CPU</label> <input${attr("id", `run-cpu-${stringify(record.id)}`)} type="text"${attr("value", form.cpu)}/> <!--[-->`);
		const each_array_14 = ensure_array_like(fieldErrorsFor("/run/cpu"));
		for (let index = 0, $$length = each_array_14.length; index < $$length; index++) {
			let message = each_array_14[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/driver")))}><label${attr("for", `run-driver-${stringify(record.id)}`)}>Driver</label> <input${attr("id", `run-driver-${stringify(record.id)}`)} type="text"${attr("value", form.driver)}/> <!--[-->`);
		const each_array_15 = ensure_array_like(fieldErrorsFor("/run/driver"));
		for (let index = 0, $$length = each_array_15.length; index < $$length; index++) {
			let message = each_array_15[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/mesa")))}><label${attr("for", `run-mesa-${stringify(record.id)}`)}>Mesa</label> <input${attr("id", `run-mesa-${stringify(record.id)}`)} type="text"${attr("value", form.mesa)}/> <!--[-->`);
		const each_array_16 = ensure_array_like(fieldErrorsFor("/run/mesa"));
		for (let index = 0, $$length = each_array_16.length; index < $$length; index++) {
			let message = each_array_16[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/kernel")))}><label${attr("for", `run-kernel-${stringify(record.id)}`)}>Kernel</label> <input${attr("id", `run-kernel-${stringify(record.id)}`)} type="text"${attr("value", form.kernel)}/> <!--[-->`);
		const each_array_17 = ensure_array_like(fieldErrorsFor("/run/kernel"));
		for (let index = 0, $$length = each_array_17.length; index < $$length; index++) {
			let message = each_array_17[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/runtime")))}><label${attr("for", `run-runtime-${stringify(record.id)}`)}>Runtime</label> <input${attr("id", `run-runtime-${stringify(record.id)}`)} type="text"${attr("value", form.runtime)}/> <!--[-->`);
		const each_array_18 = ensure_array_like(fieldErrorsFor("/run/runtime"));
		for (let index = 0, $$length = each_array_18.length; index < $$length; index++) {
			let message = each_array_18[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/resolution")))}><span class="field-label">Resolution (width × height)</span> <div class="row" style="gap:0.35rem; flex-wrap:nowrap"><input aria-label="Resolution width" type="text" inputmode="numeric" placeholder="width"${attr("value", form.resolutionWidth)}/> <input aria-label="Resolution height" type="text" inputmode="numeric" placeholder="height"${attr("value", form.resolutionHeight)}/></div> <!--[-->`);
		const each_array_19 = ensure_array_like(fieldErrorsFor("/run/resolution"));
		for (let index = 0, $$length = each_array_19.length; index < $$length; index++) {
			let message = each_array_19[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/graphics_preset")))}><label${attr("for", `run-preset-${stringify(record.id)}`)}>Graphics preset</label> <input${attr("id", `run-preset-${stringify(record.id)}`)} type="text"${attr("value", form.graphicsPreset)}/> <!--[-->`);
		const each_array_20 = ensure_array_like(fieldErrorsFor("/run/graphics_preset"));
		for (let index = 0, $$length = each_array_20.length; index < $$length; index++) {
			let message = each_array_20[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/upscaler")))}><label${attr("for", `run-upscaler-${stringify(record.id)}`)}>Upscaler</label> <input${attr("id", `run-upscaler-${stringify(record.id)}`)} type="text"${attr("value", form.upscaler)}/> <!--[-->`);
		const each_array_21 = ensure_array_like(fieldErrorsFor("/run/upscaler"));
		for (let index = 0, $$length = each_array_21.length; index < $$length; index++) {
			let message = each_array_21[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/frame_generation")))}><label${attr("for", `run-framegen-${stringify(record.id)}`)}>Frame generation</label> <input${attr("id", `run-framegen-${stringify(record.id)}`)} type="text"${attr("value", form.frameGeneration)}/> <!--[-->`);
		const each_array_22 = ensure_array_like(fieldErrorsFor("/run/frame_generation"));
		for (let index = 0, $$length = each_array_22.length; index < $$length; index++) {
			let message = each_array_22[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/ray_tracing")))}><label${attr("for", `run-rt-${stringify(record.id)}`)}>Ray tracing</label> <input${attr("id", `run-rt-${stringify(record.id)}`)} type="text"${attr("value", form.rayTracing)}/> <!--[-->`);
		const each_array_23 = ensure_array_like(fieldErrorsFor("/run/ray_tracing"));
		for (let index = 0, $$length = each_array_23.length; index < $$length; index++) {
			let message = each_array_23[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/scene")))}><label${attr("for", `run-scene-${stringify(record.id)}`)}>Scene</label> <input${attr("id", `run-scene-${stringify(record.id)}`)} type="text"${attr("value", form.scene)}/> <!--[-->`);
		const each_array_24 = ensure_array_like(fieldErrorsFor("/run/scene"));
		for (let index = 0, $$length = each_array_24.length; index < $$length; index++) {
			let message = each_array_24[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/run/target_fps")))}><label${attr("for", `run-target-${stringify(record.id)}`)}>Target FPS</label> <input${attr("id", `run-target-${stringify(record.id)}`)} type="text" inputmode="decimal"${attr("value", form.targetFps)}/> <!--[-->`);
		const each_array_25 = ensure_array_like(fieldErrorsFor("/run/target_fps"));
		for (let index = 0, $$length = each_array_25.length; index < $$length; index++) {
			let message = each_array_25[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div class="field span-all"><label${attr("for", `run-notes-${stringify(record.id)}`)}>Tester notes (read-only after import)</label> <textarea${attr("id", `run-notes-${stringify(record.id)}`)}>`);
		const $$body = escape_html(form.testerNotes);
		if ($$body) $$renderer.push(`${$$body}`);
		$$renderer.push(`</textarea></div></div> <!--[-->`);
		const each_array_26 = ensure_array_like(fieldErrorsFor("/run"));
		for (let index = 0, $$length = each_array_26.length; index < $$length; index++) {
			let message = each_array_26[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div class="form-section"><div class="form-section-title">Tester ratings</div> <div class="form-grid-3"><div${attr_class(clsx(fieldClass("/ratings/crashes")))}><label${attr("for", `rating-crashes-${stringify(record.id)}`)}>Crashes</label> <input${attr("id", `rating-crashes-${stringify(record.id)}`)} type="text" inputmode="numeric" placeholder="leave blank if unrated"${attr("value", form.crashes)}/> <!--[-->`);
		const each_array_27 = ensure_array_like(fieldErrorsFor("/ratings/crashes"));
		for (let index = 0, $$length = each_array_27.length; index < $$length; index++) {
			let message = each_array_27[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/ratings/hangs")))}><label${attr("for", `rating-hangs-${stringify(record.id)}`)}>Hangs</label> <input${attr("id", `rating-hangs-${stringify(record.id)}`)} type="text" inputmode="numeric" placeholder="leave blank if unrated"${attr("value", form.hangs)}/> <!--[-->`);
		const each_array_28 = ensure_array_like(fieldErrorsFor("/ratings/hangs"));
		for (let index = 0, $$length = each_array_28.length; index < $$length; index++) {
			let message = each_array_28[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/ratings/artifact_events")))}><label${attr("for", `rating-artifacts-${stringify(record.id)}`)}>Artifact events</label> <input${attr("id", `rating-artifacts-${stringify(record.id)}`)} type="text" inputmode="numeric" placeholder="leave blank if unrated"${attr("value", form.artifactEvents)}/> <!--[-->`);
		const each_array_29 = ensure_array_like(fieldErrorsFor("/ratings/artifact_events"));
		for (let index = 0, $$length = each_array_29.length; index < $$length; index++) {
			let message = each_array_29[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/ratings/fidelity")))}><label${attr("for", `rating-fidelity-${stringify(record.id)}`)}>Graphics fidelity (1–5)</label> <input${attr("id", `rating-fidelity-${stringify(record.id)}`)} type="text" inputmode="numeric" placeholder="1–5 or blank"${attr("value", form.fidelity)}/> <!--[-->`);
		const each_array_30 = ensure_array_like(fieldErrorsFor("/ratings/fidelity"));
		for (let index = 0, $$length = each_array_30.length; index < $$length; index++) {
			let message = each_array_30[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div></div> <div class="field-hint">Crashes, hangs and artifact events must be recorded together. Leave all rating fields blank to omit the stability and fidelity leaves.</div></div> <div class="form-section"><div class="form-section-title">Revision reason</div> <div${attr_class(clsx(fieldClass("/reason")))}><label${attr("for", `reason-${stringify(record.id)}`)}>Reason (required)</label> <textarea${attr("id", `reason-${stringify(record.id)}`)} placeholder="Explain why this run is being recorded or what changed">`);
		const $$body_1 = escape_html(form.reason);
		if ($$body_1) $$renderer.push(`${$$body_1}`);
		$$renderer.push(`</textarea> <!--[-->`);
		const each_array_31 = ensure_array_like(fieldErrorsFor("/reason"));
		for (let index = 0, $$length = each_array_31.length; index < $$length; index++) {
			let message = each_array_31[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div> <div${attr_class(clsx(fieldClass("/source")))}><label${attr("for", `source-${stringify(record.id)}`)}>Source (optional)</label> <input${attr("id", `source-${stringify(record.id)}`)} type="text" placeholder="web"${attr("value", form.source)}/> <!--[-->`);
		const each_array_32 = ensure_array_like(fieldErrorsFor("/source"));
		for (let index = 0, $$length = each_array_32.length; index < $$length; index++) {
			let message = each_array_32[index];
			$$renderer.push(`<div class="field-error">${escape_html(message)}</div>`);
		}
		$$renderer.push(`<!--]--></div></div> <div class="row"><button type="submit" class="btn-primary"${attr("disabled", submitting, true)}>${escape_html("Complete import")}</button> <span class="tiny faint">POST /api/imports/${escape_html(record.id)}/complete · field errors come from the validation response</span></div></form>`);
	});
}
// src/routes/imports/+page.svelte
function _page($$renderer, $$props) {
	$$renderer.component(($$renderer) => {
		let imports = null;
		let loading = true;
		let loadError = null;
		let uploading = false;
		let dragging = false;
		let feedback = [];
		let openIds = {};
		let completedNotice = null;
		async function loadImports() {
			try {
				const response = await apiGet("/api/imports");
				imports = response;
				const nextOpen = { ...openIds };
				for (const staged of response.staged) if (nextOpen[staged.id] === void 0) nextOpen[staged.id] = true;
				openIds = nextOpen;
				loadError = null;
			} catch (caught) {
				loadError = describeError(caught);
			} finally {
				loading = false;
			}
		}
		function onCompleted(importId, runId) {
			completedNotice = runId ? `Import #${importId} completed as run #${runId}.` : `Import #${importId} completed.`;
			loadImports();
		}
		function recordFields(record) {
			return metadataFields(record.metadata);
		}
		function recordWarnings(record) {
			return metadataWarnings(record.metadata);
		}
		head("159uxl", $$renderer, ($$renderer) => {
			$$renderer.title(($$renderer) => {
				$$renderer.push(`<title>Imports · PortWatch</title>`);
			});
		});
		$$renderer.push(`<div class="page"><div class="page-header"><div><h1>Imports</h1> <p class="page-subtitle">Upload raw logs (MangoHud per-frame CSV or BuildWatch JSON). Files are parsed and scored by the server; this page only sends bytes, displays the import log, and fills the completion form from parser metadata.</p></div> <div class="header-actions"><button type="button"${attr("disabled", loading, true)}>Refresh</button></div></div> <section class="card"><div class="card-header"><h2 class="section-title">Upload log</h2> <span class="tiny muted">POST /api/imports?filename=… · raw bytes</span></div> <div class="card-body stack-sm"><div${attr_class("dropzone", void 0, { "dragging": dragging })} role="region" aria-label="File drop zone"><div style="font-weight:600">Drop a log file here</div> <div class="small muted" style="margin-top:0.2rem">CSV or JSON, uploaded unchanged as raw bytes</div> <input id="import-file" type="file" accept=".csv,.log,.txt,.json,text/csv,application/json" multiple=""${attr("disabled", uploading, true)}/> <label for="import-file" class="sr-only">Choose log file(s)</label> `);
		$$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div> <p class="tiny faint" style="margin:0">The filename is sent as the <code>?filename=</code> query parameter. Duplicate uploads are detected by SHA-256 on the server. Rejected files are still recorded in the import log with their parser issues.</p></div></section> `);
		if (completedNotice) $$renderer.push(`<!--[0--><div class="banner banner-good" role="status"><div class="banner-title">Import completed</div> <div class="small">${escape_html(completedNotice)}</div></div>`);
		else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> `);
		if (feedback.length > 0) {
			$$renderer.push(`<!--[0--><div class="stack-sm"><!--[-->`);
			const each_array = ensure_array_like(feedback);
			for (let index = 0, $$length = each_array.length; index < $$length; index++) {
				let item = each_array[index];
				if (item.kind === "rejected") {
					$$renderer.push("<!--[0-->");
					ErrorPanel($$renderer, {
						title: `Rejected: ${stringify(item.filename)}`,
						message: item.message,
						issues: item.issues
					});
				} else if (item.kind === "duplicate") {
					$$renderer.push(`<!--[1--><div class="banner banner-warn" role="status"><div class="banner-title">Duplicate: ${escape_html(item.filename)}</div> <div class="small break">${escape_html(item.message)} `);
					if (item.runId) $$renderer.push(`<!--[0--><a${attr("href", `/runs/${stringify(item.runId)}`)}>open run #${escape_html(item.runId)}</a>`);
					else $$renderer.push("<!--[-1-->");
					$$renderer.push(`<!--]--> `);
					if (item.importId !== void 0 && item.importId !== null) $$renderer.push(`<!--[0--><span>· import #${escape_html(item.importId)}</span>`);
					else $$renderer.push("<!--[-1-->");
					$$renderer.push(`<!--]--></div></div>`);
				} else if (item.kind === "staged") {
					$$renderer.push(`<!--[2--><div class="banner banner-good" role="status"><div class="banner-title">Staged: ${escape_html(item.filename)}</div> <div class="small break">${escape_html(item.message)} `);
					if (item.importId) $$renderer.push(`<!--[0-->Import #${escape_html(item.importId)} is open below.`);
					else $$renderer.push("<!--[-1-->");
					$$renderer.push(`<!--]--></div></div>`);
				} else {
					$$renderer.push("<!--[-1-->");
					ErrorPanel($$renderer, {
						title: `Upload failed: ${stringify(item.filename)}`,
						message: item.message,
						issues: item.issues
					});
				}
				$$renderer.push(`<!--]-->`);
			}
			$$renderer.push(`<!--]--> <div class="row"><button type="button">Dismiss upload messages</button></div></div>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--> `);
		if (loading) {
			$$renderer.push("<!--[0-->");
			LoadingState($$renderer, { label: "Loading imports…" });
		} else if (loadError) {
			$$renderer.push("<!--[1-->");
			ErrorPanel($$renderer, {
				title: "Imports could not be loaded",
				message: loadError
			});
		} else if (imports) {
			$$renderer.push(`<!--[2--><section class="stack"><div class="row-between"><h2 class="section-title">Staged imports · awaiting_details</h2> <span class="tag tag-warn">${escape_html(formatNumber(imports.staged.length, 0))} staged</span></div> `);
			if (imports.staged.length === 0) $$renderer.push(`<!--[0--><div class="empty">No staged imports. Upload a log above to start a completion form.</div>`);
			else {
				$$renderer.push(`<!--[-1--><!--[-->`);
				const each_array_1 = ensure_array_like(imports.staged);
				for (let $$index_3 = 0, $$length = each_array_1.length; $$index_3 < $$length; $$index_3++) {
					let staged = each_array_1[$$index_3];
					const fields = recordFields(staged);
					const warnings = recordWarnings(staged);
					$$renderer.push(`<article class="card"><div class="card-header"><div class="row"><span class="tag tag-strong">import #${escape_html(staged.id)}</span> `);
					StatusBadge($$renderer, { status: staged.status });
					$$renderer.push(`<!----> <span class="small break">${escape_html(staged.filename)}</span></div> <button type="button"${attr("aria-expanded", openIds[staged.id] ?? true)}>${escape_html(openIds[staged.id] ?? true ? "Hide completion form" : "Open completion form")}</button></div> <div class="card-body stack"><dl class="definition-list"><dt>Origin</dt><dd>${escape_html(staged.origin)}</dd> <dt>Parser</dt><dd>${escape_html(staged.parser ?? "—")} · ${escape_html(staged.parser_version ?? "—")}</dd> <dt>Detected format</dt><dd>${escape_html(staged.detected_format ?? "—")}</dd> <dt>Filename</dt><dd class="break">${escape_html(staged.filename)}</dd> <dt>Size</dt><dd>${escape_html(formatBytes(staged.byte_size))}</dd> <dt>SHA-256</dt><dd class="tiny break">${escape_html(staged.sha256 ?? "—")}</dd> <dt>Received</dt><dd>${escape_html(formatDateTime(staged.created_at_ms))}</dd> `);
					if (staged.metrics) $$renderer.push(`<!--[0--><dt>Parsed metrics</dt> <dd>${escape_html(formatNumber(Object.values(staged.metrics).filter((value) => value !== null && typeof value === "object" && "value" in value).length, 0))} tagged metric(s) computed by the server</dd>`);
					else $$renderer.push("<!--[-1-->");
					$$renderer.push(`<!--]--></dl> `);
					if (warnings.length > 0) {
						$$renderer.push(`<!--[0--><div class="banner banner-warn"><div class="banner-title">Parser warnings</div> <ul class="issue-list" style="margin-top:0"><!--[-->`);
						const each_array_2 = ensure_array_like(warnings);
						for (let index = 0, $$length = each_array_2.length; index < $$length; index++) {
							let warning = each_array_2[index];
							$$renderer.push(`<li class="break">${escape_html(warning)}</li>`);
						}
						$$renderer.push(`<!--]--></ul></div>`);
					} else $$renderer.push("<!--[-1-->");
					$$renderer.push(`<!--]--> `);
					if (Object.keys(fields).length > 0) {
						$$renderer.push(`<!--[0--><details><summary class="small muted" style="cursor:pointer">Parser metadata fields (${escape_html(Object.keys(fields).length)}) — used to prefill the form</summary> <dl class="definition-list" style="margin-top:0.5rem"><!--[-->`);
						const each_array_3 = ensure_array_like(Object.entries(fields));
						for (let $$index_2 = 0, $$length = each_array_3.length; $$index_2 < $$length; $$index_2++) {
							let [key, value] = each_array_3[$$index_2];
							$$renderer.push(`<dt>${escape_html(key)}</dt><dd class="break">${escape_html(value)}</dd>`);
						}
						$$renderer.push(`<!--]--></dl></details>`);
					} else $$renderer.push("<!--[-1-->");
					$$renderer.push(`<!--]--> `);
					if (staged.issues.length > 0) {
						$$renderer.push("<!--[0-->");
						ErrorPanel($$renderer, {
							title: "Parser issues",
							issues: staged.issues
						});
					} else $$renderer.push("<!--[-1-->");
					$$renderer.push(`<!--]--> `);
					if (openIds[staged.id] ?? true) {
						$$renderer.push(`<!--[0--><div class="form-section"><div class="form-section-title">Complete import #${escape_html(staged.id)}</div> `);
						ImportCompletionForm($$renderer, {
							record: staged,
							oncompleted: onCompleted
						});
						$$renderer.push(`<!----></div>`);
					} else $$renderer.push("<!--[-1-->");
					$$renderer.push(`<!--]--></div></article>`);
				}
				$$renderer.push(`<!--]-->`);
			}
			$$renderer.push(`<!--]--></section> <section class="card"><div class="card-header"><h2 class="section-title">Import log</h2> <div class="tags"><span class="tag">imported</span> <span class="tag tag-bad">rejected</span> <span class="tag tag-info">duplicate</span> <span class="tag tag-warn">awaiting_details</span></div></div> <div class="card-body">`);
			if (imports.log.length === 0) $$renderer.push(`<!--[0--><div class="empty">No import history recorded yet.</div>`);
			else {
				$$renderer.push(`<!--[-1--><div class="table-wrap"><table class="data-table"><thead><tr><th>Import</th><th>Status</th><th>File</th><th>Parser / format</th><th>Size / hash</th><th>Created</th><th>Completed</th><th>Run</th><th>Issues</th></tr></thead><tbody><!--[-->`);
				const each_array_4 = ensure_array_like(imports.log);
				for (let $$index_5 = 0, $$length = each_array_4.length; $$index_5 < $$length; $$index_5++) {
					let record = each_array_4[$$index_5];
					$$renderer.push(`<tr><td class="numeric">#${escape_html(record.id)}</td><td>`);
					StatusBadge($$renderer, { status: record.status });
					$$renderer.push(`<!----></td><td class="break"><div>${escape_html(record.filename)}</div> <div class="tiny faint">origin: ${escape_html(record.origin)}</div></td><td class="break"><div>${escape_html(record.parser ?? "—")}</div> <div class="tiny faint">${escape_html(record.parser_version ?? "")}${escape_html(record.detected_format ? ` · ${record.detected_format}` : "")}</div></td><td class="small"><div>${escape_html(formatBytes(record.byte_size))}</div> <div class="tiny faint break">${escape_html(record.sha256 ? record.sha256.slice(0, 16) + "…" : "—")}</div></td><td class="small muted">${escape_html(formatDateTime(record.created_at_ms))}</td><td class="small muted">${escape_html(formatDateTime(record.completed_at_ms))}</td><td>`);
					if (record.run_id) $$renderer.push(`<!--[0--><a${attr("href", `/runs/${stringify(record.run_id)}`)}>run #${escape_html(record.run_id)}</a>`);
					else $$renderer.push(`<!--[-1--><span class="faint">—</span>`);
					$$renderer.push(`<!--]--></td><td style="min-width:220px">`);
					if (record.issues.length === 0) $$renderer.push(`<!--[0--><span class="faint">—</span>`);
					else {
						$$renderer.push(`<!--[-1--><ul class="issue-list" style="margin-top:0"><!--[-->`);
						const each_array_5 = ensure_array_like(record.issues);
						for (let index = 0, $$length = each_array_5.length; index < $$length; index++) {
							let issue = each_array_5[index];
							$$renderer.push(`<li class="break">${escape_html(formatIssue(issue))}</li>`);
						}
						$$renderer.push(`<!--]--></ul>`);
					}
					$$renderer.push(`<!--]--></td></tr>`);
				}
				$$renderer.push(`<!--]--></tbody></table></div>`);
			}
			$$renderer.push(`<!--]--></div></section>`);
		} else $$renderer.push("<!--[-1-->");
		$$renderer.push(`<!--]--></div>`);
	});
}
export { _page as default };

//# sourceMappingURL=_page.svelte.js.map