import type { EvidenceKey, Issue, MetricId, MetricMethod, RunLogMetadata, RunMetrics } from './types.ts';

export interface MetricSpec {
	id: MetricId;
	label: string;
	unit: string;
	definition: string;
}

export const METRIC_SPECS: MetricSpec[] = [
	{
		id: 'average_fps',
		label: 'Average FPS',
		unit: 'fps',
		definition: 'Throughput: frames divided by elapsed duration (or summed frametimes).'
	},
	{
		id: 'fps_column_mean',
		label: 'FPS column mean',
		unit: 'fps',
		definition: 'Secondary value: arithmetic mean of the log fps column; not the primary average FPS.'
	},
	{
		id: 'one_percent_low_fps',
		label: '1% low',
		unit: 'fps',
		definition: 'Arithmetic mean of instantaneous FPS over the slowest 1% of frames.'
	},
	{
		id: 'point_one_percent_low_fps',
		label: '0.1% low',
		unit: 'fps',
		definition: 'Arithmetic mean of instantaneous FPS over the slowest 0.1% of frames.'
	},
	{
		id: 'frametime_p50_ms',
		label: 'Frametime p50',
		unit: 'ms',
		definition: 'Median frametime.'
	},
	{
		id: 'frametime_p95_ms',
		label: 'Frametime p95',
		unit: 'ms',
		definition: '95th percentile frametime.'
	},
	{
		id: 'frametime_p99_ms',
		label: 'Frametime p99',
		unit: 'ms',
		definition: '99th percentile frametime.'
	},
	{
		id: 'stutter_count',
		label: 'Stutter count',
		unit: 'frames',
		definition: 'Frames exceeding twice the prior-window median frametime.'
	},
	{
		id: 'frametime_variance_ms2',
		label: 'Frametime variance',
		unit: 'ms^2',
		definition: 'Population variance of frametimes.'
	},
	{
		id: 'frame_count',
		label: 'Per-frame rows',
		unit: 'frames',
		definition: 'Per-frame rows in the log; never populated from BuildWatch totalFrames.'
	},
	{
		id: 'reported_total_frames',
		label: 'Reported total frames',
		unit: 'frames',
		definition: 'BuildWatch reported frame total.'
	},
	{
		id: 'duration_s',
		label: 'Run duration',
		unit: 's',
		definition: 'Elapsed timestamp span or summed frametimes.'
	},
	{
		id: 'frames_over_1s',
		label: 'Frames over 1 s',
		unit: 'frames',
		definition: 'Frames with frametime strictly greater than 1000 ms (display only).'
	},
	{
		id: 'longest_stall_ms',
		label: 'Longest stall',
		unit: 'ms',
		definition: 'Maximum frametime measured from the log or reported by BuildWatch (display only).'
	},
	{
		id: 'avg_cpu_load_pct',
		label: 'Average CPU load',
		unit: '%',
		definition: 'Mean of non-missing CPU load values.'
	},
	{
		id: 'avg_gpu_load_pct',
		label: 'Average GPU load',
		unit: '%',
		definition: 'Mean of non-missing GPU load values.'
	},
	{
		id: 'vram_peak_gib',
		label: 'VRAM peak',
		unit: 'GiB',
		definition: 'Maximum VRAM used or BuildWatch reported peak VRAM.'
	},
	{
		id: 'ram_peak_gib',
		label: 'RAM peak',
		unit: 'GiB',
		definition: 'Maximum RAM used or BuildWatch reported peak RAM.'
	},
	{
		id: 'cpu_temp_peak_c',
		label: 'CPU temperature peak',
		unit: 'degC',
		definition: 'Maximum non-missing CPU temperature.'
	},
	{
		id: 'gpu_temp_peak_c',
		label: 'GPU temperature peak',
		unit: 'degC',
		definition: 'Maximum non-missing GPU temperature.'
	},
	{
		id: 'gpu_core_clock_avg_mhz',
		label: 'GPU core clock (mean)',
		unit: 'MHz',
		definition: 'Mean non-missing GPU core clock.'
	},
	{
		id: 'gpu_core_clock_peak_mhz',
		label: 'GPU core clock (peak)',
		unit: 'MHz',
		definition: 'Maximum GPU core clock.'
	},
	{
		id: 'gpu_mem_clock_avg_mhz',
		label: 'GPU memory clock (mean)',
		unit: 'MHz',
		definition: 'Mean non-missing GPU memory clock.'
	},
	{
		id: 'gpu_mem_clock_peak_mhz',
		label: 'GPU memory clock (peak)',
		unit: 'MHz',
		definition: 'Maximum GPU memory clock.'
	},
	{
		id: 'cpu_clock_avg_mhz',
		label: 'CPU clock (mean)',
		unit: 'MHz',
		definition: 'Mean non-missing CPU clock.'
	},
	{
		id: 'cpu_clock_peak_mhz',
		label: 'CPU clock (peak)',
		unit: 'MHz',
		definition: 'Maximum CPU clock.'
	}
];

