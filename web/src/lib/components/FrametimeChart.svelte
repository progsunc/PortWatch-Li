<script lang="ts">
	import { formatNumber } from '#lib/format';
	import type { ChartCurve } from '#lib/types';

	let {
		curves,
		title = 'Frametime over time',
		chartId = 'frametime-chart',
		emptyMessage = 'No per-frame series available'
	}: {
		curves: ChartCurve[];
		title?: string;
		chartId?: string;
		emptyMessage?: string;
	} = $props();

	let yScale = $state<'linear' | 'log'>('linear');
	let hoverTime = $state<number | null>(null);

	const W = 1000;
	const H = 320;
	const M = { left: 68, right: 18, top: 18, bottom: 38 };
	const plotW = W - M.left - M.right;
	const plotH = H - M.top - M.bottom;

	const STALL_MS = 1000;

	function validPoints(curve: ChartCurve): { t: number; v: number }[] {
		const out: { t: number; v: number }[] = [];
		const length = Math.min(curve.time_s.length, curve.frametime_ms.length);
		for (let index = 0; index < length; index += 1) {
			const t = curve.time_s[index];
			const v = curve.frametime_ms[index];
			if (Number.isFinite(t) && Number.isFinite(v)) {
				out.push({ t, v });
			}
		}
		return out;
	}

	const usableCurves = $derived(
		curves
			.map((curve) => ({ curve, points: validPoints(curve) }))
			.filter((entry) => entry.points.length > 0)
	);

	const maxTime = $derived.by(() => {
		let max = 0;
		for (const { points } of usableCurves) {
			for (const point of points) {
				if (point.t > max) max = point.t;
			}
		}
		return max > 0 ? max : 1;
	});

	const layout = $derived.by(() => {
		let minPositive = Number.POSITIVE_INFINITY;
		let maxY = 0;
		for (const { points } of usableCurves) {
			for (const point of points) {
				if (point.v > 0 && point.v < minPositive) minPositive = point.v;
				if (point.v > maxY) maxY = point.v;
			}
		}
		if (!Number.isFinite(minPositive)) minPositive = 1;
		if (maxY <= 0) maxY = 1;

		let yMin = 0;
		let yMax = maxY;
		if (yScale === 'log') {
			yMin = Math.pow(10, Math.floor(Math.log10(Math.max(minPositive, 0.01))));
			yMax = Math.pow(10, Math.ceil(Math.log10(Math.max(maxY, yMin * 10))));
		}

		const yOf = (value: number): number => {
			if (yScale === 'log') {
				const clamped = Math.max(value, yMin);
				const frac =
					(Math.log10(clamped) - Math.log10(yMin)) /
					(Math.log10(yMax) - Math.log10(yMin) || 1);
				return M.top + plotH * (1 - Math.min(1, Math.max(0, frac)));
			}
			return M.top + plotH * (1 - Math.min(1, Math.max(0, value / yMax)));
		};

		const xOf = (time: number): number => {
			const clamped = Math.min(maxTime, Math.max(0, time));
			return M.left + (clamped / maxTime) * plotW;
		};

		const yTicks: { value: number; y: number; label: string }[] = [];
		if (yScale === 'log') {
			const start = Math.round(Math.log10(yMin));
			const end = Math.round(Math.log10(yMax));
			for (let power = start; power <= end; power += 1) {
				const value = Math.pow(10, power);
				yTicks.push({ value, y: yOf(value), label: `${formatNumber(value, 2)} ms` });
			}
		} else {
			for (let step = 0; step <= 4; step += 1) {
				const value = (yMax * step) / 4;
				yTicks.push({ value, y: yOf(value), label: `${formatNumber(value, 2)} ms` });
			}
		}

		const xTicks: { x: number; label: string }[] = [];
		for (let step = 0; step <= 5; step += 1) {
			const time = (maxTime * step) / 5;
			xTicks.push({ x: xOf(time), label: `${formatNumber(time, 2)} s` });
		}

		const paths = usableCurves.map(({ curve, points }) => {
			let d = '';
			for (let index = 0; index < points.length; index += 1) {
				const point = points[index];
				const command = index === 0 ? 'M' : 'L';
				d += `${command}${xOf(point.t).toFixed(2)} ${yOf(point.v).toFixed(2)} `;
			}
			return {
				key: curve.key,
				label: curve.label,
				color: curve.color,
				d: d.trim()
			};
		});

		const stallPoints: { key: string; x: number; y: number; time: number; value: number }[] = [];
		for (const { curve, points } of usableCurves) {
			for (const point of points) {
				if (point.v > STALL_MS) {
					stallPoints.push({
						key: curve.key,
						x: xOf(point.t),
						y: yOf(point.v),
						time: point.t,
						value: point.v
					});
				}
			}
		}

		const stallY = STALL_MS <= yMax && STALL_MS >= yMin ? yOf(STALL_MS) : null;

		return { yOf, xOf, yTicks, xTicks, paths, stallPoints, stallY, yMin, yMax };
	});

	function nearestIndex(points: { t: number; v: number }[], target: number): number {
		if (points.length === 0) return -1;
		let low = 0;
		let high = points.length - 1;
		while (low < high) {
			const mid = Math.floor((low + high) / 2);
			if (points[mid].t < target) {
				low = mid + 1;
			} else {
				high = mid;
			}
		}
		if (low > 0) {
			const previous = points[low - 1];
			const current = points[low];
			if (Math.abs(previous.t - target) <= Math.abs(current.t - target)) {
				return low - 1;
			}
		}
		return low;
	}

	const activeRows = $derived.by(() => {
		if (hoverTime === null) return [];
		const rows: {
			key: string;
			label: string;
			color: string;
			time: number;
			value: number;
			x: number;
			y: number;
			stall: boolean;
		}[] = [];
		for (const { curve, points } of usableCurves) {
			const index = nearestIndex(points, hoverTime);
			if (index < 0) continue;
			const point = points[index];
			rows.push({
				key: curve.key,
				label: curve.label,
				color: curve.color,
				time: point.t,
				value: point.v,
				x: layout.xOf(point.t),
				y: layout.yOf(point.v),
				stall: point.v > STALL_MS
			});
		}
		return rows;
	});

	const hoverPercent = $derived.by(() => {
		if (hoverTime === null) return 50;
		const x = layout.xOf(hoverTime);
		return Math.min(86, Math.max(14, (x / W) * 100));
	});

	const hoverX = $derived(hoverTime === null ? null : layout.xOf(hoverTime));

	const accessibleSummary = $derived.by(() => {
		const seriesText = curves
			.map(
				(curve) =>
					`${curve.label} (frames over 1 second: ${formatNumber(curve.framesOver1s ?? 0, 0)})`
			)
			.join('; ');
		return `${curves.length} overlaid frametime series aligned on elapsed seconds over 0 to ${formatNumber(maxTime, 2)} seconds. ${layout.stallPoints.length} plotted point(s) exceed the 1,000 ms stall threshold. ${seriesText}.`;
	});

	function handlePointerMove(event: PointerEvent) {
		const svg = event.currentTarget as SVGSVGElement;
		const rect = svg.getBoundingClientRect();
		if (rect.width <= 0) return;
		const xInViewBox = ((event.clientX - rect.left) / rect.width) * W;
		const plotFraction = (xInViewBox - M.left) / plotW;
		hoverTime = Math.min(1, Math.max(0, plotFraction)) * maxTime;
	}

	function handleKeydown(event: KeyboardEvent) {
		const step = maxTime / 50;
		if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
			event.preventDefault();
			if (hoverTime === null) {
				hoverTime = maxTime / 2;
				return;
			}
			const delta = event.key === 'ArrowRight' ? step : -step;
			hoverTime = Math.min(maxTime, Math.max(0, hoverTime + delta));
		} else if (event.key === 'Home') {
			event.preventDefault();
			hoverTime = 0;
		} else if (event.key === 'End') {
			event.preventDefault();
			hoverTime = maxTime;
		} else if (event.key === 'Escape') {
			hoverTime = null;
		}
	}
