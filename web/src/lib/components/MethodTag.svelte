<script lang="ts">
	import { methodLabel } from '#lib/format';

	let { method }: { method: string | null | undefined } = $props();
</script>

<span class="tag" title="Measurement method">{methodLabel(method)}</span>
