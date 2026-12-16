<script lang="ts">
	import { statusLabel } from '#lib/format';

	let { status }: { status: string | null | undefined } = $props();

	const tone = $derived(
		status === 'imported'
			? 'tag-good'
			: status === 'rejected'
				? 'tag-bad'
				: status === 'awaiting_details'
					? 'tag-warn'
					: status === 'duplicate'
						? 'tag-info'
						: 'tag-faint'
	);
</script>

<span class="tag {tone}" title="Import status">{statusLabel(status)}</span>