</script>

<div class="chart-shell" style="min-width:0">
	<div class="chart-toolbar">
		<div class="tags">
			<span class="tag tag-strong">{title}</span>
			{#if layout.stallPoints.length > 0}
				<span class="legend-item tiny muted"><span class="stall-swatch"></span>stall &gt; 1 s marked</span>
			{/if}
		</div>
		<div class="segmented" role="group" aria-label="Y-axis scale">
			<button type="button" aria-pressed={yScale === 'linear'} onclick={() => (yScale = 'linear')}>Linear Y</button>
			<button type="button" aria-pressed={yScale === 'log'} onclick={() => (yScale = 'log')}>Log Y</button>
		</div>
	</div>

	{#if usableCurves.length === 0}
		<div class="chart-empty">{emptyMessage}</div>
	{:else}
		<div class="legend" style="margin-bottom:0.45rem">
			{#each curves as curve (curve.key)}
				<span class="legend-item">
					<span class="legend-swatch" style="border-color: {curve.color}"></span>
					<span>{curve.label}</span>
					{#if curve.framesOver1s !== undefined}
						<span class="tiny muted">· frames over 1 s: {formatNumber(curve.framesOver1s, 0)}</span>
					{/if}
				</span>
			{/each}
		</div>

		<div
			class="chart-frame"
			tabindex="0"
			role="slider"
			aria-valuemin="0"
			aria-valuemax={maxTime}
			aria-valuenow={hoverTime ?? 0}
			aria-valuetext={hoverTime === null
				? 'No chart point selected'
				: activeRows.map((row) => `${row.label}: ${formatNumber(row.value, 2)} milliseconds`).join('; ')}
			aria-label="{title}. Use left and right arrow keys to inspect values, Home and End to jump, Escape to clear. Toggle linear or logarithmic Y axis above."
			onkeydown={handleKeydown}
			onfocus={() => {
				if (hoverTime === null) hoverTime = maxTime / 2;
			}}
			onblur={() => (hoverTime = null)}
		>
			<div class="chart-shell">
				<svg
					class="chart-svg"
					viewBox="0 0 {W} {H}"
					role="img"
					aria-labelledby="{chartId}-title {chartId}-summary"
					preserveAspectRatio="xMidYMid meet"
					onpointermove={handlePointerMove}
					onpointerleave={() => (hoverTime = null)}
				>
					<title id="{chartId}-title">{title}</title>
					<desc id="{chartId}-summary">{accessibleSummary}</desc>

					<!-- plot background and grid -->
					<rect
						x={M.left}
						y={M.top}
						width={plotW}
						height={plotH}
						fill="var(--bg)"
						stroke="var(--border)"
						stroke-width="1"
					/>
					{#each layout.yTicks as tick (tick.value)}
						<line
							x1={M.left}
							x2={M.left + plotW}
							y1={tick.y}
							y2={tick.y}
							stroke="var(--border-soft)"
							stroke-width="1"
						/>
						<text
							x={M.left - 8}
							y={tick.y + 3}
							text-anchor="end"
							font-size="11"
							fill="var(--muted)"
						>
							{tick.label}
						</text>
					{/each}
					{#each layout.xTicks as tick (tick.x)}
						<line
							x1={tick.x}
							x2={tick.x}
							y1={M.top}
							y2={M.top + plotH}
							stroke="var(--border-soft)"
							stroke-width="1"
						/>
						<text
							x={tick.x}
							y={M.top + plotH + 20}
							text-anchor="middle"
							font-size="11"
							fill="var(--muted)"
						>
							{tick.label}
						</text>
					{/each}

					{#if layout.stallY !== null}
						<line
							x1={M.left}
							x2={M.left + plotW}
							y1={layout.stallY}
							y2={layout.stallY}
							stroke="var(--bad)"
							stroke-width="1"
							stroke-dasharray="4 4"
							opacity="0.75"
						/>
						<text
							x={M.left + plotW - 4}
							y={layout.stallY - 5}
							text-anchor="end"
							font-size="10"
							fill="var(--bad)"
						>
							1 s stall threshold
						</text>
					{/if}

					{#each layout.paths as path (path.key)}
						<path
							d={path.d}
							fill="none"
							stroke={path.color}
							stroke-width="1.4"
							stroke-linejoin="round"
							stroke-linecap="round"
							vector-effect="non-scaling-stroke"
						/>
					{/each}

					{#each layout.stallPoints as point, index (index)}
						<circle
							cx={point.x}
							cy={point.y}
							r="2.6"
							fill="var(--bad)"
							stroke="var(--bg)"
							stroke-width="0.8"
						>
							<title>{point.key}: {formatNumber(point.value, 2)} ms stall at {formatNumber(point.time, 2)} s</title>
						</circle>
					{/each}

					{#if hoverX !== null}
						<line
							x1={hoverX}
							x2={hoverX}
							y1={M.top}
							y2={M.top + plotH}
							stroke="var(--text)"
							stroke-width="1"
							opacity="0.35"
						/>
						{#each activeRows as row (row.key)}
							<circle
								cx={row.x}
								cy={row.y}
								r="3"
								fill={row.color}
								stroke="var(--bg)"
								stroke-width="1"
							/>
						{/each}
					{/if}
				</svg>

				{#if hoverTime !== null && activeRows.length > 0}
					<div
						class="chart-tooltip"
						role="status"
						aria-live="polite"
						style="left: clamp(160px, {hoverPercent}%, calc(100% - 160px))"
					>
						<div class="tiny muted">time {formatNumber(hoverTime, 2)} s</div>
						{#each activeRows as row (row.key)}
							<div class="chart-tooltip-row">
								<span style="color:{row.color}">{row.label}</span>
								<span class="numeric">
									{formatNumber(row.value, 2)} ms{row.stall ? ' · >1s' : ''}
								</span>
							</div>
						{/each}
					</div>
				{/if}
			</div>
		</div>

		<p class="chart-caption">
			{curves.length} series aligned on elapsed time. Stall threshold is 1,000 ms; points above it are marked in red and the API's full-resolution frames-over-1-s count is shown above. Hover or focus the chart, then use ←/→ to inspect points.
		</p>
	{/if}
</div>
