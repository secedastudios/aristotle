OPTION IMPORT;

-- Aristotle SurrealDB Schema
-- Run with: make db-init

-- ── Jobs ──

DEFINE TABLE IF NOT EXISTS jobs SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS status           ON jobs TYPE string;
DEFINE FIELD IF NOT EXISTS filename         ON jobs TYPE string;
DEFINE FIELD IF NOT EXISTS model            ON jobs TYPE string;
DEFINE FIELD IF NOT EXISTS error            ON jobs TYPE option<string>;
DEFINE FIELD IF NOT EXISTS result_json      ON jobs TYPE option<string>;
DEFINE FIELD IF NOT EXISTS result_markdown  ON jobs TYPE option<string>;
DEFINE FIELD IF NOT EXISTS file_data        ON jobs TYPE option<string>;
DEFINE FIELD IF NOT EXISTS scenes_total     ON jobs TYPE option<int>;
DEFINE FIELD IF NOT EXISTS scenes_completed ON jobs TYPE option<int>;
DEFINE FIELD IF NOT EXISTS created_at       ON jobs TYPE string;
DEFINE FIELD IF NOT EXISTS updated_at       ON jobs TYPE string;

-- ── Script metadata (one per job) ──

DEFINE TABLE IF NOT EXISTS script_metadata SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS job_id            ON script_metadata TYPE string;
DEFINE FIELD IF NOT EXISTS title             ON script_metadata TYPE option<string>;
DEFINE FIELD IF NOT EXISTS subtitle_or_quote ON script_metadata TYPE option<string>;
DEFINE FIELD IF NOT EXISTS writers           ON script_metadata TYPE array<string>;
DEFINE FIELD IF NOT EXISTS credit_line       ON script_metadata TYPE option<string>;
DEFINE FIELD IF NOT EXISTS draft_date        ON script_metadata TYPE option<string>;
DEFINE FIELD IF NOT EXISTS contact_info      ON script_metadata TYPE option<string>;
DEFINE FIELD IF NOT EXISTS other_notes       ON script_metadata TYPE option<string>;
DEFINE FIELD IF NOT EXISTS created_at        ON script_metadata TYPE string;
DEFINE INDEX IF NOT EXISTS idx_script_metadata_job ON script_metadata FIELDS job_id UNIQUE;

-- ── Scene breakdowns (one per scene per job) ──

DEFINE TABLE IF NOT EXISTS scene_breakdowns SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS job_id            ON scene_breakdowns TYPE string;
DEFINE FIELD IF NOT EXISTS scene_number      ON scene_breakdowns TYPE int;
DEFINE FIELD IF NOT EXISTS scene_heading     ON scene_breakdowns TYPE string;
DEFINE FIELD IF NOT EXISTS int_ext           ON scene_breakdowns TYPE option<string>;
DEFINE FIELD IF NOT EXISTS location          ON scene_breakdowns TYPE string;
DEFINE FIELD IF NOT EXISTS time_of_day       ON scene_breakdowns TYPE string;
DEFINE FIELD IF NOT EXISTS page_length       ON scene_breakdowns TYPE string;
DEFINE FIELD IF NOT EXISTS cast              ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS extras_background ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS speaking_cast     ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS props             ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS wardrobe          ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS makeup_hair       ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS special_effects   ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS stunts            ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS animals           ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS sound_effects     ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS music             ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS visual_effects    ON scene_breakdowns TYPE array<string>;
DEFINE FIELD IF NOT EXISTS created_at        ON scene_breakdowns TYPE string;
DEFINE INDEX IF NOT EXISTS idx_scene_breakdowns_job ON scene_breakdowns FIELDS job_id;
DEFINE INDEX IF NOT EXISTS idx_scene_breakdowns_unique ON scene_breakdowns FIELDS job_id, scene_number UNIQUE;

-- ── RAG chunks ──

DEFINE TABLE IF NOT EXISTS chunks SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS job_id          ON chunks TYPE string;
DEFINE FIELD IF NOT EXISTS scene_numbers   ON chunks TYPE array<int>;
DEFINE FIELD IF NOT EXISTS text            ON chunks TYPE string;
DEFINE FIELD IF NOT EXISTS embedding       ON chunks TYPE array<float>;
DEFINE INDEX IF NOT EXISTS idx_chunks_embedding ON chunks
    FIELDS embedding HNSW DIMENSION 768 DIST COSINE;
DEFINE INDEX IF NOT EXISTS idx_chunks_job ON chunks FIELDS job_id;

-- ── Entities ──

DEFINE TABLE IF NOT EXISTS entities SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS job_id ON entities TYPE string;
DEFINE FIELD IF NOT EXISTS kind   ON entities TYPE string;
DEFINE FIELD IF NOT EXISTS name   ON entities TYPE string;
DEFINE INDEX IF NOT EXISTS idx_entities_job ON entities FIELDS job_id;

-- ── Scene-entity relations ──

DEFINE TABLE IF NOT EXISTS scene_entity SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS in   ON scene_entity TYPE record;
DEFINE FIELD IF NOT EXISTS out  ON scene_entity TYPE record;
