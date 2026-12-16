<script lang="ts">
	import { page } from '$app/state';
</script>

<div class="page">
	<div class="page-header">
		<div>
			<h1>Page not found</h1>
			<p class="page-subtitle">The requested route could not be opened.</p>
		</div>
	</div>
	<div class="banner banner-warn">
		<div class="banner-title">{page.status} {page.error?.message ?? 'Unknown error'}</div>
		<p class="small"><a href="/">Return to the dashboard</a></p>
	</div>
</div>
