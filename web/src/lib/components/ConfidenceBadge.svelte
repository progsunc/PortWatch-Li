<script lang="ts">
	import { confidenceLabel } from '#lib/format';

	let { level }: { level: string | null | undefined } = $props();

	const tone = $derived(level === 'high' ? 'tag-good' : level === 'medium' ? 'tag-warn' : 'tag-bad');
</script>

<span class="tag {tone}" title="Confidence level">{confidenceLabel(level)} confidence</span>
