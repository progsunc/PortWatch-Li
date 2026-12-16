<script lang="ts">
	import type { RunMetrics } from '#lib/types';
	import { METRIC_SPECS, formatMetricValue, unitLabel } from '#lib/format';
	import MethodTag from './MethodTag.svelte';

	let { metrics }: { metrics: RunMetrics } = $props();
</script>

<div class="table-wrap">
	<table class="data-table">
		<thead>
			<tr>
				<th>Metric</th>
				<th class="numeric">Value</th>
				<th>Unit</th>
				<th>Method</th>
			</tr>
		</thead>
		<tbody>
			{#each METRIC_SPECS as spec (spec.id)}
				{@const metric = metrics[spec.id]}
				<tr>
					<td>
						<div>{spec.label}</div>
						<div class="tiny faint break">{spec.definition}</div>
					</td>
					<td class="numeric">
						{#if metric && metric.value !== null && metric.value !== undefined}
							{formatMetricValue(metric.value, spec.unit)}
						{:else}
							<span class="faint">—</span>
						{/if}
					</td>
					<td class="small muted">{unitLabel(spec.unit)}</td>
					<td>
						{#if metric}
							<MethodTag method={metric.method} />
						{:else}
							<span class="tag tag-faint">unavailable</span>
						{/if}
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>
