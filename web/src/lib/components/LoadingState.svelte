<script lang="ts">
	let { label = 'Loading…' }: { label?: string } = $props();
</script>

<div class="card card-body muted small" role="status" aria-live="polite">{label}</div>
