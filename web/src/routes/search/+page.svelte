<script lang="ts">
	import { page } from '$app/state';
	import { apiGet, describeError } from '#lib/api';
	import type { SearchResponse } from '#lib/types';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';

	let query = $state('');
	let response = $state<SearchResponse | null>(null);
	let loading = $state(false);
	let error = $state<string | null>(null);

	const urlQuery = $derived(page.url.searchParams.get('q') ?? '');

	$effect(() => {
		const q = urlQuery.trim();
		query = q;
		response = null;
		error = null;
		if (q.length < 2) {
			loading = false;
			return;
		}
		let cancelled = false;
		loading = true;
		void (async () => {
			try {
				const result = await apiGet<SearchResponse>(`/api/search?q=${encodeURIComponent(q)}`);
				if (!cancelled) response = result;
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

	function typeLabel(type: string): string {
		switch (type) {
			case 'note':
				return 'note';
			case 'game':
				return 'game';
			case 'port':
				return 'port';
			case 'build':
				return 'build';
			case 'tester_note':
				return 'tester note';
			case 'run_scene':
				return 'run scene';
			default:
				return type;
		}
	}
</script>

<svelte:head><title>{urlQuery ? `Search: ${urlQuery}` : 'Search'} · PortWatch</title></svelte:head>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Search</h1>
			<p class="page-subtitle">
				Full-text style search over note titles and bodies, game/port/build names, tester notes and run scenes.
				Queries must be at least 2 characters; results are capped at 50.
			</p>
		</div>
	</div>

	<section class="card">
		<div class="card-body">
			<form class="row" action="/search" method="get" role="search">
				<label class="sr-only" for="search-page-q">Search query</label>
				<input
					id="search-page-q"
					type="search"
					name="q"
					placeholder="At least 2 characters…"
					value={query}
					oninput={(event) => (query = (event.currentTarget as HTMLInputElement).value)}
					minlength="2"
					maxlength="200"
					style="flex:1 1 20rem"
				/>
				<button type="submit">Search</button>
			</form>
		</div>
	</section>

	{#if loading}
		<LoadingState label="Searching…" />
	{:else if error}
		<ErrorPanel title="Search failed" message={error} />
	{:else if urlQuery.trim().length < 2}
		<div class="empty">Enter a search query of at least 2 characters above.</div>
	{:else if response}
		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Results</h2>
				<span class="tiny muted">{response.count} match(es) for “{response.query}”</span>
			</div>
			<div class="card-body">
				{#if response.results.length === 0}
					<div class="empty">No matches found.</div>
				{:else}
					<ol class="issue-list" style="margin-top:0">
						{#each response.results as result (result.type + ':' + result.id + ':' + result.href)}
							<li class="stack-sm">
								<div class="row-between">
									<div class="row">
										<span class="tag tag-strong">{typeLabel(result.type)}</span>
										<a href={result.href}><strong>{result.title}</strong></a>
									</div>
									<a class="tiny" href={result.href}>open {result.href}</a>
								</div>
								<div class="small muted break">{result.snippet}</div>
								{#if result.context}
									<div class="tiny faint break">
										{#each Object.entries(result.context) as [key, value] (key)}
											{#if value !== null && value !== undefined && value !== ''}
												<span>{key}: {String(value)} </span>
											{/if}
										{/each}
									</div>
								{/if}
							</li>
						{/each}
					</ol>
				{/if}
			</div>
		</section>
	{/if}
</div>
