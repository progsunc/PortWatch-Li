export type MetricMethod = 'log_measured' | 'buildwatch_reported';
export type EvidenceKey = 'measured_from_log' | 'buildwatch_reported' | 'rated_by_me' | string;
export type ConfidenceLevel = 'high' | 'medium' | 'low' | string;

export interface Tagged<T = number> {
	value: T;
	method: MetricMethod;
}

export interface MetricCoverage {
	present: number;
	total: number;
}

export interface RunMetrics {
	average_fps?: Tagged<number> | null;
	fps_column_mean?: Tagged<number> | null;
	one_percent_low_fps?: Tagged<number> | null;
	point_one_percent_low_fps?: Tagged<number> | null;
	frametime_p50_ms?: Tagged<number> | null;
	frametime_p95_ms?: Tagged<number> | null;
	frametime_p99_ms?: Tagged<number> | null;
	stutter_count?: Tagged<number> | null;
	frametime_variance_ms2?: Tagged<number> | null;
	frame_count?: Tagged<number> | null;
	reported_total_frames?: Tagged<number> | null;
	duration_s?: Tagged<number> | null;
	frames_over_1s?: Tagged<number> | null;
	longest_stall_ms?: Tagged<number> | null;
	avg_cpu_load_pct?: Tagged<number> | null;
	avg_gpu_load_pct?: Tagged<number> | null;
	vram_peak_gib?: Tagged<number> | null;
	ram_peak_gib?: Tagged<number> | null;
	cpu_temp_peak_c?: Tagged<number> | null;
	gpu_temp_peak_c?: Tagged<number> | null;
	gpu_core_clock_avg_mhz?: Tagged<number> | null;
	gpu_core_clock_peak_mhz?: Tagged<number> | null;
	gpu_mem_clock_avg_mhz?: Tagged<number> | null;
	gpu_mem_clock_peak_mhz?: Tagged<number> | null;
	cpu_clock_avg_mhz?: Tagged<number> | null;
	cpu_clock_peak_mhz?: Tagged<number> | null;
	coverage?: Record<string, MetricCoverage>;
}

export type MetricId = Exclude<keyof RunMetrics, 'coverage'>;

export interface LeafScore {
	id: string;
	component: string;
	label: string;
	nominal_weight: number;
	present: boolean;
	score: number | null;
	effective_weight_pct: number | null;
	contribution: number | null;
	evidence: EvidenceKey | null;
	evidence_label: string | null;
	reason: string | null;
}

export interface ComponentScore {
	id: string;
	label: string;
	nominal_weight: number;
	present_weight: number;
	score: number | null;
	evidence: EvidenceKey[];
	evidence_labels: string[];
}

export interface ConfidenceReport {
	level: ConfidenceLevel;
	per_frame_rows: number | null;
	reasons: string[];
}

export interface ScoreReport {
	score_version: string;
	composite_score: number | null;
	nominal_weight: number;
	present_weight: number;
	measured_only_weight: number;
	reported_weight: number;
	rated_weight: number;
	confidence: ConfidenceReport;
	components: ComponentScore[];
	leaves: LeafScore[];
}

export interface Resolution {
	width: number;
	height: number;
}

export interface Ratings {
	crashes: number | null;
	hangs: number | null;
	artifact_events: number | null;
	fidelity: number | null;
}

export interface RevisionData {
	id: number;
	run_id: number;
	revision_no: number;
	gpu: string | null;
	cpu: string | null;
	driver: string | null;
	mesa: string | null;
	kernel: string | null;
	runtime: string | null;
	resolution: Resolution | null;
	graphics_preset: string | null;
	upscaler: string | null;
	frame_generation: string | null;
	ray_tracing: string | null;
	scene: string | null;
	tester_notes: string;
	target_fps: number | null;
	ratings: Ratings;
	reason: string;
	source: string;
	created_at_ms: number;
}

export interface RunLogMetadata {
	fields?: Record<string, string>;
	warnings?: string[];
}

export interface RunLog {
	id: number;
	sha256: string;
	byte_size: number;
	filename: string;
	received_at_ms: number;
	parser: string;
	parser_version: string;
	frame_count: number | null;
	metadata: RunLogMetadata | Record<string, unknown>;
	parsed_at_ms: number;
}

export interface AnalysisDocument {
	metrics_version: string;
	score_version: string;
	computed_at_ms: number;
	metrics: RunMetrics;
	score: ScoreReport;
}

export interface RevisionWithAnalysis {
	revision: RevisionData;
	analysis: AnalysisDocument;
}

export interface RunSummary {
	id: number;
	build_id: number;
	created_at_ms: number;
	revision_no: number;
	confidence: ConfidenceLevel;
	composite_score: number | null;
	verified: boolean;
	representative: boolean;
}

