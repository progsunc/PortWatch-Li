<script lang="ts">
	const exports = [
		{
			href: '/api/export/builds.csv',
			title: 'Builds CSV',
			description: 'One row per build with game/port/build identity, version metadata, verification state and representative score.'
		},
		{
			href: '/api/export/runs.csv',
			title: 'Runs CSV',
			description: 'One row per run with key metadata, every metric value and method, composite score, confidence and verified flag. Text cells are CSV-injection safe.'
		},
		{
			href: '/api/export/runs.json',
			title: 'All runs JSON',
			description: 'Every run with full revision history, analysis, metrics, score and log metadata.'
		}
	];
</script>

<svelte:head><title>Export · PortWatch</title></svelte:head>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Export</h1>
			<p class="page-subtitle">
				Download PortWatch records for offline analysis or archiving. Exports never include absolute server paths.
			</p>
		</div>
	</div>

	<div class="cards-wide">
		{#each exports as item (item.href)}
			<section class="card">
				<div class="card-header">
					<h2 class="section-title">{item.title}</h2>
					<a class="btn btn-primary" href={item.href} download>Download</a>
				</div>
				<div class="card-body">
					<p class="small muted" style="margin:0">{item.description}</p>
					<div class="tiny faint" style="margin-top:0.5rem">{item.href}</div>
				</div>
			</section>
		{/each}
	</div>

	<section class="card">
		<div class="card-header">
			<h2 class="section-title">Per-run downloads</h2>
		</div>
		<div class="card-body stack-sm">
			<p class="small muted" style="margin:0">
				Each run page has direct download buttons for the original raw log, the full-resolution per-frame series CSV
				(<code>time_s</code>, <code>frametime_ms</code> and every stored column), and the single-run JSON export.
				Aggregate-only runs return an explanatory JSON 404 for the series CSV.
			</p>
			<div class="small">
				Run JSON: <code>/api/export/run/{'{id}'}.json</code> · Raw log: <code>/api/runs/{'{id}'}/log</code> ·
				Series CSV: <code>/api/runs/{'{id}'}/series.csv</code>
			</div>
		</div>
	</section>
</div>
