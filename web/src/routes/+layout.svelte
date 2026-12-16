<script lang="ts">
	import '../app.css';
	import { page } from '$app/state';

	let { children } = $props();

	const navItems = [
		{ href: '/', label: 'Dashboard' },
		{ href: '/games', label: 'Games' },
		{ href: '/builds', label: 'Builds' },
		{ href: '/compare', label: 'Compare' },
		{ href: '/imports', label: 'Imports' },
		{ href: '/export', label: 'Export' },
		{ href: '/backup', label: 'Backup' },
		{ href: '/method', label: 'Method' }
	];

	const pathname = $derived(page.url.pathname);
	const currentQuery = $derived(page.url.searchParams.get('q') ?? '');

	function active(href: string): boolean {
		if (href === '/') return pathname === '/';
		return pathname === href || pathname.startsWith(`${href}/`);
	}
</script>

<header class="topbar">
	<div class="topbar-inner">
		<a class="brand" href="/"><span class="brand-mark">■</span> PORTWATCH</a>
		<nav class="nav" aria-label="Primary">
			{#each navItems as item (item.href)}
				<a href={item.href} aria-current={active(item.href) ? 'page' : undefined}>{item.label}</a>
			{/each}
		</nav>
		<form class="topbar-search" action="/search" method="get" role="search">
			<label class="sr-only" for="global-search">Search PortWatch</label>
			<input
				id="global-search"
				type="search"
				name="q"
				placeholder="Search notes, games, builds…"
				value={pathname === '/search' ? currentQuery : ''}
				minlength="2"
				maxlength="200"
			/>
			<button type="submit">Search</button>
		</form>
		<div class="topbar-meta">local · offline · Phase 4</div>
	</div>
</header>

<main class="shell">
	{@render children()}
</main>
