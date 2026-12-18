//! 持久化层集成测试 —— `RedbDataStore` + 仓储 trait，基于临时 redb 文件。
//!
//! 每个用例使用独立的临时数据库文件（`std::env::temp_dir()` + 进程号 +
//! 单调计数器），测试结束后删除；不引入任何新依赖。
//!
//! 通过 `rustverse_lib`（`src/lib.rs` 中 `pub mod domain;` /
//! `pub mod infrastructure;`）访问生产持久化层，独立 crate 编译，
//! 不重复编译生产源码。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rustverse_lib::domain::config_keys::keys;
use rustverse_lib::domain::notification::Notification;
use rustverse_lib::domain::repository::{
    ConfigRepository, EnvVarRepository, NotificationRepository, PluginRepository, RepositoryError,
    SettingsRepository,
};
use rustverse_lib::domain::toolchain::entity::EnvVarEntryConfig;
use rustverse_lib::infrastructure::persistence::{
    RedbDataStore, delete_simple, ensure_version_in_db, get_app_metadata_for_dir, get_simple,
    migrate_from_toml, open_or_create, set_simple,
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

static DB_SEQ: AtomicU64 = AtomicU64::new(0);

/// 每个用例一条唯一的临时 redb 路径（进程号 + 计数器），先清掉同名残留文件。
fn temp_db_path(tag: &str) -> PathBuf {
    let seq = DB_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "rustverse_it_{tag}_{}_{}.redb",
        std::process::id(),
        seq
    ));
    let _ = std::fs::remove_file(&path);
    path
}

