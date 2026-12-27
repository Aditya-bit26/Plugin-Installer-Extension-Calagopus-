CREATE TABLE IF NOT EXISTS dev_adi_plugin_installer_server_config (
    server_uuid UUID PRIMARY KEY,
    detected_platform VARCHAR(64),
    detected_mc_version VARCHAR(64),
    detected_at TIMESTAMPTZ,
    override_platform VARCHAR(64),
    override_mc_version VARCHAR(64),
    dirty_since_restart BOOLEAN NOT NULL DEFAULT FALSE,
    last_update_check_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS dev_adi_plugin_installer_installed (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    server_uuid UUID NOT NULL,
    filename VARCHAR(255) NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    source VARCHAR(32) NOT NULL DEFAULT 'unknown',
    project_id VARCHAR(255),
    project_slug VARCHAR(255),
    project_name VARCHAR(255) NOT NULL,
    project_url TEXT,
    icon_url TEXT,
    version_id VARCHAR(255),
    version_number VARCHAR(128),
    download_url TEXT,
    sha1 VARCHAR(64),
    sha256 VARCHAR(128),
    sha512 VARCHAR(192),
    curseforge_fingerprint BIGINT,
    pinned BOOLEAN NOT NULL DEFAULT FALSE,
    latest_version_id VARCHAR(255),
    latest_version_number VARCHAR(128),
    latest_download_url TEXT,
    latest_filename VARCHAR(255),
    latest_changelog TEXT,
    update_available BOOLEAN NOT NULL DEFAULT FALSE,
    plugin_meta JSONB NOT NULL DEFAULT '{}'::jsonb,
    installed_by UUID,
    installed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (server_uuid, filename)
);

CREATE INDEX IF NOT EXISTS idx_adi_pi_installed_server
    ON dev_adi_plugin_installer_installed (server_uuid);

CREATE INDEX IF NOT EXISTS idx_adi_pi_installed_project
    ON dev_adi_plugin_installer_installed (server_uuid, source, project_id);

CREATE TABLE IF NOT EXISTS dev_adi_plugin_installer_history (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    server_uuid UUID NOT NULL,
    action VARCHAR(32) NOT NULL,
    source VARCHAR(32) NOT NULL DEFAULT 'unknown',
    project_id VARCHAR(255),
    project_name VARCHAR(255) NOT NULL,
    filename VARCHAR(255) NOT NULL,
    previous_filename VARCHAR(255),
    previous_version_id VARCHAR(255),
    previous_version_number VARCHAR(128),
    previous_download_url TEXT,
    new_version_id VARCHAR(255),
    new_version_number VARCHAR(128),
    new_download_url TEXT,
    backup_filename VARCHAR(255),
    actor_uuid UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_adi_pi_history_server_created
    ON dev_adi_plugin_installer_history (server_uuid, created_at DESC);