export function formatNumber(
	value: number | null | undefined,
	maxFractionDigits = 2,
	minFractionDigits = 0
): string {
	if (value === null || value === undefined || !Number.isFinite(value)) {
		return '—';
	}
	return new Intl.NumberFormat('en-US', {
		maximumFractionDigits: maxFractionDigits,
		minimumFractionDigits: minFractionDigits
	}).format(value);
}

const UNIT_FRACTION_DIGITS: Record<string, number> = {
	fps: 2,
	ms: 2,
	frames: 0,
	s: 2,
	'ms^2': 1,
	'%': 1,
	GiB: 2,
	degC: 1,
	MHz: 0
};

export function formatMetricValue(value: number | null | undefined, unit: string): string {
	if (value === null || value === undefined || !Number.isFinite(value)) {
		return '—';
	}
	return formatNumber(value, UNIT_FRACTION_DIGITS[unit] ?? 2);
}

export function unitLabel(unit: string): string {
	switch (unit) {
		case 'degC':
			return '°C';
		case 'ms^2':
			return 'ms²';
		case 's':
			return 's';
		default:
			return unit;
	}
}

export function formatSignedDelta(delta: number | null | undefined, unit = ''): string {
	if (delta === null || delta === undefined || !Number.isFinite(delta)) {
		return '—';
	}
	const sign = delta > 0 ? '+' : delta < 0 ? '−' : '';
	const text = unit ? formatMetricValue(Math.abs(delta), unit) : formatNumber(Math.abs(delta), 2);
	return `${sign}${text}`;
}

export function formatDateTime(ms: number | null | undefined): string {
	if (ms === null || ms === undefined || !Number.isFinite(ms)) {
		return '—';
	}
	const date = new Date(ms);
	if (Number.isNaN(date.getTime())) {
		return '—';
	}
	return date.toISOString().replace('T', ' ').replace(/\.\d{3}Z$/, ' UTC');
}

export function formatBytes(value: number | null | undefined): string {
	if (value === null || value === undefined || !Number.isFinite(value)) {
		return '—';
	}
	if (value < 1024) {
		return `${formatNumber(value, 0)} B`;
	}
	if (value < 1024 * 1024) {
		return `${formatNumber(value / 1024, 1)} KiB`;
	}
	return `${formatNumber(value / (1024 * 1024), 1)} MiB`;
}

export function methodLabel(method: MetricMethod | string | null | undefined): string {
	switch (method) {
		case 'log_measured':
			return 'log measured';
		case 'buildwatch_reported':
			return 'BuildWatch reported';
		default:
			return 'method not available';
	}
}

export function evidenceLabel(evidence: EvidenceKey | string | null | undefined): string {
	switch (evidence) {
		case 'measured_from_log':
		case 'measured from log':
		case 'measured from log ':
			return 'measured from log';
		case 'buildwatch_reported':
		case 'reported':
		case 'reported (BuildWatch)':
			return 'reported';
		case 'rated_by_me':
		case 'rated by me':
			return 'rated by me';
		default:
			return evidence ? String(evidence) : 'no evidence';
	}
}

export function confidenceLabel(level: string | null | undefined): string {
	if (!level) {
		return 'unknown';
	}
	return level.charAt(0).toUpperCase() + level.slice(1);
}

export function statusLabel(status: string | null | undefined): string {
	switch (status) {
		case 'awaiting_details':
			return 'awaiting_details';
		case 'imported':
			return 'imported';
		case 'rejected':
			return 'rejected';
		case 'duplicate':
			return 'duplicate';
		default:
			return status ?? 'unknown';
	}
}

