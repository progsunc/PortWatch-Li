<script lang="ts">
	import { page } from '$app/state';
	import { apiGet, describeError } from '#lib/api';
	import type { BuildDetail, Note, RunDetail } from '#lib/types';
	import {
		confidenceLabel,
		formatCompareIds,
		formatDateTime,
		formatMetricValue,
		formatNumber
	} from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';
	import VerifiedBadge from '#lib/components/VerifiedBadge.svelte';
	import ConfidenceBadge from '#lib/components/ConfidenceBadge.svelte';
	import ScoreBreakdown from '#lib/components/ScoreBreakdown.svelte';
	import NoteList from '#lib/components/NoteList.svelte';
	import NoteForm from '#lib/components/NoteForm.svelte';

	interface BuildPageData {
		build: BuildDetail;
		representative: RunDetail | null;
		representativeSummary: BuildDetail['runs'][number] | null;
	}

	let data = $state<BuildPageData | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	const buildParam = $derived(page.params.id ?? '');

	$effect(() => {
		const raw = buildParam;
		let cancelled = false;
		loading = true;
		error = null;
		data = null;
		void (async () => {
			try {
				const id = Number.parseInt(raw, 10);
				if (!Number.isInteger(id) || id <= 0 || String(id) !== raw) {
					throw new Error('build id must be a positive integer');
				}
				const build = await apiGet<BuildDetail>(`/api/builds/${id}`);
				let representative: RunDetail | null = null;
				if (build.representative_run_id !== null) {
					representative = await apiGet<RunDetail>(`/api/runs/${build.representative_run_id}`);
				}
				if (cancelled) return;
				data = {
					build,
					representative,
					representativeSummary:
						build.runs.find((run) => run.id === build.representative_run_id) ?? null
				};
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

	async function reloadBuild() {
		if (!data) return;
		const buildId = data.build.id;
		const build = await apiGet<BuildDetail>(`/api/builds/${buildId}`);
		let representative: RunDetail | null = null;
		if (build.representative_run_id !== null) {
			representative = await apiGet<RunDetail>(`/api/runs/${build.representative_run_id}`);
		}
		data = {
			build,
			representative,
			representativeSummary:
				build.runs.find((run) => run.id === build.representative_run_id) ?? null
		};
	}

	async function handleNoteCreated(_note: Note) {
		await reloadBuild();
	}

	const verifiedReason = $derived.by(() => {
		if (!data || data.build.verified) return '';
		const build = data.build;
		if (build.runs.length === 0) {
			return 'No runs are attached yet. A build is verified when it has a High-confidence per-frame run with every blocking comparability field filled.';
		}
		const rep = data.representative;
		if (!rep) {
			return 'The build has no representative run object available, so it cannot be verified.';
		}
		const confidence = rep.score.confidence;
		const reasons = confidence.reasons.length > 0 ? ` Confidence reasons: ${confidence.reasons.join('; ')}.` : '';
		if (confidence.level !== 'high') {
			return `Representative run #${rep.id} is ${confidenceLabel(confidence.level)} confidence.${reasons} A build is verified only with a High-confidence per-frame run and all blocking comparability fields filled.`;
		}
		return `Representative run #${rep.id} is High confidence, but this build is not verified: a verified run must be a per-frame log with every blocking comparability field filled (game, GPU, resolution, preset, upscaler, frame generation, ray tracing, scene, target FPS, CPU, driver, Mesa, kernel, runtime).`;
	});
</script>

<svelte:head><title>{data ? `Build #${data.build.id}` : 'Build'} · PortWatch</title></svelte:head>

<div class="page">
	{#if loading}
		<LoadingState label="Loading build…" />
	{:else if error}
		<div class="page-header">
			<div><h1>Build</h1></div>
			<div class="header-actions"><a class="btn" href="/builds">All builds</a></div>
		</div>
		<ErrorPanel title="Build could not be loaded" message={error} />
	{:else if data}
		<div class="page-header">
			<div>
				<h1>Build #{data.build.id} <span class="muted">· {data.build.latest_revision?.version ?? 'unversioned'}</span></h1>
				<p class="page-subtitle">
					{data.build.game.title} · <a href="/ports/{data.build.port.id}">{data.build.port.name}</a>
					{#if data.build.latest_revision?.commit} · commit {data.build.latest_revision.commit}{/if}
					{#if data.build.latest_revision?.date} · built {data.build.latest_revision.date}{/if}
				</p>
			</div>
			<div class="header-actions">
				<VerifiedBadge verified={data.build.verified} />
				<a class="btn" href="/ports/{data.build.port.id}">Port builds</a>
				<a class="btn" href="/compare?ids={encodeURIComponent(formatCompareIds([{ kind: 'build', id: data.build.id }]))}">Open in compare</a>
			</div>
		</div>

		{#if !data.build.verified}
			<div class="banner banner-warn">
				<div class="banner-title">Not verified — reason</div>
				<p class="small break" style="margin:0">{verifiedReason}</p>
			</div>
		{:else}
			<div class="banner banner-good">
				<div class="banner-title">Verified build</div>
				<p class="small" style="margin:0">Has a High-confidence per-frame run with all blocking comparability fields filled.</p>
			</div>
		{/if}

		<div class="cards">
			<div class="card stat">
				<div class="stat-label">Representative run</div>
				<div class="stat-value">
					{#if data.build.representative_run_id}
						<a href="/runs/{data.build.representative_run_id}">#{data.build.representative_run_id}</a>
					{:else}
						—
					{/if}
				</div>
				<div class="stat-sub">
					{#if data.representativeSummary}
						{confidenceLabel(data.representativeSummary.confidence)} confidence · rev {formatNumber(data.representativeSummary.revision_no, 0)}
					{:else}no runs{/if}
				</div>
			</div>
			<div class="card stat">
				<div class="stat-label">Representative score</div>
				<div class="stat-value">{formatNumber(data.representative?.score.composite_score ?? data.representativeSummary?.composite_score, 2)}</div>
				<div class="stat-sub">{data.representative ? `score ${data.representative.score.score_version}` : 'from API summary'}</div>
			</div>
			<div class="card stat">
				<div class="stat-label">Runs / revisions</div>
				<div class="stat-value">{formatNumber(data.build.run_count, 0)} / {formatNumber(data.build.revision_count, 0)}</div>
				<div class="stat-sub">created {formatDateTime(data.build.created_at_ms)}</div>
			</div>
			<div class="card stat">
				<div class="stat-label">Target FPS</div>
				<div class="stat-value">{formatMetricValue(data.representative?.latest_revision.target_fps, 'fps')}</div>
				<div class="stat-sub">from representative revision metadata</div>
			</div>
		</div>

		{#if data.representative}
			<section class="stack">
				<div class="row-between">
					<h2 class="section-title">Score breakdown · representative run <a href="/runs/{data.representative.id}">#{data.representative.id}</a></h2>
					<div class="row">
						<ConfidenceBadge level={data.representative.score.confidence.level} />
						{#if data.representative.representative}<span class="tag tag-info">representative</span>{/if}
					</div>
				</div>
				<ScoreBreakdown score={data.representative.score} />
			</section>
		{:else}
			<div class="empty">No representative run is available, so there is no score breakdown yet.</div>
		{/if}

		<div class="grid grid-2">
			<section class="card">
				<div class="card-header">
					<h2 class="section-title">Representative run</h2>
				</div>
				<div class="card-body">
					{#if data.representative && data.representativeSummary}
						<div class="stack-sm">
							<div class="row">
								<a href="/runs/{data.representative.id}">open run #{data.representative.id}</a>
								<ConfidenceBadge level={data.representative.score.confidence.level} />
								<VerifiedBadge verified={data.representative.verified} />
								<span class="tag">composite {formatNumber(data.representative.score.composite_score, 2)}</span>
							</div>
							<dl class="definition-list">
								<dt>Log</dt><dd>{data.representative.log.filename}</dd>
								<dt>Parser</dt><dd>{data.representative.log.parser} · {data.representative.log.parser_version}</dd>
								<dt>Per-frame rows</dt><dd>{data.representative.log.frame_count === null ? 'aggregate only' : formatNumber(data.representative.log.frame_count, 0)}</dd>
								<dt>Revision</dt><dd>{formatNumber(data.representative.latest_revision.revision_no, 0)} · {data.representative.latest_revision.reason}</dd>
								<dt>Source</dt><dd>{data.representative.latest_revision.source}</dd>
							</dl>
						</div>
					{:else}
						<div class="empty">No representative run.</div>
					{/if}
				</div>
			</section>

			<section class="card">
				<div class="card-header">
					<h2 class="section-title">Latest build revision</h2>
					<span class="tag">{formatNumber(data.build.revision_count, 0)} revision(s)</span>
				</div>
				<div class="card-body">
					{#if data.build.latest_revision}
						{@const latest = data.build.latest_revision}
						<dl class="definition-list">
							<dt>Revision</dt><dd>{formatNumber(latest.revision_no, 0)}</dd>
							<dt>Version</dt><dd>{latest.version}</dd>
							<dt>Commit</dt><dd>{latest.commit ?? '—'}</dd>
							<dt>Built on</dt><dd>{latest.date ?? '—'}</dd>
							<dt>Reason</dt><dd>{latest.reason}</dd>
							<dt>Source</dt><dd>{latest.source}</dd>
							<dt>Created</dt><dd>{formatDateTime(latest.created_at_ms)}</dd>
						</dl>
					{:else}
						<div class="empty">No build revision recorded.</div>
					{/if}
				</div>
			</section>
		</div>

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Runs</h2>
				<span class="tiny muted">{formatNumber(data.build.runs.length, 0)} run(s)</span>
			</div>
			<div class="card-body">
				{#if data.build.runs.length === 0}
					<div class="empty">No runs attached to this build.</div>
				{:else}
					<div class="table-wrap">
						<table class="data-table">
							<thead>
								<tr>
									<th>Run</th>
									<th class="numeric">Revision</th>
									<th class="numeric">Composite</th>
									<th>Confidence</th>
									<th>Verified</th>
									<th>Representative</th>
									<th>Created</th>
								</tr>
							</thead>
							<tbody>
								{#each data.build.runs as run (run.id)}
									<tr>
										<td><a href="/runs/{run.id}">run #{run.id}</a></td>
										<td class="numeric">{formatNumber(run.revision_no, 0)}</td>
										<td class="numeric">{formatNumber(run.composite_score, 2)}</td>
										<td><ConfidenceBadge level={run.confidence} /></td>
										<td><VerifiedBadge verified={run.verified} /></td>
										<td>{#if run.representative}<span class="tag tag-info">yes</span>{:else}<span class="faint">no</span>{/if}</td>
										<td class="small muted">{formatDateTime(run.created_at_ms)}</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			</div>
		</section>

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Revision history</h2>
				<span class="tag tag-faint">append-only</span>
			</div>
			<div class="card-body">
				{#if data.build.revisions.length === 0}
					<div class="empty">No build revisions recorded.</div>
				{:else}
					<div class="table-wrap">
						<table class="data-table">
							<thead>
								<tr>
									<th class="numeric">#</th>
									<th>Version</th>
									<th>Commit</th>
									<th>Built on</th>
									<th>Reason</th>
									<th>Source</th>
									<th>Created</th>
								</tr>
							</thead>
							<tbody>
								{#each data.build.revisions as revision (revision.id)}
									<tr>
										<td class="numeric">{formatNumber(revision.revision_no, 0)}</td>
										<td>{revision.version}</td>
										<td>{revision.commit ?? '—'}</td>
										<td>{revision.date ?? '—'}</td>
										<td class="break">{revision.reason}</td>
										<td>{revision.source}</td>
										<td class="small muted">{formatDateTime(revision.created_at_ms)}</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			</div>
		</section>

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Notes (append-only)</h2>
				<span class="tag tag-faint">append-only · no edit/delete</span>
			</div>
			<div class="card-body stack">
				<NoteList notes={data.build.notes} emptyMessage="No notes recorded for this build." />
				<div class="banner">
					<div class="banner-title">Add note to build #{data.build.id}</div>
					<p class="tiny muted" style="margin:0.2rem 0 0.6rem">
						Notes are append-only. Markdown is rendered server-side with raw HTML escaped, unsafe link schemes dropped,
						and images reduced to alt text with a safe link.
					</p>
					<NoteForm
						builds={[{ id: data.build.id, label: `build #${data.build.id} · ${data.build.latest_revision?.version ?? 'unversioned'}` }]}
						initialBuildId={data.build.id}
						onCreated={handleNoteCreated}
					/>
				</div>
			</div>
		</section>
	{/if}
</div>
