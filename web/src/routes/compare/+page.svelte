<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { apiGet, describeError, issuesFromError } from '#lib/api';
	import type {
		ChartCurve,
		CompareResponse,
		Issue,
		LeafDelta,
		MetricRow,
		ScoreDelta,
		SeriesResponse,
		ValueComparison
	} from '#lib/types';
	import {
		comparabilityValue,
		evidenceLabel,
		formatNumber,
		formatSignedDelta,
		formatCompareIds,
		metricDeltaIsRegression,
		parseCompareIds,
		scoreDeltaIsRegression,
		unitLabel
	} from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';
	import ConfidenceBadge from '#lib/components/ConfidenceBadge.svelte';
	import VerifiedBadge from '#lib/components/VerifiedBadge.svelte';
	import EvidenceTag from '#lib/components/EvidenceTag.svelte';
	import MethodTag from '#lib/components/MethodTag.svelte';
	import FrametimeChart from '#lib/components/FrametimeChart.svelte';

	interface SlotInput {
		kind: 'run' | 'build';
		id: string;
	}

	interface SlotSeries {
		slot: number;
		runId: number;
		series: SeriesResponse | null;
		error: string | null;
	}

	let slotInputs = $state<SlotInput[]>([
		{ kind: 'run', id: '' },
		{ kind: 'run', id: '' }
	]);
	let formError = $state<string | null>(null);
	let compare = $state<CompareResponse | null>(null);
	let seriesList = $state<SlotSeries[]>([]);
	let loading = $state(false);
	let error = $state<string | null>(null);
	let errorIssues = $state<Issue[]>([]);
	let lastSynced = '';

	const idsParam = $derived(page.url.searchParams.get('ids') ?? '');

	$effect(() => {
		const raw = idsParam;
		if (raw === lastSynced) return;
		lastSynced = raw;
		const parsed = parseCompareIds(raw);
		if (parsed.length > 0) {
			const next = parsed.map((ref) => ({ kind: ref.kind, id: String(ref.id) }));
			if (next.length < 4 && raw.trim().includes(',') === false) {
				slotInputs = next.length === 1 ? [...next, { kind: 'run', id: '' }] : next;
			} else {
				slotInputs = next.slice(0, 4);
			}
		} else if (raw.trim() === '') {
			slotInputs = [
				{ kind: 'run', id: '' },
				{ kind: 'run', id: '' }
			];
		}
	});

	$effect(() => {
		const raw = idsParam;
		let cancelled = false;
		if (!raw.trim()) {
			compare = null;
			seriesList = [];
			error = null;
			errorIssues = [];
			loading = false;
			return;
		}
		loading = true;
		error = null;
		errorIssues = [];
		compare = null;
		seriesList = [];
		void (async () => {
			try {
				const result = await apiGet<CompareResponse>(`/api/compare?ids=${encodeURIComponent(raw)}`);
				if (cancelled) return;
				const seriesResults = await Promise.all(
					result.slots.map(async (slot) => {
						try {
							const series = await apiGet<SeriesResponse>(`/api/runs/${slot.resolved_run_id}/series`);
							return { slot: slot.slot, runId: slot.resolved_run_id, series, error: null };
						} catch (caught) {
							return { slot: slot.slot, runId: slot.resolved_run_id, series: null, error: describeError(caught) };
						}
					})
				);
				if (cancelled) return;
				compare = result;
				seriesList = seriesResults;
			} catch (caught) {
				if (!cancelled) {
					error = describeError(caught);
					errorIssues = issuesFromError(caught);
				}
			} finally {
				if (!cancelled) loading = false;
			}
		})();
		return () => {
			cancelled = true;
		};
	});

	const palette = ['var(--series-1)', 'var(--series-2)', 'var(--series-3)', 'var(--series-4)'];

	const curves = $derived.by((): ChartCurve[] => {
		if (!compare) return [];
		const out: ChartCurve[] = [];
		for (const entry of seriesList) {
			const slot = compare.slots.find((item) => item.slot === entry.slot);
			if (!slot || !entry.series?.has_series || !entry.series.time_s || !entry.series.frametime_ms) continue;
			out.push({
				key: `slot-${slot.slot}`,
				label: `Slot ${slot.slot + 1} · ${slot.game.title} · ${slot.requested.type}:${slot.requested.id} → run #${slot.run_id}`,
				color: palette[slot.slot % palette.length],
				time_s: entry.series.time_s,
				frametime_ms: entry.series.frametime_ms,
				framesOver1s: entry.series.frames_over_1s,
				sourceFrameCount: entry.series.source_frame_count
			});
		}
		return out;
	});

	const aggregateSlotMessages = $derived.by(() => {
		if (!compare) return [] as { slot: number; label: string; message: string }[];
		return seriesList
			.filter((entry) => entry.series && !entry.series.has_series)
			.map((entry) => {
				const slot = compare!.slots.find((item) => item.slot === entry.slot);
				return {
					slot: entry.slot,
					label: slot ? `Slot ${slot.slot + 1} · ${slot.game.title} · run #${slot.run_id}` : `Slot ${entry.slot + 1}`,
					message: entry.series?.message ?? 'aggregate only, no per-frame data'
				};
			});
	});

	const regressions = $derived.by(() => {
		if (!compare) return [] as string[];
		const items: string[] = [];
		for (const row of compare.metric_rows) {
			for (const delta of row.deltas) {
				if (metricDeltaShown(row, delta) && metricDeltaIsRegression(row.id, delta.delta)) {
					items.push(
						`${row.label} (slot ${(delta.from_slot ?? 0) + 1} → slot ${(delta.to_slot ?? 1) + 1}): ${formatSignedDelta(delta.delta, row.unit)} ${unitLabel(row.unit)}`
					);
				}
			}
		}
		for (const component of compare.scores.components) {
			for (const delta of component.deltas) {
				if (scoreDeltaShown(compare.scores.same_method, delta) && scoreDeltaIsRegression(delta.delta)) {
					items.push(
						`${component.label} score (slot ${delta.from_slot + 1} → slot ${delta.to_slot + 1}): ${formatSignedDelta(delta.delta)} points`
					);
				}
			}
		}
		for (const delta of compare.scores.composite_score.deltas) {
			if (scoreDeltaShown(compare.scores.same_method, delta) && scoreDeltaIsRegression(delta.delta)) {
				items.push(
					`Composite score (slot ${delta.from_slot + 1} → slot ${delta.to_slot + 1}): ${formatSignedDelta(delta.delta)} points`
				);
			}
		}
		return items;
	});

	function metricDeltaShown(row: MetricRow, delta: ValueComparison): boolean {
		return (
			delta.outcome === 'delta' &&
			!row.method_differs &&
			!delta.method_differs &&
			delta.delta !== null &&
			Number.isFinite(delta.delta)
		);
	}

	function rowShowsMethodDiffers(row: MetricRow, delta: ValueComparison): boolean {
		return (
			delta.method_differs ||
			delta.outcome === 'method_differs' ||
			(row.method_differs && (delta.left !== null || delta.right !== null)) ||
			(row.method_differs && delta.outcome !== 'delta')
		);
	}

	function metricRowRegression(row: MetricRow): boolean {
		return row.deltas.some(
			(delta) => metricDeltaShown(row, delta) && metricDeltaIsRegression(row.id, delta.delta)
		);
	}

	function scoreDeltaShown(sameMethod: boolean, delta: ScoreDelta | LeafDelta): boolean {
		return sameMethod && delta.outcome === 'delta' && delta.delta !== null && Number.isFinite(delta.delta);
	}

	function applySlots() {
		formError = null;
		const cleaned: { kind: string; id: number }[] = [];
		for (const slot of slotInputs) {
			const text = slot.id.trim();
			if (!text) continue;
			const id = Number.parseInt(text, 10);
			if (!Number.isInteger(id) || id <= 0 || String(id) !== text) {
				formError = 'Each selected slot needs a positive integer ID.';
				return;
			}
			cleaned.push({ kind: slot.kind, id });
		}
		if (cleaned.length < 2 || cleaned.length > 4) {
			formError = 'Choose between two and four slots.';
			return;
		}
		void goto(`/compare?ids=${encodeURIComponent(formatCompareIds(cleaned))}`);
	}

	function addSlot() {
		if (slotInputs.length < 4) slotInputs = [...slotInputs, { kind: 'run', id: '' }];
	}

	function removeSlot(index: number) {
		if (slotInputs.length > 2) slotInputs = slotInputs.filter((_, position) => position !== index);
	}

	function seriesForSlot(slot: number): SlotSeries | undefined {
		return seriesList.find((entry) => entry.slot === slot);
	}