/// 删除临时文件。必须在 `Database` 已 drop 之后调用（Windows 无法删除打开中的文件）。
fn remove_db_file(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// 临时库文件守卫：正常返回与 panic（栈展开）路径都会清理文件。
/// 声明顺序保证 `Database` 先于守卫 drop（后进先出），Windows 句柄先释放。
struct TempDbFile(PathBuf);

impl Drop for TempDbFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// 打开一个全新的临时库，执行 `f`，随后 drop 数据库并清理文件。
fn with_temp_db<F: FnOnce(&RedbDataStore)>(tag: &str, f: F) {
    let path = temp_db_path(tag);
    let guard = TempDbFile(path.clone());
    {
        let db = open_or_create(&path).unwrap();
        let store = RedbDataStore::new(Arc::new(db));
        f(&store);
    }
    drop(guard);
}

/// 当前 Unix 毫秒时间戳（与 `created_at` 同基准）。
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// 构造 `NewNotification` JSON（`category`/`priority` 必填，其余有 serde 默认值）。
fn notif_json(category: &str, priority: &str, title: &str) -> String {
    format!(r#"{{"category":"{category}","priority":"{priority}","title":"{title}"}}"#)
}

/// 从 `notification_list` / `notification_list_paginated` 结果提取 ID 序列。
fn listed_ids(list: &[(u64, String)]) -> Vec<u64> {
    list.iter().map(|(id, _)| *id).collect()
}

// ---------------------------------------------------------------------------
// a) 新建库 + 默认 seed
// ---------------------------------------------------------------------------

#[test]
fn open_or_create_seeds_defaults_on_fresh_db() {
    with_temp_db("seed", |store| {
        // simple key-value 默认值
        assert_eq!(
            store.get_config(keys::BIN_RUSTUP),
            Some("rustup".to_string())
        );
        assert_eq!(store.get_config(keys::BIN_CARGO), Some("cargo".to_string()));
        assert_eq!(store.get_config(keys::LOCALE_FORCE), Some("C".to_string()));
        assert_eq!(
            store.get_config(keys::TIMEOUT_CARGO_SEARCH),
            Some("30".to_string())
        );
        assert!(store.get_config(keys::APP_VERSION).is_some());
        // 不存在的 key → None
        assert_eq!(store.get_config("it.no.such.key"), None);

        // settings 不参与 seed
        assert_eq!(store.get_settings(), None);

        // 官方插件列表
        let names = store.get_plugin_names();
        assert!(names.contains(&"cargo-clippy".to_string()));
        assert!(names.contains(&"miri".to_string()));
        assert!(!names.is_empty());

        // 环境变量元数据按 category 分组
        let metas = store.get_env_var_metas();
        assert!(metas.contains_key("paths_cache"));
        assert!(metas["paths_cache"].contains_key("RUSTUP_HOME"));
        assert!(metas.contains_key("network_proxy"));
        assert!(metas.contains_key("build_perf"));
        assert!(metas.contains_key("debug_diag"));
        assert!(metas.contains_key("misc"));
    });
}

// ---------------------------------------------------------------------------
// b) ConfigRepository
// ---------------------------------------------------------------------------

#[test]
fn config_repository_roundtrip_and_missing_key() {
    with_temp_db("config", |store| {
        // 缺失 key → None
        assert_eq!(store.get_config("it.roundtrip.key"), None);

        // set → get 回环；重复 set 覆盖旧值
        store.set_config("it.roundtrip.key", "value-1").unwrap();
        assert_eq!(
            store.get_config("it.roundtrip.key"),
            Some("value-1".to_string())
        );
        store.set_config("it.roundtrip.key", "value-2").unwrap();
        assert_eq!(
            store.get_config("it.roundtrip.key"),
            Some("value-2".to_string())
        );

        // 批量写 + 批量读；缺失 key 只是不出现在结果里
        store
            .set_config_batch(&[("it.batch.a", "1"), ("it.batch.b", "2")])
            .unwrap();
        let batch = store.get_config_batch(&["it.batch.a", "it.batch.b", "it.batch.missing"]);
        assert_eq!(batch.len(), 2);
        assert_eq!(batch.get("it.batch.a").map(String::as_str), Some("1"));
        assert_eq!(batch.get("it.batch.b").map(String::as_str), Some("2"));
        assert!(!batch.contains_key("it.batch.missing"));

        // seed 过的 key 同样能从批量接口读到
        let seeded = store.get_config_batch(&[keys::BIN_RUSTUP, "it.batch.missing"]);
        assert_eq!(
            seeded.get(keys::BIN_RUSTUP).map(String::as_str),
            Some("rustup")
        );

        // 空批量输入 → 空 map
        assert!(store.get_config_batch(&[]).is_empty());
    });
}

// ---------------------------------------------------------------------------
// SettingsRepository
// ---------------------------------------------------------------------------

#[test]
fn settings_repository_roundtrip() {
    with_temp_db("settings", |store| {
        // 未写入过 → None
        assert_eq!(store.get_settings(), None);

        store
            .set_settings(r#"{"minimizeToTray":true,"language":"zh-CN"}"#)
            .unwrap();
        assert_eq!(
            store.get_settings().as_deref(),
            Some(r#"{"minimizeToTray":true,"language":"zh-CN"}"#)
        );

        // 覆盖写
        store.set_settings("{}").unwrap();
        assert_eq!(store.get_settings().as_deref(), Some("{}"));
    });
}

// ---------------------------------------------------------------------------
// c) EnvVarRepository 全链
// ---------------------------------------------------------------------------

#[test]
fn env_var_repository_set_get_delete_chain() {
    with_temp_db("envvars", |store| {
        // seed 默认值存在
        let before = store.get_env_var_metas();
        assert!(before["paths_cache"].contains_key("RUSTUP_HOME"));

        // set → get
        let entry = EnvVarEntryConfig {
            rec: Some("/custom/path".to_string()),
            def: None,
            description: "integration test var".to_string(),
            notes: "created by persistence_integration".to_string(),
        };
        store
            .set_env_var_meta("paths_cache", "IT_TEST_VAR", &entry)
            .unwrap();
        let after = store.get_env_var_metas();
        let stored = &after["paths_cache"]["IT_TEST_VAR"];
        assert_eq!(stored.rec.as_deref(), Some("/custom/path"));
        assert!(stored.def.is_none());
        assert_eq!(stored.description, "integration test var");
        assert_eq!(stored.notes, "created by persistence_integration");

        // delete 已存在的条目 → true，随后不可见
        assert!(
            store
                .delete_env_var_meta("paths_cache", "IT_TEST_VAR")
                .unwrap()
        );
        assert!(!store.get_env_var_metas()["paths_cache"].contains_key("IT_TEST_VAR"));

        // 错误路径：重复删除 / 未知 category → false（不报错）
        assert!(
            !store
                .delete_env_var_meta("paths_cache", "IT_TEST_VAR")
                .unwrap()
        );
        assert!(
            !store
                .delete_env_var_meta("no_such_category", "NOPE")
                .unwrap()
        );

        // 默认数据在增删之后仍然完好
        assert!(store.get_env_var_metas()["paths_cache"].contains_key("RUSTUP_HOME"));
    });
}

// ---------------------------------------------------------------------------
// d) PluginRepository
// ---------------------------------------------------------------------------

#[test]
fn plugin_repository_set_get_roundtrip() {
    with_temp_db("plugins", |store| {
        let seeded = store.get_plugin_names();
        assert!(!seeded.is_empty());
        assert!(seeded.contains(&"cargo-clippy".to_string()));

        // 整表覆盖写 → 回环
        let custom = vec!["cargo-it-a".to_string(), "cargo-it-b".to_string()];
        store.set_plugin_names(&custom).unwrap();
        assert_eq!(store.get_plugin_names(), custom);

        // 边界：空列表是合法值（与“缺 key”不同，读回落到 default 的分支不触发）
        store.set_plugin_names(&[]).unwrap();
        assert!(store.get_plugin_names().is_empty());
    });
}

// ---------------------------------------------------------------------------
// e) NotificationRepository：insert → list/分页
// ---------------------------------------------------------------------------

#[test]
fn notification_insert_list_and_pagination() {
    with_temp_db("notif_list", |store| {
        // 空库
        assert_eq!(store.notification_count().unwrap(), 0);
        assert_eq!(store.notification_unread_count().unwrap(), 0);
        assert!(store.notification_list().unwrap().is_empty());
        assert!(store.notification_list_paginated(10, 0).unwrap().is_empty());

        // insert：ID 从 1 自增，返回分配到的 ID
        let id1 = store
            .notification_insert(&notif_json("install", "high", "first"))
            .unwrap();
        let id2 = store
            .notification_insert(&notif_json("update", "medium", "second"))
            .unwrap();
        let id3 = store
            .notification_insert(&notif_json("operation", "low", "third"))
            .unwrap();
        assert_eq!((id1, id2, id3), (1, 2, 3));
        assert_eq!(store.notification_count().unwrap(), 3);
        assert_eq!(store.notification_unread_count().unwrap(), 3);

        // 全量列表：按 ID 升序（redb key 序），payload 可反序列化回 Notification
        let all = store.notification_list().unwrap();
        assert_eq!(listed_ids(&all), vec![1, 2, 3]);
        let first: Notification = serde_json::from_str(&all[0].1).unwrap();
        assert_eq!(first.id, 1);
        assert_eq!(first.title, "first");
        assert!(!first.is_read);

        // 分页：limit 覆盖全部时按 ID 降序（最新在前）
        let page = store.notification_list_paginated(10, 0).unwrap();
        assert_eq!(listed_ids(&page), vec![3, 2, 1]);

        // 边界：offset 超出范围 → 空
        assert!(
            store
                .notification_list_paginated(10, 10)
                .unwrap()
                .is_empty()
        );

        // 分页：不满一页时按 newest-first 返回 limit 条
        let partial = store.notification_list_paginated(2, 0).unwrap();
        assert_eq!(listed_ids(&partial), vec![3, 2]);
    });
}

// ---------------------------------------------------------------------------
// e) NotificationRepository：mark_read / mark_unread / 计数
// ---------------------------------------------------------------------------

#[test]
fn notification_mark_read_unread_and_counts() {
    with_temp_db("notif_read", |store| {
        let id1 = store
            .notification_insert(&notif_json("install", "high", "one"))
            .unwrap();
        let id2 = store
            .notification_insert(&notif_json("update", "medium", "two"))
            .unwrap();

        assert_eq!(store.notification_unread_count().unwrap(), 2);

        store.notification_mark_read(id1).unwrap();
        assert_eq!(store.notification_unread_count().unwrap(), 1);
        // 已读状态不影响总数
        assert_eq!(store.notification_count().unwrap(), 2);

        store.notification_mark_unread(id1).unwrap();
        assert_eq!(store.notification_unread_count().unwrap(), 2);

        store.notification_mark_read(id2).unwrap();
        assert_eq!(store.notification_unread_count().unwrap(), 1);

        // 错误路径：未知 ID → RepositoryError::Database("... not found")
        let err = store.notification_mark_read(999).unwrap_err();
        assert!(
            matches!(&err, RepositoryError::Database(msg) if msg.contains("not found")),
            "unexpected error: {err:?}"
        );
        assert!(store.notification_mark_unread(999).is_err());

        // 状态已持久化
        let listed = store.notification_list().unwrap();
        let read_state: Vec<(u64, bool)> = listed
            .iter()
            .map(|(id, json)| {
                let n: Notification = serde_json::from_str(json).unwrap();
                (*id, n.is_read)
            })
            .collect();
        assert_eq!(read_state, vec![(1, false), (2, true)]);
    });
}

// ---------------------------------------------------------------------------
// e) NotificationRepository：delete 单条 / read_before / 全部
// ---------------------------------------------------------------------------

#[test]
fn notification_delete_paths() {
    with_temp_db("notif_delete", |store| {
        let id1 = store
            .notification_insert(&notif_json("install", "high", "one"))
            .unwrap();
        let id2 = store
            .notification_insert(&notif_json("update", "medium", "two"))
            .unwrap();
        let id3 = store
            .notification_insert(&notif_json("operation", "low", "three"))
            .unwrap();
        assert_eq!((id1, id2, id3), (1, 2, 3));

        // 删除单条
        store.notification_delete(id2).unwrap();
        assert_eq!(listed_ids(&store.notification_list().unwrap()), vec![1, 3]);

        // 错误路径：删除不存在的 ID 不报错（redb remove 缺失 key 返回 None）
        store.notification_delete(999).unwrap();
        assert_eq!(listed_ids(&store.notification_list().unwrap()), vec![1, 3]);

        // count 反映删除后的存活条数（1、3 两条）
        assert_eq!(store.notification_count().unwrap(), 2);

        // delete_read_before：只删“已读且早于 cutoff”的
        let past_cutoff = now_ms() - 60_000;
        let future_cutoff = now_ms() + 60_000;

        // 尚无已读条目 → 0
        assert_eq!(
            store
                .notification_delete_read_before(future_cutoff)
                .unwrap(),
            0
        );

        store.notification_mark_read(id1).unwrap();
        assert_eq!(
            store
                .notification_delete_read_before(future_cutoff)
                .unwrap(),
            1
        );
        // id1（已读）被删，id3（未读）保留
        assert_eq!(listed_ids(&store.notification_list().unwrap()), vec![3]);

        // 边界：cutoff 早于创建时间 → 即使已读也不删
        store.notification_mark_read(id3).unwrap();
        assert_eq!(
            store.notification_delete_read_before(past_cutoff).unwrap(),
            0
        );
        assert_eq!(listed_ids(&store.notification_list().unwrap()), vec![3]);

        // 全部删除
        store.notification_delete_all().unwrap();
        assert!(store.notification_list().unwrap().is_empty());
        // count 归零
        assert_eq!(store.notification_count().unwrap(), 0);
        // unread_count 扫表 → 0
        assert_eq!(store.notification_unread_count().unwrap(), 0);
    });
}

// ---------------------------------------------------------------------------
// f) 重复打开同一文件 + ensure_version_in_db 幂等 + g) delete 缺失 key
// ---------------------------------------------------------------------------

#[test]
fn reopen_same_file_preserves_data_and_seed_stays_idempotent() {
    let path = temp_db_path("reopen");
    let _guard = TempDbFile(path.clone());
    {
        let db = open_or_create(&path).unwrap();

        // 错误路径：删除不存在的 key → false（不报错）
        assert!(!delete_simple(&db, "it.not.there").unwrap());

        // 写入自定义数据；删除一个 seed 过的 key，用于验证重开不会重新 seed
        set_simple(&db, "it.reopen.key", "kept").unwrap();
        assert!(delete_simple(&db, keys::LOCALE_FORCE).unwrap());
        assert_eq!(get_simple(&db, keys::LOCALE_FORCE), None);

        // ensure_version_in_db 幂等：连调两次，版本稳定为 manifest 版本
        ensure_version_in_db(&db);
        ensure_version_in_db(&db);
        assert_eq!(
            get_simple(&db, keys::APP_VERSION),
            Some(env!("CARGO_PKG_VERSION").to_string())
        );
    }
    {
        // 重开同一文件：数据保留，且不会重新 seed（表非空即跳过）
        let db = open_or_create(&path).unwrap();
        assert_eq!(get_simple(&db, "it.reopen.key"), Some("kept".to_string()));
        // 被删除的 seed key 保持缺失 → 证明 seed_defaults_if_empty 未重跑
        assert_eq!(get_simple(&db, keys::LOCALE_FORCE), None);
        // 其余默认值原样保留
        assert_eq!(
            get_simple(&db, keys::BIN_RUSTUP),
            Some("rustup".to_string())
        );
        assert_eq!(
            get_simple(&db, keys::APP_VERSION),
            Some(env!("CARGO_PKG_VERSION").to_string())
        );
    }
    remove_db_file(&path);
}

// ---------------------------------------------------------------------------
// h) 应用版本号读取必须忽略升级后遗留的旧版本配置/数据库记录
// ---------------------------------------------------------------------------

fn temp_dir(tag: &str) -> PathBuf {
    let seq = DB_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "rustverse_it_dir_{tag}_{}_{}",
        std::process::id(),
        seq
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn app_metadata_ignores_stale_config_toml_and_migrated_files() {
    let dir = temp_dir("meta_cfg");
    let stale_config =
        "[app]\nname = \"RustVerse\"\nversion = \"0.0.1\"\ndescription = \"old desc\"\n";

    std::fs::write(dir.join("config.toml"), stale_config).unwrap();
    with_temp_db("meta_cfg", |store| {
        let (name, version, description) = get_app_metadata_for_dir(store, &dir);
        assert_eq!(name, "RustVerse");
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
        assert_eq!(description, "old desc");
    });

    std::fs::remove_file(dir.join("config.toml")).unwrap();
    std::fs::write(dir.join("config.toml.migrated"), stale_config).unwrap();
    with_temp_db("meta_migrated", |store| {
        let (_, version, description) = get_app_metadata_for_dir(store, &dir);
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
        assert_eq!(description, "old desc");
    });

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn app_metadata_ignores_stale_version_in_database() {
    let dir = temp_dir("meta_db");
    with_temp_db("meta_db", |store| {
        store
            .set_config(keys::APP_VERSION, "0.0.1")
            .expect("write stale version");
        let (_, version, _) = get_app_metadata_for_dir(store, &dir);
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_from_toml_writes_current_binary_version() {
    let dir = temp_dir("migrate");
    let toml_path = dir.join("config.toml");
    std::fs::write(
        &toml_path,
        "[app]\nname = \"RustVerse\"\nversion = \"0.0.1\"\ndescription = \"old\"\n\n[binaries]\nrustup = \"custom-rustup\"\ncargo = \"cargo\"\n",
    )
    .unwrap();

    let path = temp_db_path("migrate_db");
    let _guard = TempDbFile(path.clone());
    {
        let db = open_or_create(&path).unwrap();
        migrate_from_toml(&db, &toml_path).unwrap();
        assert_eq!(
            get_simple(&db, keys::APP_VERSION),
            Some(env!("CARGO_PKG_VERSION").to_string())
        );
        assert_eq!(
            get_simple(&db, keys::BIN_RUSTUP),
            Some("custom-rustup".to_string())
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
