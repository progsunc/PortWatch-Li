<script lang="ts">
	import { untrack } from 'svelte';
	import { apiPost, ApiError, describeError } from '#lib/api';
	import type { ImportRecord, Issue } from '#lib/types';
	import {
		buildCompletionPayload,
		initialImportForm,
		issuesByField,
		type ImportFormState
	} from '#lib/importForm';
	import ErrorPanel from './ErrorPanel.svelte';

	let {
		record,
		oncompleted
	}: {
		record: ImportRecord;
		oncompleted: (importId: number, runId: number | null) => void;
	} = $props();

	let form = $state<ImportFormState>(untrack(() => initialImportForm(record)));
	let submitting = $state(false);
	let submitError = $state<string | null>(null);
	let submitIssues = $state<Issue[]>([]);
	let fieldErrors = $state<Record<string, string[]>>({});

	function clearFieldError(path: string) {
		if (!fieldErrors[path]) return;
		const next = { ...fieldErrors };
		delete next[path];
		fieldErrors = next;
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		submitError = null;
		submitIssues = [];
		const built = buildCompletionPayload(form);
		if (built.issues.length > 0) {
			fieldErrors = issuesByField(built.issues);
			submitIssues = built.issues;
			submitError = 'Fix the highlighted fields before sending the completion form.';
			return;
		}
		fieldErrors = {};
		submitting = true;
		try {
			const response = await apiPost<{ import: ImportRecord; run?: { id: number } }>(
				`/api/imports/${record.id}/complete`,
				built.payload
			);
			oncompleted(record.id, response.run?.id ?? response.import?.run_id ?? null);
		} catch (caught) {
			submitError = describeError(caught);
			if (caught instanceof ApiError) {
				submitIssues = caught.issues;
				fieldErrors = issuesByField(caught.issues);
			}
		} finally {
			submitting = false;
		}
	}

	function fieldErrorsFor(path: string): string[] {
		return fieldErrors[path] ?? [];
	}

	function fieldClass(path: string): string {
		return fieldErrorsFor(path).length > 0 ? 'field has-error' : 'field';
	}
</script>

