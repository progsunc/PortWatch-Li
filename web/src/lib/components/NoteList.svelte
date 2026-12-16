<script lang="ts">
	import type { Note } from '#lib/types';
	import { formatDateTime } from '#lib/format';

	let {
		notes,
		emptyMessage = 'No notes recorded yet.'
	}: { notes: Note[]; emptyMessage?: string } = $props();
</script>

{#if notes.length === 0}
	<div class="empty">{emptyMessage}</div>
{:else}
	<div class="stack-sm">
		{#each notes as note (note.id)}
			<article class="banner note-card" id="note-{note.id}">
				<div class="row-between">
					<strong>{note.title}</strong>
					<span class="tiny faint">{formatDateTime(note.created_at_ms)}</span>
				</div>
				<!-- Only server-rendered note body_html may be injected as HTML. -->
				<div class="note-body">{@html note.body_html}</div>
				<div class="tiny muted">source: {note.source}</div>
			</article>
		{/each}
	</div>
{/if}
