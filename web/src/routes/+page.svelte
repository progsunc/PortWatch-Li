<script lang="ts">
	import { apiGet, describeError } from '#lib/api';
	import type {
		BuildDetail,
		BuildSummary,
		GameSummary,
		ImportRecord,
		ImportsResponse,
		Overview
	} from '#lib/types';
	import {
		confidenceLabel,
		formatBytes,
		formatDateTime,
		formatNumber,
		statusLabel
	} from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';
	import StatusBadge from '#lib/components/StatusBadge.svelte';
	import ConfidenceBadge from '#lib/components/ConfidenceBadge.svelte';
	import VerifiedBadge from '#lib/components/VerifiedBadge.svelte';

	interface DashboardPayload {
		overview: Overview;
		games: GameSummary[];
		builds: BuildSummary[];
		details: BuildDetail[];
		lastImport: ImportRecord | null;
	}

	interface RankedPort {
		id: number;
		slug: string;
		name: string;
		gameId: number;
		gameTitle: string;
		buildCount: number;
		verifiedBuilds: number;
		bestScore: number | null;
		bestRunId: number | null;
		bestBuildId: number | null;
		bestVersion: string | null;
	}

	let payload = $state<DashboardPayload | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	$effect(() => {
		let cancelled = false;
		void (async () => {
			try {
				const [overview, gamesResponse, buildsResponse, importsResponse] = await Promise.all([
					apiGet<Overview>('/api/overview'),
					apiGet<{ games: GameSummary[] }>('/api/games'),
					apiGet<{ builds: BuildSummary[] }>('/api/builds'),
					apiGet<ImportsResponse>('/api/imports')
				]);
				const details = await Promise.all(
					buildsResponse.builds.map((build) => apiGet<BuildDetail>(`/api/builds/${build.id}`))
				);
				if (cancelled) return;
				payload = {
					overview,
					games: gamesResponse.games,
					builds: buildsResponse.builds,
					details,
					lastImport: importsResponse.log[0] ?? null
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

	const ranked = $derived.by(() => {
		if (!payload) return { byGame: [] as { game: GameSummary; ports: RankedPort[] }[], bestVerified: null as { detail: BuildDetail; runId: number; score: number } | null };

		const portMap = new Map<number, RankedPort>();
		for (const detail of payload.details) {
			const representative = detail.runs.find((run) => run.id === detail.representative_run_id);
			const score = representative?.composite_score ?? null;
			let entry = portMap.get(detail.port.id);
			if (!entry) {
				entry = {
					id: detail.port.id,
					slug: detail.port.slug,
					name: detail.port.name,
					gameId: detail.game.id,
					gameTitle: detail.game.title,
					buildCount: 0,
					verifiedBuilds: 0,
					bestScore: null,
					bestRunId: null,
					bestBuildId: null,
					bestVersion: detail.latest_revision?.version ?? null
				};
				portMap.set(detail.port.id, entry);
			}
			entry.buildCount += 1;
			if (detail.verified) entry.verifiedBuilds += 1;
			if (score !== null && (entry.bestScore === null || score > entry.bestScore)) {
				entry.bestScore = score;
				entry.bestRunId = representative?.id ?? null;
				entry.bestBuildId = detail.id;
				entry.bestVersion = detail.latest_revision?.version ?? null;
			}
		}

		const byGame = payload.games.map((game) => {
			const ports = [...portMap.values()]
				.filter((port) => port.gameId === game.id)
				.sort((left, right) => {
					if (left.bestScore === null && right.bestScore === null) return left.name.localeCompare(right.name);
					if (left.bestScore === null) return 1;
					if (right.bestScore === null) return -1;
					if (right.bestScore !== left.bestScore) return right.bestScore - left.bestScore;
					return left.name.localeCompare(right.name);
				});
			return { game, ports };
		});

		const verified = payload.details
			.filter((detail) => detail.verified)
			.map((detail) => {
				const representative = detail.runs.find((run) => run.id === detail.representative_run_id);
				return {
					detail,
					runId: representative?.id ?? detail.representative_run_id ?? 0,
					score: representative?.composite_score ?? Number.NEGATIVE_INFINITY
				};
			})
			.filter((entry) => entry.runId > 0 && Number.isFinite(entry.score))
			.sort((left, right) => right.score - left.score);

		return { byGame, bestVerified: verified[0] ?? null };
	});

	function entityHref(item: { entity_type: string; entity_id: number | null }): string | null {
		if (item.entity_id === null) return null;
		if (item.entity_type === 'run') return `/runs/${item.entity_id}`;
		if (item.entity_type === 'build') return `/builds/${item.entity_id}`;
		return null;
	}
</script>

<svelte:head><title>Dashboard · PortWatch</title></svelte:head>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Dashboard</h1>
			<p class="page-subtitle">Local performance port database. Every metric and score is read from the PortWatch API; this UI only formats API values.</p>
		</div>
		<div class="header-actions">
			<a class="btn btn-primary" href="/imports">Import log</a>
			<a class="btn" href="/compare">Open compare</a>
			<a class="btn" href="/method">How scoring works</a>
		</div>
	</div>

	{#if loading}
		<LoadingState label="Loading dashboard…" />
	{:else if error}
		<ErrorPanel title="Dashboard could not be loaded" message={error} />
	{:else if payload}
		<section class="cards" aria-label="Counts">
			<a class="card stat" href="/games">
				<div class="stat-label">Games</div>
				<div class="stat-value">{formatNumber(payload.overview.counts.games, 0)}</div>
				<div class="stat-sub">ports: {formatNumber(payload.overview.counts.ports, 0)}</div>
			</a>
			<a class="card stat" href="/builds">
				<div class="stat-label">Builds</div>
				<div class="stat-value">{formatNumber(payload.overview.counts.builds, 0)}</div>
				<div class="stat-sub">verified: {formatNumber(payload.overview.verified_builds, 0)} · unverified: {formatNumber(payload.overview.unverified_builds, 0)}</div>
			</a>
			<div class="card stat">
				<div class="stat-label">Runs</div>
				<div class="stat-value">{formatNumber(payload.overview.counts.runs, 0)}</div>
				<div class="stat-sub">notes: {formatNumber(payload.overview.counts.notes, 0)}</div>
			</div>
			<a class="card stat" href="/imports">
				<div class="stat-label">Imports</div>
				<div class="stat-value">{formatNumber(payload.overview.counts.imports, 0)}</div>
				<div class="stat-sub">staged: {formatNumber(payload.overview.counts.staged_imports, 0)} · rejected: {formatNumber(payload.overview.counts.rejected_imports, 0)}</div>
			</a>
		</section>

		<div class="grid grid-sidebar">
			<div class="stack">
				<section class="card">
					<div class="card-header">
						<h2 class="section-title">Ranked ports per game</h2>
						<span class="tiny muted">ranked by best API composite score across build runs</span>
					</div>
					<div class="card-body stack-sm">
						{#if ranked.byGame.length === 0}
							<div class="empty">No games have been recorded yet.</div>
						{:else}
							{#each ranked.byGame as entry (entry.game.id)}
								<div class="stack-sm">
									<div class="row-between">
										<div>
											<span style="font-weight:600">{entry.game.title}</span>
											<span class="tiny faint"> · {entry.game.slug} · ports reported by API: {formatNumber(entry.game.port_count, 0)}</span>
										</div>
									</div>
									{#if entry.ports.length === 0}
										<div class="small muted">No ports with builds yet for this game.</div>
									{:else}
										<div class="table-wrap">
											<table class="data-table">
												<thead>
													<tr>
														<th>#</th>
														<th>Port</th>
														<th class="numeric">Best score</th>
														<th class="numeric">Builds</th>
														<th>Best build / run</th>
														<th class="numeric">Verified builds</th>
													</tr>
												</thead>
												<tbody>
													{#each entry.ports as port, index (port.id)}
														<tr>
															<td class="numeric">{index + 1}</td>
															<td><a href="/ports/{port.id}">{port.name}</a><div class="tiny faint">{port.slug}</div></td>
															<td class="numeric">{formatNumber(port.bestScore, 2)}</td>
															<td class="numeric">{formatNumber(port.buildCount, 0)}</td>
															<td>
																{#if port.bestBuildId}
																	<a href="/builds/{port.bestBuildId}">build #{port.bestBuildId}</a>
																	{#if port.bestVersion}<span class="tiny muted"> {port.bestVersion}</span>{/if}
																	{#if port.bestRunId}
																		<div class="tiny"><a href="/runs/{port.bestRunId}">run #{port.bestRunId}</a></div>
																	{/if}
																{:else}
																	<span class="faint">—</span>
																{/if}
															</td>
															<td class="numeric">{formatNumber(port.verifiedBuilds, 0)}</td>
														</tr>
													{/each}
												</tbody>
											</table>
										</div>
									{/if}
								</div>
							{/each}
						{/if}
					</div>
				</section>

				<div class="grid grid-2">
					<section class="card">
						<div class="card-header">
							<h2 class="section-title">Best verified build</h2>
							<a class="tiny" href="/builds">all builds</a>
						</div>
						<div class="card-body">
							{#if ranked.bestVerified}
								{@const best = ranked.bestVerified}
								<div class="stack-sm">
									<div class="row">
										<VerifiedBadge verified={true} />
										<span class="tag tag-strong">score {formatNumber(best.score, 2)}</span>
										<ConfidenceBadge level={best.detail.runs.find((run) => run.id === best.runId)?.confidence ?? 'high'} />
									</div>
									<div>
										<div style="font-weight:600"><a href="/builds/{best.detail.id}">Build #{best.detail.id}</a> {best.detail.latest_revision?.version ?? ''}</div>
										<div class="small muted">
											{best.detail.game.title} · <a href="/ports/{best.detail.port.id}">{best.detail.port.name}</a>
										</div>
									</div>
									<div class="small">
										Representative run: <a href="/runs/{best.runId}">run #{best.runId}</a>
										{#if best.detail.latest_revision?.commit} · commit {best.detail.latest_revision.commit}{/if}
									</div>
								</div>
							{:else}
								<div class="empty">No verified build yet. Verified builds need a High-confidence per-frame run with all blocking comparability fields filled.</div>
							{/if}
						</div>
					</section>

					<section class="card">
						<div class="card-header">
							<h2 class="section-title">Last import state</h2>
							<a class="tiny" href="/imports">imports</a>
						</div>
						<div class="card-body">
							{#if payload.lastImport}
								{@const last = payload.lastImport}
								<div class="stack-sm">
									<div class="row">
										<StatusBadge status={last.status} />
										<span class="small break">{last.filename}</span>
									</div>
									<div class="small muted">
										{last.parser ?? last.detected_format ?? 'unknown parser'} · {formatBytes(last.byte_size)} · {formatDateTime(last.created_at_ms)}
									</div>
									{#if last.issues.length > 0}
										<div class="small" style="color:var(--bad)">{formatNumber(last.issues.length, 0)} parser issue(s)</div>
									{/if}
									<div class="small">
										status: <strong>{statusLabel(last.status)}</strong>
										{#if last.run_id} · <a href="/runs/{last.run_id}">run #{last.run_id}</a>{/if}
									</div>
								</div>
							{:else}
								<div class="empty">No imports recorded yet.</div>
							{/if}
						</div>
					</section>
				</div>

				<section class="card">
					<div class="card-header">
						<h2 class="section-title">Recent runs</h2>
					</div>
					<div class="card-body">
						{#if payload.overview.recent_runs.length === 0}
							<div class="empty">No runs imported yet.</div>
						{:else}
							<div class="table-wrap">
								<table class="data-table">
									<thead>
										<tr>
											<th>Run</th>
											<th>Build</th>
											<th class="numeric">Rev</th>
											<th class="numeric">Composite</th>
											<th>Confidence</th>
											<th>Verified</th>
											<th>Imported</th>
										</tr>
									</thead>
									<tbody>
										{#each payload.overview.recent_runs as run (run.id)}
											<tr>
												<td><a href="/runs/{run.id}">run #{run.id}</a>{#if run.representative} <span class="tag tag-info">representative</span>{/if}</td>
												<td><a href="/builds/{run.build_id}">build #{run.build_id}</a></td>
												<td class="numeric">{formatNumber(run.revision_no, 0)}</td>
												<td class="numeric">{formatNumber(run.composite_score, 2)}</td>
												<td><ConfidenceBadge level={run.confidence} /></td>
												<td><VerifiedBadge verified={run.verified} /></td>
												<td class="small muted">{formatDateTime(run.created_at_ms)}</td>
											</tr>
										{/each}
									</tbody>
								</table>
							</div>
						{/if}
					</div>
				</section>
			</div>

			<section class="card">
				<div class="card-header">
					<h2 class="section-title">Recent activity</h2>
				</div>
				<div class="card-body">
					{#if payload.overview.recent_activity.length === 0}
						<div class="empty">No activity yet.</div>
					{:else}
						<ol class="issue-list" style="margin-top:0">
							{#each payload.overview.recent_activity as item (item.id)}
								<li class="stack-sm">
									<div class="row-between">
										<span class="tag tag-strong">{item.kind}</span>
										<span class="tiny faint">{formatDateTime(item.occurred_at_ms)}</span>
									</div>
									<div class="small break">
										{#if entityHref(item)}
											<a href={entityHref(item)}>{item.summary}</a>
										{:else}
											{item.summary}
										{/if}
									</div>
									{#if item.reason}
										<div class="tiny muted break">reason: {item.reason}</div>
									{/if}
									<div class="tiny faint">source: {item.source}{item.entity_type ? ` · ${item.entity_type}` : ''}</div>
								</li>
							{/each}
						</ol>
					{/if}
				</div>
			</section>
		</div>
	{/if}
</div>
