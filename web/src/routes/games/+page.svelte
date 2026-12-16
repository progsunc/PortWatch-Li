<script lang="ts">
	import { apiGet, describeError } from '#lib/api';
	import type { BuildSummary, GameSummary } from '#lib/types';
	import { formatDateTime, formatNumber } from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';

	interface GameWithPorts {
		game: GameSummary;
		ports: { id: number; slug: string; name: string; buildCount: number }[];
	}

	let games = $state<GameWithPorts[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	$effect(() => {
		let cancelled = false;
		void (async () => {
			try {
				const [gamesResponse, buildsResponse] = await Promise.all([
					apiGet<{ games: GameSummary[] }>('/api/games'),
					apiGet<{ builds: BuildSummary[] }>('/api/builds')
				]);
				if (cancelled) return;
				const portMap = new Map<number, { id: number; slug: string; name: string; buildCount: number; gameId: number }>();
				for (const build of buildsResponse.builds) {
					const existing = portMap.get(build.port.id);
					if (existing) {
						existing.buildCount += 1;
					} else {
						portMap.set(build.port.id, {
							id: build.port.id,
							slug: build.port.slug,
							name: build.port.name,
							buildCount: 1,
							gameId: build.game.id
						});
					}
				}
				games = gamesResponse.games.map((game) => ({
					game,
					ports: [...portMap.values()]
						.filter((port) => port.gameId === game.id)
						.sort((left, right) => left.name.localeCompare(right.name))
				}));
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

<svelte:head><title>Games · PortWatch</title></svelte:head>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Games</h1>
			<p class="page-subtitle">Games and their ports. Open a port to see its builds, scores and read-only notes.</p>
		</div>
		<div class="header-actions">
			<a class="btn" href="/imports">Import log</a>
		</div>
	</div>

	{#if loading}
		<LoadingState label="Loading games…" />
	{:else if error}
		<ErrorPanel title="Games could not be loaded" message={error} />
	{:else if games.length === 0}
		<div class="empty">No games recorded yet. Import a log to create the first game, port and build.</div>
	{:else}
		<div class="cards-wide">
			{#each games as entry (entry.game.id)}
				<section class="card">
					<div class="card-header">
						<div>
							<div style="font-weight:600">{entry.game.title}</div>
							<div class="tiny faint">{entry.game.slug} · created {formatDateTime(entry.game.created_at_ms)}</div>
						</div>
						<span class="tag tag-strong">ports: {formatNumber(entry.game.port_count, 0)}</span>
					</div>
					<div class="card-body">
						{#if entry.ports.length === 0}
							<div class="small muted">No ports with builds are referenced yet.</div>
						{:else}
							<ul class="leaf-list">
								{#each entry.ports as port (port.id)}
									<li class="leaf-item">
										<div class="row-between">
											<a href="/ports/{port.id}">{port.name}</a>
											<span class="tag">{formatNumber(port.buildCount, 0)} build(s)</span>
										</div>
										<div class="tiny faint">{port.slug}</div>
									</li>
								{/each}
							</ul>
						{/if}
					</div>
				</section>
			{/each}
		</div>
	{/if}
</div>
