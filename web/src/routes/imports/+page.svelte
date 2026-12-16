<script lang="ts">
	import { apiGet, describeError, issuesFromError, uploadRawFile } from '#lib/api';
	import type { Issue, ImportRecord, ImportsResponse, UploadResponse } from '#lib/types';
	import {
		formatBytes,
		formatDateTime,
		formatIssue,
		formatNumber,
		metadataFields,
		metadataWarnings
	} from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';
	import StatusBadge from '#lib/components/StatusBadge.svelte';
	import ImportCompletionForm from '#lib/components/ImportCompletionForm.svelte';

	interface UploadFeedback {
		kind: 'staged' | 'duplicate' | 'rejected' | 'error';
		filename: string;
		message: string;
		issues: Issue[];
		importId?: number | null;
		runId?: number | null;
	}

	let imports = $state<ImportsResponse | null>(null);
	let loading = $state(true);
	let loadError = $state<string | null>(null);
	let uploading = $state(false);
	let dragging = $state(false);
	let feedback = $state<UploadFeedback[]>([]);
	let openIds = $state<Record<number, boolean>>({});
	let completedNotice = $state<string | null>(null);

	async function loadImports() {
		try {
			const response = await apiGet<ImportsResponse>('/api/imports');
			imports = response;
			const nextOpen = { ...openIds };
			for (const staged of response.staged) {
				if (nextOpen[staged.id] === undefined) nextOpen[staged.id] = true;
			}
			openIds = nextOpen;
			loadError = null;
		} catch (caught) {
			loadError = describeError(caught);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void loadImports();
	});

	async function handleFiles(fileList: FileList | File[]) {
		const files = Array.from(fileList);
		if (files.length === 0) return;
		uploading = true;
		completedNotice = null;
		for (const file of files) {
			try {
				const response: UploadResponse = await uploadRawFile(file);
				if (response.duplicate) {
					const duplicate = response as Extract<UploadResponse, { duplicate: true }>;
					feedback = [
						{
							kind: 'duplicate',
							filename: file.name,
							message:
								duplicate.run_id !== undefined && duplicate.run_id !== null
									? `Exact file already imported as run #${duplicate.run_id}.`
									: duplicate.import_id !== undefined && duplicate.import_id !== null
										? `Exact file already staged as import #${duplicate.import_id}; complete that staged import instead.`
										: 'Exact file was already seen by the server.',
							issues: [],
							importId: duplicate.import_id ?? null,
							runId: duplicate.run_id ?? null
						},
						...feedback
					];
					if (duplicate.import_id) {
						openIds = { ...openIds, [duplicate.import_id]: true };
					}
				} else {
					const staged = response as Extract<UploadResponse, { duplicate: false }>;
					feedback = [
						{
							kind: 'staged',
							filename: file.name,
							message: `File accepted and parsed (${staged.parser ?? 'unknown parser'}); complete the details form below.`,
							issues: [],
							importId: staged.id,
							runId: null
						},
						...feedback
					];
					openIds = { ...openIds, [staged.id]: true };
				}
			} catch (caught) {
				feedback = [
					{
						kind: 'rejected',
						filename: file.name,
						message: describeError(caught),
						issues: issuesFromError(caught)
					},
					...feedback
				];
			}
		}
		await loadImports();
		uploading = false;
	}

	function onFileInput(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		if (input.files) {
			void handleFiles(input.files);
			input.value = '';
		}
	}

	function onDrop(event: DragEvent) {
		event.preventDefault();
		dragging = false;
		if (event.dataTransfer?.files) {
			void handleFiles(event.dataTransfer.files);
		}
	}

	function onDragOver(event: DragEvent) {
		event.preventDefault();
		dragging = true;
	}

	function onCompleted(importId: number, runId: number | null) {
		completedNotice = runId
			? `Import #${importId} completed as run #${runId}.`
			: `Import #${importId} completed.`;
		void loadImports();
	}

	function toggleOpen(id: number) {
		openIds = { ...openIds, [id]: !openIds[id] };
	}

	function recordFields(record: ImportRecord) {
		return metadataFields(record.metadata);
	}

	function recordWarnings(record: ImportRecord) {
		return metadataWarnings(record.metadata);
	}
</script>

