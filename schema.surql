-- Aristotle SurrealDB Schema
-- Run with: surreal import --conn http://localhost:8000 --user root --pass root --ns aristotle --db aristotle schema.surql

DEFINE TABLE IF NOT EXISTS jobs SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS status          ON jobs TYPE string;
DEFINE FIELD IF NOT EXISTS filename        ON jobs TYPE string;
DEFINE FIELD IF NOT EXISTS model           ON jobs TYPE string;
DEFINE FIELD IF NOT EXISTS error           ON jobs TYPE option<string>;
DEFINE FIELD IF NOT EXISTS result_json     ON jobs TYPE option<string>;
DEFINE FIELD IF NOT EXISTS result_markdown ON jobs TYPE option<string>;
DEFINE FIELD IF NOT EXISTS file_data       ON jobs TYPE option<string>;
DEFINE FIELD IF NOT EXISTS created_at      ON jobs TYPE string;
DEFINE FIELD IF NOT EXISTS updated_at      ON jobs TYPE string;

DEFINE TABLE IF NOT EXISTS chunks SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS job_id          ON chunks TYPE string;
DEFINE FIELD IF NOT EXISTS scene_numbers   ON chunks TYPE array<int>;
DEFINE FIELD IF NOT EXISTS text            ON chunks TYPE string;
DEFINE FIELD IF NOT EXISTS embedding       ON chunks TYPE array<float>;
DEFINE INDEX IF NOT EXISTS idx_chunks_embedding ON chunks
    FIELDS embedding HNSW DIMENSION 768 DIST COSINE;
DEFINE INDEX IF NOT EXISTS idx_chunks_job ON chunks FIELDS job_id;

DEFINE TABLE IF NOT EXISTS entities SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS job_id ON entities TYPE string;
DEFINE FIELD IF NOT EXISTS kind   ON entities TYPE string;
DEFINE FIELD IF NOT EXISTS name   ON entities TYPE string;
DEFINE INDEX IF NOT EXISTS idx_entities_job ON entities FIELDS job_id;

-- Relation table for scene <-> entity connections
DEFINE TABLE IF NOT EXISTS scene_entity SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS in   ON scene_entity TYPE record;
DEFINE FIELD IF NOT EXISTS out  ON scene_entity TYPE record;
