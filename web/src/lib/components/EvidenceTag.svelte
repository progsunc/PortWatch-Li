<script lang="ts">
	import { evidenceLabel } from '#lib/format';

	let { evidence, fallback = '' }: { evidence: string | null | undefined; fallback?: string } = $props();
</script>

<span class="tag tag-strong" title="Score evidence">{evidence ? evidenceLabel(evidence) : fallback || 'no evidence'}</span>
