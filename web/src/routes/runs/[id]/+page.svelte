<script lang="ts">
	import { page } from '$app/state';
	import { apiGet, describeError } from '#lib/api';
	import type { ChartCurve, RunDetail, SeriesResponse } from '#lib/types';
	import {
		confidenceLabel,
		formatBytes,
		formatCompareIds,
		formatDateTime,
		formatMetricValue,
		formatNumber,
		metadataFields,
		metadataWarnings
	} from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';
	import VerifiedBadge from '#lib/components/VerifiedBadge.svelte';
	import ConfidenceBadge from '#lib/components/ConfidenceBadge.svelte';
	import MethodTag from '#lib/components/MethodTag.svelte';
	import ScoreBreakdown from '#lib/components/ScoreBreakdown.svelte';
	import MetricTable from '#lib/components/MetricTable.svelte';
	import FrametimeChart from '#lib/components/FrametimeChart.svelte';
	import FpsHistogram from '#lib/components/FpsHistogram.svelte';

	interface RunPageData {
		run: RunDetail;
		series: SeriesResponse | null;
		seriesError: string | null;
	}

	let data = $state<RunPageData | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	const runParam = $derived(page.params.id ?? '');

	$effect(() => {
		const raw = runParam;
		let cancelled = false;
		loading = true;
		error = null;
		data = null;
		void (async () => {
			try {
				const id = Number.parseInt(raw, 10);
				if (!Number.isInteger(id) || id <= 0 || String(id) !== raw) {
					throw new Error('run id must be a positive integer');
				}
				const run = await apiGet<RunDetail>(`/api/runs/${id}`);
				let series: SeriesResponse | null = null;
				let seriesError: string | null = null;
				try {
					series = await apiGet<SeriesResponse>(`/api/runs/${id}/series`);
				} catch (caught) {
					seriesError = describeError(caught);
				}
				if (cancelled) return;
				data = { run, series, seriesError };
			} catch (caught) {
				if (!cancelled) error = describeError(caught);
			} finally {
				if (!cancelled) loading = false;
			}
		})();
		return () => {
			cancelled = true;
		};
	});

	const curve = $derived.by((): ChartCurve[] => {
		if (!data?.series?.has_series) return [];
		const series = data.series;
		if (!series.time_s || !series.frametime_ms) return [];
		return [
			{
				key: `run-${data.run.id}`,
				label: `${data.run.game.title} · build #${data.run.build_id} · run #${data.run.id}`,
				color: 'var(--series-1)',
				time_s: series.time_s,
				frametime_ms: series.frametime_ms,
				framesOver1s: series.frames_over_1s,
				sourceFrameCount: series.source_frame_count
			}
		];
	});

	const fields = $derived(data ? metadataFields(data.run.log.metadata) : {});
	const warnings = $derived(data ? metadataWarnings(data.run.log.metadata) : []);
</script>

<svelte:head><title>{data ? `Run #${data.run.id}` : 'Run'} · PortWatch</title></svelte:head>

