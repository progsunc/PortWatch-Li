<script lang="ts">
	import type { ScoreReport } from '#lib/types';
	import { evidenceLabel, formatNumber } from '#lib/format';
	import ConfidenceBadge from './ConfidenceBadge.svelte';
	import EvidenceTag from './EvidenceTag.svelte';

	let { score, showConfidence = true }: { score: ScoreReport; showConfidence?: boolean } = $props();

	const leavesFor = (componentId: string) =>
		score.leaves.filter((leaf) => leaf.component === componentId);
</script>

<div class="stack">
	<div class="card">
		<div class="card-body score-header">
			<div>
				<div class="stat-label">Composite score</div>
				<div class="score-big">{formatNumber(score.composite_score, 2)}</div>
				<div class="tiny faint">/ {formatNumber(score.nominal_weight, 0)} nominal weight · {score.score_version}</div>
			</div>
			<div class="stack-sm" style="flex:1; min-width:200px">
				<div class="tags">
					{#if showConfidence}<ConfidenceBadge level={score.confidence.level} />{/if}
					<span class="tag">present weight {formatNumber(score.present_weight, 1)}</span>
					<span class="tag">measured only {formatNumber(score.measured_only_weight, 1)}</span>
					<span class="tag">reported {formatNumber(score.reported_weight, 1)}</span>
					<span class="tag">rated {formatNumber(score.rated_weight, 1)}</span>
				</div>
				{#if showConfidence}
					<div class="small muted">
						Per-frame rows:
						{score.confidence.per_frame_rows === null
							? 'none (aggregate only)'
							: formatNumber(score.confidence.per_frame_rows, 0)}
					</div>
					{#if score.confidence.reasons.length > 0}
						<ul class="issue-list" style="margin-top:0.1rem">
							{#each score.confidence.reasons as reason, index (index)}
								<li class="break">{reason}</li>
							{/each}
						</ul>
					{/if}
				{/if}
			</div>
		</div>
	</div>

	<div class="cards-wide">
		{#each score.components as component (component.id)}
			<section class="component-card">
				<div class="component-head">
					<div>
						<div style="font-weight:600">{component.label}</div>
						<div class="tiny faint">
							nominal {formatNumber(component.nominal_weight, 0)} · present {formatNumber(component.present_weight, 0)}
						</div>
					</div>
					<div class="row">
						<span class="numeric" style="font-weight:600">{formatNumber(component.score, 1)}</span>
						{#each component.evidence as evidence, index (index)}
							<EvidenceTag {evidence} fallback={component.evidence_labels[index] ?? ''} />
						{/each}
					</div>
				</div>
				<ul class="leaf-list">
					{#each leavesFor(component.id) as leaf (leaf.id)}
						<li class="leaf-item" class:missing={!leaf.present}>
							<div class="leaf-main">
								<div>
									<span>{leaf.label}</span>
									<span class="tiny faint"> · weight {formatNumber(leaf.nominal_weight, 0)}</span>
								</div>
								<div class="tags">
									{#if leaf.present}
										<EvidenceTag evidence={leaf.evidence} fallback={leaf.evidence_label ?? ''} />
										<span class="numeric">{formatNumber(leaf.score, 1)} / 100</span>
									{:else}
										<span class="tag tag-faint">not present</span>
									{/if}
								</div>
							</div>
							{#if leaf.present}
								<div class="tiny muted">
									effective weight {formatNumber(leaf.effective_weight_pct, 1)}% · contribution {formatNumber(leaf.contribution, 2)}
								</div>
							{:else if leaf.reason}
								<div class="tiny muted break">{leaf.reason}</div>
							{/if}
						</li>
					{/each}
				</ul>
			</section>
		{/each}
	</div>

	<div class="tiny faint">
		Evidence labels:
		{#each ['measured_from_log', 'buildwatch_reported', 'rated_by_me'] as key, index (key)}
			{#if index > 0} · {/if}{evidenceLabel(key)}
		{/each}
	</div>
</div>
