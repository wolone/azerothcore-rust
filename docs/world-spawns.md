# World Spawn Data CLI / 世界刷新记录查询

## English

The first Rust component reads NPC spawn records for **one map** from an isolated, migrated
AzerothCore MySQL world database. It only runs a parameterized SELECT; it does not start a game
server or change any game data.

Prerequisites: a current stable Rust toolchain and an account with read-only access to
`creature` and `creature_template`. Use a snapshot migrated to match the C++ baseline
[`79f6c356`](https://github.com/wolone/azerothcore-rust/commit/79f6c35656c522201b538c6f7e8a286e8a412654),
not just the historical base dump. Check `SHOW COLUMNS FROM creature LIKE 'id';` on that snapshot.
If the column is missing, prepare a migrated copy rather than upgrading a live database for this tool.

Set `ACORE_WORLD_DATABASE_URL` to your read-only MySQL URL, for example
`mysql://acore_reader:PASSWORD@127.0.0.1:3306/acore_world`. Do not commit connection credentials.
For a remote database, require server identity verification with `ssl-mode=VERIFY_IDENTITY` (and
`ssl-ca` if required by your certificate setup).

Run from the repository root:

```sh
cargo run --manifest-path rust/Cargo.toml -- --help
cargo test --manifest-path rust/Cargo.toml
cargo run --manifest-path rust/Cargo.toml -- 0
```

Output: one JSON object per line, sorted by spawn GUID. Each record contains the spawn GUID,
primary template entry and name, map ID, XYZ, and orientation. An empty result is valid.
Rows without a matching primary template are omitted. These are database records, not a list
of visible in-game NPCs; alternate templates, events, pools, and phases are outside the scope.

## 简体中文

首个 Rust 组件从隔离且已迁移的 AzerothCore MySQL 世界库读取**一张地图**的 NPC 刷新记录。
只执行参数化 SELECT，不启动游戏服务端，也不修改任何游戏数据。

需要当前稳定版 Rust 工具链，以及仅有 `creature`、`creature_template` 读取权限的账号。
使用与上述 C++ 基线一致的已迁移数据库快照，不要直接使用历史基础 SQL。可先执行
`SHOW COLUMNS FROM creature LIKE 'id';` 检查字段；如果只有旧字段，另建已迁移的副本，
不要为了工具升级线上库。

将只读 MySQL 连接地址设为环境变量 `ACORE_WORLD_DATABASE_URL`，在仓库根目录运行上面命令。
不要提交数据库凭据。连接远程数据库时，使用 `ssl-mode=VERIFY_IDENTITY` 验证服务端身份；
如需指定证书机构，另设 `ssl-ca`。

每行输出一条 JSON，按刷新 GUID 排序。字段包括刷新 GUID、主模板 ID 和名称、地图 ID、
XYZ 坐标和朝向。无记录时允许输出为空；无匹配主模板的记录会被跳过。结果不是游戏内可见
NPC 列表，不包含备选模板、事件、刷新池或位面规则。
