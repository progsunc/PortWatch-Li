<script lang="ts">
	import type { Issue } from '#lib/types';
	import { formatIssue } from '#lib/format';

	let {
		title = 'Request failed',
		message = '',
		issues = []
	}: { title?: string; message?: string; issues?: Issue[] } = $props();
</script>

<div class="banner banner-bad" role="alert">
	<div class="banner-title">{title}</div>
	{#if message}<p class="small break" style="margin:0 0 0.25rem">{message}</p>{/if}
	{#if issues.length > 0}
		<ul class="issue-list">
			{#each issues as issue, index (index)}
				<li class="break">{formatIssue(issue)}</li>
			{/each}
		</ul>
	{/if}
</div>