export interface RunDetail {
	id: number;
	build_id: number;
	port: { id: number; slug: string; name: string };
	game: { id: number; slug: string; title: string };
	created_at_ms: number;
	verified: boolean;
	representative: boolean;
	log: RunLog;
	latest_revision: RevisionData;
	metrics: RunMetrics;
	score: ScoreReport;
	revisions: RevisionWithAnalysis[];
}

export interface BuildRevision {
	id: number;
	build_id: number;
	revision_no: number;
	version: string;
	commit: string | null;
	date: string | null;
	reason: string;
	source: string;
	created_at_ms: number;
}

export interface Note {
	id: number;
	port_id: number;
	build_id: number | null;
	title: string;
	body_markdown: string;
	body_html: string;
	created_at_ms: number;
	source: string;
}

export interface BuildSummary {
	id: number;
	port: { id: number; slug: string; name: string };
	game: { id: number; slug: string; title: string };
	created_at_ms: number;
	verified: boolean;
	run_count: number;
	revision_count: number;
	latest_revision: BuildRevision | null;
	representative_run_id: number | null;
}

export interface BuildDetail extends BuildSummary {
	runs: RunSummary[];
	revisions: BuildRevision[];
	notes: Note[];
}

export interface GameSummary {
	id: number;
	slug: string;
	title: string;
	created_at_ms: number;
	port_count: number;
}

export interface ActivityItem {
	id: number;
	occurred_at_ms: number;
	kind: string;
	entity_type: string;
	entity_id: number | null;
	summary: string;
	source: string;
	reason: string | null;
	detail: unknown;
}

export interface Overview {
	counts: {
		games: number;
		ports: number;
		builds: number;
		runs: number;
		notes: number;
		imports: number;
		staged_imports: number;
		rejected_imports: number;
	};
	verified_builds: number;
	unverified_builds: number;
	recent_runs: RunSummary[];
	recent_activity: ActivityItem[];
}

export interface Issue {
	line?: number | null;
	column?: number | null;
	field?: string | null;
	code: string;
	message: string;
}

export interface ApiErrorBody {
	error: {
		code: string;
		message: string;
		issues?: Issue[];
	};
}

export interface SeriesResponse {
	run_id?: number;
	has_series: boolean;
	aggregate_only?: boolean;
	parser?: string;
	message?: string;
	source_frame_count?: number;
	requested_points?: number;
	bucket_count?: number;
	time_s?: number[];
	frametime_ms?: number[];
	bucket_time_s?: number[];
	frametime_bucket_min_ms?: number[];
	frametime_bucket_max_ms?: number[];
	fps_histogram?: {
		bin_width_fps: number;
		bins: { from_fps: number; to_fps: number; count: number }[];
	};
	frames_over_1s?: number;
}

export interface Prefill {
	gpu: string | null;
	cpu: string | null;
	driver: string | null;
	mesa: string | null;
	kernel: string | null;
	runtime: string | null;
	resolution: Resolution | null;
	graphics_preset: string | null;
	upscaler: string | null;
	frame_generation: string | null;
	ray_tracing: string | null;
	scene: string | null;
	target_fps: number | null;
	tester_notes: string;
}

export type ImportStatus = 'awaiting_details' | 'imported' | 'rejected' | 'duplicate' | string;

export interface ImportRecord {
	id: number;
	origin: string;
	filename: string;
	sha256: string | null;
	byte_size: number | null;
	modified_at_ms: number | null;
	status: ImportStatus;
	detected_format: string | null;
	parser: string | null;
	parser_version: string | null;
	issues: Issue[];
	run_id: number | null;
	created_at_ms: number;
	completed_at_ms: number | null;
	duplicate?: boolean;
	prefill?: Prefill;
	metadata?: RunLogMetadata | Record<string, unknown>;
	metrics?: RunMetrics;
	run?: { id: number };
}

export interface ImportsResponse {
	staged: ImportRecord[];
	log: ImportRecord[];
}

export interface UploadDuplicateResponse {
	duplicate: true;
	import_id?: number | null;
	run_id?: number | null;
	import?: ImportRecord;
	run?: RunDetail;
}

export interface UploadStagedResponse extends ImportRecord {
	duplicate: false;
}

export type UploadResponse = UploadStagedResponse | UploadDuplicateResponse;

export interface CompareSlot {
	slot: number;
	requested: { type: string; id: number };
	resolved_from_build_id: number | null;
	resolved_run_id: number;
	run_id: number;
	build_id: number;
	game: { id: number; slug: string; title: string };
	confidence: ConfidenceReport;
	composite_score: number | null;
	verified: boolean;
	revision: RevisionData;
	metrics: RunMetrics;
	score: ScoreReport;
}

