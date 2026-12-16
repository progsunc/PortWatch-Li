<script lang="ts">
	import { apiGet, describeError } from '#lib/api';
	import type { BuildDetail, BuildSummary } from '#lib/types';
	import { formatDateTime, formatNumber } from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';
	import VerifiedBadge from '#lib/components/VerifiedBadge.svelte';
	import ConfidenceBadge from '#lib/components/ConfidenceBadge.svelte';

	let builds = $state<BuildDetail[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	$effect(() => {
		let cancelled = false;
		void (async () => {
			try {
				const response = await apiGet<{ builds: BuildSummary[] }>('/api/builds');
				const details = await Promise.all(
					response.builds.map((build) => apiGet<BuildDetail>(`/api/builds/${build.id}`))
				);
				if (cancelled) return;
				builds = details.sort((left, right) => left.id - right.id);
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
</script>

<svelte:head><title>Builds · PortWatch</title></svelte:head>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Builds</h1>
			<p class="page-subtitle">All builds across games and ports. Open a build for its score breakdown, representative run, revision history and verification state.</p>
		</div>
		<div class="header-actions">
			<a class="btn" href="/compare">Compare</a>
			<a class="btn" href="/imports">Import log</a>
		</div>
	</div>

	{#if loading}
		<LoadingState label="Loading builds…" />
	{:else if error}
		<ErrorPanel title="Builds could not be loaded" message={error} />
	{:else if builds.length === 0}
		<div class="empty">No builds recorded yet.</div>
	{:else}
		<section class="card">
			<div class="card-body">
				<div class="table-wrap">
					<table class="data-table">
						<thead>
							<tr>
								<th>Build</th>
								<th>Game / port</th>
								<th>Verified</th>
								<th class="numeric">Composite score</th>
								<th>Confidence</th>
								<th>Representative run</th>
								<th class="numeric">Runs</th>
								<th class="numeric">Revisions</th>
								<th>Created</th>
							</tr>
						</thead>
						<tbody>
							{#each builds as build (build.id)}
								{@const rep = build.runs.find((run) => run.id === build.representative_run_id) ?? null}
								<tr>
									<td>
										<a href="/builds/{build.id}">build #{build.id}</a>
										<div class="small">{build.latest_revision?.version ?? '—'}</div>
									</td>
									<td>
										<div>{build.game.title}</div>
										<div class="tiny"><a href="/ports/{build.port.id}">{build.port.name}</a></div>
									</td>
									<td><VerifiedBadge verified={build.verified} /></td>
									<td class="numeric">{formatNumber(rep?.composite_score, 2)}</td>
									<td>{#if rep}<ConfidenceBadge level={rep.confidence} />{:else}<span class="faint">—</span>{/if}</td>
									<td>{#if rep}<a href="/runs/{rep.id}">run #{rep.id}</a>{:else}<span class="faint">—</span>{/if}</td>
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
	{/if}
</div>
