<script lang="ts">
	import { page } from '$app/state';
	import { apiGet, describeError } from '#lib/api';
	import type { BuildDetail, BuildSummary, Note } from '#lib/types';
	import { formatCompareIds, formatDateTime, formatNumber } from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';
	import VerifiedBadge from '#lib/components/VerifiedBadge.svelte';
	import ConfidenceBadge from '#lib/components/ConfidenceBadge.svelte';

	interface PortData {
		builds: BuildDetail[];
		port: { id: number; slug: string; name: string };
		game: { id: number; slug: string; title: string };
		notes: { note: Note; buildId: number; buildVersion: string }[];
	}

	let data = $state<PortData | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	const portParam = $derived(page.params.id ?? '');

	$effect(() => {
		const raw = portParam;
		let cancelled = false;
		loading = true;
		error = null;
		data = null;
		void (async () => {
			try {
				const id = Number.parseInt(raw, 10);
				if (!Number.isInteger(id) || id <= 0 || String(id) !== raw) {
					throw new Error('port id must be a positive integer');
				}
				const buildsResponse = await apiGet<{ builds: BuildSummary[] }>('/api/builds');
				const matching = buildsResponse.builds.filter((build) => build.port.id === id);
				if (matching.length === 0) {
					throw new Error(`Port #${id} was not found or has no builds yet.`);
				}
				const details = await Promise.all(
					matching.map((build) => apiGet<BuildDetail>(`/api/builds/${build.id}`))
				);
				if (cancelled) return;
				const sorted = details.sort((left, right) => left.id - right.id);
				const notes = sorted.flatMap((build) =>
					build.notes.map((note) => ({
						note,
						buildId: build.id,
						buildVersion: build.latest_revision?.version ?? `build #${build.id}`
					}))
				);
				notes.sort((left, right) => left.note.created_at_ms - right.note.created_at_ms || left.note.id - right.note.id);
				data = {
					builds: sorted,
					port: sorted[0].port,
					game: sorted[0].game,
					notes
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

	function representativeScore(build: BuildDetail) {
		return build.runs.find((run) => run.id === build.representative_run_id) ?? null;
	}
</script>

<svelte:head><title>{data ? data.port.name : 'Port'} · PortWatch</title></svelte:head>

<div class="page">
	{#if loading}
		<LoadingState label="Loading port…" />
	{:else if error}
		<div class="page-header">
			<div><h1>Port</h1></div>
			<div class="header-actions"><a class="btn" href="/games">All games</a></div>
		</div>
		<ErrorPanel title="Port could not be loaded" message={error} />
	{:else if data}
		<div class="page-header">
			<div>
				<h1>{data.port.name}</h1>
				<p class="page-subtitle">
					{data.game.title} <span class="faint">({data.game.slug})</span> · port slug {data.port.slug} · port #{data.port.id}
				</p>
			</div>
			<div class="header-actions">
				<a class="btn" href="/games">All games</a>
				{#if data.builds.length >= 2}
					<a class="btn" href="/compare?ids={encodeURIComponent(formatCompareIds(data.builds.slice(0, 4).map((build) => ({ kind: 'build', id: build.id }))))}">Compare builds</a>
				{:else}
					<a class="btn" href="/compare">Compare</a>
				{/if}
				<a class="btn btn-primary" href="/imports">Import log</a>
			</div>
		</div>

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Builds &amp; scores</h2>
				<span class="tiny muted">{formatNumber(data.builds.length, 0)} build(s)</span>
			</div>
			<div class="card-body">
				<div class="table-wrap">
					<table class="data-table">
						<thead>
							<tr>
								<th>Build</th>
								<th>Verified</th>
								<th>Representative run</th>
								<th class="numeric">Composite score</th>
								<th>Confidence</th>
								<th class="numeric">Runs</th>
								<th class="numeric">Revisions</th>
								<th>Created</th>
							</tr>
						</thead>
						<tbody>
							{#each data.builds as build (build.id)}
								{@const rep = representativeScore(build)}
								<tr>
									<td>
										<a href="/builds/{build.id}">build #{build.id}</a>
										<div class="small">{build.latest_revision?.version ?? '—'}</div>
										{#if build.latest_revision?.commit}<div class="tiny faint">{build.latest_revision.commit}</div>{/if}
									</td>
									<td><VerifiedBadge verified={build.verified} /></td>
									<td>
										{#if rep}
											<a href="/runs/{rep.id}">run #{rep.id}</a>
											{#if rep.representative}<span class="tag tag-info">representative</span>{/if}
										{:else}
											<span class="faint">—</span>
										{/if}
									</td>
									<td class="numeric">{formatNumber(rep?.composite_score, 2)}</td>
									<td>{#if rep}<ConfidenceBadge level={rep.confidence} />{:else}<span class="faint">—</span>{/if}</td>
									<td class="numeric">{formatNumber(build.run_count, 0)}</td>
									<td class="numeric">{formatNumber(build.revision_count, 0)}</td>
									<td class="small muted">{formatDateTime(build.created_at_ms)}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</div>
		</section>

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Notes (read-only)</h2>
				<span class="tag tag-faint">read-only</span>
			</div>
			<div class="card-body">
				{#if data.notes.length === 0}
					<div class="empty">No notes recorded for builds of this port.</div>
				{:else}
					<div class="stack-sm">
						{#each data.notes as entry (entry.note.id)}
							<article class="banner">
								<div class="row-between">
									<strong>{entry.note.title}</strong>
									<span class="tiny faint">{formatDateTime(entry.note.created_at_ms)}</span>
								</div>
								<p class="small break" style="white-space:pre-wrap; margin:0.4rem 0">{entry.note.body_markdown}</p>
								<div class="tiny muted">
									<a href="/builds/{entry.buildId}">build #{entry.buildId}</a>
									<span>· {entry.buildVersion}</span>
									<span>· source: {entry.note.source}</span>
								</div>
							</article>
						{/each}
					</div>
				{/if}
			</div>
		</section>
	{/if}
</div>