<form class="stack" onsubmit={submit} novalidate>
	{#if submitError}
		<ErrorPanel title="Completion failed" message={submitError} issues={submitIssues} />
	{/if}

	<div class="form-section">
		<div class="form-section-title">Game</div>
		<div class="form-grid-3">
			<div class={fieldClass('/game/id')}>
				<label for="game-id-{record.id}">Existing game ID (optional)</label>
				<input
					id="game-id-{record.id}"
					type="text"
					inputmode="numeric"
					placeholder="leave blank to create or match by slug"
					bind:value={form.gameId}
					oninput={() => clearFieldError('/game/id')}
				/>
				{#each fieldErrorsFor('/game/id') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
			<div class={fieldClass('/game/slug')}>
				<label for="game-slug-{record.id}">Game slug</label>
				<input
					id="game-slug-{record.id}"
					type="text"
					placeholder="test-game-slug"
					bind:value={form.gameSlug}
					oninput={() => clearFieldError('/game/slug')}
				/>
				{#each fieldErrorsFor('/game/slug') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
			<div class={fieldClass('/game/title')}>
				<label for="game-title-{record.id}">Game title</label>
				<input
					id="game-title-{record.id}"
					type="text"
					placeholder="TEST game title"
					bind:value={form.gameTitle}
					oninput={() => clearFieldError('/game/title')}
				/>
				{#each fieldErrorsFor('/game/title') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
		</div>
		{#each fieldErrorsFor('/game') as message, index (index)}
			<div class="field-error">{message}</div>
		{/each}
		<div class="field-hint">If an existing ID is provided, slug and title are ignored. Otherwise an existing game with the slug is reused.</div>
	</div>

	<div class="form-section">
		<div class="form-section-title">Port</div>
		<div class="form-grid-3">
			<div class={fieldClass('/port/id')}>
				<label for="port-id-{record.id}">Existing port ID (optional)</label>
				<input
					id="port-id-{record.id}"
					type="text"
					inputmode="numeric"
					placeholder="leave blank to create or match by slug"
					bind:value={form.portId}
					oninput={() => clearFieldError('/port/id')}
				/>
				{#each fieldErrorsFor('/port/id') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
			<div class={fieldClass('/port/slug')}>
				<label for="port-slug-{record.id}">Port slug</label>
				<input
					id="port-slug-{record.id}"
					type="text"
					placeholder="test-port-slug"
					bind:value={form.portSlug}
					oninput={() => clearFieldError('/port/slug')}
				/>
				{#each fieldErrorsFor('/port/slug') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
			<div class={fieldClass('/port/name')}>
				<label for="port-name-{record.id}">Port name</label>
				<input
					id="port-name-{record.id}"
					type="text"
					placeholder="TEST port name"
					bind:value={form.portName}
					oninput={() => clearFieldError('/port/name')}
				/>
				{#each fieldErrorsFor('/port/name') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
		</div>
		{#each fieldErrorsFor('/port') as message, index (index)}
			<div class="field-error">{message}</div>
		{/each}
	</div>

	<div class="form-section">
		<div class="form-section-title">Build</div>
		<div class="form-grid-3">
			<div class={fieldClass('/build/id')}>
				<label for="build-id-{record.id}">Existing build ID (optional)</label>
				<input
					id="build-id-{record.id}"
					type="text"
					inputmode="numeric"
					placeholder="leave blank to create snapshot"
					bind:value={form.buildId}
					oninput={() => clearFieldError('/build/id')}
				/>
				{#each fieldErrorsFor('/build/id') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
			<div class={fieldClass('/build/version')}>
				<label for="build-version-{record.id}">Build version</label>
				<input
					id="build-version-{record.id}"
					type="text"
					placeholder="TEST-build-001"
					bind:value={form.buildVersion}
					oninput={() => clearFieldError('/build/version')}
				/>
				{#each fieldErrorsFor('/build/version') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
			<div class={fieldClass('/build/date')}>
				<label for="build-date-{record.id}">Built on (YYYY-MM-DD)</label>
				<input
					id="build-date-{record.id}"
					type="text"
					placeholder="2026-01-01"
					bind:value={form.buildDate}
					oninput={() => clearFieldError('/build/date')}
				/>
				{#each fieldErrorsFor('/build/date') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
			<div class={fieldClass('/build/commit')}>
				<label for="build-commit-{record.id}">Commit (optional)</label>
				<input
					id="build-commit-{record.id}"
					type="text"
					placeholder="deadbeef"
					bind:value={form.buildCommit}
					oninput={() => clearFieldError('/build/commit')}
				/>
				{#each fieldErrorsFor('/build/commit') as message, index (index)}
					<div class="field-error">{message}</div>
				{/each}
			</div>
		</div>
		{#each fieldErrorsFor('/build') as message, index (index)}
			<div class="field-error">{message}</div>
		{/each}
	</div>

	<div class="form-section">
		<div class="form-section-title">Run metadata (prefilled from parser metadata when available)</div>
		<div class="form-grid-3">
			<div class={fieldClass('/run/gpu')}>
				<label for="run-gpu-{record.id}">GPU</label>
				<input id="run-gpu-{record.id}" type="text" bind:value={form.gpu} oninput={() => clearFieldError('/run/gpu')} />
				{#each fieldErrorsFor('/run/gpu') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/cpu')}>
				<label for="run-cpu-{record.id}">CPU</label>
				<input id="run-cpu-{record.id}" type="text" bind:value={form.cpu} oninput={() => clearFieldError('/run/cpu')} />
				{#each fieldErrorsFor('/run/cpu') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/driver')}>
				<label for="run-driver-{record.id}">Driver</label>
				<input id="run-driver-{record.id}" type="text" bind:value={form.driver} oninput={() => clearFieldError('/run/driver')} />
				{#each fieldErrorsFor('/run/driver') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/mesa')}>
				<label for="run-mesa-{record.id}">Mesa</label>
				<input id="run-mesa-{record.id}" type="text" bind:value={form.mesa} oninput={() => clearFieldError('/run/mesa')} />
				{#each fieldErrorsFor('/run/mesa') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/kernel')}>
				<label for="run-kernel-{record.id}">Kernel</label>
				<input id="run-kernel-{record.id}" type="text" bind:value={form.kernel} oninput={() => clearFieldError('/run/kernel')} />
				{#each fieldErrorsFor('/run/kernel') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/runtime')}>
				<label for="run-runtime-{record.id}">Runtime</label>
				<input id="run-runtime-{record.id}" type="text" bind:value={form.runtime} oninput={() => clearFieldError('/run/runtime')} />
				{#each fieldErrorsFor('/run/runtime') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/resolution')}>
				<span class="field-label">Resolution (width × height)</span>
				<div class="row" style="gap:0.35rem; flex-wrap:nowrap">
					<input
						aria-label="Resolution width"
						type="text"
						inputmode="numeric"
						placeholder="width"
						bind:value={form.resolutionWidth}
						oninput={() => clearFieldError('/run/resolution')}
					/>
					<input
						aria-label="Resolution height"
						type="text"
						inputmode="numeric"
						placeholder="height"
						bind:value={form.resolutionHeight}
						oninput={() => clearFieldError('/run/resolution')}
					/>
				</div>
				{#each fieldErrorsFor('/run/resolution') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/graphics_preset')}>
				<label for="run-preset-{record.id}">Graphics preset</label>
				<input id="run-preset-{record.id}" type="text" bind:value={form.graphicsPreset} oninput={() => clearFieldError('/run/graphics_preset')} />
				{#each fieldErrorsFor('/run/graphics_preset') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/upscaler')}>
				<label for="run-upscaler-{record.id}">Upscaler</label>
				<input id="run-upscaler-{record.id}" type="text" bind:value={form.upscaler} oninput={() => clearFieldError('/run/upscaler')} />
				{#each fieldErrorsFor('/run/upscaler') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/frame_generation')}>
				<label for="run-framegen-{record.id}">Frame generation</label>
				<input id="run-framegen-{record.id}" type="text" bind:value={form.frameGeneration} oninput={() => clearFieldError('/run/frame_generation')} />
				{#each fieldErrorsFor('/run/frame_generation') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/ray_tracing')}>
				<label for="run-rt-{record.id}">Ray tracing</label>
				<input id="run-rt-{record.id}" type="text" bind:value={form.rayTracing} oninput={() => clearFieldError('/run/ray_tracing')} />
				{#each fieldErrorsFor('/run/ray_tracing') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/scene')}>
				<label for="run-scene-{record.id}">Scene</label>
				<input id="run-scene-{record.id}" type="text" bind:value={form.scene} oninput={() => clearFieldError('/run/scene')} />
				{#each fieldErrorsFor('/run/scene') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/run/target_fps')}>
				<label for="run-target-{record.id}">Target FPS</label>
				<input
					id="run-target-{record.id}"
					type="text"
					inputmode="decimal"
					bind:value={form.targetFps}
					oninput={() => clearFieldError('/run/target_fps')}
				/>
				{#each fieldErrorsFor('/run/target_fps') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class="field span-all">
				<label for="run-notes-{record.id}">Tester notes (read-only after import)</label>
				<textarea id="run-notes-{record.id}" bind:value={form.testerNotes}></textarea>
			</div>
		</div>
		{#each fieldErrorsFor('/run') as message, index (index)}
			<div class="field-error">{message}</div>
		{/each}
	</div>

	<div class="form-section">
		<div class="form-section-title">Tester ratings</div>
		<div class="form-grid-3">
			<div class={fieldClass('/ratings/crashes')}>
				<label for="rating-crashes-{record.id}">Crashes</label>
				<input
					id="rating-crashes-{record.id}"
					type="text"
					inputmode="numeric"
					placeholder="leave blank if unrated"
					bind:value={form.crashes}
					oninput={() => clearFieldError('/ratings/crashes')}
				/>
				{#each fieldErrorsFor('/ratings/crashes') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/ratings/hangs')}>
				<label for="rating-hangs-{record.id}">Hangs</label>
				<input
					id="rating-hangs-{record.id}"
					type="text"
					inputmode="numeric"
					placeholder="leave blank if unrated"
					bind:value={form.hangs}
					oninput={() => clearFieldError('/ratings/hangs')}
				/>
				{#each fieldErrorsFor('/ratings/hangs') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/ratings/artifact_events')}>
				<label for="rating-artifacts-{record.id}">Artifact events</label>
				<input
					id="rating-artifacts-{record.id}"
					type="text"
					inputmode="numeric"
					placeholder="leave blank if unrated"
					bind:value={form.artifactEvents}
					oninput={() => clearFieldError('/ratings/artifact_events')}
				/>
				{#each fieldErrorsFor('/ratings/artifact_events') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
			<div class={fieldClass('/ratings/fidelity')}>
				<label for="rating-fidelity-{record.id}">Graphics fidelity (1–5)</label>
				<input
					id="rating-fidelity-{record.id}"
					type="text"
					inputmode="numeric"
					placeholder="1–5 or blank"
					bind:value={form.fidelity}
					oninput={() => clearFieldError('/ratings/fidelity')}
				/>
				{#each fieldErrorsFor('/ratings/fidelity') as message, index (index)}<div class="field-error">{message}</div>{/each}
			</div>
		</div>
		<div class="field-hint">
			Crashes, hangs and artifact events must be recorded together. Leave all rating fields blank to omit the stability and fidelity leaves.
		</div>
	</div>

	<div class="form-section">
		<div class="form-section-title">Revision reason</div>
		<div class={fieldClass('/reason')}>
			<label for="reason-{record.id}">Reason (required)</label>
			<textarea
				id="reason-{record.id}"
				placeholder="Explain why this run is being recorded or what changed"
				bind:value={form.reason}
				oninput={() => clearFieldError('/reason')}
			></textarea>
			{#each fieldErrorsFor('/reason') as message, index (index)}<div class="field-error">{message}</div>{/each}
		</div>
		<div class={fieldClass('/source')}>
			<label for="source-{record.id}">Source (optional)</label>
			<input
				id="source-{record.id}"
				type="text"
				placeholder="web"
				bind:value={form.source}
				oninput={() => clearFieldError('/source')}
			/>
			{#each fieldErrorsFor('/source') as message, index (index)}<div class="field-error">{message}</div>{/each}
		</div>
	</div>

	<div class="row">
		<button type="submit" class="btn-primary" disabled={submitting}>
			{submitting ? 'Completing…' : 'Complete import'}
		</button>
		<span class="tiny faint">POST /api/imports/{record.id}/complete · field errors come from the validation response</span>
	</div>
</form>
