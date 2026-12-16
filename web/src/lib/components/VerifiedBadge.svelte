<script lang="ts">
	let { verified }: { verified: boolean } = $props();
</script>

{#if verified}
	<span class="tag tag-good" title="Verified build">verified</span>
{:else}
	<span class="tag tag-warn" title="Not verified">not verified</span>
{/if}