export function formatIssueLocation(issue: Issue): string {
	const parts: string[] = [];
	if (issue.line !== null && issue.line !== undefined) {
		parts.push(`line ${issue.line}`);
	}
	if (issue.column !== null && issue.column !== undefined) {
		parts.push(`column ${issue.column}`);
	}
	if (issue.field) {
		parts.push(issue.field.startsWith('/') ? `pointer ${issue.field}` : `field ${issue.field}`);
	}
	return parts.length > 0 ? parts.join(', ') : 'file';
}

export function formatIssue(issue: Issue): string {
	return `${formatIssueLocation(issue)} [${issue.code}]: ${issue.message}`;
}

export function metadataFields(metadata: RunLogMetadata | Record<string, unknown> | null | undefined): Record<string, string> {
	if (!metadata || typeof metadata !== 'object') {
		return {};
	}
	const container = metadata as Record<string, unknown>;
	const source =
		container.fields && typeof container.fields === 'object'
			? (container.fields as Record<string, unknown>)
			: container;
	const out: Record<string, string> = {};
	for (const [key, value] of Object.entries(source)) {
		if (value === null || value === undefined) {
			continue;
		}
		if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean') {
			out[key] = String(value);
		}
	}
	return out;
}

export function metadataWarnings(metadata: RunLogMetadata | Record<string, unknown> | null | undefined): string[] {
	if (!metadata || typeof metadata !== 'object') {
		return [];
	}
	const warnings = (metadata as Record<string, unknown>).warnings;
	return Array.isArray(warnings) ? warnings.map((item) => String(item)) : [];
}

export function slugify(text: string): string {
	return text
		.toLowerCase()
		.normalize('NFKD')
		.replace(/[\u0300-\u036f]/g, '')
		.replace(/[^a-z0-9]+/g, '-')
		.replace(/^-+|-+$/g, '')
		.slice(0, 80);
}

export interface CompareSlotRef {
	kind: 'run' | 'build';
	id: number;
}

export function parseCompareIds(raw: string): CompareSlotRef[] {
	const refs: CompareSlotRef[] = [];
	for (const part of raw.split(',')) {
		const trimmed = part.trim();
		if (!trimmed) {
			continue;
		}
		const match = /^(run|build):(\d+)$/.exec(trimmed);
		if (!match) {
			continue;
		}
		const id = Number.parseInt(match[2], 10);
		if (id > 0) {
			refs.push({ kind: match[1] as 'run' | 'build', id });
		}
	}
	return refs;
}

export function formatCompareIds(refs: { kind: string; id: string | number }[]): string {
	return refs
		.map((ref) => `${ref.kind}:${String(ref.id).trim()}`)
		.filter((item) => !item.endsWith(':'))
		.join(',');
}

export function comparabilityValue(value: unknown): string {
	if (value === null || value === undefined) {
		return '(missing)';
	}
	if (typeof value === 'string') {
		return value.length > 0 ? value : '(empty)';
	}
	if (typeof value === 'number' || typeof value === 'boolean') {
		return String(value);
	}
	if (typeof value === 'object') {
		const record = value as Record<string, unknown>;
		if (typeof record.width === 'number' && typeof record.height === 'number') {
			return `${record.width}x${record.height}`;
		}
		return JSON.stringify(value);
	}
	return String(value);
}

const LOWER_IS_BETTER = new Set([
	'frametime_p50_ms',
	'frametime_p95_ms',
	'frametime_p99_ms',
	'stutter_count',
	'frametime_variance_ms2',
	'longest_stall_ms'
]);

const HIGHER_IS_BETTER = new Set([
	'average_fps',
	'fps_column_mean',
	'one_percent_low_fps',
	'point_one_percent_low_fps'
]);

export function metricDeltaIsRegression(metricId: string, delta: number | null | undefined): boolean {
	if (delta === null || delta === undefined || !Number.isFinite(delta) || delta === 0) {
		return false;
	}
	if (HIGHER_IS_BETTER.has(metricId)) {
		return delta < 0;
	}
	if (LOWER_IS_BETTER.has(metricId)) {
		return delta > 0;
	}
	return false;
}

export function scoreDeltaIsRegression(delta: number | null | undefined): boolean {
	return delta !== null && delta !== undefined && Number.isFinite(delta) && delta < 0;
}

export function findMetric(metrics: RunMetrics, id: MetricId): MetricSpec {
	return METRIC_SPECS.find((item) => item.id === id)!;
}

export function joinNonEmpty(parts: (string | null | undefined)[], separator = ' · '): string {
	return parts.filter((part): part is string => Boolean(part && part.trim())).join(separator);
}