<div class="page">
	{#if loading}
		<LoadingState label="Loading run…" />
	{:else if error}
		<div class="page-header">
			<div><h1>Run</h1></div>
			<div class="header-actions"><a class="btn" href="/">Dashboard</a></div>
		</div>
		<ErrorPanel title="Run could not be loaded" message={error} />
	{:else if data}
		{@const run = data.run}
		<div class="page-header">
			<div>
				<h1>Run #{run.id} <span class="muted">· {run.game.title}</span></h1>
				<p class="page-subtitle">
					<a href="/ports/{run.port.id}">{run.port.name}</a> · <a href="/builds/{run.build_id}">build #{run.build_id}</a>
					· {run.log.parser} · imported {formatDateTime(run.created_at_ms)}
				</p>
			</div>
			<div class="header-actions">
				<VerifiedBadge verified={run.verified} />
				{#if run.representative}<span class="tag tag-info">representative run</span>{/if}
				<a class="btn" href="/builds/{run.build_id}">Build</a>
				<a class="btn" href="/compare?ids={encodeURIComponent(formatCompareIds([{ kind: 'run', id: run.id }]))}">Compare run</a>
				<a class="btn" href="/api/runs/{run.id}/log" download>Raw log</a>
				<a class="btn" href="/api/runs/{run.id}/series.csv" download>Series CSV</a>
				<a class="btn" href="/api/export/run/{run.id}.json" download>Run JSON</a>
			</div>
		</div>

		<section class="cards">
			<div class="card stat">
				<div class="stat-label">Composite score</div>
				<div class="stat-value">{formatNumber(run.score.composite_score, 2)}</div>
				<div class="stat-sub">{run.score.score_version} · {run.score.score_version ? `present weight ${formatNumber(run.score.present_weight, 1)}` : ''}</div>
			</div>
			<div class="card stat">
				<div class="stat-label">Confidence</div>
				<div class="stat-value">{confidenceLabel(run.score.confidence.level)}</div>
				<div class="stat-sub"><ConfidenceBadge level={run.score.confidence.level} /></div>
			</div>
			<div class="card stat">
				<div class="stat-label">Log</div>
				<div class="stat-value">{formatNumber(run.log.frame_count, 0)}</div>
				<div class="stat-sub">
					{run.log.frame_count === null ? 'aggregate-only log (no per-frame rows)' : 'per-frame rows'} · {run.log.parser_version}
				</div>
			</div>
			<div class="card stat">
				<div class="stat-label">Latest revision</div>
				<div class="stat-value">#{formatNumber(run.latest_revision.revision_no, 0)}</div>
				<div class="stat-sub">{run.latest_revision.source} · {formatDateTime(run.latest_revision.created_at_ms)}</div>
			</div>
		</section>

		<div class="grid grid-sidebar">
			<div class="stack">
				<section class="stack">
					<div class="row-between">
						<h2 class="section-title">Score breakdown &amp; evidence</h2>
						<span class="tag">confidence reasons listed below</span>
					</div>
					<ScoreBreakdown score={run.score} />
				</section>

				<section class="card">
					<div class="card-header">
						<h2 class="section-title">Metrics</h2>
						<span class="tiny muted">values and method tags come from the API</span>
					</div>
					<div class="card-body">
						<MetricTable metrics={run.metrics} />
					</div>
				</section>

				<section class="card">
					<div class="card-header">
						<h2 class="section-title">Frametime series</h2>
						<div class="tags">
							{#if data.series?.has_series}
								<MethodTag method={run.metrics.frames_over_1s?.method ?? 'log_measured'} />
								<span class="tag">source frames: {formatNumber(data.series.source_frame_count, 0)}</span>
								<span class="tag">frames over 1 s: {formatNumber(data.series.frames_over_1s, 0)}</span>
								<span class="tag">points requested: {formatNumber(data.series.requested_points, 0)}</span>
							{/if}
						</div>
					</div>
					<div class="card-body">
						{#if data.seriesError}
							<ErrorPanel title="Series could not be loaded" message={data.seriesError} />
						{:else if data.series && !data.series.has_series}
							<div class="chart-empty">aggregate only, no per-frame data</div>
							<p class="chart-caption">
								This log is {data.series.parser ?? run.log.parser} aggregate data; no per-frame curve or histogram exists for it.
							</p>
						{:else if data.series}
							<FrametimeChart
								curves={curve}
								title="Frametime (ms) over time"
								chartId="run-frametime-chart"
								emptyMessage="aggregate only, no per-frame data"
							/>
						{:else}
							<div class="chart-empty">No series data returned.</div>
						{/if}
					</div>
				</section>

				<section class="card">
					<div class="card-header">
						<h2 class="section-title">FPS histogram</h2>
						<span class="tiny muted">fixed-width bins computed server-side from the full series</span>
					</div>
					<div class="card-body">
						{#if data.series?.has_series && data.series.fps_histogram}
							<FpsHistogram series={data.series} />
						{:else if data.series && !data.series.has_series}
							<div class="chart-empty">aggregate only, no per-frame data</div>
						{:else if data.seriesError}
							<div class="small muted">Histogram unavailable: {data.seriesError}</div>
						{:else}
							<div class="chart-empty">No histogram data returned.</div>
						{/if}
					</div>
				</section>

				<section class="card">
					<div class="card-header">
						<h2 class="section-title">Revision history</h2>
						<span class="tag tag-faint">append-only</span>
					</div>
					<div class="card-body">
						{#if run.revisions.length === 0}
							<div class="empty">No revisions recorded.</div>
						{:else}
							<div class="table-wrap">
								<table class="data-table">
									<thead>
										<tr>
											<th class="numeric">Rev</th>
											<th>Reason</th>
											<th>Source</th>
											<th class="numeric">Target FPS</th>
											<th>Ratings (c / h / a / fidelity)</th>
											<th class="numeric">Composite</th>
											<th>Confidence</th>
											<th>Created</th>
										</tr>
									</thead>
									<tbody>
										{#each run.revisions as entry (entry.revision.id)}
											<tr>
												<td class="numeric">{formatNumber(entry.revision.revision_no, 0)}</td>
												<td class="break">{entry.revision.reason}</td>
												<td>{entry.revision.source}</td>
												<td class="numeric">{formatMetricValue(entry.revision.target_fps, 'fps')}</td>
												<td class="small numeric">
													{entry.revision.ratings.crashes ?? '—'} / {entry.revision.ratings.hangs ?? '—'} / {entry.revision.ratings.artifact_events ?? '—'} / {entry.revision.ratings.fidelity ?? '—'}
												</td>
												<td class="numeric">{formatNumber(entry.analysis.score.composite_score, 2)}</td>
												<td><ConfidenceBadge level={entry.analysis.score.confidence.level} /></td>
												<td class="small muted">{formatDateTime(entry.revision.created_at_ms)}</td>
											</tr>
										{/each}
									</tbody>
								</table>
							</div>
						{/if}
					</div>
				</section>
			</div>

			<div class="stack">
				<section class="card">
					<div class="card-header">
						<h2 class="section-title">Latest revision metadata</h2>
					</div>
					<div class="card-body stack-sm">
						<dl class="definition-list">
							<dt>GPU</dt><dd>{run.latest_revision.gpu ?? '—'}</dd>
							<dt>CPU</dt><dd>{run.latest_revision.cpu ?? '—'}</dd>
							<dt>Driver</dt><dd>{run.latest_revision.driver ?? '—'}</dd>
							<dt>Mesa</dt><dd>{run.latest_revision.mesa ?? '—'}</dd>
							<dt>Kernel</dt><dd>{run.latest_revision.kernel ?? '—'}</dd>
							<dt>Runtime</dt><dd>{run.latest_revision.runtime ?? '—'}</dd>
							<dt>Resolution</dt><dd>{run.latest_revision.resolution ? `${run.latest_revision.resolution.width}x${run.latest_revision.resolution.height}` : '—'}</dd>
							<dt>Graphics preset</dt><dd>{run.latest_revision.graphics_preset ?? '—'}</dd>
							<dt>Upscaler</dt><dd>{run.latest_revision.upscaler ?? '—'}</dd>
							<dt>Frame generation</dt><dd>{run.latest_revision.frame_generation ?? '—'}</dd>
							<dt>Ray tracing</dt><dd>{run.latest_revision.ray_tracing ?? '—'}</dd>
							<dt>Scene</dt><dd>{run.latest_revision.scene ?? '—'}</dd>
							<dt>Target FPS</dt><dd>{formatMetricValue(run.latest_revision.target_fps, 'fps')}</dd>
							<dt>Ratings</dt>
							<dd>
								crashes {run.latest_revision.ratings.crashes ?? '—'} · hangs {run.latest_revision.ratings.hangs ?? '—'}
								· artifacts {run.latest_revision.ratings.artifact_events ?? '—'} · fidelity {run.latest_revision.ratings.fidelity ?? '—'}/5
							</dd>
							<dt>Reason</dt><dd>{run.latest_revision.reason}</dd>
							<dt>Source</dt><dd>{run.latest_revision.source}</dd>
						</dl>
						<div>
							<div class="field-label">Tester notes (read-only)</div>
							{#if run.latest_revision.tester_notes}
								<pre class="small break">{run.latest_revision.tester_notes}</pre>
							{:else}
								<div class="small muted">No tester notes.</div>
							{/if}
						</div>
					</div>
				</section>

				<section class="card">
					<div class="card-header">
						<h2 class="section-title">Log file</h2>
					</div>
					<div class="card-body">
						<dl class="definition-list">
							<dt>Filename</dt><dd>{run.log.filename}</dd>
							<dt>Parser</dt><dd>{run.log.parser} · {run.log.parser_version}</dd>
							<dt>Size</dt><dd>{formatBytes(run.log.byte_size)}</dd>
							<dt>SHA-256</dt><dd class="break tiny">{run.log.sha256}</dd>
							<dt>Received</dt><dd>{formatDateTime(run.log.received_at_ms)}</dd>
							<dt>Parsed</dt><dd>{formatDateTime(run.log.parsed_at_ms)}</dd>
							<dt>Frame rows</dt><dd>{run.log.frame_count === null ? 'aggregate only' : formatNumber(run.log.frame_count, 0)}</dd>
						</dl>
					</div>
				</section>

				<section class="card">
					<div class="card-header">
						<h2 class="section-title">Parser metadata</h2>
						{#if Object.keys(fields).length > 0}<span class="tag">{formatNumber(Object.keys(fields).length, 0)} fields</span>{/if}
					</div>
					<div class="card-body stack-sm">
						{#if warnings.length > 0}
							<div class="banner banner-warn">
								<div class="banner-title">Parser warnings</div>
								<ul class="issue-list" style="margin-top:0">
									{#each warnings as warning, index (index)}
										<li class="break">{warning}</li>
									{/each}
								</ul>
							</div>
						{/if}
						{#if Object.keys(fields).length === 0}
							<div class="small muted">No parser metadata fields.</div>
						{:else}
							<dl class="definition-list">
								{#each Object.entries(fields) as [key, value] (key)}
									<dt>{key}</dt>
									<dd class="break">{value}</dd>
								{/each}
							</dl>
						{/if}
					</div>
				</section>
			</div>
		</div>
	{/if}
</div>
