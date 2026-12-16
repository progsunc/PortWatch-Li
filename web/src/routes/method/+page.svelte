<script lang="ts">
	import { apiGet, describeError } from '#lib/api';
	import type { MethodDoc } from '#lib/types';
	import { formatNumber, unitLabel } from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';

	let method = $state<MethodDoc | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	$effect(() => {
		let cancelled = false;
		void (async () => {
			try {
				const response = await apiGet<MethodDoc>('/api/method');
				if (!cancelled) method = response;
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

	function humanize(key: string): string {
		return key.replace(/_/g, ' ');
	}

	function formatValue(value: unknown): string {
		if (value === null || value === undefined) return '—';
		if (typeof value === 'string') return value;
		if (typeof value === 'number' || typeof value === 'boolean') return String(value);
		if (Array.isArray(value)) return value.map((item) => formatValue(item)).join(', ');
		try {
			return JSON.stringify(value);
		} catch {
			return String(value);
		}
	}

	function scalarEntries(record: Record<string, unknown>): [string, unknown][] {
		return Object.entries(record).filter(
			([, value]) => value === null || typeof value !== 'object'
		);
	}

	function nestedEntries(record: Record<string, unknown>): [string, Record<string, unknown>][] {
		const out: [string, Record<string, unknown>][] = [];
		for (const [key, value] of Object.entries(record)) {
			if (value !== null && typeof value === 'object' && !Array.isArray(value)) {
				out.push([key, value as Record<string, unknown>]);
			}
		}
		return out;
	}

	function fieldLabel(field: unknown, fallback = ''): string {
		if (field && typeof field === 'object') {
			const record = field as Record<string, unknown>;
			const label = typeof record.label === 'string' ? record.label : '';
			const id = typeof record.id === 'string' ? record.id : '';
			return label && id ? `${label} (${id})` : label || id || fallback;
		}
		return fallback;
	}


	const comparability = $derived(method ? (method.comparability as Record<string, unknown>) : {});
	const blocking = $derived(
		comparability.blocking && typeof comparability.blocking === 'object'
			? (comparability.blocking as Record<string, unknown>)
			: {}
	);
	const warningOnly = $derived(
		comparability.warning_only && typeof comparability.warning_only === 'object'
			? (comparability.warning_only as Record<string, unknown>)
			: {}
	);
	const blockingFields = $derived(Array.isArray(blocking.fields) ? blocking.fields : []);
	const warningFields = $derived(Array.isArray(warningOnly.fields) ? warningOnly.fields : []);
</script>

<svelte:head><title>Method · PortWatch</title></svelte:head>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Method</h1>
			<p class="page-subtitle">
				Published scoring, confidence and comparability rules from <code>GET /api/method</code>. The server builds this document from the same constants used by the scoring engine.
			</p>
		</div>
	</div>

	{#if loading}
		<LoadingState label="Loading method document…" />
	{:else if error}
		<ErrorPanel title="Method document could not be loaded" message={error} />
	{:else if method}
		<section class="cards">
			<div class="card stat">
				<div class="stat-label">Metrics version</div>
				<div class="stat-value" style="font-size:1rem">{method.metrics_version}</div>
			</div>
			<div class="card stat">
				<div class="stat-label">Score version</div>
				<div class="stat-value" style="font-size:1rem">{method.score_version}</div>
			</div>
			<div class="card stat">
				<div class="stat-label">Nominal weight</div>
				<div class="stat-value">{formatNumber(method.nominal_weight, 0)}</div>
			</div>
			<div class="card stat">
				<div class="stat-label">Components / leaves</div>
				<div class="stat-value">{formatNumber(method.components.length, 0)} / {formatNumber(method.leaves.length, 0)}</div>
			</div>
		</section>

		<div class="grid grid-2">
			<section class="card">
				<div class="card-header"><h2 class="section-title">Component weights</h2></div>
				<div class="card-body">
					<div class="table-wrap">
						<table class="data-table">
							<thead><tr><th>Component</th><th>ID</th><th class="numeric">Nominal weight</th></tr></thead>
							<tbody>
								{#each method.components as component (component.id)}
									<tr>
										<td>{component.label}</td>
										<td class="tiny muted">{component.id}</td>
										<td class="numeric">{formatNumber(component.nominal_weight, 0)}</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				</div>
			</section>

			<section class="card">
				<div class="card-header"><h2 class="section-title">Score leaves</h2></div>
				<div class="card-body">
					<div class="table-wrap">
						<table class="data-table">
							<thead><tr><th>Leaf</th><th>Component</th><th>ID</th><th class="numeric">Weight</th></tr></thead>
							<tbody>
								{#each method.leaves as leaf (leaf.id)}
									<tr>
										<td>{leaf.label}</td>
										<td class="small muted">{leaf.component}</td>
										<td class="tiny faint">{typeof leaf.id === 'string' ? leaf.id : formatValue(leaf.id)}</td>
										<td class="numeric">{formatNumber(leaf.nominal_weight, 0)}</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				</div>
			</section>
		</div>

		<section class="card">
			<div class="card-header"><h2 class="section-title">Evidence &amp; delta rule</h2></div>
			<div class="card-body stack-sm">
				<div class="cards">
					{#each Object.entries(method.evidence) as [key, value] (key)}
						{#if key !== 'delta_rule'}
							<div class="card stat">
								<div class="stat-label">{humanize(key)}</div>
								{#if value && typeof value === 'object'}
									{@const record = value as Record<string, unknown>}
									<div style="font-weight:600">{formatValue(record.label)}</div>
									<div class="tiny faint break">{formatValue(record.key)}</div>
								{:else}
									<div>{formatValue(value)}</div>
								{/if}
							</div>
						{/if}
					{/each}
				</div>
				{#if method.evidence.delta_rule}
					<div class="banner">
						<div class="banner-title">Delta rule</div>
						<div class="small break">{formatValue(method.evidence.delta_rule)}</div>
					</div>
				{/if}
			</div>
		</section>

		<section class="card">
			<div class="card-header"><h2 class="section-title">Scoring formulas &amp; thresholds</h2></div>
			<div class="card-body stack">
				{#if method.scoring.composite || method.scoring.renormalisation}
					<dl class="definition-list">
						{#each scalarEntries(method.scoring) as [key, value] (key)}
							<dt>{humanize(key)}</dt><dd>{formatValue(value)}</dd>
						{/each}
					</dl>
				{/if}
				<div class="cards-wide">
					{#each nestedEntries(method.scoring) as [key, section] (key)}
						<div class="component-card">
							<div class="component-head">
								<div style="font-weight:600">{humanize(key)}</div>
							</div>
							<div class="card-body">
								<dl class="definition-list">
									{#each Object.entries(section) as [entryKey, value] (entryKey)}
										<dt>{humanize(entryKey)}</dt>
										<dd>{formatValue(value)}</dd>
									{/each}
								</dl>
							</div>
						</div>
					{/each}
				</div>
			</div>
		</section>

		<div class="grid grid-2">
			<section class="card">
				<div class="card-header"><h2 class="section-title">Confidence rules</h2></div>
				<div class="card-body stack-sm">
					<dl class="definition-list">
						{#each scalarEntries(method.confidence) as [key, value] (key)}
							<dt>{humanize(key)}</dt><dd>{formatValue(value)}</dd>
						{/each}
					</dl>
					{#each nestedEntries(method.confidence) as [key, section] (key)}
						<div class="component-card">
							<div class="component-head"><div style="font-weight:600">{humanize(key)}</div></div>
							<div class="card-body stack-sm">
								<dl class="definition-list">
									{#each Object.entries(section) as [entryKey, value] (entryKey)}
										{#if value === null || typeof value !== 'object'}
											<dt>{humanize(entryKey)}</dt><dd>{formatValue(value)}</dd>
										{/if}
									{/each}
								</dl>
								{#each Object.entries(section) as [entryKey, value] (entryKey)}
									{#if value !== null && typeof value === 'object' && !Array.isArray(value)}
										<div>
											<div class="field-label">{humanize(entryKey)}</div>
											<dl class="definition-list">
												{#each Object.entries(value as Record<string, unknown>) as [nestedKey, nestedValue] (nestedKey)}
													<dt>{humanize(nestedKey)}</dt><dd>{formatValue(nestedValue)}</dd>
												{/each}
											</dl>
										</div>
									{/if}
								{/each}
							</div>
						</div>
					{/each}
				</div>
			</section>

			<section class="card">
				<div class="card-header"><h2 class="section-title">Comparability &amp; verification</h2></div>
				<div class="card-body stack-sm">
					<div class="banner">
						<div class="banner-title">Blocking fields</div>
						<div class="small muted break">{formatValue(blocking.rule)}</div>
						<ul class="issue-list">
							{#each blockingFields as field, index (index)}
								<li class="break">{fieldLabel(field, `field ${index + 1}`)}</li>
							{/each}
						</ul>
					</div>
					<div class="banner">
						<div class="banner-title">Warning-only fields</div>
						<div class="small muted break">{formatValue(warningOnly.rule)}</div>
						<ul class="issue-list">
							{#each warningFields as field, index (index)}
								<li class="break">{fieldLabel(field, `field ${index + 1}`)}</li>
							{/each}
						</ul>
					</div>
					{#if comparability.normalisation}
						<div class="small">
							<span class="field-label">Normalisation: </span>
							<span class="break">{formatValue(comparability.normalisation)}</span>
						</div>
					{/if}
					<div class="banner banner-good">
						<div class="banner-title">Verified build</div>
						<div class="small break">{formatValue(method.verified_build?.definition)}</div>
					</div>
				</div>
			</section>
		</div>

		<section class="card">
			<div class="card-header"><h2 class="section-title">Metric definitions</h2></div>
			<div class="card-body">
				<div class="table-wrap">
					<table class="data-table">
						<thead>
							<tr><th>Metric</th><th>ID</th><th>Unit</th><th>Definition</th></tr>
						</thead>
						<tbody>
							{#each method.metric_definitions as definition (definition.id)}
								<tr>
									<td>{definition.label}</td>
									<td class="tiny muted">{definition.id}</td>
									<td class="small muted">{unitLabel(definition.unit)}</td>
									<td class="small break">{definition.definition}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</div>
		</section>

		<section class="card">
			<div class="card-header"><h2 class="section-title">Parsers</h2></div>
			<div class="card-body cards-wide">
				{#each Object.entries(method.parsers) as [key, parser] (key)}
					<div class="component-card">
						<div class="component-head"><div style="font-weight:600">{key}</div></div>
						<div class="card-body">
							{#if parser && typeof parser === 'object'}
								<dl class="definition-list">
									{#each Object.entries(parser as Record<string, unknown>) as [entryKey, value] (entryKey)}
										<dt>{humanize(entryKey)}</dt><dd>{formatValue(value)}</dd>
									{/each}
								</dl>
							{:else}
								{formatValue(parser)}
							{/if}
						</div>
					</div>
				{/each}
			</div>
		</section>

		<section class="card">
			<div class="card-header"><h2 class="section-title">Backup</h2></div>
			<div class="card-body small break">{method.backup}</div>
		</section>
	{/if}
</div>
