<script lang="ts">
	import { apiPost, describeError, issuesFromError } from '#lib/api';
	import type { Issue, Note } from '#lib/types';
	import { formatIssue } from '#lib/format';

	let {
		builds,
		initialBuildId = null,
		onCreated
	}: {
		builds: { id: number; label: string }[];
		initialBuildId?: number | null;
		onCreated: (note: Note) => void | Promise<void>;
	} = $props();

	let selectedBuildId = $state<number>(0);

	$effect(() => {
		const available = builds;
		if (!available.some((entry) => entry.id === selectedBuildId)) {
			selectedBuildId = initialBuildId ?? available[0]?.id ?? 0;
		}
	});
	let title = $state('');
	let bodyMarkdown = $state('');
	let submitting = $state(false);
	let error = $state<string | null>(null);
	let issues = $state<Issue[]>([]);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		submitting = true;
		error = null;
		issues = [];
		try {
			const note = await apiPost<Note>(`/api/builds/${selectedBuildId}/notes`, {
				title,
				body_markdown: bodyMarkdown,
				source: 'web'
			});
			title = '';
			bodyMarkdown = '';
			await onCreated(note);
		} catch (caught) {
			error = describeError(caught);
			issues = issuesFromError(caught);
		} finally {
			submitting = false;
		}
	}
</script>

<form class="stack-sm note-form" onsubmit={submit}>
	<div class="row">
		<div class="field" style="flex:1 1 16rem">
			<label class="field-label" for="note-build">Build</label>
			<select id="note-build" bind:value={selectedBuildId} disabled={builds.length === 0}>
				{#each builds as build (build.id)}
					<option value={build.id}>{build.label}</option>
				{/each}
			</select>
		</div>
		<div class="field" style="flex:1 1 16rem">
			<label class="field-label" for="note-title">Title (required)</label>
			<input id="note-title" type="text" bind:value={title} placeholder="Short note title" required />
		</div>
	</div>
	<div class="field">
		<label class="field-label" for="note-body">Markdown body</label>
		<textarea id="note-body" bind:value={bodyMarkdown} placeholder="Markdown notes; raw HTML is escaped and unsafe links are dropped."></textarea>
	</div>
	{#if error}
		<div class="field-error break">
			{error}
			{#each issues as issue, index (index)}
				<div>{formatIssue(issue)}</div>
			{/each}
		</div>
	{/if}
	<div class="row-between">
		<button type="submit" class="btn-primary" disabled={submitting || builds.length === 0}>
			{submitting ? 'Adding note…' : 'Add note'}
		</button>
		<span class="tiny faint">Notes are append-only: they cannot be edited or deleted.</span>
	</div>
</form>
