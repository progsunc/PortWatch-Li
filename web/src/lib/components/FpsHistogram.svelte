<script lang="ts">
	import type { SeriesResponse } from '#lib/types';
	import { formatNumber } from '#lib/format';

	let { series }: { series: SeriesResponse } = $props();

	const histogram = $derived(series.fps_histogram ?? null);
	const bins = $derived(histogram?.bins ?? []);
	const maxCount = $derived.by(() => {
		let max = 0;
		for (const bin of bins) {
			if (bin.count > max) max = bin.count;
		}
		return max > 0 ? max : 1;
	});
</script>

{#if !histogram || bins.length === 0}
	<div class="chart-empty">{series.message ?? 'No FPS histogram available'}</div>
{:else}
	<div class="stack-sm">
		<div class="row-between">
			<span class="tag tag-strong">FPS histogram</span>
			<span class="tiny muted">
				bin width {formatNumber(histogram.bin_width_fps, 1)} FPS · computed server-side from the full series
			</span>
		</div>
		<div
			role="img"
			aria-label="FPS histogram with fixed {formatNumber(histogram.bin_width_fps, 1)} FPS bins computed from {formatNumber(series.source_frame_count ?? 0, 0)} frames. Hover a bar for its count."
		>
			{#each bins as bin, index (index)}
				<div class="bar-row" title="{formatNumber(bin.from_fps, 1)}–{formatNumber(bin.to_fps, 1)} FPS: {formatNumber(bin.count, 0)} frames">
					<span class="numeric muted">{formatNumber(bin.from_fps, 0)}–{formatNumber(bin.to_fps, 0)}</span>
					<span class="bar-track" aria-hidden="true">
						<span class="bar-fill" style="width: {(bin.count / maxCount) * 100}%"></span>
					</span>
					<span class="numeric" style="text-align:right">{formatNumber(bin.count, 0)}</span>
				</div>
			{/each}
		</div>
		<p class="chart-caption">
			Each bin shows the full-resolution count of frames in that FPS range. Bins come directly from the series endpoint; the browser only formats them.
		</p>
	</div>
{/if}
