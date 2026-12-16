<script lang="ts">
	import { apiGet, apiPost, describeError } from '#lib/api';
	import type { BackupCreateResponse, BackupsResponse, BackupEntry } from '#lib/types';
	import { formatBytes, formatDateTime, formatNumber } from '#lib/format';
	import LoadingState from '#lib/components/LoadingState.svelte';
	import ErrorPanel from '#lib/components/ErrorPanel.svelte';

	let backups = $state<BackupEntry[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let creating = $state(false);
	let createError = $state<string | null>(null);
	let notice = $state<BackupCreateResponse | null>(null);

	async function loadBackups() {
		try {
			const response = await apiGet<BackupsResponse>('/api/backups');
			backups = response.backups;
			error = null;
		} catch (caught) {
			error = describeError(caught);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void loadBackups();
	});

	async function createBackup() {
		creating = true;
		createError = null;
		notice = null;
		try {
			const created = await apiPost<BackupCreateResponse>('/api/backup', {});
			notice = created;
			await loadBackups();
		} catch (caught) {
			createError = describeError(caught);
		} finally {
			creating = false;
		}
	}
</script>

<svelte:head><title>Backup · PortWatch</title></svelte:head>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Backup</h1>
			<p class="page-subtitle">
				Create an online SQLite snapshot with <code>VACUUM INTO</code>. Snapshots include every raw log blob.
				There is no automatic rotation or deletion, and no restore endpoint; restore by stopping the server and
				replacing the database file (see README).
			</p>
		</div>
		<div class="header-actions">
			<button type="button" class="btn-primary" onclick={() => void createBackup()} disabled={creating}>
				{creating ? 'Creating backup…' : 'Create backup'}
			</button>
			<button type="button" onclick={() => void loadBackups()} disabled={loading}>Refresh</button>
		</div>
	</div>

	{#if createError}
		<ErrorPanel title="Backup failed" message={createError} />
	{/if}

	{#if notice}
		<div class="banner banner-good">
			<div class="banner-title">Backup created</div>
			<div class="small">
				{notice.name} · {formatBytes(notice.size)} · integrity: <strong>{notice.integrity}</strong>
			</div>
		</div>
	{/if}

	{#if loading}
		<LoadingState label="Loading backups…" />
	{:else if error}
		<ErrorPanel title="Backups could not be loaded" message={error} />
	{:else}
		<section class="card">
			<div class="card-header">
				<h2 class="section-title">Backups</h2>
				<span class="tiny muted">{formatNumber(backups.length, 0)} snapshot(s)</span>
			</div>
			<div class="card-body">
				{#if backups.length === 0}
					<div class="empty">No backups yet. Create one to snapshot the current database and raw logs.</div>
				{:else}
					<div class="table-wrap">
						<table class="data-table">
							<thead>
								<tr>
									<th>Name</th>
									<th class="numeric">Size</th>
									<th>Created (UTC)</th>
									<th>Download</th>
								</tr>
							</thead>
							<tbody>
								{#each backups as backup (backup.name)}
									<tr>
										<td class="break">{backup.name}</td>
										<td class="numeric">{formatBytes(backup.size)}</td>
										<td class="small muted">{backup.created || formatDateTime(backup.created_at_ms)}</td>
										<td><a class="btn" href="/api/backups/{encodeURIComponent(backup.name)}" download>Download</a></td>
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
				<h2 class="section-title">Restore outline (manual)</h2>
			</div>
			<div class="card-body small muted stack-sm">
				<div>1. Stop PortWatch.</div>
				<div>2. Back up the current database file, then replace it with the downloaded snapshot.</div>
				<div>3. Remove stale <code>-wal</code> / <code>-shm</code> sidecar files next to the database.</div>
				<div>4. Start PortWatch and verify the dashboard and a run log download.</div>
			</div>
		</section>
	{/if}
</div>
