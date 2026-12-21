# AzerothCore Rust

[English](#english) | [简体中文](#简体中文)

## English

AzerothCore Rust is a fork of [AzerothCore](https://github.com/azerothcore/azerothcore-wotlk).
It aims to reimplement the World of Warcraft: Wrath of the Lich King (3.3.5a) server in Rust,
using the upstream C++ server as a reference for behavior and client compatibility.

**Status: early development.** This branch still contains the upstream C++ implementation.
The first Rust component is a [read-only NPC spawn data tool](../docs/world-spawns.md), not a playable server.
For the C++ server, see the [upstream installation guide](https://www.azerothcore.org/wiki/installation).

| Branch | Purpose |
| --- | --- |
| `master` | Tracks the upstream C++ project; no Rust rewrite changes. |
| `develop` | Rust rewrite, development documentation, and development log. |

Commit messages use an English prefix and an English description: `<type>: <description>`.
For example: `docs: Add development notes`.

- [Development documentation](../docs/README.md)
- [Development log](../docs/development-log.md)

The upstream source is licensed under [GNU GPL v2](../LICENSE). See [AUTHORS](../AUTHORS)
for upstream credits. This is an independent community project, not an official Blizzard
Entertainment product.

## 简体中文

AzerothCore Rust 是 [AzerothCore](https://github.com/azerothcore/azerothcore-wotlk) 的分支项目，
目标是用 Rust 重写《魔兽世界：巫妖王之怒》3.3.5a 服务端，
以上游 C++ 服务端为基准，逐步验证游戏行为和客户端兼容性。

**项目状态：早期开发。** 本分支仍保留上游 C++ 实现。首个 Rust 组件是 [NPC 刷新记录查询工具](../docs/world-spawns.md)，并非可玩的服务端。
如需运行 C++ 版本，请参阅[上游安装文档](https://www.azerothcore.org/wiki/installation)。

| 分支 | 用途 |
| --- | --- |
| `master` | 跟踪上游 C++ 项目，不放入 Rust 重构改动。 |
| `develop` | 存放 Rust 重构、开发文档和开发记录。 |

提交消息采用英文前缀和英文描述：`<type>: <description>`。
例如：`docs: Add development notes`。

- [开发文档](../docs/README.md)
- [开发记录](../docs/development-log.md)

上游源码采用 [GNU GPL v2](../LICENSE) 许可证，贡献者见 [AUTHORS](../AUTHORS)。
本项目为独立社区项目，并非暴雪娱乐官方产品。