<svelte:head><title>Imports · PortWatch</title></svelte:head>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Imports</h1>
			<p class="page-subtitle">
				Upload raw logs (MangoHud per-frame CSV or BuildWatch JSON). Files are parsed and scored by the server; this page only sends bytes, displays the import log, and fills the completion form from parser metadata.
			</p>
		</div>
		<div class="header-actions">
			<button type="button" onclick={() => void loadImports()} disabled={loading}>Refresh</button>
		</div>
	</div>

	<section class="card">
		<div class="card-header">
			<h2 class="section-title">Upload log</h2>
			<span class="tiny muted">POST /api/imports?filename=… · raw bytes</span>
		</div>
		<div class="card-body stack-sm">
			<div
				class="dropzone"
				class:dragging
				role="region"
				aria-label="File drop zone"
				ondragover={onDragOver}
				ondragleave={() => (dragging = false)}
				ondrop={onDrop}
			>
				<div style="font-weight:600">Drop a log file here</div>
				<div class="small muted" style="margin-top:0.2rem">CSV or JSON, uploaded unchanged as raw bytes</div>
				<input
					id="import-file"
					type="file"
					accept=".csv,.log,.txt,.json,text/csv,application/json"
					multiple
					onchange={onFileInput}
					disabled={uploading}
				/>
				<label for="import-file" class="sr-only">Choose log file(s)</label>
				{#if uploading}
					<div class="small muted" role="status" style="margin-top:0.5rem">Uploading and parsing…</div>
				{/if}
			</div>
			<p class="tiny faint" style="margin:0">
				The filename is sent as the <code>?filename=</code> query parameter. Duplicate uploads are detected by SHA-256 on the server. Rejected files are still recorded in the import log with their parser issues.
			</p>
		</div>
	</section>

	{#if completedNotice}
		<div class="banner banner-good" role="status">
			<div class="banner-title">Import completed</div>
			<div class="small">{completedNotice}</div>
		</div>
	{/if}

	{#if feedback.length > 0}
		<div class="stack-sm">
			{#each feedback as item, index (index)}
				{#if item.kind === 'rejected'}
					<ErrorPanel
						title="Rejected: {item.filename}"
						message={item.message}
						issues={item.issues}
					/>
				{:else if item.kind === 'duplicate'}
					<div class="banner banner-warn" role="status">
						<div class="banner-title">Duplicate: {item.filename}</div>
						<div class="small break">
							{item.message}
							{#if item.runId}<a href="/runs/{item.runId}"> open run #{item.runId}</a>{/if}
							{#if item.importId !== undefined && item.importId !== null}
								<span> · import #{item.importId}</span>
							{/if}
						</div>
					</div>
				{:else if item.kind === 'staged'}
					<div class="banner banner-good" role="status">
						<div class="banner-title">Staged: {item.filename}</div>
						<div class="small break">
							{item.message}
							{#if item.importId}Import #{item.importId} is open below.{/if}
						</div>
					</div>
				{:else}
					<ErrorPanel title="Upload failed: {item.filename}" message={item.message} issues={item.issues} />
				{/if}
			{/each}
			<div class="row">
				<button type="button" onclick={() => (feedback = [])}>Dismiss upload messages</button>
			</div>
		</div>
	{/if}

	{#if loading}
		<LoadingState label="Loading imports…" />
	{:else if loadError}
		<ErrorPanel title="Imports could not be loaded" message={loadError} />
	{:else if imports}
		<section class="stack">
			<div class="row-between">
				<h2 class="section-title">Staged imports · awaiting_details</h2>
				<span class="tag tag-warn">{formatNumber(imports.staged.length, 0)} staged</span>
			</div>
			{#if imports.staged.length === 0}
				<div class="empty">No staged imports. Upload a log above to start a completion form.</div>
			{:else}
				{#each imports.staged as staged (staged.id)}
					{@const fields = recordFields(staged)}
					{@const warnings = recordWarnings(staged)}
					<article class="card">
						<div class="card-header">
							<div class="row">
								<span class="tag tag-strong">import #{staged.id}</span>
								<StatusBadge status={staged.status} />
								<span class="small break">{staged.filename}</span>
							</div>
							<button
								type="button"
								aria-expanded={openIds[staged.id] ?? true}
								onclick={() => toggleOpen(staged.id)}
							>
								{openIds[staged.id] ?? true ? 'Hide completion form' : 'Open completion form'}
							</button>
						</div>
						<div class="card-body stack">
							<dl class="definition-list">
								<dt>Origin</dt><dd>{staged.origin}</dd>
								<dt>Parser</dt><dd>{staged.parser ?? '—'} · {staged.parser_version ?? '—'}</dd>
								<dt>Detected format</dt><dd>{staged.detected_format ?? '—'}</dd>
								<dt>Filename</dt><dd class="break">{staged.filename}</dd>
								<dt>Size</dt><dd>{formatBytes(staged.byte_size)}</dd>
								<dt>SHA-256</dt><dd class="tiny break">{staged.sha256 ?? '—'}</dd>
								<dt>Received</dt><dd>{formatDateTime(staged.created_at_ms)}</dd>
								{#if staged.metrics}
									<dt>Parsed metrics</dt>
									<dd>
										{formatNumber(
											Object.values(staged.metrics).filter(
												(value) => value !== null && typeof value === 'object' && 'value' in value
											).length,
											0
										)} tagged metric(s) computed by the server
									</dd>
								{/if}
							</dl>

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

							{#if Object.keys(fields).length > 0}
								<details>
									<summary class="small muted" style="cursor:pointer">Parser metadata fields ({Object.keys(fields).length}) — used to prefill the form</summary>
									<dl class="definition-list" style="margin-top:0.5rem">
										{#each Object.entries(fields) as [key, value] (key)}
											<dt>{key}</dt><dd class="break">{value}</dd>
										{/each}
									</dl>
								</details>
							{/if}

							{#if staged.issues.length > 0}
								<ErrorPanel title="Parser issues" issues={staged.issues} />
							{/if}

							{#if openIds[staged.id] ?? true}
								<div class="form-section">
									<div class="form-section-title">Complete import #{staged.id}</div>
									<ImportCompletionForm record={staged} oncompleted={onCompleted} />
								</div>
							{/if}
						</div>
					</article>
				{/each}
			{/if}
		</section>

		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Import log</h2>
				<div class="tags">
					<span class="tag">imported</span>
					<span class="tag tag-bad">rejected</span>
					<span class="tag tag-info">duplicate</span>
					<span class="tag tag-warn">awaiting_details</span>
				</div>
			</div>
			<div class="card-body">
				{#if imports.log.length === 0}
					<div class="empty">No import history recorded yet.</div>
				{:else}
					<div class="table-wrap">
						<table class="data-table">
							<thead>
								<tr>
									<th>Import</th>
									<th>Status</th>
									<th>File</th>
									<th>Parser / format</th>
									<th>Size / hash</th>
									<th>Created</th>
									<th>Completed</th>
									<th>Run</th>
									<th>Issues</th>
								</tr>
							</thead>
							<tbody>
								{#each imports.log as record (record.id)}
									<tr>
										<td class="numeric">#{record.id}</td>
										<td><StatusBadge status={record.status} /></td>
										<td class="break">
											<div>{record.filename}</div>
											<div class="tiny faint">origin: {record.origin}</div>
										</td>
										<td class="break">
											<div>{record.parser ?? '—'}</div>
											<div class="tiny faint">{record.parser_version ?? ''}{record.detected_format ? ` · ${record.detected_format}` : ''}</div>
										</td>
										<td class="small">
											<div>{formatBytes(record.byte_size)}</div>
											<div class="tiny faint break">{record.sha256 ? record.sha256.slice(0, 16) + '…' : '—'}</div>
										</td>
										<td class="small muted">{formatDateTime(record.created_at_ms)}</td>
										<td class="small muted">{formatDateTime(record.completed_at_ms)}</td>
										<td>
											{#if record.run_id}
												<a href="/runs/{record.run_id}">run #{record.run_id}</a>
											{:else}
												<span class="faint">—</span>
											{/if}
										</td>
										<td style="min-width:220px">
											{#if record.issues.length === 0}
												<span class="faint">—</span>
											{:else}
												<ul class="issue-list" style="margin-top:0">
													{#each record.issues as issue, index (index)}
														<li class="break">{formatIssue(issue)}</li>
													{/each}
												</ul>
											{/if}
										</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			</div>
		</section>
	{/if}
</div>
