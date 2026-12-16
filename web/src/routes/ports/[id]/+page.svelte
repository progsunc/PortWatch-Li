<script lang="ts">
	import { page } from '$app/state';
	import { apiGet, describeError } from '#lib/api';
	import type { BuildDetail, BuildSummary, Note, PortRanking, RankingsResponse } from '#lib/types';
	import { formatCompareIds, formatDateTime, formatNumber } from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';
	import VerifiedBadge from '#lib/components/VerifiedBadge.svelte';
	import ConfidenceBadge from '#lib/components/ConfidenceBadge.svelte';
	import NoteList from '#lib/components/NoteList.svelte';
	import NoteForm from '#lib/components/NoteForm.svelte';

	interface PortNoteEntry {
		note: Note;
		buildId: number;
		buildVersion: string;
	}

	interface PortData {
		builds: BuildDetail[];
		port: { id: number; slug: string; name: string };
		game: { id: number; slug: string; title: string };
		notes: PortNoteEntry[];
		ranking: PortRanking | null;
	}

	let data = $state<PortData | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	const portParam = $derived(page.params.id ?? '');

	async function loadPort(raw: string) {
		loading = true;
		error = null;
		try {
			const id = Number.parseInt(raw, 10);
			if (!Number.isInteger(id) || id <= 0 || String(id) !== raw) {
				throw new Error('port id must be a positive integer');
			}
			const [buildsResponse, rankingsResponse] = await Promise.all([
				apiGet<{ builds: BuildSummary[] }>('/api/builds'),
				apiGet<RankingsResponse>('/api/rankings')
			]);
			const matching = buildsResponse.builds.filter((build) => build.port.id === id);
			const details = await Promise.all(
				matching.map((build) => apiGet<BuildDetail>(`/api/builds/${build.id}`))
			);
			const sorted = details.sort((left, right) => left.id - right.id);
			const fallbackPort =
				matching[0]?.port ?? rankingsResponse.ports.find((entry) => entry.port.id === id)?.port;
			const fallbackGame =
				matching[0]?.game ?? rankingsResponse.ports.find((entry) => entry.port.id === id)?.game;
			if (!fallbackPort || !fallbackGame) {
				throw new Error(`Port #${id} was not found or has no builds yet.`);
			}
			const notes = sorted.flatMap((build) =>
				build.notes.map((note) => ({
					note,
					buildId: build.id,
					buildVersion: build.latest_revision?.version ?? `build #${build.id}`
				}))
			);
			notes.sort(
				(left, right) =>
					left.note.created_at_ms - right.note.created_at_ms || left.note.id - right.note.id
			);
			data = {
				builds: sorted,
				port: fallbackPort,
				game: fallbackGame,
				notes,
				ranking: rankingsResponse.ports.find((entry) => entry.port.id === id) ?? null
			};
		} catch (caught) {
			error = describeError(caught);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		const raw = portParam;
		data = null;
		void loadPort(raw);
	});

	async function handleNoteCreated(_note: Note) {
		await loadPort(portParam);
	}

	function buildLabel(build: BuildDetail): string {
		return `build #${build.id} · ${build.latest_revision?.version ?? 'unversioned'}`;
	}

	const noteFormBuilds = $derived(
		data ? data.builds.map((build) => ({ id: build.id, label: buildLabel(build) })) : []
	);
	const noteList = $derived(data ? data.notes.map((entry) => entry.note) : []);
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
				<h2 class="section-title">Measured build ranking</h2>
				<span class="tiny muted">same method · identical present leaf set · ranked by composite score</span>
			</div>
			<div class="card-body stack">
				{#if data.ranking && data.ranking.measured_groups.length > 0}
					{#each data.ranking.measured_groups as group, groupIndex (group.method + ':' + group.present_leaves.join(',') + ':' + groupIndex)}
						<div class="stack-sm">
							<div class="small muted">
								Group {groupIndex + 1} · method <span class="tag">{group.method}</span> · present leaves:
								{group.present_leaves.join(', ') || 'none'}
							</div>
							<div class="table-wrap">
								<table class="data-table">
									<thead>
										<tr>
											<th class="numeric">Rank</th>
											<th>Build</th>
											<th class="numeric">Composite</th>
											<th>Confidence</th>
											<th>Verified</th>
											<th>Run</th>
										</tr>
									</thead>
									<tbody>
										{#each group.builds as entry (entry.build_id)}
											<tr>
												<td class="numeric">{entry.rank}</td>
												<td>
													<a href="/builds/{entry.build_id}">build #{entry.build_id}</a>
													<div class="small">{entry.version ?? '—'}</div>
												</td>
												<td class="numeric">{formatNumber(entry.composite_score, 2)}</td>
												<td><ConfidenceBadge level={entry.confidence} /></td>
												<td><VerifiedBadge verified={entry.verified} /></td>
												<td><a href="/runs/{entry.run_id}">run #{entry.run_id}</a></td>
											</tr>
										{/each}
									</tbody>
								</table>
							</div>
						</div>
					{/each}
				{:else}
					<div class="empty">No measured builds are available to rank for this port.</div>
				{/if}
			</div>
		</section>

		{#if data.ranking && (data.ranking.reported_only_groups.length > 0 || data.ranking.other_groups.length > 0)}
			<section class="card">
				<div class="card-header">
					<h2 class="section-title">BuildWatch-reported-only builds (shown separately)</h2>
					<span class="tag tag-faint">never ranked above measured builds</span>
				</div>
				<div class="card-body stack">
					{#each data.ranking.reported_only_groups as group, groupIndex (group.method + ':' + group.present_leaves.join(',') + ':r' + groupIndex)}
						<div class="stack-sm">
							<div class="small muted">
								Reported group {groupIndex + 1} · method <span class="tag">{group.method}</span> · present leaves:
								{group.present_leaves.join(', ') || 'none'}
							</div>
							<div class="table-wrap">
								<table class="data-table">
									<thead>
										<tr>
											<th class="numeric">Rank</th>
											<th>Build</th>
											<th class="numeric">Reported composite</th>
											<th>Confidence</th>
											<th>Verified</th>
											<th>Run</th>
										</tr>
									</thead>
									<tbody>
										{#each group.builds as entry (entry.build_id)}
											<tr>
												<td class="numeric">{entry.rank}</td>
												<td>
													<a href="/builds/{entry.build_id}">build #{entry.build_id}</a>
													<div class="small">{entry.version ?? '—'}</div>
												</td>
												<td class="numeric">{formatNumber(entry.composite_score, 2)}</td>
												<td><ConfidenceBadge level={entry.confidence} /></td>
												<td><VerifiedBadge verified={entry.verified} /></td>
												<td><a href="/runs/{entry.run_id}">run #{entry.run_id}</a></td>
											</tr>
										{/each}
									</tbody>
								</table>
							</div>
						</div>
					{/each}
					{#each data.ranking.other_groups as group, groupIndex (group.method + ':' + group.present_leaves.join(',') + ':o' + groupIndex)}
						<div class="stack-sm">
							<div class="small muted">Other group {groupIndex + 1} · method <span class="tag">{group.method}</span></div>
							<div class="table-wrap">
								<table class="data-table">
									<thead>
										<tr>
											<th class="numeric">Rank</th>
											<th>Build</th>
											<th class="numeric">Composite</th>
											<th>Confidence</th>
											<th>Run</th>
										</tr>
									</thead>
									<tbody>
										{#each group.builds as entry (entry.build_id)}
											<tr>
												<td class="numeric">{entry.rank}</td>
												<td><a href="/builds/{entry.build_id}">build #{entry.build_id}</a></td>
												<td class="numeric">{formatNumber(entry.composite_score, 2)}</td>
												<td><ConfidenceBadge level={entry.confidence} /></td>
												<td><a href="/runs/{entry.run_id}">run #{entry.run_id}</a></td>
											</tr>
										{/each}
									</tbody>
								</table>
							</div>
						</div>
					{/each}
				</div>
			</section>
		{/if}

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">All builds on this port</h2>
				<span class="tiny muted">{formatNumber(data.builds.length, 0)} build(s)</span>
			</div>
			<div class="card-body">
				<div class="table-wrap">
					<table class="data-table">
						<thead>
							<tr>
								<th>Build</th>
								<th>Verified</th>
								<th class="numeric">Runs</th>
								<th class="numeric">Revisions</th>
								<th>Created</th>
							</tr>
						</thead>
						<tbody>
							{#each data.builds as build (build.id)}
								<tr>
									<td>
										<a href="/builds/{build.id}">build #{build.id}</a>
										<div class="small">{build.latest_revision?.version ?? '—'}</div>
										{#if build.latest_revision?.commit}<div class="tiny faint">{build.latest_revision.commit}</div>{/if}
									</td>
									<td><VerifiedBadge verified={build.verified} /></td>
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
				<h2 class="section-title">Notes (append-only)</h2>
				<span class="tag tag-faint">append-only · no edit/delete</span>
			</div>
			<div class="card-body stack">
				<NoteList notes={noteList} emptyMessage="No notes recorded for builds of this port." />
				<div class="banner">
					<div class="banner-title">Add note to a build of {data.port.name}</div>
					<p class="tiny muted" style="margin:0.2rem 0 0.6rem">
						Choose which build of this port the note belongs to. Notes are append-only and rendered server-side.
					</p>
					<NoteForm builds={noteFormBuilds} onCreated={handleNoteCreated} />
				</div>
			</div>
		</section>
	{/if}
</div>