export interface ValueComparison {
	left: number | null;
	right: number | null;
	left_method: MetricMethod | null;
	right_method: MetricMethod | null;
	method_differs: boolean;
	outcome: string;
	delta: number | null;
	delta_percent: number | null;
	from_slot?: number;
	to_slot?: number;
}

export interface MetricRow {
	id: string;
	label: string;
	unit: string;
	method_differs: boolean;
	values: { slot: number; value: number | null; method: MetricMethod | null }[];
	deltas: ValueComparison[];
}

export interface ScoreDelta {
	from_slot: number;
	to_slot: number;
	from_run_id: number;
	to_run_id: number;
	delta: number | null;
	outcome: string;
}

export interface SlotScoreValue {
	slot: number;
	run_id: number;
	score: number | null;
}

export interface ComponentScoreComparison {
	id: string;
	label: string;
	nominal_weight: number;
	slots: { slot: number; run_id: number; score: number | null; present_weight: number }[];
	deltas: ScoreDelta[];
}

export interface LeafSlotValue {
	slot: number;
	run_id: number;
	present: boolean;
	score: number | null;
	contribution: number | null;
	evidence: EvidenceKey | null;
	evidence_label: string | null;
	reason: string | null;
}

export interface LeafDelta extends ScoreDelta {
	contribution_delta: number | null;
}

export interface LeafComparison {
	id: string;
	component: string;
	label: string;
	nominal_weight: number;
	slots: LeafSlotValue[];
	deltas: LeafDelta[];
}

export interface ScoreComparison {
	same_method: boolean;
	composite_score: {
		left: number | null;
		right: number | null;
		delta: number | null;
		slots: SlotScoreValue[];
		deltas: ScoreDelta[];
	};
	components: ComponentScoreComparison[];
	leaves: LeafComparison[];
}

export interface FieldDifference {
	field: string;
	label: string;
	tier: string;
	left: unknown;
	right: unknown;
	reason: string;
}

export interface CompareWinner {
	slot: number;
	slot_id: string;
	run_id: number;
	composite_score: number;
}

export interface CompareResponse {
	slots: CompareSlot[];
	comparable: boolean;
	blocking_differences: FieldDifference[];
	warnings: FieldDifference[];
	mismatched_blocking: string[];
	mismatched_warnings: string[];
	method_differs: boolean;
	metrics: Record<string, ValueComparison>;
	metric_rows: MetricRow[];
	scores: ScoreComparison;
	winner: CompareWinner | null;
	winner_run_id: number | null;
	winner_reason: string | null;
}

export interface MethodComponent {
	id: string;
	label: string;
	nominal_weight: number;
}

export interface MethodLeaf {
	id: string;
	component: string;
	label: string;
	nominal_weight: number;
}

export interface MethodMetricDefinition {
	id: string;
	label: string;
	unit: string;
	definition: string;
}

export interface ChartCurve {
	key: string;
	label: string;
	color: string;
	time_s: number[];
	frametime_ms: number[];
	framesOver1s?: number;
	sourceFrameCount?: number;
}

export interface MethodDoc {
	metrics_version: string;
	score_version: string;
	nominal_weight: number;
	parsers: Record<string, Record<string, unknown>>;
	components: MethodComponent[];
	leaves: MethodLeaf[];
	evidence: Record<string, unknown>;
	metric_definitions: MethodMetricDefinition[];
	scoring: Record<string, unknown>;
	confidence: Record<string, unknown>;
	comparability: Record<string, unknown>;
	verified_build: { definition: string };
	backup: string;
}


export interface SearchResult {
	type: 'note' | 'game' | 'port' | 'build' | 'tester_note' | 'run_scene' | string;
	id: number;
	title: string;
	snippet: string;
	match_field?: string;
	href: string;
	context?: Record<string, unknown>;
	created_at_ms?: number;
}

export interface SearchResponse {
	query: string;
	count: number;
	results: SearchResult[];
}

export interface RankingBuild {
	rank: number;
	build_id: number;
	run_id: number;
	version: string | null;
	composite_score: number | null;
	confidence: ConfidenceLevel;
	verified: boolean;
	method: string;
	present_leaves: string[];
}

export interface RankingGroup {
	method: string;
	present_leaves: string[];
	builds: RankingBuild[];
}

export interface PortRanking {
	port: { id: number; slug: string; name: string };
	game: { id: number; slug: string; title: string };
	measured_groups: RankingGroup[];
	reported_only_groups: RankingGroup[];
	other_groups: RankingGroup[];
}

export interface RankingsResponse {
	ports: PortRanking[];
}

export interface BackupEntry {
	name: string;
	size: number;
	created: string;
	created_at_ms: number;
}

export interface BackupsResponse {
	backups: BackupEntry[];
}

export interface BackupCreateResponse {
	name: string;
	size: number;
	integrity: string;
	created_at_ms: number;
	created: string;
}
