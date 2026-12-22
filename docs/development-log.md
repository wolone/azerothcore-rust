# Development Log / 开发记录

Record completed changes, verification results, and open questions here. Put the newest entry first.

记录已完成的改动、验证结果和待解决的问题，最新记录放在最前面。

## 2026-12-22

### Stock auth database handoff / 上游登录库交接

- Read only the current session record from the stock auth schema and verify the request using the existing library. The initial conservative policy admits only the configured open Wrath realm, fresh session from the recorded IPv4 peer, permitted security level, non-banned and offline account without an unresolved country restriction.
- The isolated third MySQL schema tests forbidden account, expired or missing session, wrong peer, IP ban and restricted or offline realm. No production database access, login writes, public socket listener, or multi-session policy is implemented.
- 接入上游登录库只读会话查询，要求正确服务器版本、同一可信 IPv4、近期登录会话、服务器准入权限及未封禁。对尚未支持的限制保守拒绝；所有数据均为 CI 合成夹具。

### Verified login-service handoff / 已验证的登录服务交接

- Added the established [wow_srp](https://docs.rs/wow_srp/0.7.0/wow_srp/wrath_header/) library for Wrath compatibility at the authentication boundary. The trusted login service supplies the already-authorized account; the proof must verify before the Rust world session is created.
- The synthetic fixture now enters through the library-backed proof check. Account, build, realm, and invalid proof rejections are tested. There is no public listener or custom cryptography; a future transport must preserve account policy, challenge expiration, input limits, and generic client-facing failures.
- 复用现有库验证 Wrath 登录证明，通过后才能进入 Rust 世界会话。隔离账户测试验证正确交接与拒绝错误账号、客户端版本、服务器及证明。尚未接入真实登录服务、网络监听或原版客户端。
- [Authentication handoff CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50947157979): valid and rejected proof cases plus the isolated typed session loop.

### NPC minimum-level stats / NPC 最低等级属性

- Loaded the primary map templates and their class-level base health, faction and speed multipliers. The fixture uses expansion-specific health and explicit rank rates; the preview does not select a random live level or infer missing data.
- 读取当前地图主模板的职业等级基础生命值、阵营及速度倍率；隔离测试按资料片选择生命值并显式传入精英倍率。不把最低等级预览当作完整生物重生逻辑。
- [NPC database stats CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50946352189): expansion-specific health, missing class-level rows, map isolation, and database-backed health in the initial NPC object.

### Bounded post-authentication request processing / 认证后的有界请求处理

- Connected typed roster, selection, map entry and movement requests to a single sequential session loop with bounded channels and disconnect cleanup. The caller still supplies authenticated identity, validated messages and live NPC data; this is not a public network listener.
- 在有界消息通道中串接角色列表、选角、入图、移动；断开时丢弃会话，错误终止处理。认证、消息校验及 NPC 实例仍由可信调用方负责。
- [Bounded session CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50943519770): one-slot request and response channels, account roster, selected map, NPC visibility changes, duplicate suppression and clean disconnect.

- Wired the offline character screen, map loading, and movement into an authenticated-account world session.
- Initial view must match the selected mover and map; mismatches leave loading state unchanged.
- 用同一离线会话状态串联角色列表、选角、入图和移动；不匹配角色或地图时保留加载状态。

- [World session CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50938273551), including mismatched initial views, preserved loading state, and movement from the selected character's initial view.
- 下一阶段：把现有离线会话接到受控的服务器 I/O 测试，从已验证的身份交接、消息边界和会话清理做起。复用既有认证实现，不跳过认证；原版客户端验收仍单独进行。

### Trusted request stages / 可信请求阶段

- Added offline request routing for the authenticated character screen and in-world movement stages.
- Before authentication, roster, selection, and movement are rejected. Stage and authentication remain caller-owned.
- 新增离线请求路由：认证前拒绝世界请求，选角阶段和入图后的移动分开处理。不会自行认证或启用监听。

- [Request-stage routing CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50937947535).

### Active character restrictions / 有效角色限制

- Matched AzerothCore's active character restriction: mark the roster row as locked and reject entry lookup while the restriction is active.
- The MySQL fixture verifies inactive history and multiple restriction rows do not duplicate roster entries.
- 对齐上游角色限制：有效时在列表标锁且不返回入图位置；历史失效记录不拦截，多条记录不会重复列角色。

- [Active character restrictions CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50937611603).

### Current pet preview / 当前宠物预览

- Connected the character-list preview to the current Hunter/Warlock pets, resolving family from world templates.
- The dual-schema test checks active-slot filtering and hides pets for ghost previews.
- 补齐猎人和术士当前宠物的预览；双库测试验证当前槽过滤、世界库宠物种类和幽灵角色隐藏宠物。

- [Current pet preview CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50937251772).

### Equipment appearance / 装备外观

- Added basic equipment appearance for Wrath character lists using saved slots and world item templates.
- Kept slot alignment on malformed or missing items. Enchantment aura lookups are not implemented.
- 角色列表可用角色库装备槽和世界库物品模板生成基础外观；异常或缺失槽位不挪动，附魔光效尚未接入。

- [Equipment appearance CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50936376183).

### Character display flags / 角色列表状态标记

- Mapped the Wrath character preview's hide-helm, hide-cloak, ghost, rename, and customization fields using AzerothCore's precedence rules.
- Treats these fields only as display metadata; this does not change login or moderation rules.
- 按上游规则补齐隐藏头盔／披风、幽灵、重命名和重塑标记，保留复活覆盖及重塑优先级。此处只影响列表展示。

- [Character flag CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50935794380).

### Guild and first login / 公会和首次登录

- Added guild IDs and first-login behavior to the Wrath character list, including area zero on first login.
- Kept the guild join optional so characters without a guild remain in the roster.
- 补齐角色列表的公会 ID 和首次登录标记，首次登录的区域按上游规则置为 0；无公会角色仍会列出。

- [Guild and first-login CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50934216628).

### Wrath character list preview / 3.3.5a 角色列表基础消息

- Added an offline Wrath character list preview from basic roster data.
- Unit and isolated MySQL tests cover serialization, ordering, customization, and invalid rows.
- 新增离线 3.3.5a 角色列表基础消息，并验证 DB 排序和外观字段能够进入消息；装备、公会和宠物尚未接入。

- [Character list preview CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50933807582).

### Account character roster / 账号角色列表

- Added a session-account-scoped character roster query with saved ordering and basic appearance/location data.
- Applied both soft-deletion markers to the roster and single-character lookup.
- 新增按账号隔离的角色列表读取，保留原有排序；两类软删除标记均会过滤。

- [Character roster CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50933434924).

### Selected character world snapshot / 选角后的世界快照

- Added a read-only bridge from selected characters to their saved map's NPC spawns and model definitions.
- The dual-schema CI fixture builds an initial NPC update from actual query results without a real client or database writes.
- 串联选角、角色存档和世界库数据，隔离双库测试使用查得的记录构建首批 NPC 消息；不连接原版客户端，也不写业务库。

- [Dual-schema snapshot CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50933069744).

### Wrath character selection / 3.3.5a 选角

- Connected decoded Wrath character selection to account-scoped saved entry locations.
- The MySQL fixture exercises a serialized selection request and rejects invalid GUIDs and cross-account selections.
- 接通 3.3.5a 选角消息与账号所属角色的入图位置读取；隔离测试验证无效 GUID 和跨账号选择不会得到位置。

- [Character selection CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50932668054).

### Character positions / 角色存档位置

- Added a read-only character position lookup scoped to the authenticated account and requested character.
- Added a separate disposable MySQL character schema fixture for owner matches, cross-account denial, deleted characters, and the entry conversion.
- 新增角色库的只读入图位置查询，要求同时匹配已认证账号和角色 GUID；隔离 MySQL 验证非所属和软删除角色不会返回。

- [Character position MySQL CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50932162160).

### Offline world message flow / 离线入图和移动消息流

- Added a public-API integration test for the offline Wrath map and movement byte stream with NPC additions and removals.
- Checked message order, duplicate suppression, and cross-map isolation.
- 新增 3.3.5a 离线消息流集成测试，串联入图、移动解码和 NPC 进出视野，检查顺序、重复抑制以及地图隔离。

- [World message flow CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50931850715).

### Initial map view / 入图初始视野

- Added offline Wrath initial map-location and NPC-view preparation for a server-authorized character.
- Seeded movement tracking from the initial view so an unchanged first heartbeat does not duplicate NPC creates.
- 新增离线入图位置和首批 NPC 的消息构建；复用初始视野，避免第一条原地心跳重复创建。

- [Initial world view CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50931538374).

### Retryable movement updates / 可重试移动更新

- Bound heartbeat-to-update building commits the new view only after object resolution succeeds.
- A test now retries the same heartbeat after missing runtime data is supplied, without losing the create event.
- 对象数据全部就绪后才更新视野；缺少数据后重试同一条移动，仍能生成 NPC 创建消息。

- [Movement retry CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50931000265).

### Combined visibility update / 合并视野更新

- Combined NPC removal and creation blocks in a single Wrath visibility update with removal first.
- Missing runtime data fails the whole packet build; an empty delta does not produce a packet.
- 将 NPC 离开和进入视野合成一条更新消息，先移除后创建；数据不齐就报错，空差量不发包。

- [Combined visibility CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50930684461).

### NPC creation / NPC 进入视野

- Added Wrath NPC create blocks using supplied runtime identity, selected model, position, and initial unit values.
- Added an offline enter/leave test with the same runtime object GUID and input checks for invalid identity and state.
- 新增 3.3.5a NPC 创建区块，使用调用方提供的运行时 GUID、模型、坐标和初始属性。
- 增加离线进出视野编码测试，同一个运行时 GUID 对应创建和移除；尚未联调原版客户端。

- [NPC creation CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50930113308) with an offline enter/leave roundtrip.

### NPC model data / NPC 模型数据

- Added an optional NPC model query for primary templates: display ID, scale, index, and raw weight.
- Extended the isolated MySQL test to cover model order, shared templates, empty model lists, and combined options.
- 新增 NPC 主模板的模型数据查询，保留显示 ID、缩放、模型索引和原始权重。默认输出不变。
- 扩展隔离 MySQL 测试，覆盖模型排序、多个刷新点共享模板、无模型及选项组合。

- [Model reader CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50928979019), including model ordering, missing model configuration, and unchanged default CLI output.

### Out-of-range objects / NPC 离开视野

- Added an outbound Wrath out-of-range object block for NPCs that leave the simulated view.
- The adapter requires runtime GUIDs and does not treat database spawn IDs as client-visible IDs.
- 新增离线编码 NPC 离开视野的 3.3.5a 对象更新，要求调用方提供运行时对象 GUID。

- [Out-of-range object CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50926141142), including offline server-frame encoding and decoding.

### Bound movement view / 绑定角色视野

- Bound each movement view to a server-selected mover and map. Rejected GUIDs and invalid positions leave the view unchanged.
- 将移动视野绑定到服务端选定的角色和地图，拒绝其他角色的消息和无效坐标，不改变现有视野。

- [Bound mover CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50925821047).

### Wrath heartbeat adapter / 3.3.5a 心跳适配

- Added an optional Wrath 3.3.5a movement heartbeat adapter using the existing `wow_world_messages` crate.
- Added a synthetic frame test that decodes a position and exercises the existing NPC visibility tracker.
- 新增可选的 3.3.5a 移动心跳适配器，用合成消息验证解码位置后能驱动现有 NPC 视野差量。
- 本阶段不接入网络、不处理账号认证，也不将客户端坐标直接视为服务端权威状态。

- [Heartbeat adapter CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50925432452) with the optional feature enabled.

### Offline map replay / 离线地图回放

- Added an offline map replay example using exported spawn data and JSON waypoints.
- CI uses a sparse Rust checkout and verifies the replay against the same fixture used by the MySQL CLI test.
- 新增离线地图回放示例，从导出的刷新数据和 JSON 路径逐帧生成视野差量。
- CI 缩小检出范围，并用 MySQL 命令行测试的同一份数据验证回放。

- [Replay CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50924160403), including the full route test against exported MySQL fixture data.

### Movement visibility deltas / 移动视野差量

- Added a single-map visibility tracker that reports deterministic entered and left GUIDs between updates.
- 新增单地图视野差量计算，移动时返回进入和离开范围的刷新 GUID；仍是距离模型，不包含网络与客户端同步。

- [Visibility tracker CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50923777028).

### Radius filtering / 半径筛选

- Added a reusable XY radius filter and optional `--near X Y RADIUS` for spawn records on a single map.
- Extended MySQL CLI verification to combine the radius filter and template choice output.
- 新增可复用的单地图 XY 半径筛选，命令行可用 `--near X Y RADIUS`，并在 MySQL 测试中验证它与候选模板输出组合使用。

- [Radius filtering CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50923402103), including the combined MySQL CLI test.

### NPC template choices / NPC 候选模板

- Extracted reusable Rust world-data readers and added optional `--choices` output for raw NPC template weights.
- Extended the MySQL smoke fixture to cover choice ordering, spawn type isolation, and unchanged default output.
- 提取可复用的 Rust 世界数据读取模块，新增可选的 `--choices` 输出，显示 NPC 候选模板原始权重。
- 扩展 MySQL 验证数据，覆盖候选项排序、刷新类型隔离和默认输出兼容性。

- [Choice reader CI passed](https://github.com/wolone/azerothcore-rust/actions/runs/50922572691), including MySQL verification and unchanged default output.

### Rust CI setup / Rust CI 配置

- Configured Rust CI for `develop` with formatting, linting, unit tests, and an isolated MySQL CLI smoke test.
- [The first run](https://github.com/wolone/azerothcore-rust/actions/runs/50921668221) passed formatting, Clippy, unit tests, and the MySQL 8.4 CLI smoke test.
- 为 `develop` 配置 Rust CI：格式检查、Clippy、单元测试和隔离的 MySQL 命令行验证。
- [首次运行](https://github.com/wolone/azerothcore-rust/actions/runs/50921668221)通过全部检查，验证了 Rust 构建及临时 MySQL 8.4 上的命令行查询。

### First Rust component / 首个 Rust 组件

- Added the first [Rust world-data tool](world-spawns.md): query one map’s primary-template NPC spawn rows without writing to the database.
- Checked the exact SQL on a synthetic fixture: map filter, GUID order, repeated templates, missing templates, and Unicode names.
- Rust compilation and MySQL verification remain pending; no C++ code or SQL migrations changed.

- 新增首个 [Rust 世界数据工具](world-spawns.md)，只读查询指定地图的 NPC 主模板刷新记录。
- 使用合成数据验证查询的地图筛选、GUID 排序、重复模板、缺失模板和 Unicode 名称。
- Rust 编译和 MySQL 联调待验证；未修改 C++ 代码或 SQL 迁移。

### Branch and documentation setup / 分支和文档初始化

- Created `develop` from `master` for the Rust rewrite. The upstream C++ baseline remains on `master`.
- Rewrote the repository README in English and Simplified Chinese and added the development documentation index.
- Adopted `<type>: <description>` with both the prefix and description in English.
- Documentation and branch setup only; no server implementation changed.

- 从 `master` 创建 `develop` 作为 Rust 重构开发分支，`master` 保留上游 C++ 基线。
- 将仓库 README 改写为英文和简体中文，新增开发文档索引。
- 确定提交格式为 `<type>: <description>`，前缀和描述均使用英文。
- 本次只涉及文档和分支设置，未修改服务端实现。