</script>

<svelte:head><title>Compare · PortWatch</title></svelte:head>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Compare</h1>
			<p class="page-subtitle">Two to four runs or builds. Curves overlay on elapsed time; metric and score deltas are shown only when methods match. Deltas are never computed across different methods.</p>
		</div>
		<div class="header-actions">
			<a class="btn" href="/">Dashboard</a>
		</div>
	</div>

	<section class="card">
		<div class="card-header">
			<h2 class="section-title">Slots</h2>
			<span class="tiny muted">query format: /compare?ids=run:1,build:2</span>
		</div>
		<div class="card-body stack-sm">
			<form onsubmit={(event) => { event.preventDefault(); applySlots(); }}>
				<div class="stack-sm">
					{#each slotInputs as slot, index (index)}
						<div class="row" style="align-items:flex-end">
							<div class="field" style="width:108px">
								<span class="field-label">Slot {index + 1}</span>
								<select bind:value={slot.kind} aria-label="Slot {index + 1} type">
									<option value="run">run</option>
									<option value="build">build</option>
								</select>
							</div>
							<div class="field" style="width:130px">
								<label for="compare-slot-{index}">ID</label>
								<input
									id="compare-slot-{index}"
									type="number"
									min="1"
									step="1"
									placeholder="1"
									bind:value={slot.id}
								/>
							</div>
							<button type="button" onclick={() => removeSlot(index)} disabled={slotInputs.length <= 2}>Remove</button>
						</div>
					{/each}
					<div class="row">
						<button type="button" onclick={addSlot} disabled={slotInputs.length >= 4}>Add slot</button>
						<button type="submit" class="btn-primary">Load comparison</button>
					</div>
				</div>
			</form>
			{#if formError}<div class="field-error" role="alert">{formError}</div>{/if}
		</div>
	</section>

	{#if loading}
		<LoadingState label="Loading comparison and frame series…" />
	{:else if error}
		<ErrorPanel title="Comparison could not be loaded" message={error} issues={errorIssues} />
	{:else if !idsParam.trim()}
		<div class="empty">Choose two to four slots above, or open a run/build page and use its compare link.</div>
	{:else if compare}
		{#if !compare.comparable || compare.warnings.length > 0 || compare.method_differs}
			<div class="stack-sm">
				{#if !compare.comparable}
					<div class="banner banner-bad" role="status">
						<div class="banner-title">Not comparable</div>
						{#if compare.blocking_differences.length > 0}
							<div class="small" style="margin-bottom:0.2rem">Blocking mismatches:</div>
							<ul class="issue-list" style="margin-top:0">
								{#each compare.blocking_differences as difference (difference.field)}
									<li class="break">
										<strong>{difference.label}</strong>
										<span class="tiny muted">({difference.field})</span>:
										{comparabilityValue(difference.left)} vs {comparabilityValue(difference.right)}
										{#if difference.reason}<span class="muted"> — {difference.reason}</span>{/if}
									</li>
								{/each}
							</ul>
						{/if}
						{#if compare.warnings.length > 0}
							<div class="small" style="margin:0.4rem 0 0.2rem">Warning mismatches:</div>
							<ul class="issue-list" style="margin-top:0">
								{#each compare.warnings as difference (difference.field)}
									<li class="break">
										<strong>{difference.label}</strong>
										<span class="tiny muted">({difference.field})</span>:
										{comparabilityValue(difference.left)} vs {comparabilityValue(difference.right)}
										{#if difference.reason}<span class="muted"> — {difference.reason}</span>{/if}
									</li>
								{/each}
							</ul>
						{/if}
					</div>
				{:else if compare.warnings.length > 0}
					<div class="banner banner-warn" role="status">
						<div class="banner-title">Comparable with warnings</div>
						<ul class="issue-list" style="margin-top:0">
							{#each compare.warnings as difference (difference.field)}
								<li class="break">
									<strong>{difference.label}</strong>
									<span class="tiny muted">({difference.field})</span>:
									{comparabilityValue(difference.left)} vs {comparabilityValue(difference.right)}
									{#if difference.reason}<span class="muted"> — {difference.reason}</span>{/if}
								</li>
							{/each}
						</ul>
					</div>
				{/if}
				{#if compare.method_differs}
					<div class="banner banner-warn" role="status">
						<div class="banner-title">Measurement methods differ across slots</div>
						<p class="small" style="margin:0">Metrics with different methods are shown side by side with a “method differs” tag and no delta. Score deltas are suppressed as well.</p>
					</div>
				{/if}
			</div>
		{/if}

		{#if compare.winner}
			<div class="banner banner-good">
				<div class="banner-title">
					Winner: slot {compare.winner.slot + 1} · <a href="/runs/{compare.winner.run_id}">run #{compare.winner.run_id}</a>
				</div>
				<div class="small">Composite score {formatNumber(compare.winner.composite_score, 2)} (requested {compare.winner.slot_id})</div>
			</div>
		{:else}
			<div class="banner banner-warn">
				<div class="banner-title">No winner</div>
				<div class="small break">{compare.winner_reason ?? 'no winner reason returned'}</div>
			</div>
		{/if}

		<section class="cards">
			{#each compare.slots as slot (slot.slot)}
				{@const slotSeries = seriesForSlot(slot.slot)}
				<article class="card">
					<div class="card-header">
						<div>
							<div style="font-weight:600">Slot {slot.slot + 1}</div>
							<div class="tiny faint">requested {slot.requested.type}:{slot.requested.id}</div>
						</div>
						<ConfidenceBadge level={slot.confidence.level} />
					</div>
					<div class="card-body stack-sm">
						<div>
							<a href="/runs/{slot.run_id}">run #{slot.run_id}</a>
							<span class="muted"> · </span>
							<a href="/builds/{slot.build_id}">build #{slot.build_id}</a>
						</div>
						<div class="small">{slot.game.title}</div>
						{#if slot.resolved_from_build_id}
							<div class="tiny muted">resolved from build #{slot.resolved_from_build_id}</div>
						{/if}
						<div class="tags">
							<VerifiedBadge verified={slot.verified} />
							<span class="tag">composite {formatNumber(slot.composite_score, 2)}</span>
							<span class="tag">rev {formatNumber(slot.revision.revision_no, 0)}</span>
							{#if slotSeries?.series?.has_series}
								<span class="tag tag-info">per-frame series</span>
							{:else if slotSeries?.series && !slotSeries.series.has_series}
								<span class="tag tag-faint">aggregate only, no per-frame data</span>
							{:else if slotSeries?.error}
								<span class="tag tag-warn">series unavailable</span>
							{/if}
						</div>
						<div class="tiny faint">
							{slot.revision.gpu ?? 'GPU —'} · {slot.revision.resolution ? `${slot.revision.resolution.width}x${slot.revision.resolution.height}` : 'resolution —'}
						</div>
					</div>
				</article>
			{/each}
		</section>

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Overlaid frametime curves</h2>
				<span class="tiny muted">aligned on elapsed time in seconds</span>
			</div>
			<div class="card-body stack-sm">
				{#if curves.length > 0}
					<FrametimeChart
						curves={curves}
						title="Overlaid frametime curves"
						chartId="compare-frametime-chart"
						emptyMessage="aggregate only, no per-frame data"
					/>
				{:else if aggregateSlotMessages.length > 0}
					<div class="chart-empty">aggregate only, no per-frame data</div>
					<div class="stack-sm">
						{#each aggregateSlotMessages as message (message.slot)}
							<div class="tiny muted break">{message.label}: {message.message}</div>
						{/each}
					</div>
				{:else}
					<div class="chart-empty">No per-frame series available for these slots.</div>
				{/if}
				{#if curves.length > 0 && aggregateSlotMessages.length > 0}
					<div class="stack-sm">
						{#each aggregateSlotMessages as message (message.slot)}
							<div class="banner"><span class="small">{message.label}: <strong>{message.message}</strong></span></div>
						{/each}
					</div>
				{/if}
				{#if seriesList.some((entry) => entry.error)}
					<div class="small muted">
						{#each seriesList.filter((entry) => entry.error) as failed (failed.slot)}
							<div>Slot {failed.slot + 1} series error: {failed.error}</div>
						{/each}
					</div>
				{/if}
			</div>
		</section>

		{#if regressions.length > 0}
			<div class="banner banner-bad">
				<div class="banner-title">Regression highlights (from API deltas)</div>
				<ul class="issue-list" style="margin-top:0">
					{#each regressions as item, index (index)}
						<li class="break">{item}</li>
					{/each}
				</ul>
			</div>
		{/if}

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Metric delta table</h2>
				<span class="tiny muted">values side by side with method tags; no delta across methods</span>
			</div>
			<div class="card-body">
				<div class="table-wrap">
					<table class="data-table">
						<thead>
							<tr>
								<th>Metric</th>
								{#each compare.slots as slot (slot.slot)}
									<th class="numeric">Slot {slot.slot + 1} value</th>
								{/each}
								{#each compare.slots.slice(1) as slot (slot.slot)}
									<th class="numeric">Δ slot 1 → {slot.slot + 1}</th>
								{/each}
							</tr>
						</thead>
						<tbody>
							{#each compare.metric_rows as row (row.id)}
								<tr class:regression={metricRowRegression(row)}>
									<td>
										<div>{row.label}</div>
										<div class="tiny faint">{unitLabel(row.unit)}{row.method_differs ? ' · rows mix methods' : ''}</div>
									</td>
									{#each compare.slots as slot (slot.slot)}
										{@const entry = row.values.find((item) => item.slot === slot.slot)}
										<td class="numeric">
											<div class="value-cell">
												{#if entry && entry.value !== null && entry.value !== undefined}
													<span>{formatNumber(entry.value, unitLabel(row.unit) === 'frames' ? 0 : 2)} {unitLabel(row.unit)}</span>
													<MethodTag method={entry.method} />
												{:else}
													<span class="faint">—</span>
												{/if}
											</div>
										</td>
									{/each}
									{#each compare.slots.slice(1) as slot (slot.slot)}
										{@const delta = row.deltas.find((item) => item.to_slot === slot.slot) ?? row.deltas[slot.slot - 1]}
										<td class="numeric">
											{#if delta}
												{#if rowShowsMethodDiffers(row, delta)}
													<span class="tag tag-warn">method differs</span>
												{:else if metricDeltaShown(row, delta)}
													<div class="stack-sm" style="align-items:flex-end; gap:0.05rem">
														<span class:numeric={true}>
															{formatSignedDelta(delta.delta, row.unit)} {unitLabel(row.unit)}
															{#if metricDeltaIsRegression(row.id, delta.delta)}<span class="tag tag-bad" style="margin-left:0.25rem">regression</span>{/if}
														</span>
														{#if delta.delta_percent !== null && delta.delta_percent !== undefined && Number.isFinite(delta.delta_percent)}
															<span class="tiny faint">{delta.delta_percent > 0 ? '+' : ''}{formatNumber(delta.delta_percent, 2)}%</span>
														{/if}
													</div>
												{:else}
													<span class="faint">—</span>
												{/if}
											{:else}
												<span class="faint">—</span>
											{/if}
										</td>
									{/each}
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</div>
		</section>

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Score comparison</h2>
				{#if !compare.scores.same_method}<span class="tag tag-warn">different measurement methods</span>{/if}
			</div>
			<div class="card-body stack">
				<div class="table-wrap">
					<table class="data-table">
						<thead>
							<tr>
								<th>Composite score</th>
								{#each compare.scores.composite_score.slots as slot (slot.slot)}
									<th class="numeric">Slot {slot.slot + 1} · run #{slot.run_id}</th>
								{/each}
								{#each compare.scores.composite_score.deltas as delta (delta.to_slot)}
									<th class="numeric">Δ slot {delta.from_slot + 1} → {delta.to_slot + 1}</th>
								{/each}
							</tr>
						</thead>
						<tbody>
							<tr>
								<td>Composite</td>
								{#each compare.scores.composite_score.slots as slot (slot.slot)}
									<td class="numeric">{formatNumber(slot.score, 2)}</td>
								{/each}
								{#each compare.scores.composite_score.deltas as delta (delta.to_slot)}
									<td class="numeric">
										{#if !compare.scores.same_method || delta.outcome === 'method_differs'}
											<span class="tag tag-warn">method differs</span>
										{:else if scoreDeltaShown(compare.scores.same_method, delta)}
											<span class:numeric={true} class:regression-text={scoreDeltaIsRegression(delta.delta)}>
												{formatSignedDelta(delta.delta)}
												{#if scoreDeltaIsRegression(delta.delta)}<span class="tag tag-bad" style="margin-left:0.25rem">regression</span>{/if}
											</span>
										{:else}
											<span class="faint">—</span>
										{/if}
									</td>
								{/each}
							</tr>
						</tbody>
					</table>
				</div>

				<div class="table-wrap">
					<table class="data-table">
						<thead>
							<tr>
								<th>Component</th>
								<th class="numeric">Nominal weight</th>
								{#each compare.slots as slot (slot.slot)}
									<th class="numeric">Slot {slot.slot + 1}</th>
								{/each}
								{#each compare.slots.slice(1) as slot (slot.slot)}
									<th class="numeric">Δ slot 1 → {slot.slot + 1}</th>
								{/each}
							</tr>
						</thead>
						<tbody>
							{#each compare.scores.components as component (component.id)}
								<tr>
									<td>{component.label}</td>
									<td class="numeric">{formatNumber(component.nominal_weight, 0)}</td>
									{#each component.slots as slot (slot.slot)}
										<td class="numeric">{formatNumber(slot.score, 2)}</td>
									{/each}
									{#each component.deltas as delta (delta.to_slot)}
										<td class="numeric">
											{#if !compare.scores.same_method || delta.outcome === 'method_differs'}
												<span class="tag tag-warn">method differs</span>
											{:else if scoreDeltaShown(compare.scores.same_method, delta)}
												<span class="numeric">
													{formatSignedDelta(delta.delta)}
													{#if scoreDeltaIsRegression(delta.delta)}<span class="tag tag-bad" style="margin-left:0.25rem">regression</span>{/if}
												</span>
											{:else}
												<span class="faint">—</span>
											{/if}
										</td>
									{/each}
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</div>
		</section>

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Component &amp; leaf score deltas</h2>
				<span class="tiny muted">each leaf shows its evidence label</span>
			</div>
			<div class="card-body">
				<div class="table-wrap">
					<table class="data-table">
						<thead>
							<tr>
								<th>Leaf</th>
								<th class="numeric">Weight</th>
								{#each compare.slots as slot (slot.slot)}
									<th>Slot {slot.slot + 1} score &amp; evidence</th>
								{/each}
								{#each compare.slots.slice(1) as slot (slot.slot)}
									<th class="numeric">Δ slot 1 → {slot.slot + 1}</th>
								{/each}
							</tr>
						</thead>
						<tbody>
							{#each compare.scores.leaves as leaf (leaf.id)}
								<tr>
									<td>
										<div>{leaf.label}</div>
										<div class="tiny faint">{leaf.component}</div>
									</td>
									<td class="numeric">{formatNumber(leaf.nominal_weight, 0)}</td>
									{#each leaf.slots as slot (slot.slot)}
										<td>
											{#if slot.present}
												<div class="tags">
													<span class="numeric">{formatNumber(slot.score, 1)}</span>
													<EvidenceTag evidence={slot.evidence} fallback={slot.evidence_label ?? ''} />
												</div>
												<div class="tiny faint">contribution {formatNumber(slot.contribution, 2)}</div>
											{:else}
												<div class="tags"><span class="tag tag-faint">not present</span></div>
												{#if slot.reason}<div class="tiny muted break">{slot.reason}</div>{/if}
											{/if}
										</td>
									{/each}
									{#each leaf.deltas as delta (delta.to_slot)}
										<td class="numeric">
											{#if !compare.scores.same_method || delta.outcome === 'method_differs'}
												<span class="tag tag-warn">method differs</span>
											{:else if scoreDeltaShown(compare.scores.same_method, delta)}
												<div>{formatSignedDelta(delta.delta)}</div>
												{#if delta.contribution_delta !== null && delta.contribution_delta !== undefined}
													<div class="tiny faint">contribution {formatSignedDelta(delta.contribution_delta)}</div>
												{/if}
												{#if scoreDeltaIsRegression(delta.delta)}<span class="tag tag-bad">regression</span>{/if}
											{:else if delta.outcome === 'missing'}
												<span class="tiny muted">— missing</span>
											{:else}
												<span class="faint">—</span>
											{/if}
										</td>
									{/each}
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</div>
		</section>

		<div class="tiny faint">
			Evidence labels:
			{#each ['measured_from_log', 'buildwatch_reported', 'rated_by_me'] as key, index (key)}
				{#if index > 0} · {/if}{evidenceLabel(key)}
			{/each}
		</div>
	{/if}
</div>
