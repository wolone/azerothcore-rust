# World Spawn Data CLI / 世界刷新记录查询

## English

The first Rust component reads NPC spawn records for **one map** from an isolated, migrated
AzerothCore MySQL world database. It only runs parameterized SELECT queries; it does not start a game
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
Rows without a matching primary template are omitted. These records are not a list of visible in-game NPCs.

To include configured template choices, run:

```sh
cargo run --manifest-path rust/Cargo.toml -- 0 --choices
```

This mode also needs read access to [`spawn_entry`](https://www.azerothcore.org/wiki/spawn_entry).
The optional `choices` field lists `entry` and raw `weight` in `Idx` order (or `[]` if unconfigured).
The full configured list is returned, including the primary template if present. The tool does not
validate candidate templates, normalize weights, select a template, or apply spawn groups, events, pools, or phases.
The library exposes `load_spawns` and `load_spawn_choices` for other Rust components.

To filter a single map to a circular area, use `--near X Y RADIUS`. The radius is in map units,
includes the boundary, and ignores height. It can be combined with `--choices`:

```sh
cargo run --manifest-path rust/Cargo.toml -- 0 --near -8949 524 80 --choices
```

For in-memory movement simulation, a `VisibilityTracker` compares each update with the previous
one. It reports entered and left spawn GUIDs for the viewer's map, sorted by GUID. This is XY
proximity tracking only; no network messages or live game visibility are implemented.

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
NPC 列表，不应用刷新组、事件、刷新池或位面规则。

在地图 ID 后加 `--choices` 可以查看配置的候选模板，需额外授予 `spawn_entry` 的读取权限。
此时输出增加 `choices`，按 `Idx` 排列，包含模板 `entry` 和原始 `weight`；没有配置时为 `[]`。
如主模板本身也在候选表中，会原样保留。工具不验证候选模板、不归一化权重，也不做随机抽选。
其他 Rust 组件可复用库里的 `load_spawns` 和 `load_spawn_choices`。

`--near X Y RADIUS` 可筛选指定地图上的圆形区域，半径使用地图坐标单位，包含边界，
不考虑高度，可与 `--choices` 同时使用。它只判断距离，不判断遮挡或计算游戏内可见性。

`VisibilityTracker` 可供内存中的移动模拟使用：比较当前位置与上次更新，返回进入或离开
当前地图范围的刷新 GUID，按 GUID 排序。它还不发送网络消息，也不实现真实游戏视野。

## Offline map replay / 离线地图回放

Export spawn records once, then use them to replay a route without a database connection.
A route is a non-empty JSON array of `[x, y]` waypoints. The example emits one JSON line per
zero-based frame with the position and the spawn GUIDs that entered or left the radius.

先导出地图记录，再离线回放路径，无需保持数据库连接。路径是非空的 `[x, y]` 坐标数组。
每个点输出一行 JSON，包含从 0 开始的帧序号、位置和进入或离开范围的刷新 GUID。

```sh
cargo run --manifest-path rust/Cargo.toml -- 0 > spawns.jsonl
printf '%s\n' '[[-8949,524],[-8900,535],[-8850,545]]' > route.json
cargo run --manifest-path rust/Cargo.toml --example map_replay -- 0 80 route.json < spawns.jsonl
```

## Wrath movement fixture / 3.3.5a 移动消息验证

The optional `wrath-wire` feature uses [wow_world_messages](https://docs.rs/wow_world_messages/latest/wow_world_messages/)
for Wrath 3.3.5a (build 12340) message definitions. The offline test decodes a fixed synthetic
`MSG_MOVE_HEARTBEAT` frame, converts its XY coordinates into a view area, and checks the
resulting NPC GUID changes. The test does not open a socket or process a live client session.

可选的 `wrath-wire` 功能用于离线验证 3.3.5a（12340）移动心跳。测试把合成消息里的坐标交给视野模块，
检查 NPC 的进入和离开。没有启动监听端口，也没有连接原版客户端。

```sh
cargo test --manifest-path rust/Cargo.toml --features wrath-wire wrath::tests
```

`BoundMovementView` keeps one view bound to the server-selected mover GUID and map.
Passing a different GUID or invalid coordinates returns an error without updating the view.
This is not session authentication, collision detection, or movement-speed validation.

`BoundMovementView` 将视野绑定到服务端选定的角色 GUID 和地图。GUID 不匹配或坐标无效时会拒绝，
并保留原有视野状态。这不替代会话认证、碰撞检查或移动速度验证。

`out_of_range_update` turns the left side of a visibility delta into a Wrath `SMSG_UPDATE_OBJECT`
block. The caller supplies **runtime object GUIDs**; a missing or zero GUID rejects the update.
The offline test encodes and decodes the server frame without opening a connection.

`out_of_range_update` 把离开视野的 NPC 转成 3.3.5a 的 `SMSG_UPDATE_OBJECT` 区块。
调用方必须提供运行时对象 GUID；不能用数据库刷新 ID 代替。当前仅离线验证编码和解码，不发送给客户端。

## NPC model data / NPC 模型数据

With `--models`, each row includes the configured models for its **primary** template, ordered by
`Idx`: model index, display ID, scale, and raw weight. This mode needs read access to
[`creature_template_model`](https://www.azerothcore.org/wiki/creature_template_model).
A missing configuration produces `models: []`. The reader does not choose a model, apply runtime
overrides, or check client data files. It can be combined with `--choices` and `--near`.

`--models` 会按 `Idx` 返回 NPC **主模板**配置的模型索引、显示 ID、缩放和原始权重。
无配置时输出 `models: []`；不自动选模型、不处理运行时覆盖，也不检查客户端数据文件。
可与 `--choices`、`--near` 同时使用，默认输出保持不变。

```sh
cargo run --manifest-path rust/Cargo.toml -- 0 --models
```

`npc_create_update` builds the matching Wrath create block for an existing NPC entering view.
The caller provides its runtime GUID, selected model, and initial unit state, including movement rates.
The offline test encodes and decodes creation and removal with the same GUID. It does not demonstrate
a real client rendering the NPC.

`npc_create_update` 编码 NPC 进入视野时的 3.3.5a 创建区块。调用方需提供运行时 GUID、已选模型、
初始属性和移动速度。离线测试用同一个 GUID 验证创建和移除，不代表原版客户端已实际显示 NPC。

`visibility_update` can put the out-of-range block and subsequent NPC create blocks in one
3.3.5a update. If any required runtime GUID, model, or unit state cannot be resolved, it returns
an error rather than a partial packet.

`visibility_update` 可把离开范围区块和随后的 NPC 创建区块合成一条 3.3.5a 更新消息。
如果解析不到需要的运行时 GUID、模型或单位状态，会返回错误，不交付半条消息。

For an accepted heartbeat, `BoundMovementView::build_heartbeat_update` commits the next view
only if all object blocks can be built. If resolving an object fails, retrying the same movement
after resolving it can still produce the original update. Network delivery and acknowledgement
remain outside this helper.

`BoundMovementView::build_heartbeat_update` 只在对象区块全部构建成功后推进视野状态。
如果缺少对象数据，补齐后重试同一次移动仍能得到原本应发的更新。网络发送和确认不在此方法内。

`prepare_initial_world_view` builds a Wrath initial map-location packet and the NPC blocks for
the initial view, then retains that view for movement. The first heartbeat at the same position
does not create the same NPCs again. These are offline packet values, not a complete login sequence.

`prepare_initial_world_view` 同时准备 3.3.5a 入图位置和首批 NPC 区块，并把初始视野交给后续移动。
角色在原地发送第一条心跳时不会重复创建 NPC。这仍是离线消息构建，不是完整登录流程。

The `wrath_world_flow` integration test exercises the public helpers as a single byte stream:
initial map location, initial NPCs, a decoded movement heartbeat, and the resulting removal/create
blocks. It also checks that replaying the same position produces no new update and that a spawn
on a different map is excluded.

`wrath_world_flow` 集成测试把入图位置、初始 NPC、移动消息解码和视野增减串成一条离线消息流，
同时验证重复位置不产生新消息、其他地图的 NPC 不会混入。

`load_character_position` reads the saved map and position from the separate character database.
It accepts an account ID from the authenticated session and the requested character GUID; both
must match, and soft-deleted rows are excluded. The returned position converts into
`WorldEntryLocation`; the helper does not authenticate a session itself.

`load_character_position` 从独立角色库只读查询保存的地图和坐标。账号 ID 必须来自已认证会话，
并和角色 GUID 同时匹配；已软删除角色不返回。查询结果可转换成 `WorldEntryLocation`，
但查询本身不做身份认证。

`resolve_character_entry` maps a decoded 3.3.5a `CMSG_PLAYER_LOGIN` to the saved location for the
authenticated session's account. It rejects an empty or non-player GUID; another account's
character still produces no location. The isolated CI fixture exercises a serialized request.

`resolve_character_entry` 将解码后的 3.3.5a 选角消息映射到当前已认证账号所属角色的存档位置。
空 GUID、非玩家 GUID 会被拒绝，其他账号的角色不会返回位置。隔离 CI 验证了消息编码、解码和查询。

`load_character_world_snapshot` reads the selected character first, then loads NPC spawns and
models for that saved map from a separate world database. A refused selection does not initiate
world data queries. The MySQL fixture builds the initial NPC create block from this snapshot with
an explicitly supplied runtime GUID and initial NPC stats.

`load_character_world_snapshot` 先校验选中角色的归属，再从独立世界库加载该角色保存地图的 NPC
刷新和模型。拒绝选角时不查世界库。隔离 MySQL 测试用查得的数据加上显式提供的运行时 GUID 和
初始属性，构建首批 NPC 的创建区块。

`load_character_roster` reads active character summaries for the authenticated session's
account. It preserves saved character order, with GUID as a stable fallback, and returns the
basic customization and location fields needed to prepare a character-list response later.

`load_character_roster` 读取已认证账号的未删除角色列表，并保留存档排序，缺省时用 GUID 排序。
这一步提供角色外观和位置数据，还没有编到 3.3.5a 角色列表消息里。

`character_list_preview` encodes basic account-scoped roster data as a Wrath `SMSG_CHAR_ENUM`.
It preserves the stored order and includes basic customization, position, guild ID, and the
first-login marker. First-login characters advertise area zero, as the C++ core does. The database
reader also needs read access to `guild_member`. The character list also maps visual status and customization flags. Equipment, pets, and
server-policy flags are unresolved, so this is not a complete
character-screen response for a live client.

`character_list_preview` 将账号角色列表的基础字段编码成 3.3.5a 的 `SMSG_CHAR_ENUM`，
保留排序、外观、坐标和公会 ID。首次登录时区域字段按上游规则写入 0，查询需要读取 `guild_member`。已按上游规则编码外观状态和重塑标记；装备、宠物及服务端策略相关标记尚未接入。

`character_list_with_equipment` can add the base display ID and inventory type for each saved
equipment slot. Cache parsing keeps slot order; the world database lookup uses batched bound IDs
and leaves missing or malformed slots empty. Enchantment auras are not resolved yet.

`character_list_with_equipment` 保留装备槽顺序，从世界库读取基础外观 ID 和库存类型。
缺失或错误的槽位保留为空；目前不解析附魔光效。原有基础列表接口仍可使用。

`load_character_list_preview` resolves equipment and the current Hunter/Warlock pet across
the two read-only databases. A character shown as a ghost has no pet preview. Missing pet
templates, Death Knight-specific rules, and enchantment auras are not yet represented.

`load_character_list_preview` 从两套只读库解析装备和猎人／术士当前宠物。角色以幽灵状态展示时，
不显示宠物；暂未处理死亡骑士特例、缺失的宠物模板和附魔光效。

Active entries in `character_banned` mark a character as locked in the roster and prevent the
read-only entry lookup from resolving that character. Inactive historical rows have no effect.
This depends on the existing server's maintained active marker and is not an account login policy.

`character_banned` 中仍有效的记录会让角色在列表显示为锁定，并使入图查询不返回该角色。
历史失效记录不影响查询。这里只使用上游维护的有效状态，不替代账号登录验证。

`route_world_request` accepts decoded requests only in the trusted session stage that supports
them. Roster and character selection are restricted to the character screen, and movement is
restricted to the in-world stage. Before authentication, none of these world requests are routed.
The router does not authenticate, open sockets, or advance stages on its own.

`route_world_request` 按服务端提供的会话阶段分派已解码消息：角色列表和选角只在角色界面处理，
移动只在入图后处理，认证前拒绝这些世界请求。它不实现身份认证，也不打开网络端口。

`WorldSession` coordinates the character screen, loading, and in-world states for an existing
authenticated account. It looks up the selected character without accepting an account ID from
the packet, rejects requests during loading, and accepts the initial view only for the selected
mover and map. The test exercises this sequence against isolated databases; no authenticating
listener is provided.

`WorldSession` 将已认证账号的角色界面、加载中和入图后状态串联起来。账号不从客户端消息取得；
加载中不处理世界请求，初始视野必须与已选角色和地图匹配。隔离数据库测试不启动认证监听。
